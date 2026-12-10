//! A loopback Verification association over Tokio.

#![cfg(feature = "tokio")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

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

#[tokio::test]
async fn concurrent_associations_are_served() {
    let scp = AsyncScp::bind("127.0.0.1:0").await.expect("bind");
    let addr = scp.local_addr().expect("address");
    let errors = Arc::new(AtomicUsize::new(0));
    let server_errors = Arc::clone(&errors);
    let server = tokio::spawn(async move {
        scp.serve(move |_error| {
            server_errors.fetch_add(1, Ordering::Relaxed);
        })
        .await
    });

    let mut first = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("first");
    let mut second = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("second");
    first.echo().await.expect("first echo");
    second.echo().await.expect("second echo");
    first.release().await.expect("first release");
    second.release().await.expect("second release");

    server.abort();
    let _ = server.await;
    assert_eq!(errors.load(Ordering::Relaxed), 0);
}
