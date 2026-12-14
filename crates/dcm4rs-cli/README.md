# dcm4rs-cli

[![CI](https://github.com/xbmlz/dcm4rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/xbmlz/dcm4rs/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/dcm4rs-cli.svg)](https://crates.io/crates/dcm4rs-cli)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.88-blue.svg)](#installation)

Command-line tools built on [`dcm4rs`](https://crates.io/crates/dcm4rs): inspect, dump and
decompress DICOM files, and regenerate the crate's generated tables.

## Installation

```bash
cargo install dcm4rs-cli
```

Rust 1.88 or newer is required.

## The `dcm4rs` command

```bash
dcm4rs info scan.dcm                    # transfer syntax, patient, pixel summary
dcm4rs dump scan.dcm                    # one line per element, like pydicom
dcm4rs dump scan.dcm --limit 20         # stop after 20 lines
dcm4rs decompress in.dcm out.dcm        # decode the frames, write native Pixel Data
```

`info` reports the transfer syntax and the data set summary a PACS would show; `dump` prints one
element per line with its tag, VR, length and value, and follows sequences; `decompress` decodes
every encapsulated frame with `dcm4rs::DicomFile::decompress` and writes an Explicit VR Little
Endian file with native *Pixel Data*.

## Generators

Two binaries regenerate the committed tables of the library, so building never needs the network:

```bash
# PS3.6 dictionary (5212 elements and 88 repeating groups)
cargo run -p dcm4rs-cli --bin dictgen -- \
    data/part06.xml crates/dcm4rs/src/dictionary/generated.rs

# PS3.16 SR coding concepts, context groups and SNOMED mappings
cargo run -p dcm4rs-cli --bin cidgen -- \
    data/cid/valuesets/fhir/json data/part16_O.html data/part16_D.html \
    crates/dcm4rs/src/sr/generated.rs
```

Both take their source files as arguments; they are not committed. See
[`data/README.md`](https://github.com/xbmlz/dcm4rs/blob/main/data/README.md) for how to fetch them
and what the generators guarantee, including the keyword derivation rules `cidgen` shares with
pydicom's generator.

## Development

```bash
cargo test -p dcm4rs-cli
cargo clippy -p dcm4rs-cli --all-targets -- -D warnings
```

The two generators carry unit tests for their parsers and their output, which is how the committed
tables and the parsers that rebuild them stay in step.

## License

MIT. See [LICENSE](https://github.com/xbmlz/dcm4rs/blob/main/LICENSE).
