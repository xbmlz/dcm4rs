//! A loopback MPPS association over Tokio: N-CREATE and N-SET.

use std::sync::Arc;

use dcm4rs::{DataSet, Tag, Vr};
use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, NCreateRequest, NResponse, NSetRequest, ScpConfig,
    ScpHandler, ScuConfig, MPPS_SOP_CLASS,
};

const INSTANCE: &str = "2.25.100.2";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const STEP_STATUS: Tag = Tag::new(0x0040, 0x0252);

struct MppsHandler;

impl ScpHandler for MppsHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == MPPS_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn n_create(&self, request: NCreateRequest<'_>) -> dcm4rs_net::Result<NResponse> {
        assert_eq!(request.dataset.string(STEP_STATUS)?, "IN PROGRESS");
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }

    fn n_set(&self, request: NSetRequest<'_>) -> dcm4rs_net::Result<NResponse> {
        assert_eq!(request.dataset.string(STEP_STATUS)?, "COMPLETED");
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }
}

fn status(text: &str) -> DataSet {
    let mut dataset = DataSet::new();
    dataset.set_string(STEP_STATUS, Vr::Cs, text);
    dataset
}

#[tokio::test]
async fn mpps_create_and_set_round_trip() {
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), Arc::new(MppsHandler))
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let proposals = [ContextProposal::new(1, MPPS_SOP_CLASS, &[EXPLICIT_LE])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");

    let created = scu
        .n_create(MPPS_SOP_CLASS, INSTANCE, &status("IN PROGRESS"))
        .await
        .expect("create");
    assert!(created.is_success());
    assert!(created.dataset.is_none());

    let set = scu
        .n_set(MPPS_SOP_CLASS, INSTANCE, &status("COMPLETED"))
        .await
        .expect("set");
    assert!(set.is_success());
    assert!(set.dataset.is_none());

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}
