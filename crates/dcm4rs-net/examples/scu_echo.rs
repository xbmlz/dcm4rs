//! C-ECHO (DICOM Verification) against an SCP.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scu_echo -- 127.0.0.1:11112
//! ```

use dcm4rs_net::{Scu, ScuConfig};

fn main() -> dcm4rs_net::Result<()> {
    let addr = std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("usage: scu_echo <host:port>");
        std::process::exit(2);
    });
    let mut scu = Scu::connect(&addr, &ScuConfig::default())?;
    scu.echo()?;
    println!("C-ECHO succeeded against {addr}");
    scu.release()?;
    Ok(())
}
