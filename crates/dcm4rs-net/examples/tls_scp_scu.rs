//! TLS (PS3.15 B.10) round trip: a TLS provider and requestor exchanging C-ECHO.
//!
//! Generate a self-signed certificate for testing:
//!
//! ```text
//! openssl req -x509 -newkey rsa:2048 -nodes -keyout key.pem -out cert.pem -days 1 \
//!     -subj "/CN=localhost"
//! cargo run -p dcm4rs-net --features tls --example tls_scp_scu -- cert.pem key.pem
//! ```

use dcm4rs_net::{Scp, ScpConfig, Scu, ScuConfig, TlsClient, TlsServer};

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let cert = args.next().unwrap_or_else(|| {
        eprintln!("usage: tls_scp_scu <cert.pem> <key.pem>");
        std::process::exit(2);
    });
    let key = args.next().unwrap_or_else(|| {
        eprintln!("usage: tls_scp_scu <cert.pem> <key.pem>");
        std::process::exit(2);
    });
    let cert_pem = std::fs::read(&cert)?;
    let key_pem = std::fs::read(&key)?;

    let scp = Scp::bind_with_config(
        "127.0.0.1:0",
        ScpConfig {
            tls: Some(TlsServer::from_pem(&cert_pem, &key_pem)?),
            ..ScpConfig::default()
        },
    )?;
    let addr = scp.local_addr()?;
    let server = std::thread::spawn(move || scp.serve_one());

    // `with_roots_pem` verifies the server certificate against the supplied CA; for a self-signed
    // certificate pass the same cert.pem as the trust anchor. `unverified()` is available for
    // quick local tests.
    let config = ScuConfig {
        tls: Some(TlsClient::with_roots_pem(&cert_pem)?),
        ..ScuConfig::default()
    };
    let mut scu = Scu::connect(addr, &config)?;
    scu.echo()?;
    scu.release()?;
    server.join().expect("server thread")?;
    println!("TLS C-ECHO succeeded");
    Ok(())
}
