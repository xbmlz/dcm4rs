# dcm4rs-net

[![CI](https://github.com/xbmlz/dcm4rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/xbmlz/dcm4rs/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.88-blue.svg)](#installation)

The DICOM upper layer for [`dcm4rs`](https://crates.io/crates/dcm4rs): associations and the
DIMSE services over TCP, as both requestor and provider. This is the workspace's equivalent of
*pynetdicom*.

## Features

The blocking `std::net` transport is always available and pulls in no async runtime. Everything
else is opt-in:

| Feature | Default | Adds |
|---|---|---|
| — | — | blocking `Scu` / `Scp` over `std::net` |
| `tokio` | no | `AsyncScu` / `AsyncScp` for Tokio-based async use |
| `tls` | no | TLS (PS3.15 B.10) for the blocking transport, via rustls |
| `tokio-tls` | no | TLS for the Tokio transport; implies `tls` and `tokio` |

## Blocking requestor and provider

```rust
use dcm4rs_net::{Scp, Scu, ScuConfig};

fn main() -> dcm4rs_net::Result<()> {
    let scp = Scp::bind("127.0.0.1:11112")?;
    let server = std::thread::spawn(move || scp.serve_one());

    let mut scu = Scu::connect("127.0.0.1:11112", &ScuConfig::default())?;
    scu.echo()?;
    scu.release()?;

    server.join().expect("server thread")?;
    Ok(())
}
```

## The same service with Tokio

```rust
use dcm4rs_net::{AsyncScp, AsyncScu, ScuConfig};

#[tokio::main]
async fn main() -> dcm4rs_net::Result<()> {
    let scp = AsyncScp::bind("127.0.0.1:11112").await?;
    tokio::spawn(async move {
        loop {
            if let Err(error) = scp.serve_one().await {
                eprintln!("association failed: {error}");
            }
        }
    });

    let mut scu = AsyncScu::connect("127.0.0.1:11112", &ScuConfig::default()).await?;
    scu.echo().await?;
    scu.release().await?;
    Ok(())
}
```

For many associations, spawn a Tokio task per `serve_one` call, or move the blocking `Scp` to a
dedicated thread or `spawn_blocking`.

## A ready-to-use directory SCP

`DirectoryArchive` implements `ScpHandler` on top of a directory of Part 10 files, so no
application code is needed to accept studies and serve queries:

```rust
use std::sync::Arc;
use dcm4rs_net::{DirectoryArchive, Scp};

let archive = DirectoryArchive::new("/path/to/archive")?;
let scp = Scp::bind_with("0.0.0.0:11112", Default::default(), Arc::new(archive))?;
scp.serve(|error| eprintln!("association failed: {error}"))?;
# Ok::<(), dcm4rs_net::Error>(())
```

C-STORE writes each instance as `<sop_instance_uid>.dcm` with an atomic rename; existing `.dcm`
files are indexed on startup. C-FIND (Patient Root and Study Root, patient/study/series/image
levels with `*`/`?` wildcard matching), C-GET, C-MOVE and Storage Commitment answer from those
files. Register C-MOVE destinations with `with_move_destination` or `set_move_destination`, using
the destination's AE title and `host:port`.

The `dcm4rs-scp` binary wraps this up:

```bash
cargo run -p dcm4rs-net --bin dcm4rs-scp -- \
    --directory /path/to/archive --listen 0.0.0.0:11112 \
    --move-dest MYSCU=127.0.0.1:11113
```

`Scp::serve` spawns one thread per association. That is required for C-MOVE: the provider opens
a second association to the move destination while the original C-MOVE association is active.

## Services

The Verification service (C-ECHO), C-STORE, C-FIND, C-GET, C-MOVE, the Storage Commitment Push
Model (N-ACTION / N-EVENT-REPORT), the Modality Performed Procedure Step SOP Class (N-CREATE /
N-SET), N-GET and N-DELETE, as both requestor and provider.

Associations can negotiate the encapsulated transfer syntaxes `dcm4rs` can produce — RLE
Lossless, JPEG Baseline, JPEG-LS Lossless, JPEG 2000 Lossless and JPEG XL Lossless — and a data
set with native *Pixel Data* is compressed to the negotiated syntax on the way out.

A provider implements `ScpHandler`: C-STORE data sets go to `ScpHandler::store`, C-FIND queries
to `ScpHandler::find`, C-GET through `ScpHandler::get`, C-MOVE through `ScpHandler::move_to`, and
the N-services through `n_create`, `n_set`, `n_get`, `n_delete`, `n_action` and `n_event_report`.
`dcm4rs::uid` (re-exported here as `dcm4rs_net::uid`) provides constants for all 306 PS3.6 SOP
Classes and all transfer syntaxes, generated from the registry, so applications can write
`uid::CT_IMAGE_STORAGE`, `uid::VERIFICATION` or `SUPPORTED_TRANSFER_SYNTAXES` instead of raw
UID strings. A requestor can cancel a C-FIND with `Scu::find_until`
(returning `false` sends C-CANCEL-RQ, and the provider ends with status `0xFE00`), or a C-GET /
C-MOVE with `get_until` / `move_until` (returning [`Continue`]). It can present a user identity
(`ScuConfig::user_identity`), propose an Asynchronous Operations Window
(`ScuConfig::async_operations_window`) and SOP Class Extended Negotiation
(`ScuConfig::sop_class_extended`); the matching `ScpHandler` methods validate them.

The SOP Classes the 17 service classes of PS3.4 define are exposed as typed constants, including
the Non-Patient Object Storage, Relevant Patient Information Query, Product Characteristics
Query and Unified Procedure Step classes.

## TLS

TLS lives behind the `tls` feature for the blocking transport and `tokio-tls` for the Tokio one.
A requestor sets `ScuConfig::tls` to a `TlsClient` and a provider sets `ScpConfig::tls` to a
`TlsServer`.

```rust
use dcm4rs_net::{Scu, ScuConfig, TlsClient};

let config = ScuConfig {
    tls: Some(TlsClient::with_roots_pem(ca_pem)?),
    ..ScuConfig::default()
};
let mut scu = Scu::connect("127.0.0.1:2762", &config)?;
scu.echo()?;
scu.release()?;
# Ok::<(), dcm4rs_net::Error>(())
```

`TlsClient::with_webpki_roots` verifies the provider against the built-in roots and
`with_roots_pem` against a private CA; `TlsClient::unverified` accepts any certificate, and
`TlsClient::verify_peer` adds a callback over the provider's DER chain after the handshake.
`TlsClient::with_client_certificate` and `TlsServer::require_client_certificate` add mutual
authentication, and `TlsServer::verify_client` runs a callback over the requestor's chain. Both
sides use TLS 1.2 and 1.3 with the rustls `ring` provider, and the handshake is bounded by the
association timeout.

## Installation

This package stays `publish = false`; depend on it by path from the workspace:

```toml
[dependencies]
dcm4rs-net = { path = "crates/dcm4rs-net", features = ["tokio"] }
```

Rust 1.88 or newer is required.

## Examples

`crates/dcm4rs-net/examples` has runnable programs for the common SCU and SCP operations:

| Example | What it does |
|---|---|
| `scp_directory` | Directory-backed C-ECHO / C-STORE / C-FIND / C-GET / C-MOVE / Storage Commitment SCP (same as `dcm4rs-scp`) |
| `scp_store` | Custom `ScpHandler` that accepts C-STORE and writes files itself |
| `scu_echo` | C-ECHO |
| `scu_store` | C-STORE a local Part 10 file |
| `scu_find` | C-FIND on Patient Root / Study Root with wildcard matching |
| `scu_get` | C-GET instances and write them to a directory |
| `scu_move` | C-MOVE to a registered destination AE title |
| `scu_worklist` | Modality Worklist C-FIND |
| `scu_storage_commitment` | Storage Commitment N-ACTION / N-EVENT-REPORT |
| `scu_cancel_find` | C-CANCEL-FIND-RQ after a limited number of responses |
| `async_scu` | Tokio C-ECHO, C-STORE and C-FIND (`--features tokio`) |
| `async_scp` | Tokio directory-backed SCP (`--features tokio`) |
| `tls_scp_scu` | TLS C-ECHO round trip (`--features tls`) |

Run any of them with `cargo run -p dcm4rs-net --example <name> -- [args...]`; each prints its usage when called without arguments. For example, to try a full round trip locally:

```bash
cargo run -p dcm4rs-net --example scp_directory -- /tmp/archive 127.0.0.1:11112
cargo run -p dcm4rs-net --example scu_echo -- 127.0.0.1:11112
```

## Development

```bash
cargo test -p dcm4rs-net --all-features
cargo clippy -p dcm4rs-net --all-targets --all-features -- -D warnings
```

The test modules mirror *pynetdicom*'s, one file per service class, so behaviour can be compared
service by service.

## License

MIT. See [LICENSE](https://github.com/xbmlz/dcm4rs/blob/main/LICENSE).
