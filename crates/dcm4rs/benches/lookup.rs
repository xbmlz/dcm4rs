//! Benchmarks for the concept dictionaries and the File-set records.
//!
//! The dictionaries are generated data, so these measure the lookup paths over them rather than
//! the data itself; the File-set benchmark builds and numbers records in memory. Run them with
//! `cargo bench -p dcm4rs --bench lookup`.

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, Criterion};

use dcm4rs::dictionary::tags;
use dcm4rs::sr;
use dcm4rs::{DataSet, DicomFile, FileSet, TransferSyntax, Vr};

/// A tiny instance for the File-set benchmark.
fn instance(patient: &str, study: &str, series: &str, sop: &str) -> DicomFile {
    let mut ds = DataSet::new();
    ds.set_string(tags::SOP_CLASS_UID, Vr::Ui, "1.2.840.10008.5.1.4.1.1.2");
    ds.set_string(tags::SOP_INSTANCE_UID, Vr::Ui, sop);
    ds.set_string(tags::PATIENT_ID, Vr::Lo, patient);
    ds.set_string(tags::PATIENT_NAME, Vr::Pn, "Doe^Jane");
    ds.set_string(tags::STUDY_INSTANCE_UID, Vr::Ui, study);
    ds.set_string(tags::SERIES_INSTANCE_UID, Vr::Ui, series);
    ds.set_string(tags::MODALITY, Vr::Cs, "CT");
    DicomFile::new(ds, TransferSyntax::ExplicitVrLittleEndian).expect("file")
}

fn sr_lookups(c: &mut Criterion) {
    let mut group = c.benchmark_group("sr");
    // A keyword near the end of the SCT scheme, so the binary search has to work.
    group.bench_function("code", |b| {
        b.iter(|| black_box(sr::code("SCT", "Chest").unwrap()));
    });
    group.bench_function("code_unknown", |b| {
        b.iter(|| black_box(sr::code("SCT", "NotAKeyword").is_err()));
    });
    group.bench_function("context_group", |b| {
        b.iter(|| black_box(sr::context_group(10).unwrap()));
    });
    group.bench_function("context_group_code", |b| {
        b.iter(|| black_box(sr::context_group_code(10, "Median").ok()));
    });
    group.bench_function("schemes", |b| {
        b.iter(|| black_box(sr::schemes()));
    });
    group.bench_function("keywords", |b| {
        b.iter(|| black_box(sr::keywords("SCT")));
    });
    group.bench_function("snomed_rt_to_ct", |b| {
        b.iter(|| black_box(sr::snomed_srt_to_sct("T-B7000")));
    });
    group.finish();
}

fn file_set(c: &mut Criterion) {
    let mut group = c.benchmark_group("fileset");
    for count in [10usize, 100] {
        group.bench_function(format!("records_{count}"), |b| {
            b.iter_batched(
                || {
                    let mut set = FileSet::new("BENCH");
                    for index in 0..count {
                        set.add(instance(
                            "P1",
                            "1.2.3",
                            "1.2.3.4",
                            &format!("1.2.3.4.{index}"),
                        ))
                        .expect("add");
                    }
                    set
                },
                |mut set| black_box(set.records().expect("records")),
                criterion::BatchSize::SmallInput,
            );
        });
    }
    group.finish();
}

criterion_group!(benches, sr_lookups, file_set);
criterion_main!(benches);
