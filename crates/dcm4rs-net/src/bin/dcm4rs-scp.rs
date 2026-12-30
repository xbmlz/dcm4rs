//! The `dcm4rs-scp` command: a ready-to-use DICOM storage and query/retrieve SCP.
//!
//! Usage:
//!
//! ```text
//! dcm4rs-scp --directory /path/to/archive [--listen 0.0.0.0:11112] [--move-dest AE=host:port]
//! ```

use std::process::ExitCode;
use std::sync::Arc;

use dcm4rs_net::{DirectoryArchive, Scp, ScpConfig};

const USAGE: &str = "\
usage: dcm4rs-scp --directory <path> [--listen <addr>] [--move-dest <AE=host:port>]

options:
  --directory <path>        directory to store and serve Part 10 files (required)
  --listen <addr>           TCP address to bind (default 0.0.0.0:11112)
  --move-dest <AE=addr>     register a C-MOVE destination (repeatable)
  -h, --help                print this help

The provider answers C-ECHO, C-STORE, C-FIND, C-GET, C-MOVE and Storage Commitment
from the files in --directory. Existing .dcm files are indexed on startup.";

fn main() -> ExitCode {
    match run(std::env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dcm4rs-scp: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut listen = "0.0.0.0:11112".to_owned();
    let mut directory = None;
    let mut destinations = Vec::new();
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--listen" => listen = args.next().ok_or("--listen needs an address")?,
            "--directory" => directory = Some(args.next().ok_or("--directory needs a path")?),
            "--move-dest" => {
                let value = args.next().ok_or("--move-dest needs AE=host:port")?;
                let (ae, addr) = value
                    .split_once('=')
                    .ok_or_else(|| format!("--move-dest must be AE=host:port, got {value:?}"))?;
                if ae.is_empty() || addr.is_empty() {
                    return Err(format!("--move-dest must be AE=host:port, got {value:?}"));
                }
                destinations.push((ae.to_owned(), addr.to_owned()));
            }
            other => return Err(format!("unknown argument {other:?}; try --help")),
        }
    }
    let directory = directory.ok_or("--directory is required; try --help")?;
    let mut archive = DirectoryArchive::new(&directory)
        .map_err(|err| format!("open archive {directory:?}: {err}"))?;
    for (ae, addr) in destinations {
        archive = archive.with_move_destination(ae, addr);
    }
    let scp = Scp::bind_with(&listen, ScpConfig::default(), Arc::new(archive))
        .map_err(|err| format!("bind {listen:?}: {err}"))?;
    eprintln!(
        "dcm4rs-scp listening on {} with archive {directory:?}",
        scp.local_addr().map_err(|err| err.to_string())?
    );
    scp.serve(|error| eprintln!("dcm4rs-scp: association failed: {error}"))
        .map_err(|error| error.to_string())
}
