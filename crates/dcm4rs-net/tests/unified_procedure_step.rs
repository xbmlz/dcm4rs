//! A loopback Unified Procedure Step association: C-FIND and N-CREATE.

use std::sync::Arc;
use std::thread;

use dcm4rs::{DataSet, Tag, Vr};
use dcm4rs_net::{
    ContextProposal, FindRequest, NCreateRequest, NResponse, Scp, ScpConfig, ScpHandler, Scu,
    ScuConfig, UNIFIED_PROCEDURE_STEP_PUSH_SOP_CLASS, UNIFIED_PROCEDURE_STEP_QUERY_SOP_CLASS,
};

const INSTANCE: &str = "2.25.100.2";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const STUDY_DESCRIPTION: Tag = Tag::new(0x0008, 0x1030);

struct UpsHandler;

impl ScpHandler for UpsHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == UNIFIED_PROCEDURE_STEP_QUERY_SOP_CLASS
            || abstract_syntax == UNIFIED_PROCEDURE_STEP_PUSH_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn find(&self, _request: FindRequest<'_>) -> dcm4rs_net::Result<Vec<DataSet>> {
        let mut dataset = DataSet::new();
        dataset.set_string(STUDY_DESCRIPTION, Vr::Lo, "CT HEAD");
        Ok(vec![dataset])
    }

    fn n_create(&self, request: NCreateRequest<'_>) -> dcm4rs_net::Result<NResponse> {
        assert_eq!(request.sop_instance, INSTANCE);
        assert_eq!(request.dataset.string(STUDY_DESCRIPTION)?, "CT HEAD");
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }
}

#[test]
fn a_unified_procedure_step_find_and_create_round_trip() {
    let scp =
        Scp::bind_with("127.0.0.1:0", ScpConfig::default(), Arc::new(UpsHandler)).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    let proposals = [
        ContextProposal::new(1, UNIFIED_PROCEDURE_STEP_QUERY_SOP_CLASS, &[EXPLICIT_LE]),
        ContextProposal::new(3, UNIFIED_PROCEDURE_STEP_PUSH_SOP_CLASS, &[EXPLICIT_LE]),
    ];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");

    let mut descriptions = Vec::new();
    let status = scu
        .find(
            UNIFIED_PROCEDURE_STEP_QUERY_SOP_CLASS,
            &DataSet::new(),
            |response| {
                descriptions.push(response.string(STUDY_DESCRIPTION)?.to_string());
                Ok(())
            },
        )
        .expect("find");
    assert_eq!(status, 0);
    assert_eq!(descriptions, vec!["CT HEAD"]);

    let mut dataset = DataSet::new();
    dataset.set_string(STUDY_DESCRIPTION, Vr::Lo, "CT HEAD");
    let created = scu
        .n_create(UNIFIED_PROCEDURE_STEP_PUSH_SOP_CLASS, INSTANCE, &dataset)
        .expect("create");
    assert!(created.is_success());

    scu.release().expect("release");
    server.join().expect("server").expect("serve");
}
