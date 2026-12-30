//! A directory-backed storage and query/retrieve SCP.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scp_directory -- \
//!     /path/to/archive 0.0.0.0:11112 [AE=host:port ...]
//! ```
//!
//! C-STORE writes each instance as `<sop_instance_uid>.dcm`; C-FIND, C-GET, C-MOVE and
//! Storage Commitment answer from the files in the directory.

use std::sync::Arc;

use dcm4rs_net::{DirectoryArchive, Scp, ScpConfig};

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let directory = args.next().unwrap_or_else(|| {
        eprintln!("usage: scp_directory <archive-dir> [listen-addr] [AE=host:port ...]");
        std::process::exit(2);
    });
    let listen = args.next().unwrap_or_else(|| "0.0.0.0:11112".to_owned());

    let mut archive = DirectoryArchive::new(&directory)?;
    for destination in args {
        let (ae, addr) = destination.split_once('=').unwrap_or_else(|| {
            eprintln!("invalid --move-dest {destination:?}, expected AE=host:port");
            std::process::exit(2);
        });
        archive = archive.with_move_destination(ae, addr);
    }

    let scp = Scp::bind_with(&listen, ScpConfig::default(), Arc::new(archive))?;
    eprintln!("directory SCP listening on {}", scp.local_addr()?);
    scp.serve(|error| eprintln!("association: {error}"))
}
