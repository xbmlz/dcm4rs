//! A loopback Storage Commitment association over Tokio.

use std::sync::Arc;

use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, ScpConfig, ScpHandler, ScuConfig,
    StorageCommitmentFailure, StorageCommitmentItem, StorageCommitmentRequest,
    STORAGE_COMMITMENT_PUSH_MODEL,
};

const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

struct CommitmentHandler {
    failed: Vec<StorageCommitmentFailure>,
}

impl ScpHandler for CommitmentHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == STORAGE_COMMITMENT_PUSH_MODEL
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn supports_scu_role(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == STORAGE_COMMITMENT_PUSH_MODEL
    }

    fn storage_commitment(
        &self,
        request: StorageCommitmentRequest<'_>,
    ) -> dcm4rs_net::Result<Vec<StorageCommitmentFailure>> {
        let _ = request;
        Ok(self.failed.clone())
    }
}

fn item(instance: &str) -> StorageCommitmentItem {
    StorageCommitmentItem {
        sop_class: CT.to_owned(),
        sop_instance: instance.to_owned(),
    }
}

fn proposals() -> [ContextProposal; 1] {
    [ContextProposal::new_with_roles(
        1,
        STORAGE_COMMITMENT_PUSH_MODEL,
        &[EXPLICIT_LE],
        true,
        true,
    )]
}

#[tokio::test]
async fn storage_commitment_round_trips_the_result() {
    let handler: Arc<dyn ScpHandler> = Arc::new(CommitmentHandler { failed: Vec::new() });
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals())
        .await
        .expect("associate");

    let instances = vec![item("1.2.3.4"), item("1.2.3.5")];
    let result = scu
        .storage_commitment(&instances)
        .await
        .expect("storage commitment");
    assert_eq!(result.event_type, 1);
    assert_eq!(result.committed, instances);
    assert!(result.failed.is_empty());

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}

struct NoScpRoleHandler;

impl ScpHandler for NoScpRoleHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == STORAGE_COMMITMENT_PUSH_MODEL
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }
}

#[tokio::test]
async fn storage_commitment_requires_the_scp_role() {
    let handler: Arc<dyn ScpHandler> = Arc::new(NoScpRoleHandler);
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals())
        .await
        .expect("associate");

    let instances = vec![item("1.2.3.4")];
    let error = scu.storage_commitment(&instances).await.unwrap_err();
    assert!(matches!(error, dcm4rs_net::Error::Dimse(message) if message.contains("SCP role")));

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}

#[tokio::test]
async fn storage_commitment_reports_failed_instances() {
    let failed = vec![StorageCommitmentFailure {
        sop_class: CT.to_owned(),
        sop_instance: "1.2.3.4".to_owned(),
        reason: 0x0110,
    }];
    let handler: Arc<dyn ScpHandler> = Arc::new(CommitmentHandler {
        failed: failed.clone(),
    });
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals())
        .await
        .expect("associate");

    let instances = vec![item("1.2.3.4"), item("1.2.3.5")];
    let result = scu
        .storage_commitment(&instances)
        .await
        .expect("storage commitment");
    assert_eq!(result.event_type, 2);
    assert_eq!(result.committed, vec![item("1.2.3.5")]);
    assert_eq!(result.failed, failed);

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}
