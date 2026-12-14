//! A loopback Modality Worklist query over Tokio.

use std::sync::Arc;

use dcm4rs::{DataSet, Tag, Value, Vr};
use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, FindRequest, ScpConfig, ScpHandler, ScuConfig,
    MODALITY_WORKLIST_SOP_CLASS,
};

const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

struct WorklistHandler {
    responses: Vec<DataSet>,
}

impl ScpHandler for WorklistHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == MODALITY_WORKLIST_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn find(&self, request: FindRequest<'_>) -> dcm4rs_net::Result<Vec<DataSet>> {
        let _ = request;
        Ok(self.responses.clone())
    }
}

fn response(name: &str) -> DataSet {
    let mut dataset = DataSet::new();
    let _ = dataset.set(PATIENT_NAME, Vr::Pn, Value::from_str(name));
    dataset
}

fn proposals() -> [ContextProposal; 1] {
    [ContextProposal::new(
        1,
        MODALITY_WORKLIST_SOP_CLASS,
        &[EXPLICIT_LE],
    )]
}

#[tokio::test]
async fn a_worklist_query_collects_every_response_async() {
    let handler: Arc<dyn ScpHandler> = Arc::new(WorklistHandler {
        responses: vec![response("FIRST^PATIENT"), response("SECOND^PATIENT")],
    });
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals())
        .await
        .expect("associate");

    let mut names = Vec::new();
    let status = scu
        .worklist(&DataSet::new(), |response| {
            names.push(response.string(PATIENT_NAME)?.to_string());
            Ok(())
        })
        .await
        .expect("worklist");
    assert_eq!(status, 0);
    assert_eq!(names, vec!["FIRST^PATIENT", "SECOND^PATIENT"]);

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}

#[tokio::test]
async fn a_worklist_query_can_stop_after_the_first_response_async() {
    let handler: Arc<dyn ScpHandler> = Arc::new(WorklistHandler {
        responses: (0..1000)
            .map(|index| response(&format!("PATIENT{index}")))
            .collect(),
    });
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals())
        .await
        .expect("associate");

    let mut received = 0;
    let status = scu
        .worklist_until(&DataSet::new(), |_| {
            received += 1;
            Ok(false)
        })
        .await
        .expect("worklist");
    assert_eq!(status, 0xFE00);
    assert!(received >= 1);

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}
