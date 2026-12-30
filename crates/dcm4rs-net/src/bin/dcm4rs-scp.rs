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

struct Args {
    listen: String,
    directory: String,
    destinations: Vec<(String, String)>,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Option<Args>, String> {
    let mut args = args.into_iter();
    let mut listen = "0.0.0.0:11112".to_owned();
    let mut directory = None;
    let mut destinations = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(None);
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
    Ok(Some(Args {
        listen,
        directory: directory.ok_or("--directory is required; try --help")?,
        destinations,
    }))
}

fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let Some(Args {
        listen,
        directory,
        destinations,
    }) = parse_args(args)?
    else {
        return Ok(());
    };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn parses_defaults_and_destinations() {
        let args = parse_args(argv(&[
            "--directory",
            "/tmp/archive",
            "--move-dest",
            "A=127.0.0.1:11112",
            "--move-dest",
            "B=127.0.0.1:11113",
        ]))
        .expect("parse")
        .expect("not help");
        assert_eq!(args.listen, "0.0.0.0:11112");
        assert_eq!(args.directory, "/tmp/archive");
        assert_eq!(args.destinations.len(), 2);
        assert_eq!(args.destinations[1].0, "B");
    }

    #[test]
    fn parses_explicit_listen() {
        let args = parse_args(argv(&["--listen", "127.0.0.1:0", "--directory", "/tmp/a"]))
            .expect("parse")
            .expect("not help");
        assert_eq!(args.listen, "127.0.0.1:0");
    }

    #[test]
    fn help_exits_early() {
        assert!(parse_args(argv(&["--help"])).expect("parse").is_none());
        assert!(parse_args(argv(&["-h"])).expect("parse").is_none());
    }

    #[test]
    fn rejects_bad_arguments() {
        assert!(parse_args(argv(&[])).is_err());
        assert!(parse_args(argv(&["--directory"])).is_err());
        assert!(parse_args(argv(&["--listen"])).is_err());
        assert!(parse_args(argv(&["--move-dest"])).is_err());
        assert!(parse_args(argv(&["--directory", "/tmp", "--move-dest", "NOEQUALS"])).is_err());
        assert!(parse_args(argv(&["--directory", "/tmp", "--move-dest", "=addr"])).is_err());
        assert!(parse_args(argv(&["--directory", "/tmp", "--move-dest", "AE="])).is_err());
        assert!(parse_args(argv(&["--unknown"])).is_err());
    }
}
