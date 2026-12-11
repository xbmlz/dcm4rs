//! A loopback association that proposes an Asynchronous Operations Window and a SOP Class
//! Extended Negotiation (PS3.8 D.3.3.3 and D.3.3.5).

use std::sync::Arc;
use std::thread;

use dcm4rs_net::{
    AsyncOperationsWindow, Scp, ScpConfig, ScpHandler, Scu, ScuConfig, SopClassExtendedNegotiation,
};

const VERIFICATION: &str = "1.2.840.10008.5.1.4.1.1.1";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

struct ExtendedHandler;

impl ScpHandler for ExtendedHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == VERIFICATION
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn async_operations_window(
        &self,
        proposed: Option<AsyncOperationsWindow>,
    ) -> Option<AsyncOperationsWindow> {
        let proposed = proposed.expect("window proposed");
        Some(AsyncOperationsWindow {
            invoked: proposed.performed,
            performed: proposed.invoked,
        })
    }

    fn sop_class_extended(&self, sop_class: &str, information: &[u8]) -> Option<Vec<u8>> {
        assert_eq!(sop_class, VERIFICATION);
        Some(information.to_vec())
    }
}

fn scu_config() -> ScuConfig {
    ScuConfig {
        async_operations_window: Some(AsyncOperationsWindow {
            invoked: 1,
            performed: 2,
        }),
        sop_class_extended: vec![SopClassExtendedNegotiation {
            sop_class: VERIFICATION.to_owned(),
            information: vec![1, 0],
        }],
        ..ScuConfig::default()
    }
}

#[test]
fn the_granted_negotiations_are_reported() {
    let scp = Scp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(ExtendedHandler),
    )
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    let mut scu = Scu::connect(addr, &scu_config()).expect("associate");

    let window = scu.async_operations_window().expect("window");
    assert_eq!((window.invoked, window.performed), (2, 1));
    let extended = scu.sop_class_extended();
    assert_eq!(extended.len(), 1);
    assert_eq!(extended[0].sop_class, VERIFICATION);
    assert_eq!(extended[0].information, vec![1, 0]);

    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");
}

#[test]
fn the_default_provider_grants_synchronous_operations_only() {
    let scp = Scp::bind_with_config("127.0.0.1:0", ScpConfig::default()).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    let mut scu = Scu::connect(addr, &scu_config()).expect("associate");

    assert!(scu.async_operations_window().is_none());
    assert!(scu.sop_class_extended().is_empty());

    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");
}
