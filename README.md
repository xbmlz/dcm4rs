# *dcm4rs*

[![CI](https://github.com/xbmlz/dcm4rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/xbmlz/dcm4rs/actions/workflows/ci.yml)
[![codecov](https://codecov.io/gh/xbmlz/dcm4rs/branch/main/graph/badge.svg)](https://codecov.io/gh/xbmlz/dcm4rs)
[![pylibjpeg-data](https://github.com/xbmlz/dcm4rs/actions/workflows/pylibjpeg-data.yml/badge.svg?branch=main)](https://github.com/xbmlz/dcm4rs/actions/workflows/pylibjpeg-data.yml)
[![crates.io](https://img.shields.io/crates/v/dcm4rs.svg)](https://crates.io/crates/dcm4rs)
[![docs.rs](https://docs.rs/dcm4rs/badge.svg)](https://docs.rs/dcm4rs)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.88-blue.svg)](#installation)

*dcm4rs* is a pure-Rust library for working with [DICOM](https://www.dicomstandard.org/) files. It
reads, modifies and writes DICOM data sets, and decodes and encodes *Pixel Data*, without unsafe
code in the core and without a C toolchain unless you ask for one. Values are stored as the bytes
the standard defines, so a file that is read and written back unmodified loses nothing.

Note that *dcm4rs* is a general-purpose framework concerned with reading and writing DICOM data.
It does not handle the specifics of individual SOP classes. DICOM networking — associations and
the DIMSE services — is provided by the `dcm4rs-net` package in this workspace, the way
*pydicom* keeps networking in [*pynetdicom*](https://github.com/pydicom/pynetdicom). The DICOM
JSON model, media storage directories and waveform decoding are part of the library.

> **Work in progress.** *dcm4rs* is under active development and is **not ready for production
> use**. APIs may change without notice, and several codecs and the network layer are still
> missing (see [Status](#status)). Use it for experiments, prototypes and evaluation only.

## Installation

```toml
[dependencies]
dcm4rs = "0.6"
```

Rust 1.88 or newer is required, because the current releases of `encoding_rs` and
`oxiarc-jpeg` need it. The default `pixel-jpeg` feature decodes eight-bit and 12-bit
JPEG; the remaining codecs are opt-in:

| Feature | Default | Codec |
|---|---|---|
| `pixel-jpeg` | yes | 8-bit and 12-bit JPEG baseline, extended and progressive via `zune-jpeg` and `oxiarc-jpeg` |
| `pixel-jpegls` | no | JPEG-LS lossless and near-lossless via `charls` (needs CMake and a C++ toolchain) |
| `pixel-j2k` | no | JPEG 2000 / HTJ2K via `jpeg2k` with the pure-Rust `openjp2` port |
| `pixel-jxl` | no | JPEG XL decoding via `jxl-oxide`, encoding via `zune-jpegxl` |

JPEG Lossless (Process 14 and Selection Value 1) needs no feature: it is pure Rust in the core,
next to RLE Lossless.

## Command line

`dcm4rs-cli` builds a `dcm4rs` binary that reads files with the library:

```bash
cargo install dcm4rs-cli

dcm4rs info scan.dcm        # transfer syntax, patient, pixel summary
dcm4rs dump scan.dcm        # one line per element, like pydicom
dcm4rs dump scan.dcm --limit 20
dcm4rs decompress in.dcm out.dcm   # decode the frames, write native Pixel Data
```

## Documentation

The [API reference](https://docs.rs/dcm4rs) is on docs.rs; every module documents the standard
clauses it implements.

## Benchmarks

The lookup and File-set benchmarks run in CI on every change, and their history is charted at
**<https://xbmlz.github.io/dcm4rs/dev/bench/>**: each point is a run on `main`, so a slowdown shows
up as a step in the graph. A pull request that makes one of them more than 50% slower fails the
check.

To run them locally:

```bash
cargo bench -p dcm4rs --bench lookup --features sr   # dictionary and File-set lookups
cargo bench -p dcm4rs --bench io                     # read, write and frame decoding
```

## Data sets

```rust
use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, Tag, Value, Vr};

let mut ds = DataSet::new();
ds.set_string(tags::PATIENT_NAME, Vr::Pn, "Doe^John");
ds.set_u16(tags::COLUMNS, 512);
ds.set(tags::PIXEL_DATA, Vr::Ow, Value::from_u16s(&[0, 1]));

assert_eq!(ds.string(tags::PATIENT_NAME).unwrap(), "Doe^John");
assert_eq!(ds.u16(tags::COLUMNS).unwrap(), 512);
assert_eq!(ds.get(tags::PATIENT_NAME).unwrap().tag, Tag::new(0x0010, 0x0010));
```

The VRs with internal structure are tedious to use as bytes, so the `valuerep` module parses them
on demand and, like *pydicom*, keeps the text each value was written as:

```rust
use dcm4rs::dictionary::tags;

let dataset = DicomFile::read_file("image.dcm")?.dataset;
let name = dataset.person_name(tags::PATIENT_NAME)?;      // PN: three groups of five components
let thickness = dataset.decimal_strings(tags::SLICE_THICKNESS)?; // DS: text + f64
let echo = dataset.integer_strings(tags::ECHO_NUMBERS)?;  // IS: text + i32
let date = dataset.date(tags::STUDY_DATE)?;               // DA: year / month / day
let time = dataset.time(tags::STUDY_TIME)?;               // TM: hour / minute / second / fraction
let stamp = dataset.date_time(tags::ACQUISITION_DATE_TIME)?; // DT: partial values are allowed
```

Each accessor checks the VR and reports `Error::WrongVr` on a mismatch. `DateTime` keeps the UTC
offset (`offset_minutes`) out of `Ord` on purpose: a value with an offset names a different
instant from the same fields without one, so comparing them silently would hide that.

## Reading and writing files

```rust
use dcm4rs::dictionary::tags;
use dcm4rs::{DicomFile, TransferSyntax};

let file = DicomFile::read_file("image.dcm").unwrap();
println!("{}", file.dataset.string(tags::PATIENT_NAME).unwrap());

assert_eq!(file.transfer_syntax().unwrap(), TransferSyntax::ExplicitVrLittleEndian);

// Stored bytes are written back as they are, so the data set must match the syntax.
let bytes = file.write().unwrap();
```

Supported input: explicit VR little endian, explicit VR big endian (retired), implicit VR,
deflated, sequences with defined or undefined lengths and encapsulated pixel data. A malformed
encoding is an error by default; `ReadOptions::lenient_undefined_length` relaxes the one common
case, an undefined length on a VR that does not allow it, by scanning to the item delimiter the
way *pydicom* does. Repeated elements keep the first occurrence, where *pydicom* warns; the tags
that appeared more than once are listed by `DataSet::duplicates`. Writing is canonical: sequences
get defined lengths, group length elements are dropped and values are padded to even length, so
most sources round-trip semantically rather than byte for byte; the 128-byte preamble is kept as
read, and a file built with `DicomFile::new` starts with zeros. `DataSet::read` decodes a bare data
set without a file meta; `DataSet::to_endian` converts numeric values, including nested sequence
items, to another byte order.

## *Pixel Data*

Compressed and uncompressed *Pixel Data* is available as the frames it is:
`DicomFile::pixel_frames` returns the encoded frames, `PixelDescriptor` describes them, and
`decode_frame` or `decode_pixel_data` produce samples.

```rust
use dcm4rs::DicomFile;

let file = DicomFile::read_file("image.dcm").unwrap();
let descriptor = file.pixel_descriptor().unwrap();
let pixels = file.decode_frame(0).unwrap();
println!("{}x{}, {} bytes", descriptor.columns, descriptor.rows, pixels.len());
```

### Colour

`decode_rgb_frame` decodes a frame and returns displayable RGB: a `PALETTE COLOR` image is mapped
through its colour lookup table, `YBR_FULL`, `YBR_FULL_422` and `YBR_PARTIAL_422` are converted,
and a monochrome frame comes back as the samples it stores. The pieces are public on their own
too: `convert_color_space`, `expand_ybr422`, `PaletteColorLut` and, for one-bit values such as
Overlay Data, `unpack_bits` and `pack_bits`.

```rust
let rgb = file.decode_rgb_frame(0).unwrap();
let mapped = file.apply_color_lut(0).unwrap();
```

### Streaming

`iter_frames` decodes one frame at a time, so a long multi-frame image never holds its decoded
form in memory twice. With `ReadOptions::defer_size` the stored samples are not read either: a
native frame is read from the source when it is asked for, so a file larger than its frames still
needs only one frame's bytes and samples in memory.

```rust
let options = ReadOptions {
    defer_size: 1 << 20,
    ..ReadOptions::default()
};
let file = DicomFile::read_file_with_options("volume.dcm", options).unwrap();
for frame in file.iter_frames().unwrap() {
    let samples = frame.unwrap();
    // one frame at a time, the rest still in the file
}
```

The source of a file read from disk is opened on the first frame and kept open for the iteration.
Replacing the file mid-iteration leaves later frames reading the handle that was opened, and
deleting it under Unix does the same; the next frame reports the error on Windows. Encapsulated
Pixel Data is not deferred, because its items are read as items rather than as a value, so its
compressed frames are still collected up front — those are the compressed bytes, not the samples.
`pixel_frames` returns every encoded frame at once when that is what you want.

### Decompressing

RLE Lossless, JPEG Lossless, 8-bit and 12-bit JPEG, JPEG-LS, JPEG 2000 / HTJ2K and JPEG XL are
decoded with 8, 12, 14, 15 or 16-bit samples. Frames follow the Basic Offset Table and may span
several fragments; an empty table falls back to `Number of Frames` and JPEG end-of-image
markers, as *pydicom* does. Codestream precision that differs from `Bits Stored` is accepted,
again matching *pydicom*.

MPEG video stays undecoded on purpose — as far as *dcm4che* goes, and no further. Frames come out
of `encapsulated_frames` as the compressed bitstreams they are, `mpeg2_sequence_header` reads the
MPEG-2 sequence header into Rows, Columns, Cine Rate, Frame Time and Pixel Aspect Ratio, and
asking for a pixel reports `Error::UnsupportedPixelData`.

### Compressing

`compress_rle`, `compress_jpeg(quality)`, `compress_jpegls`, `compress_j2k` and `compress_jxl`
replace the frames with encapsulated data and switch the transfer syntax. Baseline JPEG writes
8-bit samples and turns a colour frame into `YBR_FULL_422`; the others are lossless:

| Method | Transfer syntax |
|---|---|
| `compress_rle` | RLE Lossless |
| `compress_jpeg(q)` | JPEG Baseline (8-bit, `YBR_FULL_422` for colour) |
| `compress_jpegls` | JPEG-LS Lossless |
| `compress_j2k` | JPEG 2000 Lossless |
| `compress_jxl` | JPEG XL Lossless |

### Writing native samples

`decompress` decodes every encapsulated frame and rewrites the file as Explicit VR Little Endian.
The JPEG, JPEG 2000 / HTJ2K and JPEG XL decoders hand back RGB, so a colour image they produced
becomes `RGB` with an interleaved planar configuration; RLE Lossless keeps the coded samples and
so keeps its photometric interpretation. `set_pixel_data` is the way back in: it stores native
samples and keeps `Number of Frames` in step with their length.

## Data dictionary

The PS3.6 dictionary is generated and committed, so building needs no network access: 5212
standard elements and 88 repeating groups. Regenerate it with the generator in `dcm4rs-cli`:

```bash
cargo run -p dcm4rs-cli --bin dictgen -- data/part06.xml crates/dcm4rs/src/dictionary/generated.rs
```

See [data/README.md](data/README.md) for the source files.

## Networking

The `dcm4rs-net` package implements the DICOM upper layer, the Verification service (C-ECHO),
C-STORE, C-FIND, C-GET, C-MOVE, the Storage Commitment Push Model (N-ACTION / N-EVENT-REPORT),
the Modality Performed Procedure Step SOP Class (N-CREATE / N-SET), N-GET and N-DELETE, as both
requestor and provider.
Associations can also negotiate the encapsulated transfer syntaxes this crate can produce — RLE
Lossless, JPEG Baseline, JPEG-LS Lossless, JPEG 2000 Lossless and JPEG XL Lossless — and a data
set with native Pixel Data is compressed to the negotiated syntax on the way out. Two transports
share the same protocol code:

- the blocking `Scu` and `Scp` are always available and use `std::net`;
- the `tokio` feature adds `AsyncScu` and `AsyncScp` for Tokio-based async use.

Blocking requestor and provider:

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

The same service with the `tokio` feature:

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

Enable the async transport with
`dcm4rs-net = { path = "crates/dcm4rs-net", features = ["tokio"] }`; without that feature the
crate uses `std::net` and pulls in no async runtime. For many associations, spawn a Tokio task per
`serve_one` call, or move the blocking `Scp` to a dedicated thread or `spawn_blocking`.

TLS (PS3.15 B.10) is built on rustls and lives behind the `tls` feature for the blocking
transport and `tokio-tls` for the Tokio one. A requestor sets `ScuConfig::tls` to a `TlsClient`
and a provider sets `ScpConfig::tls` to a `TlsServer`. `TlsClient::with_webpki_roots` verifies the
provider against the built-in roots and `TlsClient::with_roots_pem` against a private CA;
`TlsClient::unverified` accepts any certificate, and `TlsClient::verify_peer` adds a callback
over the provider's DER chain after the handshake (the equivalent of pynetdicom's `verify_peer`),
returning an error to abort the association. `TlsClient::with_client_certificate` and
`TlsServer::require_client_certificate` add mutual authentication, and `TlsServer::verify_client`
runs a callback over the requestor's chain. Both sides use TLS 1.2 and 1.3 with the rustls `ring`
provider, and the handshake is bounded by the association timeout. The provider's server name is
the peer's socket address, so a certificate for an IP endpoint needs an IP subject alternative
name:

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

For a ready-to-use provider, `DirectoryArchive` implements `ScpHandler` on top of a directory of
Part 10 files: C-STORE writes each instance as `<sop_instance_uid>.dcm` with an atomic rename,
and C-FIND (Patient Root / Study Root), C-GET, C-MOVE and Storage Commitment answer from the
indexed files. The `dcm4rs-scp` binary starts one:

```bash
cargo run -p dcm4rs-net --bin dcm4rs-scp -- \
    --directory /path/to/archive --listen 0.0.0.0:11112 \
    --move-dest MYSCU=127.0.0.1:11113
```

`Scp::serve` accepts associations concurrently, which C-MOVE needs because it opens a second
association to the move destination while the C-MOVE association is still active. Custom
storage or query backends can implement `ScpHandler` instead; `dcm4rs::uid` (re-exported as `dcm4rs_net::uid`) provides
constants for all 306 PS3.6 SOP Classes and all transfer syntaxes, so applications do not have to
write raw UID strings (for example `uid::CT_IMAGE_STORAGE`, `uid::VERIFICATION`, `uid::EXPLICIT_VR_LITTLE_ENDIAN`,
`dcm4rs_net::SUPPORTED_TRANSFER_SYNTAXES`). C-STORE data
sets are delivered to `ScpHandler::store`, and `Scu::store` sends a data set over an accepted
Storage presentation context. The rest of the service surface:
C-FIND queries go to `ScpHandler::find`, which
returns the matching data sets; `Scu::find` invokes a callback for each pending response and
returns the final status. `Scu::find_until` takes a callback that returns `bool` instead:
returning `false` sends a C-CANCEL-RQ, and the provider ends its pending responses with status
`0xFE00`. `Scu::get_until` and `Scu::move_until` take callbacks that return [`Continue`] instead,
so a C-GET or C-MOVE can be cancelled between sub-operations the same way. A requestor can
present a user identity in the A-ASSOCIATE-RQ with
`ScuConfig::user_identity`; `ScpHandler::user_identity` validates it (the default rejects it with
reason 2, authentication failure) and `Scu::user_identity_response` reports the answer. A requestor can
also propose an Asynchronous Operations Window and SOP Class Extended Negotiations with
`ScuConfig::async_operations_window` and `ScuConfig::sop_class_extended`; the matching
`ScpHandler` methods answer them (the defaults grant synchronous operations only and decline
extended negotiation) and `Scu::async_operations_window` / `Scu::sop_class_extended` report the
result. C-GET retrieves through `ScpHandler::get`: the provider sends C-STORE
sub-operations over the association and `Scu::get` delivers each one to a store callback, then
returns the status and sub-operation counts. C-MOVE goes through `ScpHandler::move_to`, which
returns the destination association details and the instances; the provider opens its own
association to that destination, sends C-STORE sub-operations, and `Scu::move_to` returns the
final status and counts. Storage Commitment goes through `ScpHandler::storage_commitment`, which
reports the instances it could not commit; the provider answers N-ACTION and then sends the
N-EVENT-REPORT on the same association, and `Scu::storage_commitment` returns the committed and
failed instances. The association that proposes the Storage Commitment context must ask for both
roles (`ContextProposal::new_with_roles(id, STORAGE_COMMITMENT_PUSH_MODEL, &[...], true, true)`),
and the provider grants the requestor SCP role from `ScpHandler::supports_scu_role`. MPPS goes
through `ScpHandler::n_create` and `ScpHandler::n_set`: `Scu::n_create` sends the N-CREATE and
returns the status and the attribute list the provider may return, and `Scu::n_set` sends the
modifications, e.g. the performed procedure step end and `COMPLETED` status. N-GET, N-DELETE and
the other N-services go through `ScpHandler::n_get`, `n_delete`, `n_event_report` and `n_action`,
with `Scu::n_get`, `n_delete`, `n_event_report` and `n_action` on the requestor side; N-GET may
name the attributes to read in the Attribute Identifier List (0000,1005). The package stays
`publish = false`.

## Contributing

```bash
cargo test --workspace --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo fmt --all -- --check
```

CI runs formatting and lint checks, runs the suites under `cargo-llvm-cov` and uploads the LCOV
report to Codecov (add a `CODECOV_TOKEN` repository secret; upload failures do not block CI). A
nightly job fuzzes the file and encapsulated-data parsers from a generated seed corpus. To run
the same targets locally, install `cargo-fuzz`, write the seeds with
`cargo run -p dcm4rs --no-default-features --example make_fuzz_seeds`, and run
`cargo +nightly fuzz run parse_file` from `fuzz/`.
The test modules mirror *pydicom*'s, one file per module, so behaviour can be compared module by
module.

There is an optional conformance run over the
[pylibjpeg-data](https://github.com/pydicom/pylibjpeg-data) corpus (about 70 MB, downloaded on
demand, never committed); lossless categories are compared byte-for-byte with the uncompressed
`_matching_dataset`. It skips when the corpus is absent:

```bash
sh scripts/fetch-pylibjpeg-data.sh
cargo test --all-features --test pylibjpeg_data -- --nocapture
```

The workspace:

```
Cargo.toml  virtual workspace
crates/dcm4rs/      library: Tag / Vr / Value / Element / DataSet, dictionary, file and pixel I/O
crates/dcm4rs-cli/  package `dcm4rs-cli`: the `dcm4rs` command and the dictionary generator
crates/dcm4rs-net/  package `dcm4rs-net`: the DICOM upper layer and DIMSE services
data/               PS3.6 DocBook source (not committed)
```

## Status

Implemented: data model and dictionary, Part 10 read/write, character set conversion, DEFLATE,
private dictionary registration, private creator blocks, deferred reads, the DICOM JSON model
(PS3.18 F.2), modality and VOI LUTs, media storage directories (the DICOMDIR), waveform decoding,
typed views for the structured VRs (`PN`, `DS`, `IS`, `DA`, `TM` and `DT`), UID generation under the
`2.25.` UUID root, colour conversion and palette colour lookup, pixel data write-back and
decompression, dataset walking and the `formatted_lines` dump, private tag removal and group
selection, `write_file`, reading from any byte stream and from files without a preamble, lazy
frame iteration, RLE Lossless, baseline
JPEG, JPEG-LS, JPEG 2000 and JPEG XL encoding, and RLE / JPEG Lossless / 8-bit and 12-bit JPEG /
JPEG-LS / JPEG 2000 / JPEG XL decoding.

The `dcm4rs-net` package adds association negotiation, the Verification service (C-ECHO), C-STORE,
C-FIND, C-GET, C-MOVE, the Storage Commitment Push Model, MPPS, N-GET and N-DELETE, as both
requestor and provider, plus `DirectoryArchive` and the `dcm4rs-scp` binary — a ready-to-use
directory-backed storage and query/retrieve SCP.

Where *dcm4rs* deliberately differs from *pydicom*, the difference is pinned by a test:

| Area | dcm4rs |
|---|---|
| Part 10 preamble | kept as read and written back; a file built with `DicomFile::new` starts with 128 zero bytes |
| Group length elements | never written; `(0002,0000)` and `(xxxx,0000)` are dropped |
| Ambiguous VR | corrected on write from Pixel Representation, Bits Allocated and LUT context |
| Unknown escape sequence | `Error::InvalidText` instead of *pydicom*'s warning and default encoding |
| `DataSet` equality | compares elements; byte order and inherited character set do not take part |
| Unknown/undefined-length non-SQ element | `Error::InvalidData`, except `UN` (read as `SQ`) and `OB`/`OW` (read as fragments); `ReadOptions::lenient_undefined_length` scans to the item delimiter instead |
| JSON `BulkDataURI` | `Error::InvalidValue` on read, because fetching it needs whatever hosts the payload |
| JSON encapsulated pixel data | `Error::UnsupportedPixelData` on write, because the fragments would come back as one opaque blob |
| Deferred reads | the tag stays out of the data set until `load_element` re-reads it, rather than holding a placeholder whose value fetches on access |
| DICOMDIR | the tree is rebuilt from the record flags, not from the byte offsets; writing recomputes the offsets from the record order |
| `decompress` | the photometric interpretation becomes `RGB` when the codec handed back RGB, because the expanded chroma no longer matches `YBR_FULL_422`; *pydicom* leaves the attribute alone |
| Colour conversion | eight-bit three-sample frames only; `YBR_ICT` and `YBR_RCT` need no conversion because the JPEG 2000 decoder already applies their inverse |
| Generated UIDs | the `2.25.` UUID-derived root, which needs no registration, instead of *pydicom*'s `1.2.826.0.1.3680043.8.498.` prefix |

## Security

*dcm4rs* reads files it did not write, so malformed input is expected rather than exceptional.
The reader is strict by default and every relaxation is an opt-in `ReadOptions` flag; the core
crate forbids unsafe code, and only the `pixel-jpegls` feature links C code.

The parser bounds sequence nesting (`ReadOptions::max_sequence_depth`, 128 items by default),
refuses to inflate a deflated data set past `ReadOptions::max_inflated_size` (one GiB by default),
refuses to buffer a streamed input past `ReadOptions::max_stream_size` (one GiB by default), and
refuses to decode a frame larger than `ReadOptions::max_decoded_frame_size` (one GiB by default).
The frame limit is checked against the data set descriptor and, for each codec, against the
codestream header before samples are allocated. `max_sequence_depth` is disabled by zero and the
byte limits by `usize::MAX`. An element's length is still bounded only by the input. The file and
encapsulated parsers are fuzzed in CI from a generated seed corpus for a bounded time (see
`fuzz/`), which is not a substitute for those limits. The crate is pre-1.0 and not ready for
production use.

## License

MIT. See [LICENSE](LICENSE).
