//! A loopback Relevant Patient Information query.

use std::sync::Arc;
use std::thread;

use dcm4rs::{DataSet, Tag, Value, Vr};
use dcm4rs_net::{
    ContextProposal, FindRequest, Scp, ScpConfig, ScpHandler, Scu, ScuConfig,
    GENERAL_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS,
};

const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

struct InformationHandler;

impl ScpHandler for InformationHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == GENERAL_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn find(&self, request: FindRequest<'_>) -> dcm4rs_net::Result<Vec<DataSet>> {
        let _ = request;
        let mut dataset = DataSet::new();
        let _ = dataset.set(PATIENT_NAME, Vr::Pn, Value::from_str("PATIENT^NAME"));
        Ok(vec![dataset])
    }
}

fn proposals() -> [ContextProposal; 1] {
    [ContextProposal::new(
        1,
        GENERAL_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS,
        &[EXPLICIT_LE],
    )]
}

#[test]
fn a_relevant_patient_information_query_is_answered() {
    let handler = Arc::new(InformationHandler);
    let scp = Scp::bind_with("127.0.0.1:0", ScpConfig::default(), handler).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals()).expect("associate");

    let mut names = Vec::new();
    let status = scu
        .relevant_patient_information(
            GENERAL_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS,
            &DataSet::new(),
            |response| {
                names.push(response.string(PATIENT_NAME)?.to_string());
                Ok(())
            },
        )
        .expect("query");
    assert_eq!(status, 0);
    assert_eq!(names, vec!["PATIENT^NAME"]);

    scu.release().expect("release");
    server.join().expect("server").expect("serve");
}

#[test]
fn a_relevant_patient_information_query_can_stop() {
    let handler = Arc::new(InformationHandler);
    let scp = Scp::bind_with("127.0.0.1:0", ScpConfig::default(), handler).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals()).expect("associate");

    let mut received = 0;
    let status = scu
        .relevant_patient_information_until(
            GENERAL_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS,
            &DataSet::new(),
            |_| {
                received += 1;
                Ok(true)
            },
        )
        .expect("query");
    assert_eq!(status, 0);
    assert_eq!(received, 1);

    scu.release().expect("release");
    server.join().expect("server").expect("serve");
}
