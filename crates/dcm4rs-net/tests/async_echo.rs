//! A loopback Verification association over Tokio.

#![cfg(feature = "tokio")]

use dcm4rs_net::{AsyncScp, AsyncScu, ScuConfig};

#[tokio::test]
async fn c_echo_round_trip_async() {
    let scp = AsyncScp::bind("127.0.0.1:0").await.expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("associate");
    assert_eq!(scu.transfer_syntax(), "1.2.840.10008.1.2.1");
    scu.echo().await.expect("first echo");
    scu.echo().await.expect("second echo");
    scu.release().await.expect("release");

    server.await.expect("server task").expect("serve");
}
