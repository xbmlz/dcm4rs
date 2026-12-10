//! A loopback Verification association between the provider and the requestor.

use std::thread;
use std::time::Duration;

use dcm4rs_net::{Scp, Scu, ScuConfig};

#[test]
fn c_echo_round_trip() {
    let scp = Scp::bind("127.0.0.1:0").expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());

    let config = ScuConfig {
        timeout: Some(Duration::from_secs(5)),
        ..ScuConfig::default()
    };
    let mut scu = Scu::connect(addr, &config).expect("associate");
    assert_eq!(scu.transfer_syntax(), "1.2.840.10008.1.2.1");
    scu.echo().expect("first echo");
    scu.echo().expect("second echo");
    scu.release().expect("release");

    server.join().expect("server thread").expect("serve");
}
