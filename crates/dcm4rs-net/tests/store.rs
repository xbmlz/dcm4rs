//! A loopback C-STORE association with a provider handler.

use std::sync::{Arc, Mutex};
use std::thread;

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    ContextProposal, Scp, ScpConfig, ScpHandler, Scu, ScuConfig, StoreRequest, StoreResponse,
};

const VERIFICATION: &str = "1.2.840.10008.5.1.4.1.1.1";
const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const INSTANCE: &str = "1.2.3.4.5.6.7.8.9";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

const SOP_CLASS_UID: Tag = Tag::new(0x0008, 0x0016);
const SOP_INSTANCE_UID: Tag = Tag::new(0x0008, 0x0018);
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

#[derive(Default)]
struct StoreHandler {
    seen: Mutex<Vec<(String, String, Vec<u8>)>>,
}

impl ScpHandler for StoreHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == VERIFICATION || abstract_syntax == CT
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn store(&self, request: StoreRequest<'_>) -> dcm4rs_net::Result<StoreResponse> {
        self.seen.lock().expect("lock").push((
            request.sop_class.to_owned(),
            request.sop_instance.to_owned(),
            request.data.to_vec(),
        ));
        Ok(StoreResponse::success())
    }
}

#[test]
fn c_store_round_trip() {
    let handler = Arc::new(StoreHandler::default());
    let scp = Scp::bind_with("127.0.0.1:0", ScpConfig::default(), handler.clone()).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());

    let proposals = [
        ContextProposal::new(1, VERIFICATION, &[EXPLICIT_LE]),
        ContextProposal::new(3, CT, &[EXPLICIT_LE]),
    ];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");
    assert_eq!(scu.contexts().len(), 2);

    let mut dataset = DataSet::new();
    let _ = dataset.set(SOP_CLASS_UID, Vr::Ui, Value::from_str(CT));
    let _ = dataset.set(SOP_INSTANCE_UID, Vr::Ui, Value::from_str(INSTANCE));
    let _ = dataset.set(PATIENT_NAME, Vr::Pn, Value::from_str("STORE^TEST"));

    let response = scu.store(CT, INSTANCE, &dataset).expect("store");
    assert!(response.is_success());
    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");

    let seen = handler.seen.lock().expect("lock");
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, CT);
    assert_eq!(seen[0].1, INSTANCE);
    let parsed = DataSet::read(&seen[0].2, TransferSyntax::ExplicitVrLittleEndian)
        .expect("decode stored data set");
    assert_eq!(
        parsed.string(PATIENT_NAME).expect("patient name"),
        "STORE^TEST"
    );
}

struct FailingHandler;

impl ScpHandler for FailingHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == CT
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        abstract_syntax == CT && transfer_syntax == EXPLICIT_LE
    }

    fn store(&self, _request: StoreRequest<'_>) -> dcm4rs_net::Result<StoreResponse> {
        Err(dcm4rs_net::Error::Dimse("refusing the store".to_owned()))
    }
}

#[test]
fn a_handler_failure_is_returned_as_status() {
    let scp = Scp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(FailingHandler),
    )
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());

    let proposals = [ContextProposal::new(3, CT, &[EXPLICIT_LE])];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");
    let response = scu.store(CT, INSTANCE, &DataSet::new()).expect("store");
    assert!(!response.is_success());
    assert_eq!(response.status, 0xC000);
    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");
}
