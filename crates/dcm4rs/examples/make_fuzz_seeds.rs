//! Write the seed corpus used by the fuzz targets in `fuzz/`.
//!
//! Run from the repository root before fuzzing:
//!
//! ```text
//! cargo run -p dcm4rs --no-default-features --example make_fuzz_seeds
//! cargo +nightly fuzz run parse_file
//! ```
//!
//! The files land under `fuzz/corpus`, which is ignored by git. The corpus gives the fuzzer
//! valid transfer syntaxes, sequences (defined and undefined lengths), encapsulated Pixel Data
//! and bare data sets to mutate, instead of starting from random bytes.

use std::fs;
use std::path::{Path, PathBuf};

use dcm4rs::dictionary::tags;
use dcm4rs::encaps;
use dcm4rs::{DataSet, DicomFile, Endian, Error, Result, Tag, TransferSyntax, Value, Vr};

fn main() -> Result<()> {
    let root = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("fuzz/corpus"), PathBuf::from);
    let files = root.join("parse_file");
    let encaps_dir = root.join("parse_encaps");
    fs::create_dir_all(&files).map_err(io)?;
    fs::create_dir_all(&encaps_dir).map_err(io)?;

    let set = image();
    write(
        &files,
        "explicit-le.dcm",
        &DicomFile::new(set.clone(), TransferSyntax::ExplicitVrLittleEndian)?.write()?,
    )?;
    write(
        &files,
        "implicit-le.dcm",
        &DicomFile::new(set.clone(), TransferSyntax::ImplicitVrLittleEndian)?.write()?,
    )?;
    write(
        &files,
        "explicit-be.dcm",
        &DicomFile::new(
            set.clone().to_endian(Endian::Big)?,
            TransferSyntax::ExplicitVrBigEndian,
        )?
        .write()?,
    )?;
    write(
        &files,
        "deflated.dcm",
        &DicomFile::new(set, TransferSyntax::DeflatedExplicitVrLittleEndian)?.write()?,
    )?;
    write(&files, "encapsulated.dcm", &encapsulated_file()?.write()?)?;
    write(&files, "undefined-length.bin", &undefined_length_dataset())?;

    let frame: Vec<u8> = (0..64).map(|value| (value * 7) as u8).collect();
    let value = encaps::encapsulate(std::slice::from_ref(&frame), 1, true)?;
    write(&encaps_dir, "value.bin", &value)?;
    let (_, start) = encaps::parse_basic_offsets(&value, Endian::Little)?;
    let mut fragments = value[start..].to_vec();
    fragments.extend_from_slice(&[0xFE, 0xFF, 0xDD, 0xE0, 0, 0, 0, 0]);
    write(&encaps_dir, "fragments.bin", &fragments)?;
    let mut big_endian = item_be(&[]);
    big_endian.extend_from_slice(&item_be(&frame));
    big_endian.extend_from_slice(&[0xFF, 0xFE, 0xE0, 0xDD, 0, 0, 0, 0]);
    write(&encaps_dir, "value-be.bin", &big_endian)?;

    Ok(())
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    fs::write(dir.join(name), bytes).map_err(io)
}

fn io(error: std::io::Error) -> Error {
    Error::Io(error.to_string())
}

/// A small image with text, a defined-length sequence and native 16-bit Pixel Data.
fn image() -> DataSet {
    let mut set = DataSet::new();
    set.set(
        tags::SOP_CLASS_UID,
        Vr::Ui,
        Value::from_str("1.2.840.10008.5.1.4.1.1.4"),
    );
    set.set(
        tags::SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str("1.2.826.0.1.3680043.10.1000.2"),
    );
    set.set(tags::PATIENT_NAME, Vr::Pn, Value::from_str("Doe^Jane"));
    set.set(tags::PATIENT_ID, Vr::Lo, Value::from_str("PID-0002"));
    set.set(tags::MODALITY, Vr::Cs, Value::from_str("MR"));
    set.set(tags::ROWS, Vr::Us, Value::from_u16s(&[16]));
    set.set(tags::COLUMNS, Vr::Us, Value::from_u16s(&[16]));
    set.set(tags::SAMPLES_PER_PIXEL, Vr::Us, Value::from_u16s(&[1]));
    set.set(tags::BITS_ALLOCATED, Vr::Us, Value::from_u16s(&[16]));
    set.set(tags::BITS_STORED, Vr::Us, Value::from_u16s(&[16]));
    set.set(tags::HIGH_BIT, Vr::Us, Value::from_u16s(&[15]));
    set.set(tags::PIXEL_REPRESENTATION, Vr::Us, Value::from_u16s(&[0]));
    set.set(
        tags::PHOTOMETRIC_INTERPRETATION,
        Vr::Cs,
        Value::from_str("MONOCHROME2"),
    );
    set.set(tags::NUMBER_OF_FRAMES, Vr::Is, Value::from_str("1"));

    let mut item = DataSet::new();
    item.set(Tag::new(0x0008, 0x0100), Vr::Sh, Value::from_str("CODE"));
    item.set(
        Tag::new(0x0008, 0x0104),
        Vr::Lo,
        Value::from_str("Procedure"),
    );
    set.set(
        Tag::new(0x0008, 0x1032),
        Vr::Sq,
        Value::sequence(vec![item]),
    );

    set.set(tags::PIXEL_DATA, Vr::Ow, Value::from_bytes(vec![0u8; 512]));
    set
}

/// A file whose Pixel Data is one encapsulated frame, as RLE Lossless would carry it.
fn encapsulated_file() -> Result<DicomFile> {
    let mut set = image();
    set.set(
        tags::PIXEL_DATA,
        Vr::Ob,
        Value::Fragments(vec![Vec::new(), vec![0x11u8; 64]]),
    );
    DicomFile::new(set, TransferSyntax::Encapsulated("1.2.840.10008.1.2.5"))
}

/// A bare data set with an undefined-length sequence and an undefined-length `UT` element that
/// only [`dcm4rs::ReadOptions::lenient_undefined_length`] accepts.
fn undefined_length_dataset() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&tag_le(0x0008, 0x1115));
    out.extend_from_slice(b"SQ");
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&u32::MAX.to_le_bytes());
    out.extend_from_slice(&tag_le(0xFFFE, 0xE000));
    out.extend_from_slice(&u32::MAX.to_le_bytes());
    out.extend_from_slice(&element_le("LO", Tag::new(0x0008, 0x0104), b"LEANIENT"));
    out.extend_from_slice(&[0xFE, 0xFF, 0x0D, 0xE0, 0, 0, 0, 0]);

    out.extend_from_slice(&tag_le(0x0008, 0x0104));
    out.extend_from_slice(b"UT");
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&u32::MAX.to_le_bytes());
    out.extend_from_slice(b"LENIENT");
    out.extend_from_slice(&[0xFE, 0xFF, 0x0D, 0xE0, 0, 0, 0, 0]);
    out
}

fn element_le(vr: &str, tag: Tag, body: &[u8]) -> Vec<u8> {
    let mut out = tag_le(tag.group(), tag.element()).to_vec();
    out.extend_from_slice(vr.as_bytes());
    out.extend_from_slice(&(body.len() as u16).to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn tag_le(group: u16, element: u16) -> [u8; 4] {
    let mut out = [0u8; 4];
    out[0..2].copy_from_slice(&group.to_le_bytes());
    out[2..4].copy_from_slice(&element.to_le_bytes());
    out
}

fn item_be(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&[0xFF, 0xFE, 0xE0, 0x00]);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
    out
}
