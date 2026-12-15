# *dcm4rs*

[![CI](https://github.com/xbmlz/dcm4rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/xbmlz/dcm4rs/actions/workflows/ci.yml)
[![codecov](https://codecov.io/gh/xbmlz/dcm4rs/branch/main/graph/badge.svg)](https://codecov.io/gh/xbmlz/dcm4rs)
[![crates.io](https://img.shields.io/crates/v/dcm4rs.svg)](https://crates.io/crates/dcm4rs)
[![docs.rs](https://docs.rs/dcm4rs/badge.svg)](https://docs.rs/dcm4rs)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.88-blue.svg)](#installation)

*dcm4rs* is a pure-Rust library for working with [DICOM](https://www.dicomstandard.org/) files. It
reads, modifies and writes DICOM data sets, and decodes and encodes *Pixel Data*, without unsafe
code in the core and without a C toolchain unless you ask for one. Values are stored as the bytes
the standard defines, so a file that is read and written back unmodified loses nothing.

The library covers the data model, Part 10 file I/O, the PS3.6 dictionary, the pixel codecs, the
DICOM JSON model, media storage directories (DICOMDIR), File-sets, Overlay Planes, the SR coding
concepts and waveform decoding. Networking lives in the `dcm4rs-net` package of the same
workspace, the way *pydicom* keeps networking in *pynetdicom*.

> **Work in progress.** APIs may change without notice. Use it for experiments, prototypes and
> evaluation only.

## Installation

```toml
[dependencies]
dcm4rs = "0.6"
```

Rust 1.88 or newer is required. The default `pixel-jpeg` feature decodes eight-bit and 12-bit
JPEG; the remaining codecs are opt-in:

| Feature | Default | Codec |
|---|---|---|
| `pixel-jpeg` | yes | 8-bit and 12-bit JPEG baseline, extended and progressive via `zune-jpeg` and `oxiarc-jpeg` |
| `pixel-jpegls` | no | JPEG-LS lossless and near-lossless via `charls` (needs CMake and a C++ toolchain) |
| `pixel-j2k` | no | JPEG 2000 / HTJ2K via `jpeg2k` with the pure-Rust `openjp2` port |
| `pixel-jxl` | no | JPEG XL decoding via `jxl-oxide`, encoding via `zune-jpegxl` |
| `sr` | no | the PS3.16 coding concepts (`dcm4rs::sr`), about 5.8 MB of generated tables |

JPEG Lossless (Process 14 and Selection Value 1) and RLE Lossless need no feature. The `sr`
dictionaries are most of the library's compile time, so they are opt in:

```toml
dcm4rs = { version = "0.6", features = ["sr"] }
```

## Data sets

```rust
use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, Tag, Value, Vr};

let mut ds = DataSet::new();
ds.set_string(tags::PATIENT_NAME, Vr::Pn, "Doe^John");
ds.set_u16(tags::COLUMNS, 512);

assert_eq!(ds.string(tags::PATIENT_NAME).unwrap(), "Doe^John");
assert_eq!(ds.u16(tags::COLUMNS).unwrap(), 512);
assert_eq!(ds.get(tags::PATIENT_NAME).unwrap().tag, Tag::new(0x0010, 0x0010));
```

The VRs with internal structure are parsed on demand: `person_name`, `decimal_strings`,
`integer_strings`, `date`, `time` and `date_time` check the VR and keep the text each value was
written as, as *pydicom* does.

## Reading and writing files

```rust
use dcm4rs::dictionary::tags;
use dcm4rs::{DicomFile, TransferSyntax};

let file = DicomFile::read_file("image.dcm").unwrap();
println!("{}", file.dataset.string(tags::PATIENT_NAME).unwrap());
assert_eq!(file.transfer_syntax().unwrap(), TransferSyntax::ExplicitVrLittleEndian);
```

Supported input: explicit VR little endian, explicit VR big endian (retired), implicit VR,
deflated, sequences with defined or undefined lengths and encapsulated pixel data. Writing is
canonical — defined lengths, no group lengths, even-length values — while the 128-byte preamble is
kept as read.

## *Pixel Data*

```rust
use dcm4rs::DicomFile;

let file = DicomFile::read_file("image.dcm").unwrap();
let descriptor = file.pixel_descriptor().unwrap();
let rgb = file.decode_rgb_frame(0).unwrap();
println!("{}x{}, {} bytes", descriptor.columns, descriptor.rows, rgb.len());
```

`pixel_frames`, `decode_frame`, `decode_pixel_data`, `decode_rgb_frame`, `apply_color_lut` and
`iter_frames` (one frame at a time; with `ReadOptions::defer_size` the stored samples are read
from the source as they are asked for) cover decoding. `compress_rle`, `compress_jpeg`,
`compress_jpegls`, `compress_j2k` and `compress_jxl` encode; `decompress` and `set_pixel_data`
write native samples back. MPEG video stays undecoded on purpose: frames come out as the
compressed bitstreams they are, and `mpeg2_sequence_header` reads the header.

## Beyond the data set

- `dictionary` — the generated PS3.6 tables: 5212 standard elements and 88 repeating groups.
- `dicomdir` — read, build and write media storage directories, with the PS3.10 byte offsets.
- `fileset` — File-set management: PS3.10 File IDs, the PATIENT / STUDY / SERIES / leaf record
  chain inferred from the SOP Class, and writing a File-set with its `DICOMDIR`, like pydicom's
  `pydicom.fileset`.
- `overlay` — Overlay Planes (`(60xx,3000)` Overlay Data) decoded to one byte per pixel.
- `sr` — the SR coding concepts of PS3.16: `Code`, the concept dictionaries, context groups and
  the SNOMED mappings, like pydicom's `pydicom.sr`.
- `json` — the DICOM JSON model (PS3.18 F.2).
- `waveform` — waveform decoding; `encaps` — encapsulated pixel data framing; `mpeg` — MPEG-2
  sequence headers; `uid` — UID generation under the `2.25.` root; `private_dict` — private
  creator blocks.

## Documentation

The [API reference](https://docs.rs/dcm4rs) is on docs.rs; every module documents the standard
clauses it implements. The workspace [README](https://github.com/xbmlz/dcm4rs#readme) covers the
networking package, the design notes and where *dcm4rs* deliberately differs from *pydicom*.

## Benchmarks

The dictionary and File-set benchmarks are charted over time at
<https://xbmlz.github.io/dcm4rs/dev/bench/>; a pull request that regresses one of them by more
than 50% fails the CI check.

```bash
cargo bench -p dcm4rs --bench lookup --features sr
```

## Security

The reader is strict by default and every relaxation is an opt-in `ReadOptions` flag. The parser
bounds sequence nesting and the size of inflated, streamed and decoded frames, and the file and
encapsulated parsers are fuzz-tested in CI. An element's length is still bounded only by the
input. The crate forbids unsafe code; only the `pixel-jpegls` feature links C code.

## License

MIT. See [LICENSE](https://github.com/xbmlz/dcm4rs/blob/main/LICENSE).
