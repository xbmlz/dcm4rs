//! A loopback Verification association over TLS with Tokio.

#![cfg(feature = "tokio-tls")]

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use common::Pki;
use dcm4rs::DataSet;
use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, Error, GetInstance, GetRequest, ScpConfig, ScpHandler,
    ScuConfig, StoreResponse, TlsClient, TlsServer,
};

async fn provider(
    pki: &Pki,
    configure: impl FnOnce(TlsServer) -> TlsServer,
) -> (AsyncScp, SocketAddr) {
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
    let scp = AsyncScp::bind_with_config("127.0.0.1:0", config)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    (scp, addr)
}

async fn requestor(pki: &Pki, configure: impl FnOnce(TlsClient) -> TlsClient) -> ScuConfig {
    ScuConfig {
        tls: Some(configure(
            TlsClient::with_roots_pem(pki.ca_pem.as_bytes()).expect("roots"),
        )),
        ..ScuConfig::default()
    }
}

#[tokio::test]
async fn an_echo_over_tls_with_a_trusted_root_succeeds_async() {
    let pki = Pki::new();
    let (scp, addr) = provider(&pki, |tls| tls).await;
    let server = tokio::spawn(async move { scp.serve_one().await });

    let mut scu = AsyncScu::connect(addr, &requestor(&pki, |tls| tls).await)
        .await
        .expect("associate");
    scu.echo().await.expect("echo");
    scu.release().await.expect("release");

    server.await.expect("server task").expect("serve");
}

#[tokio::test]
async fn an_unverified_provider_is_accepted_async() {
    let pki = Pki::new();
    let (scp, addr) = provider(&pki, |tls| tls).await;
    let server = tokio::spawn(async move { scp.serve_one().await });

    let config = ScuConfig {
        tls: Some(TlsClient::unverified()),
        ..ScuConfig::default()
    };
    let mut scu = AsyncScu::connect(addr, &config).await.expect("associate");
    scu.echo().await.expect("echo");
    scu.release().await.expect("release");

    server.await.expect("server task").expect("serve");
}

#[tokio::test]
async fn an_untrusted_provider_is_rejected_async() {
    let pki = Pki::new();
    let (scp, addr) = provider(&pki, |tls| tls).await;
    let server = tokio::spawn(async move { scp.serve_one().await });

    let config = ScuConfig {
        tls: Some(TlsClient::with_webpki_roots()),
        ..ScuConfig::default()
    };
    let error = AsyncScu::connect(addr, &config).await.unwrap_err();
    assert!(matches!(error, Error::Io(_)));
    let _ = server.await;
}

#[tokio::test]
async fn a_verify_peer_refusal_aborts_the_association_async() {
    let pki = Pki::new();
    let (scp, addr) = provider(&pki, |tls| tls).await;
    let server = tokio::spawn(async move { scp.serve_one().await });

    let config = ScuConfig {
        tls: Some(TlsClient::unverified_with(Arc::new(
            |_chain: &[Vec<u8>]| Err("not ours".to_owned()),
        ))),
        ..ScuConfig::default()
    };
    let error = AsyncScu::connect(addr, &config).await.unwrap_err();
    assert!(matches!(error, Error::Io(_)));
    let _ = server.await;
}

#[tokio::test]
async fn the_provider_requires_a_client_certificate_async() {
    let pki = Pki::new();
    let (scp, addr) = provider(&pki, |tls| {
        tls.require_client_certificate(pki.ca_pem.as_bytes())
            .expect("client roots")
    })
    .await;
    let server = tokio::spawn(async move { scp.serve_one().await });

    let error = AsyncScu::connect(addr, &requestor(&pki, |tls| tls).await)
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Io(_)));
    let _ = server.await;

    let (scp, addr) = provider(&pki, |tls| {
        tls.require_client_certificate(pki.ca_pem.as_bytes())
            .expect("client roots")
    })
    .await;
    let server = tokio::spawn(async move { scp.serve_one().await });
    let config = requestor(&pki, |tls| {
        tls.with_client_certificate(
            pki.client_cert_pem.as_bytes(),
            pki.client_key_pem.as_bytes(),
        )
        .expect("client certificate")
    })
    .await;
    let mut scu = AsyncScu::connect(addr, &config).await.expect("associate");
    scu.echo().await.expect("echo");
    scu.release().await.expect("release");

    server.await.expect("server task").expect("serve");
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

#[tokio::test]
async fn a_c_get_over_tls_succeeds_async() {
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
    let scp = AsyncScp::bind_with("127.0.0.1:0", config, Arc::new(GetHandler))
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [
        ContextProposal::new(1, GET, &[EXPLICIT_LE]),
        ContextProposal::new(3, CT, &[EXPLICIT_LE]),
    ];
    let mut scu =
        AsyncScu::connect_with_contexts(addr, &requestor(&pki, |tls| tls).await, &proposals)
            .await
            .expect("associate");
    let result = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect("get");
    assert!(result.is_success());
    assert_eq!(result.completed, 1);
    assert_eq!(result.failed, 0);
    assert_eq!(result.warning, 0);

    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}

#[tokio::test]
async fn a_silent_provider_times_out_the_handshake_async() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("address");
    let silent = tokio::spawn(async move {
        let (_stream, _) = listener.accept().await.expect("accept");
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let config = ScuConfig {
        timeout: Some(Duration::from_millis(300)),
        tls: Some(TlsClient::unverified()),
        ..ScuConfig::default()
    };
    let error = AsyncScu::connect(addr, &config).await.unwrap_err();
    assert!(matches!(error, Error::Io(_)));
    silent.abort();
}
