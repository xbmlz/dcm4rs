#![no_main]

//! Fuzz the DICOM file and data set parsers with arbitrary bytes.
//!
//! A Part 10 file is tried first; the same bytes are then read as a bare data set under each
//! native transfer syntax, with the lenient undefined-length option and with deferred values
//! enabled. Whatever parses is written back and read again, which exercises the writer and the
//! second read with the same input.

use dcm4rs::{DataSet, DicomFile, ReadOptions, TransferSyntax};
use libfuzzer_sys::fuzz_target;

const NATIVE: [TransferSyntax; 3] = [
    TransferSyntax::ImplicitVrLittleEndian,
    TransferSyntax::ExplicitVrLittleEndian,
    TransferSyntax::ExplicitVrBigEndian,
];

fuzz_target!(|data: &[u8]| {
    let _ = DicomFile::read(data);
    let _ = DicomFile::read_from(std::io::Cursor::new(data));
    let _ = DicomFile::read_with_options(
        data,
        ReadOptions {
            defer_size: 64,
            max_inflated_size: 64 << 20,
            ..ReadOptions::default()
        },
    );

    for syntax in NATIVE {
        let _ = DataSet::read(data, syntax);
        let _ = DicomFile::read_with_options(
            data,
            ReadOptions {
                lenient_undefined_length: true,
                max_inflated_size: 64 << 20,
                no_preamble: true,
                assumed_syntax: syntax,
                ..ReadOptions::default()
            },
        );
    }

    if let Ok(file) = DicomFile::read(data) {
        if let Ok(bytes) = file.write() {
            let _ = DicomFile::read(&bytes);
        }
    }
});
