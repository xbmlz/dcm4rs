//! A loopback C-FIND association over Tokio with a provider handler.

#![cfg(feature = "tokio")]

use std::sync::Arc;

use dcm4rs::{DataSet, Tag, Value, Vr};
use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, FindRequest, ScpConfig, ScpHandler, ScuConfig,
};

const VERIFICATION: &str = "1.2.840.10008.5.1.4.1.1.1";
const FIND: &str = "1.2.840.10008.5.1.4.1.2.2.1";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

struct FindHandler;

impl ScpHandler for FindHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == FIND || abstract_syntax == VERIFICATION
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn find(&self, request: FindRequest<'_>) -> dcm4rs_net::Result<Vec<DataSet>> {
        let _ = request;
        let mut first = DataSet::new();
        let _ = first.set(PATIENT_NAME, Vr::Pn, Value::from_str("FIRST^PATIENT"));
        let mut second = DataSet::new();
        let _ = second.set(PATIENT_NAME, Vr::Pn, Value::from_str("SECOND^PATIENT"));
        Ok(vec![first, second])
    }
}

#[tokio::test]
async fn c_find_round_trip_async() {
    let handler = Arc::new(FindHandler);
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [ContextProposal::new(1, FIND, &[EXPLICIT_LE])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");

    let mut names = Vec::new();
    let status = scu
        .find(FIND, &DataSet::new(), |response| {
            names.push(response.string(PATIENT_NAME)?.to_string());
            Ok(())
        })
        .await
        .expect("find");
    assert_eq!(status, 0);
    assert_eq!(names, vec!["FIRST^PATIENT", "SECOND^PATIENT"]);

    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}

struct FailingFindHandler;

impl ScpHandler for FailingFindHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == FIND
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        abstract_syntax == FIND && transfer_syntax == EXPLICIT_LE
    }

    fn find(&self, _request: FindRequest<'_>) -> dcm4rs_net::Result<Vec<DataSet>> {
        Err(dcm4rs_net::Error::Dimse("refusing the find".to_owned()))
    }
}

#[tokio::test]
async fn a_callback_error_leaves_the_association_usable_async() {
    let handler = Arc::new(FindHandler);
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [
        ContextProposal::new(1, FIND, &[EXPLICIT_LE]),
        ContextProposal::new(3, VERIFICATION, &[EXPLICIT_LE]),
    ];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let error = scu
        .find(FIND, &DataSet::new(), |_response| {
            Err(dcm4rs_net::Error::Dimse("stop delivering".to_owned()))
        })
        .await
        .expect_err("the callback error");
    assert!(matches!(error, dcm4rs_net::Error::Dimse(_)));
    scu.echo().await.expect("the association is still usable");
    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}

#[tokio::test]
async fn a_handler_failure_is_returned_as_status_async() {
    let scp = AsyncScp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(FailingFindHandler),
    )
    .await
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [ContextProposal::new(1, FIND, &[EXPLICIT_LE])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let status = scu
        .find(FIND, &DataSet::new(), |_response| Ok(()))
        .await
        .expect("find");
    assert_eq!(status, 0xC000);
    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}

#[tokio::test]
async fn a_find_without_a_matching_context_is_reported_async() {
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), Arc::new(FindHandler))
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [ContextProposal::new(1, FIND, &[EXPLICIT_LE])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let error = scu
        .find("1.2.3", &DataSet::new(), |_response| Ok(()))
        .await
        .expect_err("the accepted contexts do not cover 1.2.3");
    assert!(matches!(error, dcm4rs_net::Error::Dimse(_)));
    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}
