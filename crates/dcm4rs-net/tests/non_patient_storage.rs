//! A loopback C-STORE of a non-patient object through its SOP Class constant.

use std::sync::{Arc, Mutex};
use std::thread;

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    ContextProposal, Scp, ScpConfig, ScpHandler, Scu, ScuConfig, StoreRequest, StoreResponse,
    SEGMENTATION_STORAGE_SOP_CLASS,
};

const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const INSTANCE: &str = "1.2.3.4.5.6.7.8.9.10";

const SOP_CLASS_UID: Tag = Tag::new(0x0008, 0x0016);
const SOP_INSTANCE_UID: Tag = Tag::new(0x0008, 0x0018);
const SEGMENT_LABEL: Tag = Tag::new(0x0062, 0x0002);
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

#[derive(Default)]
struct SegmentationHandler {
    seen: Mutex<Vec<(String, Vec<u8>)>>,
}

impl ScpHandler for SegmentationHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == SEGMENTATION_STORAGE_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn store(&self, request: StoreRequest<'_>) -> dcm4rs_net::Result<StoreResponse> {
        self.seen
            .lock()
            .expect("lock")
            .push((request.sop_class.to_owned(), request.data.to_vec()));
        Ok(StoreResponse::success())
    }
}

#[test]
fn a_segmentation_object_is_stored() {
    let handler = Arc::new(SegmentationHandler::default());
    let scp = Scp::bind_with("127.0.0.1:0", ScpConfig::default(), handler.clone()).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());

    let proposals = [ContextProposal::new(
        1,
        SEGMENTATION_STORAGE_SOP_CLASS,
        &[EXPLICIT_LE],
    )];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");

    let mut dataset = DataSet::new();
    let _ = dataset.set(
        SOP_CLASS_UID,
        Vr::Ui,
        Value::from_str(SEGMENTATION_STORAGE_SOP_CLASS),
    );
    let _ = dataset.set(SOP_INSTANCE_UID, Vr::Ui, Value::from_str(INSTANCE));
    let _ = dataset.set(PATIENT_NAME, Vr::Pn, Value::from_str("SEG^TEST"));
    let _ = dataset.set(SEGMENT_LABEL, Vr::Lo, Value::from_str("LIVER"));

    let response = scu
        .store(SEGMENTATION_STORAGE_SOP_CLASS, INSTANCE, &dataset)
        .expect("store");
    assert!(response.is_success());
    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");

    let seen = handler.seen.lock().expect("lock");
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, SEGMENTATION_STORAGE_SOP_CLASS);
    let parsed = DataSet::read(&seen[0].1, TransferSyntax::ExplicitVrLittleEndian)
        .expect("decode stored data set");
    assert_eq!(
        parsed.string(SEGMENT_LABEL).expect("segment label"),
        "LIVER"
    );
}
