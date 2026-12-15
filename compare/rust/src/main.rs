//! Generate the comparison inputs and benchmark dcm4rs on them.
//!
//! ```text
//! compare-dcm4rs generate <dir>
//! compare-dcm4rs run <file> <iterations>
//! ```
//!
//! `run` prints one JSON object for the file: the parse, element-access and write timings in
//! milliseconds. It warms up once and then reports the median and the 95th percentile of the
//! measured runs. `compare/run.py` turns the per-runner objects into one table.

use std::path::Path;
use std::time::Instant;

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, DicomFile, TransferSyntax, Value, Vr};

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("generate") => {
            let dir = args.next().expect("a directory");
            generate(Path::new(&dir)).expect("generate");
        }
        Some("run") => {
            let path = args.next().expect("a file");
            let iterations: usize = args.next().unwrap_or_else(|| "10".to_owned()).parse().expect("iterations");
            run(Path::new(&path), iterations);
        }
        _ => {
            eprintln!("usage: compare-dcm4rs generate <dir> | run <file> <iterations>");
            std::process::exit(2);
        }
    }
}

/// The three inputs: a small image, a standard one, and one with deep sequences.
fn generate(dir: &Path) -> dcm4rs::Result<()> {
    std::fs::create_dir_all(dir).map_err(|error| dcm4rs::Error::Io(error.to_string()))?;
    for (name, columns, rows, items) in [
        ("small.dcm", 64u16, 64u16, 0usize),
        ("std.dcm", 512, 512, 0),
        ("deep.dcm", 512, 512, 200),
    ] {
        let file = image(columns, rows, items).expect("build dataset");
        file.write_file(dir.join(name))?;
    }
    Ok(())
}

fn image(columns: u16, rows: u16, items: usize) -> dcm4rs::Result<DicomFile> {
    let mut ds = DataSet::new();
    ds.set_string(tags::SOP_CLASS_UID, Vr::Ui, "1.2.840.10008.5.1.4.1.1.2");
    ds.set_string(tags::SOP_INSTANCE_UID, Vr::Ui, "1.2.3.4.5");
    ds.set_string(tags::PATIENT_NAME, Vr::Pn, "Doe^Jane");
    ds.set_string(tags::PATIENT_ID, Vr::Lo, "12345");
    ds.set_string(tags::STUDY_INSTANCE_UID, Vr::Ui, "1.2.3.4");
    ds.set_string(tags::STUDY_DATE, Vr::Da, "20260101");
    ds.set_string(tags::STUDY_TIME, Vr::Tm, "120000");
    ds.set_string(tags::SERIES_INSTANCE_UID, Vr::Ui, "1.2.3.4.1");
    ds.set_string(tags::MODALITY, Vr::Cs, "CT");
    ds.set_u16(tags::SERIES_NUMBER, 1);
    ds.set_string(tags::STUDY_DESCRIPTION, Vr::Lo, "Comparison");
    ds.set_u16(tags::ROWS, rows);
    ds.set_u16(tags::COLUMNS, columns);
    ds.set_u16(tags::BITS_ALLOCATED, 16);
    ds.set_u16(tags::BITS_STORED, 16);
    ds.set_u16(tags::PIXEL_REPRESENTATION, 0);

    let samples = vec![0u16; usize::from(columns) * usize::from(rows)];
    ds.set(tags::PIXEL_DATA, Vr::Ow, Value::from_u16s(&samples));

    if items > 0 {
        ds.set_sequence(tags::REFERENCED_SERIES_SEQUENCE, (0..items).map(item).collect());
    }
    DicomFile::new(ds, TransferSyntax::ExplicitVrLittleEndian)
}

/// A nested item, three levels deep, so parsing has real sequences to walk.
fn item(index: usize) -> DataSet {
    let mut leaf = DataSet::new();
    leaf.set_u16(tags::SERIES_NUMBER, index as u16);
    leaf.set_string(tags::SERIES_INSTANCE_UID, Vr::Ui, "1.2.3.4.1.1");
    let mut middle = DataSet::new();
    middle.set_sequence(tags::REFERENCED_IMAGE_SEQUENCE, vec![leaf]);
    let mut outer = DataSet::new();
    outer.set_sequence(tags::REFERENCED_IMAGE_SEQUENCE, vec![middle]);
    outer.set_string(tags::STUDY_DATE, Vr::Da, "20260101");
    outer
}

fn run(path: &Path, iterations: usize) {
    let parse = measure(iterations, || {
        let file = DicomFile::read_file(path).expect("read");
        std::hint::black_box(&file);
    });

    // Element access needs a parsed file, measured separately from the parse.
    let file = DicomFile::read_file(path).expect("read");
    let access = measure(iterations, || {
        let ds = &file.dataset;
        std::hint::black_box(ds.string(tags::PATIENT_NAME).expect("name"));
        std::hint::black_box(ds.string(tags::STUDY_DATE).expect("date"));
        std::hint::black_box(ds.u16(tags::ROWS).expect("rows"));
        std::hint::black_box(ds.u16(tags::COLUMNS).expect("columns"));
        std::hint::black_box(ds.string(tags::SERIES_INSTANCE_UID).expect("series"));
    });

    // Every implementation saves to a file, so the comparison includes the same I/O.
    let output = path.with_extension("out");
    let write = measure(iterations, || {
        file.write_file(&output).expect("write");
    });

    // Walk every nested sequence item, so a lazy parser (pydicom reads SQ elements on first
    // access) is timed for the work an eager one did during parse.
    let walk = measure(iterations, || {
        std::hint::black_box(walk_items(&file.dataset));
    });

    let case = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("?");
    println!(
        r#"{{"runner":"dcm4rs","version":"{}","case":{},"operations":{{{}}}}}"#,
        env!("CARGO_PKG_VERSION"),
        json_string(case),
        [("parse", &parse), ("access", &access), ("walk", &walk), ("write", &write)]
            .iter()
            .map(|(name, runs)| format!("{}:{}", json_string(name), operation(runs)))
            .collect::<Vec<_>>()
            .join(",")
    );
}

/// Count every item in every sequence, nested ones included.
fn walk_items(set: &DataSet) -> usize {
    let mut total = 0;
    for element in set.iter() {
        if let Value::Sequence(items) = &element.value {
            for item in items {
                total += 1 + walk_items(item);
            }
        }
    }
    total
}

fn measure(iterations: usize, mut body: impl FnMut()) -> Vec<f64> {
    body();
    let mut runs = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        body();
        runs.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    runs
}

fn operation(runs: &[f64]) -> String {
    let mut sorted = runs.to_vec();
    sorted.sort_by(|left, right| left.partial_cmp(right).expect("finite"));
    let median = sorted[sorted.len() / 2];
    let p95 = sorted[(sorted.len() * 95 / 100).min(sorted.len() - 1)];
    format!(
        r#"{{"median_ms":{median:.4},"p95_ms":{p95:.4},"runs":[{}]}}"#,
        runs.iter().map(|value| format!("{value:.4}")).collect::<Vec<_>>().join(",")
    )
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
