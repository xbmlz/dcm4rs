//! Tokio-based SCP backed by `DirectoryArchive`, serving associations concurrently.
//!
//! ```text
//! cargo run -p dcm4rs-net --features tokio --example async_scp -- /path/to/archive 0.0.0.0:11112
//! ```

use std::sync::Arc;

use dcm4rs_net::{AsyncScp, DirectoryArchive, ScpConfig};

#[tokio::main]
async fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let directory = args.next().unwrap_or_else(|| {
        eprintln!("usage: async_scp <archive-dir> [listen-addr]");
        std::process::exit(2);
    });
    let listen = args.next().unwrap_or_else(|| "0.0.0.0:11112".to_owned());

    let archive = DirectoryArchive::new(&directory)?;
    let scp = AsyncScp::bind_with(&listen, ScpConfig::default(), Arc::new(archive)).await?;
    eprintln!("async directory SCP listening on {}", scp.local_addr()?);
    scp.serve(|error| eprintln!("association: {error}")).await
}
