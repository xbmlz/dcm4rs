//! A loopback association covering N-GET, N-DELETE, N-EVENT-REPORT and N-ACTION.

use std::sync::Arc;
use std::thread;

use dcm4rs::{DataSet, Tag, Vr};
use dcm4rs_net::{
    ContextProposal, NActionRequest, NDeleteRequest, NEventReportRequest, NGetRequest, NResponse,
    Result, Scp, ScpConfig, ScpHandler, Scu, ScuConfig,
};

const TEST_SOP_CLASS: &str = "1.2.3.4.5";
const INSTANCE: &str = "2.25.100.2";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

struct NHandler;

impl ScpHandler for NHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == TEST_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn supports_scu_role(&self, abstract_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax)
    }

    fn n_get(&self, request: NGetRequest<'_>) -> Result<NResponse> {
        assert_eq!(request.sop_instance, INSTANCE);
        assert_eq!(request.attribute_identifiers, Some(&[PATIENT_NAME][..]));
        let mut dataset = DataSet::new();
        dataset.set_string(PATIENT_NAME, Vr::Pn, "DOE^JOHN");
        Ok(NResponse {
            status: 0x0000,
            dataset: Some(dataset),
        })
    }

    fn n_delete(&self, request: NDeleteRequest<'_>) -> Result<u16> {
        assert_eq!(request.sop_instance, INSTANCE);
        Ok(0x0000)
    }

    fn n_event_report(&self, request: NEventReportRequest<'_>) -> Result<NResponse> {
        assert_eq!(request.sop_instance, INSTANCE);
        assert_eq!(request.event_type, 1);
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }

    fn n_action(&self, request: NActionRequest<'_>) -> Result<NResponse> {
        assert_eq!(request.sop_instance, INSTANCE);
        assert_eq!(request.action_type, 3);
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }
}

#[test]
fn n_get_delete_event_report_and_action_round_trip() {
    let scp =
        Scp::bind_with("127.0.0.1:0", ScpConfig::default(), Arc::new(NHandler)).expect("bind");
    let addr = scp.local_addr().expect("address");
    let thread = thread::spawn(move || scp.serve_one());
    let proposals = [ContextProposal::new_with_roles(
        1,
        TEST_SOP_CLASS,
        &[EXPLICIT_LE],
        true,
        true,
    )];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");

    let got = scu
        .n_get(TEST_SOP_CLASS, INSTANCE, Some(&[PATIENT_NAME]))
        .expect("get");
    assert!(got.is_success());
    assert_eq!(
        got.dataset
            .expect("response dataset")
            .string(PATIENT_NAME)
            .expect("name"),
        "DOE^JOHN"
    );

    assert_eq!(
        scu.n_delete(TEST_SOP_CLASS, INSTANCE).expect("delete"),
        0x0000
    );

    let report = scu
        .n_event_report(TEST_SOP_CLASS, INSTANCE, 1, &DataSet::new())
        .expect("report");
    assert!(report.is_success());

    let action = scu
        .n_action(TEST_SOP_CLASS, INSTANCE, 3, &DataSet::new())
        .expect("action");
    assert!(action.is_success());

    scu.release().expect("release");
    thread.join().expect("server").expect("serve");
}

#[test]
fn an_event_report_without_the_scp_role_is_refused_locally() {
    let scp =
        Scp::bind_with("127.0.0.1:0", ScpConfig::default(), Arc::new(NHandler)).expect("bind");
    let addr = scp.local_addr().expect("address");
    let thread = thread::spawn(move || scp.serve_one());
    let proposals = [ContextProposal::new_with_roles(
        1,
        TEST_SOP_CLASS,
        &[EXPLICIT_LE],
        true,
        false,
    )];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");

    assert!(scu
        .n_event_report(TEST_SOP_CLASS, INSTANCE, 1, &DataSet::new())
        .is_err());

    scu.release().expect("release");
    thread.join().expect("server").expect("serve");
}
