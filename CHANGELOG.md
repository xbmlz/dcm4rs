# Changelog

## Unreleased

### Added

- `dcm4rs-net` now ships `DirectoryArchive`, a ready-to-use `ScpHandler` backed by a directory
  of Part 10 files: C-STORE stores instances atomically, and C-FIND (Patient Root / Study Root),
  C-GET, C-MOVE and Storage Commitment answer from the indexed files. The `dcm4rs-scp` binary
  starts it from the command line, and `Scp::serve` accepts associations concurrently so C-MOVE's
  destination sub-association is not blocked behind the original C-MOVE association.
  C-FIND matching implements PS3.4 C.2.2.2 date/time ranges (`A-B`, `A-`, `-B`), PN
  component-wise matching, `*`/`?` wildcards and multi-valued `\` matching.
- `crates/dcm4rs-net/examples` adds runnable programs for the common SCU and SCP operations:
  `scp_directory`, `scp_store`, `scu_echo`, `scu_store`, `scu_find`, `scu_get`, `scu_move`,
  `scu_worklist`, `scu_storage_commitment` and `scu_cancel_find`, plus `async_scu`,
  `async_scp` and `tls_scp_scu` for the Tokio and TLS features.
- `dcm4rs::uid` exposes generated constants for all 306 PS3.6 SOP Classes and all transfer
  syntaxes, re-exported as `dcm4rs_net::uid`, so applications implementing `ScpHandler` no longer
  need raw UID strings. `dcm4rs_net::SUPPORTED_TRANSFER_SYNTAXES` is also public.

### Fixed

- `dcm4rs-net` used `1.2.840.10008.5.1.4.1.1.1` (Computed Radiography Image Storage) as its
  Verification SOP Class UID instead of the PS3.6 value `1.2.840.10008.1.1`. Associations between
  two `dcm4rs-net` peers worked, but C-ECHO with other DICOM implementations failed.

### Changed

- Writing a file no longer copies the data set. Ambiguous VRs are resolved while encoding
  instead of by cloning and rewriting the data set first, byte values are written straight into
  the output instead of through a padded clone, and the file is encoded into one buffer instead
  of three. The comparison benchmarks against DCMTK, GDCM, pydicom and dcm4che now write to a
  file in every implementation; on the same runner dcm4rs's 512x512 write went from 2.4x GDCM's
  time to faster than it.
- Nested sequence parsing does less work per item: VR codes are decoded from their two bytes
  instead of allocating an uppercased string and scanning every VR, each element goes through
  one `BTreeMap` lookup instead of a `contains` plus `insert`, and a sequence item no longer
  clones the private creator map when it is empty. The comparison benchmarks gained a `walk`
  operation that counts every nested sequence item, so a lazy parser (pydicom keeps sequence
  elements as `RawDataElement` until accessed) is timed for the work an eager one does during
  `parse`; under `parse` + `walk`, dcm4rs is the fastest on the deep case.
- `DicomFile::read_file` no longer copies large element values out of the buffer it read. Values
  share that buffer through an `Arc` and detach only if mutated, so reading a 524 KB Pixel Data
  element allocates once instead of twice. `Value::PartialEq` compares owned and shared byte
  values by content, so files read from disk and from memory stay equal.
- The comparison runner for DCMTK now passes the largest `maxReadLength`, so DCMTK reads element
  values over 4096 bytes during `parse` instead of deferring them to first access like it does by
  default. Without this, DCMTK appeared ~15x faster than dcm4rs on the 512x512 case because it
  was not reading Pixel Data at all.

## 0.6.0 — 2026-12-15

### Changed

- **Breaking:** the PS3.16 coding concepts are now behind the non-default `sr` feature, because
  the generated tables are 5.8 MB and most of the library's compile time. Code that uses
  `dcm4rs::sr` or `dcm4rs::Code` must enable the feature:

  ```toml
  dcm4rs = { version = "0.6", features = ["sr"] }
  ```

  A default build no longer includes the dictionaries. `benches/lookup` requires the feature.
- `FileSetInstance::for_moving()` reports an instance a write would store under a different File
  ID, `FileSet::is_staged()` reports whether a write would change the File-set, and
  `FileSet::clear_staged()` cancels staged changes without touching committed instances.

### Added

- `sr::schemes()` and `sr::keywords()` are computed once and kept instead of walking the whole
  dictionary on every call, and File-set record merging no longer allocates per comparison:
  `sr/schemes` 103 µs to 4.7 ns, `sr/keywords("SCT")` 51 µs to 28 ns, `fileset/records_100`
  2.96 ms to 1.62 ms.
- A Bench workflow runs `benches/lookup` on main and on every pull request and fails a pull
  request that regresses a benchmark by more than 50%.

## 0.5.0 — 2026-12-14

### Added

- `dcm4rs-cli` now builds a `dcm4rs` binary (`info`, `dump`, `decompress`) and can be installed
  with `cargo install dcm4rs-cli`. The package was called `cli` and was not published.
- `dcm4rs-net`, a new package implementing the DICOM upper layer: A-ASSOCIATE negotiation,
  P-DATA-TF, release and abort, the Verification service (C-ECHO), C-STORE, C-FIND, C-GET,
  C-MOVE, the Storage Commitment Push Model (N-ACTION / N-EVENT-REPORT), MPPS (N-CREATE /
  N-SET), N-GET and N-DELETE, as both requestor and provider; an N-ACTION or N-EVENT-REPORT that
  is not Storage Commitment reaches the matching `ScpHandler` method. C-CANCEL is honoured
  during a C-FIND, C-GET and C-MOVE: `Scu::find_until`, `Scu::get_until` and `Scu::move_until`
  send one when their callback returns `false` or `Continue::Cancel`, and the provider ends the
  pending responses and sub-operations with status `0xFE00`. C-STORE, C-FIND, the
  instances of C-GET and C-MOVE
  and the Storage Commitment outcome and N-service requests are delivered to an `ScpHandler`
  implementation. Encapsulated transfer syntaxes (RLE, JPEG Baseline, JPEG-LS, JPEG 2000 and
  JPEG XL Lossless) are negotiated like any other, and native Pixel Data is compressed to the
  negotiated syntax when a data set goes out. The blocking API uses `std::net`; the `tokio`
  feature adds `AsyncScu` and
  `AsyncScp` for sharing a runtime with a web framework. The package is not published.
- A-ASSOCIATE SCP/SCU Role Selection (`ContextProposal::new_with_roles`), so a provider can send
  the Storage Commitment N-EVENT-REPORT on the requestor's association.
- `ScuConfig::max_pdu_length` sets the maximum PDU length the requestor advertises it can receive
  in the A-ASSOCIATE-RQ user information (default 16 KiB).
- User Identity Negotiation (PS3.8 9.3.3.7): `ScuConfig::user_identity` presents a username,
  username and password, or an opaque identity; `ScpHandler::user_identity` validates it (the
  default rejects with reason 2), and `Scu::user_identity_response` reports the provider's answer.
- Asynchronous Operations Window and SOP Class Extended Negotiation (PS3.8 D.3.3.3 and D.3.3.5):
  `ScuConfig::async_operations_window` and `ScuConfig::sop_class_extended` propose them,
  `ScpHandler::async_operations_window` and `ScpHandler::sop_class_extended` answer them (the
  defaults grant synchronous operations only and decline extended negotiation), and
  `Scu::async_operations_window` / `Scu::sop_class_extended` report what the provider granted.
- TLS for the upper layer (PS3.15 B.10) behind the `tls` feature for the blocking transport and
  `tokio-tls` for the Tokio one. `ScuConfig::tls` takes a `TlsClient` and `ScpConfig::tls` a
  `TlsServer`, both built on rustls with TLS 1.2 and 1.3: the webpki roots or a supplied CA
  verify the peer, `TlsClient::unverified` accepts any certificate, and
  `TlsClient::verify_peer` / `TlsServer::verify_client` run a callback over the peer's DER chain
  (the equivalent of pynetdicom's `verify_peer`). Client certificates are supported on both
  sides, and the handshake is bounded by the association timeout.
- Criterion benchmarks for reading, writing and iterating frames:
  `cargo bench -p dcm4rs --bench io`.
- `Overlay` decodes an Overlay Plane (`(60xx,3000)` Overlay Data, PS3.3 C.9.2 and C.9.3) into
  one byte per pixel, with the frames stored one after another. `DataSet::overlay(group)` and
  `Overlay::groups` find the planes of a data set, the way pydicom's `Dataset.overlay_array` does.
- `dcm4rs` gains an `sr` module with the DICOM coding concepts of PS3.16, the equivalent of
  pydicom's `pydicom.sr`: `Code` (with the SNOMED RT to CT equivalence of its equality),
  `sr::code(scheme, keyword)`, `sr::keywords`, `sr::schemes`, `sr::context_group(id)`,
  `sr::context_group_code(id, keyword)` and the SNOMED mappings. The concepts, 1442 context
  groups and 8251 SNOMED mappings are generated from the DICOM FHIR value sets and PS3.16
  chapters D and O by a new `cidgen` binary, which follows pydicom's generator including its
  keyword rules and overrides. See `data/README.md` to regenerate.
- `dcm4rs::fileset` manages a DICOMDIR File-set, the equivalent of pydicom's `pydicom.fileset`:
  `generate_filename` and `is_conformant_file_id` produce and check PS3.10 File IDs, and
  `FileSet` adds instances (inferring the PATIENT / STUDY / SERIES / leaf record chain from the
  SOP Class, sharing the upper records across instances), removes and clears them, builds the
  DICOMDIR with `DicomDir`, and writes the whole File-set plus its `DICOMDIR` to a directory.
- A CI job that checks the workspace on the declared MSRV.
- Fuzz targets for the file/data-set parsers and for encapsulated Pixel Data framing, run on
  nightly in CI; see `fuzz/`.
- `ReadOptions::max_sequence_depth` bounds parser recursion over nested sequences (128 by
  default; zero disables the limit).
- `ReadOptions::max_inflated_size` refuses to inflate a deflated data set past that many bytes
  (one GiB by default; `usize::MAX` disables the limit).
- `ReadOptions::max_stream_size` bounds how many bytes `DicomFile::read_from` buffers (one GiB
  by default; `usize::MAX` disables the limit).
- `Error::LimitExceeded` reports which configured limit a read exceeded, so callers can tell a
  resource cap from malformed input.
- `crates/dcm4rs/examples/make_fuzz_seeds.rs` writes the seed corpus the fuzz targets start from; the
  CI fuzz job runs it before fuzzing.
- `ReadOptions::max_decoded_frame_size` bounds the samples one frame may decode to (one GiB by
  default; `usize::MAX` disables the limit). It is checked against the data set descriptor and
  against the codestream header of JPEG, JPEG Lossless, JPEG 2000 and JPEG XL before a codec
  allocates its output.
- `PixelDescriptor::checked_frame_size` reports a frame size that does not fit in `usize`
  instead of overflowing.
- `dcm4rs-net` supports the Instance Availability Notification SOP Class (`1.2.840.10008.5.1.4.33`):
  `InstanceAvailabilityNotification` builds and parses the N-CREATE attribute list (studies,
  series, instances and their availability), and `Scu::notify_instance_availability` /
  `AsyncScu::notify_instance_availability` send it.
- `dcm4rs-net` supports Print Management: `FilmSession`, `FilmBox` and `GrayscaleImageBox` build
  and parse the Basic Film Session, Basic Film Box and Basic Grayscale Image Box attribute lists,
  and `Scu::create_film_session`, `create_film_box`, `set_grayscale_image_box`,
  `print_film_box`, `delete_film_box` and `delete_film_session` (plus the `AsyncScu`
  counterparts) drive the grayscale print flow.
- `dcm4rs-net` adds a Modality Worklist convenience: the `MODALITY_WORKLIST_SOP_CLASS` constant
  and `Scu::worklist` / `Scu::worklist_until` (plus the `AsyncScu` counterparts), which query the
  Modality Worklist Information Model - FIND SOP Class.
- `dcm4rs-net` adds the Relevant Patient Information Query SOP Classes: the
  `GENERAL_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS`,
  `BREAST_IMAGING_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS` and
  `CARDIAC_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS` constants and
  `Scu::relevant_patient_information` / `relevant_patient_information_until` (plus the `AsyncScu`
  counterparts).
- `dcm4rs-net` adds the SOP Class UIDs for the remaining query service classes: Hanging Protocol,
  Color Palette, Defined Procedure Protocol, Protocol Approval, Generic Implant Template, Implant
  Template Group and Inventory FIND/MOVE/GET, and the Substance Approval Query. The existing
  `Scu::find`, `move` and `get` cover the operations.
- `dcm4rs-net` adds the SOP Class UIDs of the Non-Patient Object Storage Service Class (PS3.4
  Annex I): Raw Data, Spatial Registration, Spatial Fiducials, Deformable Spatial Registration,
  Segmentation, Surface Segmentation, Tractography Results, Label Map Segmentation and Height Map
  Segmentation Storage. `Scu::store` and the provider side cover the operations.
- `dcm4rs-net` adds the Product Characteristics Query SOP Class and the five Unified Procedure Step
  SOP Classes (Push, Watch, Pull, Event and Query). The existing C-FIND and N-service operations
  cover them.

### Changed

- `pixels::unpack_bits` and `pixels::pack_bits` now work least significant bit first, as PS3.5
  8.1.2 requires for Overlay Data and as pydicom's `unpack_bits` / `pack_bits` do. The first value
  was previously the most significant bit of each byte, so bit-packed data read with the old
  functions came out with every byte's bits reversed; callers that unpack with one function and
  pack with the other are unaffected.
- Workspace members now live under `crates/` (`crates/dcm4rs`, `crates/dcm4rs-cli`,
  `crates/dcm4rs-net`); package names and published artifacts are unchanged.
- `dcm4rs-net`'s protocol layer is split into `pdu/`, `dimse/` and `protocol/` module
  directories, one file per concern, instead of three files of up to 1,800 lines. The public API
  and every `crate::pdu` / `crate::dimse` / `crate::protocol` path are unchanged.
- `dcm4rs-net`'s blocking and Tokio transports are split the same way into `sync/` and
  `asynchronous/` directories (`stream`, `scu`, `scp`, `serve`, `session`, `services/*` and
  `tests`), so no source file in the package is over a thousand lines. The public API is
  unchanged.
- `dcm4rs-net`'s module files now have descriptive names: `pdu/association.rs`,
  `dimse/c_commands.rs` and `dimse/n_commands.rs` (the DIMSE-C and DIMSE-N command sets) and
  `protocol/identity.rs` (the user identity and extended negotiation types). The public API is
  unchanged.
- The sequence-nesting and inflation limits now report `Error::LimitExceeded` instead of
  `Error::InvalidData`; code matching the old variant must follow.

- The public enums that may gain variants are `#[non_exhaustive]`: `Error`, `Value`,
  `TransferSyntax`, `Charset`, `PhotometricInterpretation`, `ColorSpace` and `VrDef`. Downstream
  matches now need a wildcard arm.

- The declared MSRV is Rust 1.88, up from 1.75. Current `encoding_rs` releases need 1.88 (Cargo
  1.75 cannot even parse their edition-2024 manifests), and `oxiarc-jpeg` needs 1.85. The
  separate 1.80 floor `pixel-jxl` had in 0.3.0 no longer matters.
- `chunks_exact` calls with a constant size now use `as_chunks`, and manual modulo checks use
  `is_multiple_of`; both are available from Rust 1.88 and clear the Rust 1.98 Clippy lints.

### Fixed

- `data/README.md` regenerates the dictionary through the `dcm4rs-cli` package; the command
  still named the old `cli` package.

## 0.4.0 — 2026-11-19

### Added

- `iter_frames` streams a deferred native Pixel Data: with `ReadOptions::defer_size` the stored
  samples never enter the data set, and each frame is read from the source as it is asked for. A
  file read from disk keeps one handle open for the iteration instead of reopening it per frame.
  `pixel_descriptor`, `pixel_frames`, `decode_frame` and `decode_pixel_data` still read the whole
  element back first, as before.

### Changed

- `DeferredElement` carries `offset`: where the value it stands for starts in the source, counted
  from the start of the file the read came from. Code that builds one with a struct literal must
  supply it.
- A file whose Pixel Data was deferred now iterates its frames instead of failing on the missing
  element. Encapsulated Pixel Data is still never deferred, because its items are read as items
  rather than as a value.

## 0.3.0 — 2026-11-19

### Added

- `DicomDir` and `DirectoryRecord`, the media storage directory of PS3.10 8.5. The record tree is
  rebuilt from each record's offset and sibling flags, so the byte offsets a writer computed are
  not needed to read it.
- `Waveform`, which decodes the multiplex groups of `(5400,0100)` into per-channel samples with
  Channel Sensitivity, its correction factor and Channel Baseline applied (PS3.3 C.10.9.1).
- The `mpeg` module: the MPEG-2 sequence header read without decoding the video, giving Rows,
  Columns, Cine Rate, Frame Time and Pixel Aspect Ratio. `DicomFile::mpeg2_sequence_header` reads
  it and `apply_mpeg2_sequence_header` writes those attributes into the data set.
- The DICOM JSON model of PS3.18 F.2: `DataSet::to_json` and `DataSet::from_json`, with values
  decoded to the type their VR names. `BulkDataURI` is written but never fetched.
- `PrivateBlock`, with `DataSet::private_block` and `DataSet::private_block_or_create`, following
  the creator block layout of PS3.5 7.8.1.
- Pixel value transforms of PS3.3 C.11.2 and C.11.6: `apply_modality_lut`, `apply_voi_lut` and
  `apply_windowing` work one frame at a time and never change the stored pixel data.
- Deferred reads: `ReadOptions::defer_size` keeps long values out of the data set, which
  `DicomFile::deferred_elements`, `is_deferred`, `load_element` and `load_deferred` then read back
  from the source the file was read from.
- Compression, which turns native Pixel Data into encapsulated frames: `compress_rle` (RLE
  Lossless), `compress_jpeg` (JPEG Baseline), `compress_jpegls` (JPEG-LS Lossless), `compress_j2k`
  (JPEG 2000 Lossless) and `compress_jxl` (JPEG XL Lossless, through `zune-jpegxl`).
- `DicomFile::from_parts` builds a file from its meta group, data set and preamble.

### Changed

- `pixel-jxl` encodes through `zune-jpegxl` instead of `oxideav-jpegxl` and needs Rust 1.80.

## 0.2.0 — 2026-11-18

First public release, ported from pydicom's `dataset`, `dictionary`, `uid` and `encaps` modules and
checked against the pylibjpeg-data conformance corpus.

### Added

- `DataSet`, `Element`, `Tag` and the PS3.6 data dictionary, with explicit VR little and big
  endian, implicit VR and deflated transfer syntaxes.
- `DicomFile`: Part 10 files with a file meta group, sequences of defined or undefined length,
  and encapsulated pixel data. The 128-byte preamble is kept as read.
- `ReadOptions::lenient_undefined_length`, which relaxes the one common malformed encoding: an
  undefined length on a VR that does not allow it, scanned to the item delimiter the way pydicom
  does.
- Typed value views over the stored bytes: `Date`, `Time`, `DateTime`, `PersonName`,
  `DecimalString` and `IntegerString`.
- `Uid`, backed by the PS3.6 registry, and `is_valid` for syntactic checks.
- `PrivateDictionary` and `itemize_fragment` for private tags and encapsulated fragments.
- `DataSet::duplicates`, listing tags the stream carried more than once.
- Pixel decoders: JPEG Baseline and Extended 12-bit, JPEG Lossless (Process 14), and the optional
  `pixel-jpegls`, `pixel-j2k` and `pixel-jxl` features.

### Changed

- `DicomFile` carries a `preamble: [u8; 128]` field. Code that builds a `DicomFile` with a struct
  literal must supply it; `DicomFile::new` fills it with zeros.
- `DataSet` equality compares elements only; the byte order and the character set are not part of
  it, so two data sets read from the same bytes in different encodings compare equal.
