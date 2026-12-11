//! A loopback association that presents a user identity (PS3.8 9.3.3.7).

use std::sync::Arc;
use std::thread;

use dcm4rs_net::{
    Result, Scp, ScpConfig, ScpHandler, Scu, ScuConfig, UserIdentity, UserIdentityRequest,
    UserIdentityResponse,
};

struct IdentityHandler {
    accept: bool,
}

impl ScpHandler for IdentityHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == "1.2.840.10008.5.1.4.1.1.1"
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == "1.2.840.10008.1.2.1"
    }

    fn user_identity(&self, request: UserIdentityRequest<'_>) -> Result<UserIdentityResponse> {
        assert_eq!(request.identity_type, 2);
        assert_eq!(request.primary, b"user");
        assert_eq!(request.secondary, b"secret");
        Ok(UserIdentityResponse {
            positive: self.accept,
            reason: if self.accept { 0 } else { 2 },
            response: Vec::new(),
        })
    }
}

#[test]
fn an_accepted_user_identity_is_reported() {
    let scp = Scp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(IdentityHandler { accept: true }),
    )
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let thread = thread::spawn(move || scp.serve_one());
    let config = ScuConfig {
        user_identity: Some(UserIdentity::username_password("user", "secret")),
        ..ScuConfig::default()
    };
    let mut scu = Scu::connect(addr, &config).expect("associate");

    let response = scu.user_identity_response().expect("response");
    assert!(response.positive);

    scu.release().expect("release");
    thread.join().expect("server").expect("serve");
}

#[test]
fn a_rejected_user_identity_is_reported() {
    let scp = Scp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(IdentityHandler { accept: false }),
    )
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let thread = thread::spawn(move || scp.serve_one());
    let config = ScuConfig {
        user_identity: Some(UserIdentity::username_password("user", "secret")),
        ..ScuConfig::default()
    };
    let mut scu = Scu::connect(addr, &config).expect("associate");

    let response = scu.user_identity_response().expect("response");
    assert!(!response.positive);
    assert_eq!(response.reason, 2);

    scu.release().expect("release");
    thread.join().expect("server").expect("serve");
}
