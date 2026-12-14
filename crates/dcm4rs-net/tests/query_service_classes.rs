//! A loopback query through one of the typed query service class constants.

use std::sync::Arc;
use std::thread;

use dcm4rs::{DataSet, Tag, Value, Vr};
use dcm4rs_net::{
    ContextProposal, FindRequest, Scp, ScpConfig, ScpHandler, Scu, ScuConfig,
    HANGING_PROTOCOL_FIND_SOP_CLASS, PRODUCT_CHARACTERISTICS_QUERY_SOP_CLASS,
};

const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const PROTOCOL_NAME: Tag = Tag::new(0x0072, 0x0002);

struct HangingProtocolHandler;

impl ScpHandler for HangingProtocolHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == HANGING_PROTOCOL_FIND_SOP_CLASS
            || abstract_syntax == PRODUCT_CHARACTERISTICS_QUERY_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn find(&self, request: FindRequest<'_>) -> dcm4rs_net::Result<Vec<DataSet>> {
        let _ = request;
        let mut dataset = DataSet::new();
        let _ = dataset.set(PROTOCOL_NAME, Vr::Lo, Value::from_str("CT HEAD"));
        Ok(vec![dataset])
    }
}

#[test]
fn a_hanging_protocol_query_is_answered() {
    let handler = Arc::new(HangingProtocolHandler);
    let scp = Scp::bind_with("127.0.0.1:0", ScpConfig::default(), handler).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    let proposals = [ContextProposal::new(
        1,
        HANGING_PROTOCOL_FIND_SOP_CLASS,
        &[EXPLICIT_LE],
    )];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");

    let mut names = Vec::new();
    let status = scu
        .find(
            HANGING_PROTOCOL_FIND_SOP_CLASS,
            &DataSet::new(),
            |response| {
                names.push(response.string(PROTOCOL_NAME)?.to_string());
                Ok(())
            },
        )
        .expect("find");
    assert_eq!(status, 0);
    assert_eq!(names, vec!["CT HEAD"]);

    scu.release().expect("release");
    server.join().expect("server").expect("serve");
}

#[test]
fn a_product_characteristics_query_is_answered() {
    let handler = Arc::new(HangingProtocolHandler);
    let scp = Scp::bind_with("127.0.0.1:0", ScpConfig::default(), handler).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    let proposals = [ContextProposal::new(
        1,
        PRODUCT_CHARACTERISTICS_QUERY_SOP_CLASS,
        &[EXPLICIT_LE],
    )];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");

    let mut names = Vec::new();
    let status = scu
        .find(
            PRODUCT_CHARACTERISTICS_QUERY_SOP_CLASS,
            &DataSet::new(),
            |response| {
                names.push(response.string(PROTOCOL_NAME)?.to_string());
                Ok(())
            },
        )
        .expect("find");
    assert_eq!(status, 0);
    assert_eq!(names, vec!["CT HEAD"]);

    scu.release().expect("release");
    server.join().expect("server").expect("serve");
}
