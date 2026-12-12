#![cfg(feature = "tls")]

mod common;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use common::Pki;
use dcm4rs::DataSet;
use dcm4rs_net::{
    ContextProposal, Error, GetInstance, GetRequest, Scp, ScpConfig, ScpHandler, Scu, ScuConfig,
    StoreResponse, TlsClient, TlsServer,
};

fn provider(
    pki: &Pki,
    configure: impl FnOnce(TlsServer) -> TlsServer,
) -> (SocketAddr, thread::JoinHandle<Result<(), Error>>) {
    let config = ScpConfig {
        tls: Some(configure(
            TlsServer::from_pem(
                pki.server_cert_pem.as_bytes(),
                pki.server_key_pem.as_bytes(),
            )
            .expect("provider TLS"),
        )),
        ..ScpConfig::default()
    };
    let scp = Scp::bind_with_config("127.0.0.1:0", config).expect("bind");
    let addr = scp.local_addr().expect("address");
    let handle = thread::spawn(move || scp.serve_one());
    (addr, handle)
}

fn requestor(pki: &Pki, configure: impl FnOnce(TlsClient) -> TlsClient) -> ScuConfig {
    ScuConfig {
        tls: Some(configure(
            TlsClient::with_roots_pem(pki.ca_pem.as_bytes()).expect("roots"),
        )),
        ..ScuConfig::default()
    }
}

#[test]
fn an_echo_over_tls_with_a_trusted_root_succeeds() {
    let pki = Pki::new();
    let (addr, handle) = provider(&pki, |tls| tls);
    let mut scu = Scu::connect(addr, &requestor(&pki, |tls| tls)).expect("associate");
    scu.echo().expect("echo");
    scu.release().expect("release");
    handle.join().expect("thread").expect("serve");
}

#[test]
fn an_untrusted_provider_is_rejected() {
    let pki = Pki::new();
    let (addr, handle) = provider(&pki, |tls| tls);
    let config = ScuConfig {
        tls: Some(TlsClient::with_webpki_roots()),
        ..ScuConfig::default()
    };
    let error = Scu::connect(addr, &config).unwrap_err();
    assert!(matches!(error, Error::Io(_)));
    let _ = handle.join();
}

#[test]
fn an_unverified_provider_is_accepted() {
    let pki = Pki::new();
    let (addr, handle) = provider(&pki, |tls| tls);
    let config = ScuConfig {
        tls: Some(TlsClient::unverified()),
        ..ScuConfig::default()
    };
    let mut scu = Scu::connect(addr, &config).expect("associate");
    scu.echo().expect("echo");
    scu.release().expect("release");
    handle.join().expect("thread").expect("serve");
}

#[test]
fn a_verify_peer_refusal_aborts_the_association() {
    let pki = Pki::new();
    let (addr, handle) = provider(&pki, |tls| tls);
    let config = ScuConfig {
        tls: Some(TlsClient::unverified_with(Arc::new(
            |_chain: &[Vec<u8>]| Err("not ours".to_owned()),
        ))),
        ..ScuConfig::default()
    };
    let error = Scu::connect(addr, &config).unwrap_err();
    assert!(matches!(error, Error::Io(_)));
    let _ = handle.join();
}

#[test]
fn a_verify_peer_callback_sees_the_provider_chain() {
    let pki = Pki::new();
    let (addr, handle) = provider(&pki, |tls| tls);
    let seen = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&seen);
    let config = requestor(&pki, |tls| {
        tls.verify_peer(Arc::new(move |chain| {
            assert!(!chain.is_empty(), "the provider chain is empty");
            flag.store(true, Ordering::SeqCst);
            Ok(())
        }))
    });
    let mut scu = Scu::connect(addr, &config).expect("associate");
    scu.echo().expect("echo");
    scu.release().expect("release");
    assert!(seen.load(Ordering::SeqCst));
    handle.join().expect("thread").expect("serve");
}

#[test]
fn the_provider_requires_a_client_certificate() {
    let pki = Pki::new();
    let (addr, handle) = provider(&pki, |tls| {
        tls.require_client_certificate(pki.ca_pem.as_bytes())
            .expect("client roots")
    });
    let error = Scu::connect(addr, &requestor(&pki, |tls| tls)).unwrap_err();
    assert!(matches!(error, Error::Io(_)));
    let _ = handle.join();

    let (addr, handle) = provider(&pki, |tls| {
        tls.require_client_certificate(pki.ca_pem.as_bytes())
            .expect("client roots")
    });
    let config = requestor(&pki, |tls| {
        tls.with_client_certificate(
            pki.client_cert_pem.as_bytes(),
            pki.client_key_pem.as_bytes(),
        )
        .expect("client certificate")
    });
    let mut scu = Scu::connect(addr, &config).expect("associate");
    scu.echo().expect("echo");
    scu.release().expect("release");
    handle.join().expect("thread").expect("serve");
}

#[test]
fn the_provider_checks_the_requestor_chain() {
    let pki = Pki::new();
    let (addr, handle) = provider(&pki, |tls| {
        tls.verify_client(Arc::new(|_chain: &[Vec<u8>]| Err("refused".to_owned())))
    });
    let config = requestor(&pki, |tls| {
        tls.with_client_certificate(
            pki.client_cert_pem.as_bytes(),
            pki.client_key_pem.as_bytes(),
        )
        .expect("client certificate")
    });
    let error = Scu::connect(addr, &config).unwrap_err();
    assert!(matches!(error, Error::Io(_) | Error::Dimse(_)));
    let _ = handle.join();
}

const GET: &str = "1.2.840.10008.5.1.4.1.2.2.3";
const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const INSTANCE: &str = "1.2.3.4.5.6.7.8.9";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

struct GetHandler;

impl ScpHandler for GetHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == GET || abstract_syntax == CT
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn get(&self, _request: GetRequest<'_>) -> dcm4rs_net::Result<Vec<GetInstance>> {
        Ok(vec![GetInstance {
            sop_class: CT.to_owned(),
            sop_instance: INSTANCE.to_owned(),
            data: DataSet::new(),
        }])
    }
}

#[test]
fn a_c_get_over_tls_succeeds() {
    let pki = Pki::new();
    let config = ScpConfig {
        tls: Some(
            TlsServer::from_pem(
                pki.server_cert_pem.as_bytes(),
                pki.server_key_pem.as_bytes(),
            )
            .expect("provider TLS"),
        ),
        ..ScpConfig::default()
    };
    let scp = Scp::bind_with("127.0.0.1:0", config, Arc::new(GetHandler)).expect("bind");
    let addr = scp.local_addr().expect("address");
    let handle = thread::spawn(move || scp.serve_one());

    let proposals = [
        ContextProposal::new(1, GET, &[EXPLICIT_LE]),
        ContextProposal::new(3, CT, &[EXPLICIT_LE]),
    ];
    let mut scu = Scu::connect_with_contexts(addr, &requestor(&pki, |tls| tls), &proposals)
        .expect("associate");
    let result = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .expect("get");
    assert!(result.is_success());
    assert_eq!(result.completed, 1);
    assert_eq!(result.failed, 0);
    assert_eq!(result.warning, 0);

    scu.release().expect("release");
    handle.join().expect("thread").expect("serve");
}
