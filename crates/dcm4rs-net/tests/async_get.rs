//! A loopback C-GET association over Tokio with a provider handler.

#![cfg(feature = "tokio")]

use std::sync::Arc;

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, GetInstance, GetRequest, ScpConfig, ScpHandler, ScuConfig,
    StoreResponse,
};

const VERIFICATION: &str = "1.2.840.10008.5.1.4.1.1.1";
const GET: &str = "1.2.840.10008.5.1.4.1.2.2.3";
const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const INSTANCE: &str = "1.2.3.4.5.6.7.8.9";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

const SOP_CLASS_UID: Tag = Tag::new(0x0008, 0x0016);
const SOP_INSTANCE_UID: Tag = Tag::new(0x0008, 0x0018);
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

struct GetHandler;

impl ScpHandler for GetHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == VERIFICATION || abstract_syntax == GET || abstract_syntax == CT
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn get(&self, request: GetRequest<'_>) -> dcm4rs_net::Result<Vec<GetInstance>> {
        let _ = request;
        let mut data = DataSet::new();
        let _ = data.set(SOP_CLASS_UID, Vr::Ui, Value::from_str(CT));
        let _ = data.set(SOP_INSTANCE_UID, Vr::Ui, Value::from_str(INSTANCE));
        let _ = data.set(PATIENT_NAME, Vr::Pn, Value::from_str("GET^PATIENT"));
        Ok(vec![GetInstance {
            sop_class: CT.to_owned(),
            sop_instance: INSTANCE.to_owned(),
            data,
        }])
    }
}

#[tokio::test]
async fn c_get_round_trip_async() {
    let handler = Arc::new(GetHandler);
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [
        ContextProposal::new(1, GET, &[EXPLICIT_LE]),
        ContextProposal::new(3, CT, &[EXPLICIT_LE]),
        ContextProposal::new(5, VERIFICATION, &[EXPLICIT_LE]),
    ];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");

    let mut stored = Vec::new();
    let result = scu
        .get(GET, &DataSet::new(), |request| {
            assert_eq!(request.sop_class, CT);
            assert_eq!(request.sop_instance, INSTANCE);
            let dataset = DataSet::read(request.data, TransferSyntax::ExplicitVrLittleEndian)?;
            stored.push(dataset.string(PATIENT_NAME)?.to_string());
            Ok(StoreResponse::success())
        })
        .await
        .expect("get");
    assert!(result.is_success());
    assert_eq!(result.completed, 1);
    assert_eq!(result.failed, 0);
    assert_eq!(result.warning, 0);
    assert_eq!(stored, vec!["GET^PATIENT"]);

    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}

struct FailingGetHandler;

impl ScpHandler for FailingGetHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == VERIFICATION || abstract_syntax == GET
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn get(&self, _request: GetRequest<'_>) -> dcm4rs_net::Result<Vec<GetInstance>> {
        Err(dcm4rs_net::Error::Dimse("refusing the get".to_owned()))
    }
}

#[tokio::test]
async fn a_store_warning_is_counted_async() {
    let handler = Arc::new(GetHandler);
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [
        ContextProposal::new(1, GET, &[EXPLICIT_LE]),
        ContextProposal::new(3, CT, &[EXPLICIT_LE]),
    ];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let result = scu
        .get(GET, &DataSet::new(), |_request| {
            Ok(StoreResponse::failure(0xB000))
        })
        .await
        .expect("get");
    assert_eq!(result.status, 0xB000);
    assert_eq!(result.completed, 0);
    assert_eq!(result.failed, 0);
    assert_eq!(result.warning, 1);
    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}

#[tokio::test]
async fn a_handler_failure_is_returned_as_status_async() {
    let scp = AsyncScp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(FailingGetHandler),
    )
    .await
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [ContextProposal::new(1, GET, &[EXPLICIT_LE])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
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
    assert_eq!(result.status, 0xC000);
    assert_eq!(result.completed, 0);
    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}

#[tokio::test]
async fn an_instance_without_a_storage_context_is_reported_async() {
    let handler = Arc::new(GetHandler);
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [
        ContextProposal::new(1, GET, &[EXPLICIT_LE]),
        ContextProposal::new(5, VERIFICATION, &[EXPLICIT_LE]),
    ];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let mut stored = false;
    let result = scu
        .get(GET, &DataSet::new(), |_request| {
            stored = true;
            Ok(StoreResponse::success())
        })
        .await
        .expect("get");
    assert_eq!(result.status, 0xA702);
    assert_eq!(result.completed, 0);
    assert_eq!(result.failed, 1);
    assert!(!stored);
    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}

#[tokio::test]
async fn a_callback_error_leaves_the_association_usable_async() {
    let handler = Arc::new(GetHandler);
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [
        ContextProposal::new(1, GET, &[EXPLICIT_LE]),
        ContextProposal::new(3, CT, &[EXPLICIT_LE]),
        ContextProposal::new(5, VERIFICATION, &[EXPLICIT_LE]),
    ];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let error = scu
        .get(GET, &DataSet::new(), |_request| {
            Err(dcm4rs_net::Error::Dimse("stop storing".to_owned()))
        })
        .await
        .expect_err("the callback error");
    assert!(matches!(error, dcm4rs_net::Error::Dimse(_)));
    scu.echo().await.expect("the association is still usable");
    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}

#[tokio::test]
async fn a_get_without_a_matching_context_is_reported_async() {
    let scp = AsyncScp::bind("127.0.0.1:0").await.expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let proposals = [ContextProposal::new(1, VERIFICATION, &[EXPLICIT_LE])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let error = scu
        .get("1.2.3", &DataSet::new(), |_request| {
            Ok(StoreResponse::success())
        })
        .await
        .expect_err("the accepted contexts do not cover 1.2.3");
    assert!(matches!(error, dcm4rs_net::Error::Dimse(_)));
    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}
