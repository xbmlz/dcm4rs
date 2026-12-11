//! A loopback association over Tokio that presents a user identity (PS3.8 9.3.3.7).

use std::sync::Arc;

use dcm4rs_net::{
    AsyncScp, AsyncScu, Result, ScpConfig, ScpHandler, ScuConfig, UserIdentity,
    UserIdentityRequest, UserIdentityResponse,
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

#[tokio::test]
async fn an_accepted_user_identity_is_reported() {
    let scp = AsyncScp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(IdentityHandler { accept: true }),
    )
    .await
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let config = ScuConfig {
        user_identity: Some(UserIdentity::username_password("user", "secret")),
        ..ScuConfig::default()
    };
    let mut scu = AsyncScu::connect(addr, &config).await.expect("associate");

    let response = scu.user_identity_response().expect("response");
    assert!(response.positive);

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}

#[tokio::test]
async fn a_rejected_user_identity_is_reported() {
    let scp = AsyncScp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(IdentityHandler { accept: false }),
    )
    .await
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let config = ScuConfig {
        user_identity: Some(UserIdentity::username_password("user", "secret")),
        ..ScuConfig::default()
    };
    let mut scu = AsyncScu::connect(addr, &config).await.expect("associate");

    let response = scu.user_identity_response().expect("response");
    assert!(!response.positive);
    assert_eq!(response.reason, 2);

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}
