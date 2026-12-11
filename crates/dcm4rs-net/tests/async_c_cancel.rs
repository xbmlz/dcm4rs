//! A loopback C-FIND over Tokio that the requestor cancels with C-CANCEL.

use std::sync::Arc;

use dcm4rs::{DataSet, Tag, Vr};
use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, FindRequest, Result, ScpConfig, ScpHandler, ScuConfig,
};

const FIND_SOP_CLASS: &str = "1.2.840.10008.5.1.4.1.2.2.1";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

struct FindHandler;

impl ScpHandler for FindHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == FIND_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn find(&self, request: FindRequest<'_>) -> Result<Vec<DataSet>> {
        let _ = request;
        Ok((0..200)
            .map(|index| {
                let mut dataset = DataSet::new();
                dataset.set_string(PATIENT_NAME, Vr::Lo, &format!("PATIENT{index}"));
                dataset
            })
            .collect())
    }
}

#[tokio::test]
async fn a_find_is_cancelled_after_the_first_response() {
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), Arc::new(FindHandler))
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let proposals = [ContextProposal::new(1, FIND_SOP_CLASS, &[EXPLICIT_LE])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");

    let mut received = 0;
    let status = scu
        .find_until(FIND_SOP_CLASS, &DataSet::new(), |_| {
            received += 1;
            Ok(false)
        })
        .await
        .expect("find");
    assert_eq!(status, 0xFE00);
    assert!(received >= 1);

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}
