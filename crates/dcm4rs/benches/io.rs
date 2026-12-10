//! Benchmarks for reading, writing and decoding frames.
//!
//! The fixtures are synthetic and small enough that a full run finishes in seconds, so these
//! numbers can gate a release without the pylibjpeg-data corpus. Run them with
//! `cargo bench -p dcm4rs --bench io`.

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, Criterion, Throughput};

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, DicomFile, ReadOptions, Tag, TransferSyntax, Value, Vr};

const ROWS: u16 = 256;
const COLUMNS: u16 = 256;
const FRAMES: u32 = 16;
const BITS_ALLOCATED: u16 = 16;

fn frame_size() -> usize {
    ROWS as usize * COLUMNS as usize * usize::from(BITS_ALLOCATED) / 8
}

/// A one-frame-per-image synthetic data set with sequences, text and native Pixel Data.
fn image() -> DataSet {
    let mut ds = DataSet::new();
    ds.set(
        tags::SOP_CLASS_UID,
        Vr::Ui,
        Value::from_str("1.2.840.10008.5.1.4.1.1.4"),
    );
    ds.set(
        tags::SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str("1.2.826.0.1.3680043.10.1000.1"),
    );
    ds.set(tags::PATIENT_NAME, Vr::Pn, Value::from_str("Doe^Jane^Q"));
    ds.set(tags::PATIENT_ID, Vr::Lo, Value::from_str("PID-0001"));
    ds.set(tags::STUDY_DATE, Vr::Da, Value::from_str("20260101"));
    ds.set(tags::MODALITY, Vr::Cs, Value::from_str("MR"));
    ds.set(tags::ROWS, Vr::Us, Value::from_u16s(&[ROWS]));
    ds.set(tags::COLUMNS, Vr::Us, Value::from_u16s(&[COLUMNS]));
    ds.set(tags::SAMPLES_PER_PIXEL, Vr::Us, Value::from_u16s(&[1]));
    ds.set(
        tags::BITS_ALLOCATED,
        Vr::Us,
        Value::from_u16s(&[BITS_ALLOCATED]),
    );
    ds.set(
        tags::BITS_STORED,
        Vr::Us,
        Value::from_u16s(&[BITS_ALLOCATED]),
    );
    ds.set(
        tags::HIGH_BIT,
        Vr::Us,
        Value::from_u16s(&[BITS_ALLOCATED - 1]),
    );
    ds.set(tags::PIXEL_REPRESENTATION, Vr::Us, Value::from_u16s(&[0]));
    ds.set(
        tags::PHOTOMETRIC_INTERPRETATION,
        Vr::Cs,
        Value::from_str("MONOCHROME2"),
    );
    ds.set(
        tags::NUMBER_OF_FRAMES,
        Vr::Is,
        Value::from_str(&FRAMES.to_string()),
    );

    let mut procedure = DataSet::new();
    procedure.set(Tag::new(0x0008, 0x0100), Vr::Sh, Value::from_str("CODE"));
    procedure.set(
        Tag::new(0x0008, 0x0104),
        Vr::Lo,
        Value::from_str("Procedure"),
    );
    ds.set(
        Tag::new(0x0008, 0x1032),
        Vr::Sq,
        Value::sequence(vec![procedure]),
    );

    let samples: Vec<u8> = (0..frame_size() * FRAMES as usize)
        .map(|value| (value % 251) as u8)
        .collect();
    ds.set(tags::PIXEL_DATA, Vr::Ow, Value::from_bytes(samples));
    ds
}

fn fixture() -> (DataSet, Vec<u8>) {
    let ds = image();
    let file = DicomFile::new(ds.clone(), TransferSyntax::ExplicitVrLittleEndian).unwrap();
    let bytes = file.write().unwrap();
    (ds, bytes)
}

fn read(c: &mut Criterion) {
    let (ds, file_bytes) = fixture();
    let set_bytes = ds.write(TransferSyntax::ExplicitVrLittleEndian).unwrap();

    let mut group = c.benchmark_group("read");
    group.throughput(Throughput::Bytes(file_bytes.len() as u64));
    group.bench_function("part10", |b| {
        b.iter(|| DicomFile::read(black_box(&file_bytes)).unwrap())
    });
    group.throughput(Throughput::Bytes(set_bytes.len() as u64));
    group.bench_function("data_set", |b| {
        b.iter(|| {
            DataSet::read(
                black_box(&set_bytes),
                TransferSyntax::ExplicitVrLittleEndian,
            )
            .unwrap()
        })
    });
    group.finish();
}

fn write(c: &mut Criterion) {
    let (ds, _) = fixture();
    let file = DicomFile::new(ds, TransferSyntax::ExplicitVrLittleEndian).unwrap();

    let mut group = c.benchmark_group("write");
    group.throughput(Throughput::Bytes(file.write().unwrap().len() as u64));
    group.bench_function("part10", |b| b.iter(|| file.write().unwrap()));
    group.finish();
}

fn frames(c: &mut Criterion) {
    let (_, bytes) = fixture();
    let file = DicomFile::read(black_box(&bytes)).unwrap();
    let deferred = DicomFile::read_with_options(
        black_box(&bytes),
        ReadOptions {
            defer_size: 1 << 20,
            ..ReadOptions::default()
        },
    )
    .unwrap();

    let mut group = c.benchmark_group("frames");
    group.throughput(Throughput::Bytes(frame_size() as u64 * u64::from(FRAMES)));
    group.sample_size(20);
    group.bench_function("decode_all", |b| {
        b.iter(|| file.decode_pixel_data().unwrap())
    });
    group.bench_function("iterate", |b| {
        b.iter(|| {
            for frame in file.iter_frames().unwrap() {
                black_box(frame.unwrap());
            }
        })
    });
    group.bench_function("iterate_deferred", |b| {
        b.iter(|| {
            for frame in deferred.iter_frames().unwrap() {
                black_box(frame.unwrap());
            }
        })
    });
    group.finish();
}

criterion_group!(benches, read, write, frames);
criterion_main!(benches);
