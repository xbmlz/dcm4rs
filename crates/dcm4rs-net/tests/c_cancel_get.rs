//! A loopback C-GET that the requestor cancels with C-CANCEL.

use std::sync::Arc;
use std::thread;

use dcm4rs::{DataSet, Tag, Value, Vr};
use dcm4rs_net::{
    ContextProposal, Continue, GetInstance, GetRequest, Scp, ScpConfig, ScpHandler, Scu, ScuConfig,
    StoreResponse,
};

const GET: &str = "1.2.840.10008.5.1.4.1.2.2.3";
const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const SOP_CLASS_UID: Tag = Tag::new(0x0008, 0x0016);
const SOP_INSTANCE_UID: Tag = Tag::new(0x0008, 0x0018);

struct GetHandler;

impl ScpHandler for GetHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == GET || abstract_syntax == CT
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn get(&self, request: GetRequest<'_>) -> dcm4rs_net::Result<Vec<GetInstance>> {
        let _ = request;
        Ok((0..200)
            .map(|index| {
                let mut data = DataSet::new();
                let _ = data.set(SOP_CLASS_UID, Vr::Ui, Value::from_str(CT));
                let _ = data.set(
                    SOP_INSTANCE_UID,
                    Vr::Ui,
                    Value::from_str(&format!("2.25.{index}")),
                );
                GetInstance {
                    sop_class: CT.to_owned(),
                    sop_instance: format!("2.25.{index}"),
                    data,
                }
            })
            .collect())
    }
}

#[test]
fn a_get_is_cancelled_after_the_first_sub_operation() {
    let scp =
        Scp::bind_with("127.0.0.1:0", ScpConfig::default(), Arc::new(GetHandler)).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    let proposals = [
        ContextProposal::new(1, GET, &[EXPLICIT_LE]),
        ContextProposal::new(3, CT, &[EXPLICIT_LE]),
    ];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");

    let mut stored = 0;
    let result = scu
        .get_until(GET, &DataSet::new(), |_request| {
            stored += 1;
            Ok((StoreResponse::success(), Continue::Cancel))
        })
        .expect("get");
    assert_eq!(result.status, 0xFE00);
    assert!(stored >= 1);

    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");
}
