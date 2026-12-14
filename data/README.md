# Data source

`part06.xml` is the DocBook source of DICOM PS3.6 (currently 2026d), used to generate
`crates/dcm4rs/src/dictionary/generated.rs`. The file is about 9.6 MB and is not committed.

To fetch and regenerate:

```bash
curl -L -o data/part06.xml https://dicom.nema.org/medical/dicom/current/source/docbook/part06/part06.xml
cargo run -p dcm4rs-cli --bin dictgen -- data/part06.xml crates/dcm4rs/src/dictionary/generated.rs
```

The generator locates its columns by the five headers `Tag` / `Name` / `Keyword` / `VR` / `VM`
only, so layout changes in PS3.6 (new tables, added or removed description columns) do not break
parsing. It also:

- strips the zero-width spaces DocBook inserts into keywords (`U+200B` and the like);
- detects retired elements from the sixth column (`RET`);
- turns patterns such as `60xx,0010` into repeating-group entries with mask and value;
- turns `PatientName` into the `PATIENT_NAME` constant name.

To check: after generating, confirm the entry counts match the official registry (currently 5212
entries and 88 repeating groups), and spot-check common attributes with
`cargo test -p dcm4rs`.

# SR concept dictionaries

`crates/dcm4rs/src/sr/generated.rs` holds the coding concepts of PS3.16: the FHIR value sets, the
DICOM code definitions of Table D-1 and the SNOMED mapping of Table O-1. The three sources are
not committed. To fetch them:

```bash
mkdir -p data/cid
curl -L -o data/cid/valuesets.zip \
  https://dicom.nema.org/medical/dicom/resources/valuesets/DICOM_ValueSets2026e_release_fhir_json_20261121084655.zip
unzip -q -d data/cid data/cid/valuesets.zip
curl -L -o data/part16_O.html https://dicom.nema.org/medical/dicom/current/output/chtml/part16/chapter_O.html
curl -L -o data/part16_D.html https://dicom.nema.org/medical/dicom/current/output/chtml/part16/chapter_D.html
```

The value sets land in `data/cid/valuesets/fhir/json`; check the linked release in
`https://dicom.nema.org/medical/dicom/resources/valuesets/` before upgrading the version in the
URL. Then regenerate:

```bash
cargo run -p dcm4rs-cli --bin cidgen -- \
  data/cid/valuesets/fhir/json data/part16_O.html data/part16_D.html \
  crates/dcm4rs/src/sr/generated.rs
```

The generator follows pydicom's `util/generate_cids/generate_concept_dicts.py`: it derives each
keyword from the code meaning with the same rules and applies the same manual `KEYWORD_FIXES`
overrides (`cidgen/keyword_fixes.rs`) and code corrections. One deliberate difference: SNOMED RT
(`http://snomed.info/srt`) is kept as its own `SRT` scheme, because the current value sets use it,
where the pydicom release predates it. A keyword may therefore name several codes; the `sr`
module reports that rather than picking one, as pydicom's `Collection` does.

To check: `cargo test -p dcm4rs-cli --bin cidgen` covers the keyword derivation against pydicom
reference values, and `cargo test -p dcm4rs sr::` exercises the generated dictionaries.
