//! DICOMDIR File-set management (PS3.10 Chapter 8, PS3.3 Annex F.5).
//!
//! A File-set is a root directory holding a `DICOMDIR` and the instances it references, each
//! stored under a File ID of at most eight components of at most eight characters. This mirrors
//! pydicom's `pydicom.fileset`: [`generate_filename`] and [`is_conformant_file_id`] are
//! pydicom's functions of the same names, and [`FileSet`] adds instances and writes the whole
//! set out.
//!
//! ```
//! use dcm4rs::dictionary::tags;
//! use dcm4rs::{DataSet, DicomFile, FileSet, TransferSyntax, Vr};
//!
//! let mut ds = DataSet::new();
//! ds.set_string(tags::SOP_CLASS_UID, Vr::Ui, "1.2.840.10008.5.1.4.1.1.2");
//! ds.set_string(tags::SOP_INSTANCE_UID, Vr::Ui, "1.2.3.4.5");
//! ds.set_string(tags::PATIENT_ID, Vr::Lo, "12345");
//! let file = DicomFile::new(ds, TransferSyntax::ExplicitVrLittleEndian).unwrap();
//!
//! let mut set = FileSet::new("MYFILESET");
//! set.add(file).unwrap();
//! assert_eq!(set.len(), 1);
//! ```

use std::path::{Path, PathBuf};

use crate::dataset::DataSet;
use crate::dicomdir::{DicomDir, DirectoryEntry};
use crate::dictionary::tags;
use crate::error::{Error, Result};
use crate::file::DicomFile;
use crate::tag::Tag;
use crate::transfer_syntax::TransferSyntax;
use crate::uid::Uid;
use crate::value::Value;
use crate::vr::Vr;

/// The characters a File ID component may use (PS3.10 8.5), in the order pydicom counts them.
const FILE_ID_CHARS: &str = "0123456789ABCDEFGHIKLMNOPQRSTUVWXYZ";

/// The longest a File ID or one of its components may be (PS3.10 8.5).
const FILE_ID_MAX_COMPONENT: usize = 8;
const FILE_ID_MAX_PARTS: usize = 8;

/// Single-level Directory Record Type of a SOP Class (PS3.3 F.5).
const SINGLE_LEVEL: &[(&str, &str)] = &[
    ("1.2.840.10008.5.1.4.38.1", "HANGING PROTOCOL"),
    ("1.2.840.10008.5.1.4.39.1", "PALETTE"),
    ("1.2.840.10008.5.1.4.43.1", "IMPLANT"),
    ("1.2.840.10008.5.1.4.44.1", "IMPLANT ASSY"),
    ("1.2.840.10008.5.1.4.45.1", "IMPLANT GROUP"),
];

/// Fourth-level Directory Record Type of a SOP Class (PS3.3 F.5).
const FOUR_LEVEL: &[(&str, &str)] = &[
    ("1.2.840.10008.5.1.4.1.1.11.1", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.2", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.3", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.4", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.5", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.6", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.7", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.8", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.9", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.10", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.11", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.12", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.13", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.14", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.15", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.16", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.17", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.18", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.19", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.20", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.21", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.22", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.23", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.24", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.25", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.26", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.27", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.28", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.29", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.11.30", "PRESENTATION"),
    ("1.2.840.10008.5.1.4.1.1.12.1", "RT DOSE"),
    ("1.2.840.10008.5.1.4.1.1.13.1.1", "RT STRUCTURE SET"),
    ("1.2.840.10008.5.1.4.1.1.13.1.2", "RT STRUCTURE SET"),
    ("1.2.840.10008.5.1.4.1.1.13.1.3", "RT PLAN"),
    ("1.2.840.10008.5.1.4.1.1.20", "RT TREAT RECORD"),
    ("1.2.840.10008.5.1.4.1.1.481.1", "IMAGE"),
    ("1.2.840.10008.5.1.4.1.1.481.2", "RT DOSE"),
    ("1.2.840.10008.5.1.4.1.1.481.3", "RT STRUCTURE SET"),
    ("1.2.840.10008.5.1.4.1.1.481.5", "RT PLAN"),
    ("1.2.840.10008.5.1.4.1.1.481.6", "RT TREAT RECORD"),
    ("1.2.840.10008.5.1.4.1.1.481.7", "RT TREAT RECORD"),
    ("1.2.840.10008.5.1.4.1.1.481.8", "RT TREAT RECORD"),
    ("1.2.840.10008.5.1.4.1.1.481.9", "RT TREAT RECORD"),
    ("1.2.840.10008.5.1.4.1.1.88.11", "SR DOCUMENT"),
    ("1.2.840.10008.5.1.4.1.1.88.22", "SR DOCUMENT"),
    ("1.2.840.10008.5.1.4.1.1.88.33", "SR DOCUMENT"),
    ("1.2.840.10008.5.1.4.1.1.88.34", "SR DOCUMENT"),
    ("1.2.840.10008.5.1.4.1.1.88.50", "SR DOCUMENT"),
    ("1.2.840.10008.5.1.4.1.1.88.59", "KEY OBJECT DOC"),
    ("1.2.840.10008.5.1.4.1.1.88.65", "SR DOCUMENT"),
    ("1.2.840.10008.5.1.4.1.1.88.68", "SR DOCUMENT"),
    ("1.2.840.10008.5.1.4.1.1.88.73", "SR DOCUMENT"),
    ("1.2.840.10008.5.1.4.1.1.104.1", "ENCAP DOC"),
    ("1.2.840.10008.5.1.4.1.1.104.2", "ENCAP DOC"),
    ("1.2.840.10008.5.1.4.1.1.104.3", "ENCAP DOC"),
    ("1.2.840.10008.5.1.4.1.1.104.4", "ENCAP DOC"),
    ("1.2.840.10008.5.1.4.1.1.128", "IMAGE"),
    ("1.2.840.10008.5.1.4.1.1.130", "IMAGE"),
    ("1.2.840.10008.5.1.4.1.1.66.4", "RAW DATA"),
    ("1.2.840.10008.5.1.4.1.1.9.1.1", "WAVEFORM"),
    ("1.2.840.10008.5.1.4.1.1.9.1.2", "WAVEFORM"),
    ("1.2.840.10008.5.1.4.1.1.9.1.3", "WAVEFORM"),
    ("1.2.840.10008.5.1.4.1.1.9.1.4", "WAVEFORM"),
];

/// The prefix of each record type's File ID component, as pydicom's `_PREFIXES`.
fn prefix_for(record_type: &str) -> &'static str {
    match record_type {
        "PATIENT" => "PT",
        "STUDY" => "ST",
        "SERIES" => "SE",
        "IMAGE" => "IM",
        "RT DOSE" => "RD",
        "RT STRUCTURE SET" => "RS",
        "RT PLAN" => "RP",
        "RT TREAT RECORD" => "RX",
        "PRESENTATION" => "PR",
        "WAVEFORM" => "WV",
        "SR DOCUMENT" => "SR",
        "KEY OBJECT DOC" => "KY",
        "SPECTROSCOPY" => "SP",
        "RAW DATA" => "RW",
        "REGISTRATION" => "RG",
        "FIDUCIAL" => "FD",
        "HANGING PROTOCOL" => "HG",
        "ENCAP DOC" => "ED",
        "VALUE MAP" => "VM",
        "STEREOMETRIC" => "SX",
        "PALETTE" => "PA",
        "IMPLANT" => "IP",
        "IMPLANT ASSY" => "IA",
        "IMPLANT GROUP" => "IG",
        _ => "IM",
    }
}

/// A generator of conformant File IDs, as pydicom's `generate_filename`.
///
/// Each value is eight characters: `prefix` followed by a suffix counting up from `start` in the
/// character set `0-9` (or `0-9` and `A-Z` when `alphanumeric` is set).
#[derive(Clone, Debug)]
pub struct FileNames<'a> {
    prefix: &'a str,
    chars: &'a str,
    length: usize,
    index: usize,
    base: usize,
}

impl Iterator for FileNames<'_> {
    type Item = String;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.base.pow(u32::try_from(self.length).ok()?) {
            return None;
        }
        let mut n = self.index;
        let mut suffix = String::new();
        while n > 0 {
            suffix.push(self.chars.as_bytes()[n % self.base] as char);
            n /= self.base;
        }
        let mut out = String::with_capacity(8);
        out.push_str(self.prefix);
        for _ in suffix.len()..self.length {
            out.push('0');
        }
        out.extend(suffix.chars().rev());
        self.index += 1;
        Some(out)
    }
}

/// Yield conformant File IDs, as pydicom's `generate_filename`.
///
/// The prefix must be shorter than eight characters, since the suffix needs the rest of the
/// eight. The iterator stops when the suffix runs out of digits.
pub fn generate_filename(prefix: &str, start: usize, alphanumeric: bool) -> Result<FileNames<'_>> {
    if prefix.chars().count() > 7 {
        return Err(Error::InvalidValue(format!(
            "the File ID prefix {prefix:?} must be shorter than 8 characters"
        )));
    }
    if !prefix
        .chars()
        .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase() || c == '_')
    {
        return Err(Error::InvalidValue(format!(
            "the File ID prefix {prefix:?} may only use 0-9, A-Z and _"
        )));
    }
    let chars = if alphanumeric {
        FILE_ID_CHARS
    } else {
        &FILE_ID_CHARS[..10]
    };
    Ok(FileNames {
        prefix,
        chars,
        length: FILE_ID_MAX_COMPONENT - prefix.chars().count(),
        index: start,
        base: chars.len(),
    })
}

/// Whether `path` is a conformant File ID (PS3.10 8.5, PS3.3 F.3.2.2).
///
/// A File ID has at most eight components of at most eight characters each; every character is
/// ASCII `0-9`, `A-Z` or `_`. Either separator of a relative path counts. An empty path is
/// conformant, as it is for pydicom's `is_conformant_file_id`.
pub fn is_conformant_file_id(path: &str) -> bool {
    let parts: Vec<&str> = path
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() > FILE_ID_MAX_PARTS {
        return false;
    }
    if parts
        .iter()
        .any(|part| part.chars().count() > FILE_ID_MAX_COMPONENT)
    {
        return false;
    }
    parts.iter().all(|part| {
        part.chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase() || c == '_')
    })
}

/// What a write would do with an instance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// The instance is part of the File-set and a write keeps it.
    #[default]
    Committed,
    /// The instance was added and a write adds it.
    Addition,
    /// The instance was removed and a write drops it.
    Removal,
}

/// One instance of a [`FileSet`].
#[derive(Debug)]
pub struct FileSetInstance {
    /// The File ID components, e.g. `["PT000001", "ST000001", "SE000001", "IM000001"]`.
    pub file_id: Vec<String>,
    /// The instance itself.
    pub file: DicomFile,
    stage: Stage,
    /// Whether the next write would store this instance under a different File ID.
    moving: bool,
    /// The records supplied to [`FileSet::add_custom`], highest level first.
    custom_records: Option<Vec<DataSet>>,
}

impl FileSetInstance {
    /// The File ID as a path relative to the File-set root.
    pub fn path(&self) -> PathBuf {
        let mut path = PathBuf::new();
        for component in &self.file_id {
            path.push(component);
        }
        path
    }

    /// The File ID as the multi-valued `(0004,1500)` Referenced File ID.
    pub fn referenced_file_id(&self) -> String {
        self.file_id.join("\\")
    }

    /// What a write would do with this instance, as pydicom's `is_staged`.
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Whether the instance was added and a write would add it.
    pub fn for_addition(&self) -> bool {
        self.stage == Stage::Addition
    }

    /// Whether the instance was removed and a write would drop it.
    pub fn for_removal(&self) -> bool {
        self.stage == Stage::Removal
    }

    /// Whether a write would store the instance under a different File ID, as pydicom's
    /// `for_moving`.
    ///
    /// A File-set numbers its instances as it writes them, so adding, removing or reordering one
    /// can move the ones after it. The flag is false for an instance that is only being added:
    /// it has no stored File ID to move from.
    pub fn for_moving(&self) -> bool {
        self.moving && self.stage != Stage::Addition
    }

    /// Whether the instance is staged for a change.
    pub fn is_staged(&self) -> bool {
        self.stage != Stage::Committed || self.for_moving()
    }
}

/// A DICOMDIR File-set: the instances it manages and the DICOMDIR that indexes them.
#[derive(Debug, Default)]
pub struct FileSet {
    file_set_id: String,
    instances: Vec<FileSetInstance>,
}

impl FileSet {
    /// An empty File-set with this File-set ID (`(0004,1130)`).
    pub fn new(file_set_id: impl Into<String>) -> Self {
        Self {
            file_set_id: file_set_id.into(),
            instances: Vec::new(),
        }
    }

    /// The File-set ID.
    pub fn file_set_id(&self) -> &str {
        &self.file_set_id
    }

    /// The number of instances a write would store.
    pub fn len(&self) -> usize {
        self.active().count()
    }

    /// Whether a write would store no instances.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The instances a write would store, in the order they were added.
    pub fn instances(&self) -> Vec<&FileSetInstance> {
        self.active().collect()
    }

    /// The instances a write would store.
    fn active(&self) -> impl Iterator<Item = &FileSetInstance> {
        self.instances
            .iter()
            .filter(|instance| instance.stage != Stage::Removal)
    }

    /// Add an instance, as pydicom's `FileSet.add`.
    ///
    /// The instance is staged for addition: it takes part in the next [`records`](Self::records),
    /// [`directory`](Self::directory) or [`write`](Self::write). Adding an instance that is
    /// already present is an error, except one staged for removal, whose removal is cancelled,
    /// as pydicom does.
    pub fn add(&mut self, file: DicomFile) -> Result<()> {
        let uid = file.dataset.string(tags::SOP_INSTANCE_UID)?.to_string();
        if let Some(existing) = self
            .instances
            .iter_mut()
            .find(|instance| instance_sop_instance_uid(instance).as_deref() == Some(uid.as_str()))
        {
            if existing.stage != Stage::Removal {
                return Err(Error::InvalidValue(format!(
                    "an instance with SOP Instance UID {uid} is already in the File-set"
                )));
            }
            existing.stage = Stage::Committed;
            return Ok(());
        }
        // Assign a provisional File ID; `write` renumbers the whole set in insertion order.
        self.instances.push(FileSetInstance {
            file_id: Vec::new(),
            file,
            stage: Stage::Addition,
            moving: false,
            custom_records: None,
        });
        Ok(())
    }

    /// Add an instance read from a file.
    pub fn add_file(&mut self, path: impl AsRef<Path>) -> Result<()> {
        self.add(DicomFile::read_file(path)?)
    }

    /// Add an instance with the directory records supplied by the caller, as pydicom's
    /// `FileSet.add_custom`.
    ///
    /// `records` runs from the highest level to the leaf. The leaf gets the referenced instance
    /// elements and the File ID of the next write, and every record gets the in-use flag; the
    /// rest of the records are stored as given.
    pub fn add_custom(&mut self, file: DicomFile, records: Vec<DataSet>) -> Result<()> {
        if records.is_empty() {
            return Err(Error::InvalidValue(
                "add_custom needs at least one directory record".to_owned(),
            ));
        }
        let uid = file.dataset.string(tags::SOP_INSTANCE_UID)?.to_string();
        if self
            .instances
            .iter()
            .any(|instance| instance_sop_instance_uid(instance).as_deref() == Some(uid.as_str()))
        {
            return Err(Error::InvalidValue(format!(
                "an instance with SOP Instance UID {uid} is already in the File-set"
            )));
        }
        self.instances.push(FileSetInstance {
            file_id: Vec::new(),
            file,
            stage: Stage::Addition,
            moving: false,
            custom_records: Some(records),
        });
        Ok(())
    }

    /// Remove the instance with this SOP Instance UID, returning whether one was found.
    ///
    /// The removal is staged: the instance leaves the records of the next write, but stays
    /// visible through [`Stage::Removal`] until then. Removing an instance that is staged for
    /// addition cancels the addition instead, as pydicom does.
    pub fn remove(&mut self, sop_instance_uid: &str) -> bool {
        let Some(position) = self.instances.iter().position(|instance| {
            instance_sop_instance_uid(instance).as_deref() == Some(sop_instance_uid)
        }) else {
            return false;
        };
        // Removing an instance that was only staged for addition cancels the addition: it was
        // never part of the File-set, so no removal is left staged for it.
        if self.instances[position].stage == Stage::Addition {
            self.instances.remove(position);
        } else {
            self.instances[position].stage = Stage::Removal;
        }
        true
    }

    /// Remove every instance, staged or not.
    pub fn clear(&mut self) {
        self.instances.clear();
    }

    /// Cancel every staged change: additions leave and removals come back, as if neither had
    /// been asked for.
    pub fn clear_staged(&mut self) {
        self.instances.retain(|instance| !instance.for_addition());
        for instance in &mut self.instances {
            if instance.stage == Stage::Removal {
                instance.stage = Stage::Committed;
            }
        }
    }

    /// Whether a write would change the File-set, as pydicom's `is_staged`.
    pub fn is_staged(&self) -> bool {
        self.instances.iter().any(|instance| instance.is_staged())
    }

    /// Build the DICOMDIR for the current instances, numbering the File IDs.
    ///
    /// The records are a PATIENT, STUDY, SERIES, leaf chain per instance, sharing the records of
    /// the patients, studies and series the instances have in common. Instances whose SOP Class
    /// is a single-level type (a hanging protocol, palette or implant template) get one record.
    pub fn directory(&mut self) -> Result<DicomDir> {
        self.assign_file_ids();
        let records = self.records()?;
        let sop_instance_uid = Uid::generate()?;
        DicomDir::build(&self.file_set_id, sop_instance_uid.as_str(), records)
    }

    /// The directory records of the File-set, without a DICOMDIR around them.
    ///
    /// This numbers the File IDs of every instance a write would store, since the records carry
    /// them. Instances staged for removal take no part.
    pub fn records(&mut self) -> Result<Vec<DirectoryEntry>> {
        self.assign_file_ids();
        let mut patients: Vec<DirectoryEntry> = Vec::new();
        for instance in self.instances.iter().filter(|i| i.stage != Stage::Removal) {
            let chain = match &instance.custom_records {
                Some(records) => {
                    custom_chain(records, &instance.file, &instance.referenced_file_id())?
                }
                None => record_chain(&instance.file, &instance.referenced_file_id())?,
            };
            merge_chain(&mut patients, chain);
        }
        self.commit();
        Ok(patients)
    }

    /// Apply the staged changes: additions become part of the File-set and removals leave it.
    fn commit(&mut self) {
        self.instances
            .retain(|instance| instance.stage != Stage::Removal);
        for instance in &mut self.instances {
            instance.stage = Stage::Committed;
        }
    }

    /// Write the File-set to `root`: the instances under their File IDs and the `DICOMDIR`.
    ///
    /// The directory must exist. Instances staged for removal are not written. Returns the
    /// DICOMDIR that was written.
    pub fn write(&mut self, root: impl AsRef<Path>) -> Result<DicomDir> {
        let root = root.as_ref();
        if !root.is_dir() {
            return Err(Error::Io(format!("{} is not a directory", root.display())));
        }
        let directory = self.directory()?;
        for instance in self.instances.iter().filter(|i| i.stage != Stage::Removal) {
            let path = root.join(instance.path());
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| Error::Io(error.to_string()))?;
            }
            instance.file.write_file(&path)?;
        }
        directory.file().write_file(root.join("DICOMDIR"))?;
        Ok(directory)
    }

    /// Number the File IDs of every instance a write would store, in insertion order.
    fn assign_file_ids(&mut self) {
        let mut patients: Vec<String> = Vec::new();
        let mut studies: Vec<(String, String)> = Vec::new();
        let mut series: Vec<(String, String)> = Vec::new();
        let mut leaves: Vec<(String, String)> = Vec::new();

        for instance in self
            .instances
            .iter_mut()
            .filter(|i| i.stage != Stage::Removal)
        {
            let dataset = &instance.file.dataset;
            let patient = text(dataset, tags::PATIENT_ID).unwrap_or_default();
            let study = text(dataset, tags::STUDY_INSTANCE_UID).unwrap_or_default();
            let series_uid = text(dataset, tags::SERIES_INSTANCE_UID).unwrap_or_default();
            let leaf_record = leaf_record_type(dataset);

            let patient_index = index_of(&mut patients, &patient);
            let study_key = (patient.clone(), study.clone());
            let study_index = index_of(&mut studies, &study_key);
            let series_key = (study.clone(), series_uid.clone());
            let series_index = index_of(&mut series, &series_key);
            let leaf_key = (
                series_uid.clone(),
                instance_sop_instance_uid(instance).unwrap_or_default(),
            );
            let leaf_index = index_of(&mut leaves, &leaf_key);

            let single = single_level_record_type(dataset);
            let file_id = match single {
                Some(record_type) => vec![file_id_component(record_type, leaf_index)],
                None => vec![
                    file_id_component("PATIENT", patient_index),
                    file_id_component("STUDY", study_index),
                    file_id_component("SERIES", series_index),
                    file_id_component(leaf_record, leaf_index),
                ],
            };
            instance.moving = !instance.file_id.is_empty() && instance.file_id != file_id;
            instance.file_id = file_id;
        }
    }

    /// The DICOMDIR data set, without writing it.
    pub fn to_file(&mut self) -> Result<DicomFile> {
        Ok(self.directory()?.file().clone())
    }
}

fn instance_sop_instance_uid(instance: &FileSetInstance) -> Option<String> {
    instance
        .file
        .dataset
        .string(tags::SOP_INSTANCE_UID)
        .ok()
        .map(std::borrow::Cow::into_owned)
}

/// The index of `key` in `keys`, adding it when absent.
fn index_of<K: PartialEq + Clone>(keys: &mut Vec<K>, key: &K) -> usize {
    match keys.iter().position(|existing| existing == key) {
        Some(index) => index,
        None => {
            keys.push(key.clone());
            keys.len() - 1
        }
    }
}

fn file_id_component(record_type: &str, index: usize) -> String {
    let prefix = prefix_for(record_type);
    let length = FILE_ID_MAX_COMPONENT - prefix.len();
    let chars = &FILE_ID_CHARS[..10];
    let mut n = index;
    let mut suffix = String::new();
    while n > 0 {
        suffix.push(chars.as_bytes()[n % chars.len()] as char);
        n /= chars.len();
    }
    let mut out = String::from(prefix);
    for _ in suffix.len()..length {
        out.push('0');
    }
    out.extend(suffix.chars().rev());
    out
}

fn text(dataset: &DataSet, tag: Tag) -> Option<String> {
    dataset.string(tag).ok().map(std::borrow::Cow::into_owned)
}

/// The single-level Directory Record Type of the instance, when it has one.
fn single_level_record_type(dataset: &DataSet) -> Option<&'static str> {
    let sop_class = text(dataset, tags::SOP_CLASS_UID)?;
    SINGLE_LEVEL
        .iter()
        .find(|(uid, _)| *uid == sop_class)
        .map(|(_, record_type)| *record_type)
}

/// The fourth-level Directory Record Type of the instance (PS3.3 F.5).
fn leaf_record_type(dataset: &DataSet) -> &'static str {
    if let Some(modality) = text(dataset, tags::MODALITY) {
        match modality.as_str() {
            "RTINTENT" | "RTSEGANN" | "RTRAD" => return "RADIOTHERAPY",
            "PLAN" => return "PLAN",
            _ => {}
        }
    }
    if dataset.contains(tags::ENCAPSULATED_DOCUMENT) {
        return "ENCAP DOC";
    }
    if dataset.contains(tags::RT_PLAN_LABEL) {
        return "RT PLAN";
    }
    let sop_class = text(dataset, tags::SOP_CLASS_UID).unwrap_or_default();
    FOUR_LEVEL
        .iter()
        .find(|(uid, _)| *uid == sop_class)
        .map_or("IMAGE", |(_, record_type)| *record_type)
}

/// The PATIENT, STUDY, SERIES, leaf records of one instance, highest level first.
fn record_chain(file: &DicomFile, referenced_file_id: &str) -> Result<Vec<DataSet>> {
    let dataset = &file.dataset;
    let mut records = Vec::with_capacity(4);

    if let Some(record_type) = single_level_record_type(dataset) {
        let mut record = DataSet::new();
        record.set_string(tags::DIRECTORY_RECORD_TYPE, Vr::Cs, record_type);
        return Ok(vec![record]);
    }

    // PATIENT
    let mut patient = DataSet::new();
    for (tag, vr) in [
        (tags::PATIENT_ID, Vr::Lo),
        (tags::PATIENT_NAME, Vr::Pn),
        (tags::PATIENT_BIRTH_DATE, Vr::Da),
        (tags::PATIENT_SEX, Vr::Cs),
    ] {
        if let Some(value) = text(dataset, tag) {
            patient.set_string(tag, vr, &value);
        }
    }
    patient.set_string(tags::DIRECTORY_RECORD_TYPE, Vr::Cs, "PATIENT");
    records.push(patient);

    // STUDY
    let mut study = DataSet::new();
    for (tag, vr) in [
        (tags::STUDY_DATE, Vr::Da),
        (tags::STUDY_TIME, Vr::Tm),
        (tags::STUDY_DESCRIPTION, Vr::Lo),
        (tags::STUDY_INSTANCE_UID, Vr::Ui),
        (tags::STUDY_ID, Vr::Sh),
        (tags::ACCESSION_NUMBER, Vr::Sh),
    ] {
        if let Some(value) = text(dataset, tag) {
            study.set_string(tag, vr, &value);
        }
    }
    study.set_string(tags::DIRECTORY_RECORD_TYPE, Vr::Cs, "STUDY");
    records.push(study);

    // SERIES
    let mut series = DataSet::new();
    for (tag, vr) in [
        (tags::MODALITY, Vr::Cs),
        (tags::SERIES_INSTANCE_UID, Vr::Ui),
        (tags::SERIES_NUMBER, Vr::Is),
    ] {
        if let Some(value) = text(dataset, tag) {
            series.set_string(tag, vr, &value);
        }
    }
    series.set_string(tags::DIRECTORY_RECORD_TYPE, Vr::Cs, "SERIES");
    records.push(series);

    // Leaf
    let mut leaf = DataSet::new();
    if let Some(value) = text(dataset, tags::INSTANCE_NUMBER) {
        leaf.set_string(tags::INSTANCE_NUMBER, Vr::Is, &value);
    }
    leaf.set_string(
        tags::DIRECTORY_RECORD_TYPE,
        Vr::Cs,
        leaf_record_type(dataset),
    );
    leaf.set_string(tags::REFERENCED_FILE_ID, Vr::Cs, referenced_file_id);
    if let Some(value) = text(dataset, tags::SOP_CLASS_UID) {
        leaf.set_string(tags::REFERENCED_SOP_CLASS_UID_IN_FILE, Vr::Ui, &value);
    }
    if let Some(value) = text(dataset, tags::SOP_INSTANCE_UID) {
        leaf.set_string(tags::REFERENCED_SOP_INSTANCE_UID_IN_FILE, Vr::Ui, &value);
    }
    let syntax = file
        .transfer_syntax()
        .unwrap_or(TransferSyntax::ExplicitVrLittleEndian);
    leaf.set_string(
        tags::REFERENCED_TRANSFER_SYNTAX_UID_IN_FILE,
        Vr::Ui,
        syntax.uid(),
    );
    if let Some(value) = text(dataset, tags::SPECIFIC_CHARACTER_SET) {
        for record in &mut records {
            record.set_string(tags::SPECIFIC_CHARACTER_SET, Vr::Cs, &value);
        }
        leaf.set_string(tags::SPECIFIC_CHARACTER_SET, Vr::Cs, &value);
    }
    records.push(leaf);

    for record in &mut records {
        record.set(
            tags::RECORD_IN_USE_FLAG,
            Vr::Us,
            Value::from_u16s(&[0xFFFF]),
        );
    }
    Ok(records)
}

/// The records supplied to `add_custom`, with the instance references and flags filled in.
///
/// The caller owns the record types and their attributes; this adds what a DICOMDIR needs to
/// store them: the in-use flag on every record, and the referenced instance elements on the leaf
/// unless the caller set them already.
fn custom_chain(
    records: &[DataSet],
    file: &DicomFile,
    referenced_file_id: &str,
) -> Result<Vec<DataSet>> {
    let mut chain: Vec<DataSet> = records.to_vec();
    let Some(leaf) = chain.last_mut() else {
        return Err(Error::InvalidValue(
            "add_custom needs at least one directory record".to_owned(),
        ));
    };
    leaf.set_string(tags::REFERENCED_FILE_ID, Vr::Cs, referenced_file_id);
    if let Some(value) = text(&file.dataset, tags::SOP_CLASS_UID) {
        leaf.set_string(tags::REFERENCED_SOP_CLASS_UID_IN_FILE, Vr::Ui, &value);
    }
    if let Some(value) = text(&file.dataset, tags::SOP_INSTANCE_UID) {
        leaf.set_string(tags::REFERENCED_SOP_INSTANCE_UID_IN_FILE, Vr::Ui, &value);
    }
    let syntax = file
        .transfer_syntax()
        .unwrap_or(TransferSyntax::ExplicitVrLittleEndian);
    if !leaf.contains(tags::REFERENCED_TRANSFER_SYNTAX_UID_IN_FILE) {
        leaf.set_string(
            tags::REFERENCED_TRANSFER_SYNTAX_UID_IN_FILE,
            Vr::Ui,
            syntax.uid(),
        );
    }
    for record in &mut chain {
        if !record.contains(tags::RECORD_IN_USE_FLAG) {
            record.set(
                tags::RECORD_IN_USE_FLAG,
                Vr::Us,
                Value::from_u16s(&[0xFFFF]),
            );
        }
    }
    Ok(chain)
}

/// Merge a record chain into the tree, sharing the records the chains have in common.
///
/// The chain runs from the highest level (PATIENT) to the leaf, so walking it forward descends
/// the tree, reusing the record of a patient, study or series the chains share and adding a new
/// entry when a level is reached for the first time.
fn merge_chain(roots: &mut Vec<DirectoryEntry>, chain: Vec<DataSet>) {
    let mut level = roots;
    for record in chain {
        let key = merge_key(&record);
        let position = level
            .iter()
            .position(|entry| merge_key(&entry.record) == key);
        let entry_index = match position {
            Some(index) => index,
            None => {
                level.push(DirectoryEntry::new(record));
                level.len() - 1
            }
        };
        level = &mut level[entry_index].children;
    }
}

/// The attributes that decide whether two records describe the same entity.
fn merge_key(record: &DataSet) -> (std::borrow::Cow<'_, str>, std::borrow::Cow<'_, str>) {
    let record_type = record
        .string(tags::DIRECTORY_RECORD_TYPE)
        .unwrap_or_default();
    let identity = match record_type.as_ref() {
        "PATIENT" => record.string(tags::PATIENT_ID),
        "STUDY" => record.string(tags::STUDY_INSTANCE_UID),
        "SERIES" => record.string(tags::SERIES_INSTANCE_UID),
        _ => record.string(tags::REFERENCED_SOP_INSTANCE_UID_IN_FILE),
    }
    .unwrap_or_default();
    (record_type, identity)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance(patient: &str, study: &str, series: &str, sop: &str, modality: &str) -> DicomFile {
        let mut ds = DataSet::new();
        ds.set_string(tags::SOP_CLASS_UID, Vr::Ui, "1.2.840.10008.5.1.4.1.1.2");
        ds.set_string(tags::SOP_INSTANCE_UID, Vr::Ui, sop);
        ds.set_string(tags::PATIENT_ID, Vr::Lo, patient);
        ds.set_string(tags::PATIENT_NAME, Vr::Pn, "Doe^Jane");
        ds.set_string(tags::STUDY_INSTANCE_UID, Vr::Ui, study);
        ds.set_string(tags::SERIES_INSTANCE_UID, Vr::Ui, series);
        ds.set_string(tags::MODALITY, Vr::Cs, modality);
        DicomFile::new(ds, TransferSyntax::ExplicitVrLittleEndian).expect("file")
    }

    #[test]
    fn file_ids_count_up_and_stay_conformant() {
        let ids: Vec<String> = generate_filename("IM", 0, false)
            .expect("prefix")
            .take(3)
            .collect();
        assert_eq!(ids, vec!["IM000000", "IM000001", "IM000002"]);
        assert!(ids.iter().all(|id| is_conformant_file_id(id)));

        let alpha: Vec<String> = generate_filename("", 9, true)
            .expect("prefix")
            .take(3)
            .collect();
        assert_eq!(alpha, vec!["00000009", "0000000A", "0000000B"]);

        assert!(generate_filename("12345678", 0, false).is_err());
        assert!(generate_filename("ab", 0, false).is_err());
    }

    #[test]
    fn file_id_conformance_follows_ps3_10() {
        assert!(is_conformant_file_id("IM000001"));
        assert!(is_conformant_file_id("PT000001/ST000001/SE000001/IM000001"));
        assert!(is_conformant_file_id(""));
        assert!(!is_conformant_file_id("123456789"));
        assert!(!is_conformant_file_id("im000001"));
        assert!(!is_conformant_file_id("a/b/c/d/e/f/g/h/i"));
    }

    #[test]
    fn an_instance_gets_four_level_records() {
        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        let directory = set.directory().expect("directory");
        let tree: Vec<_> = directory.records().expect("records").to_vec();
        assert!(!tree.is_empty());

        let instance = &set.instances()[0];
        assert_eq!(
            instance.file_id,
            vec!["PT000000", "ST000000", "SE000000", "IM000000"]
        );
        assert!(is_conformant_file_id(
            &instance.referenced_file_id().replace('\\', "/")
        ));
    }

    #[test]
    fn instances_sharing_a_patient_share_the_upper_records() {
        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.6", "CT"))
            .expect("add");
        set.add(instance("P1", "1.2.9", "1.2.9.4", "1.2.9.4.5", "MR"))
            .expect("add");

        let records = set.records().expect("records");
        assert_eq!(records.len(), 1, "one patient");
        assert_eq!(records[0].children.len(), 2, "two studies");
        let first_study = &records[0].children[0];
        assert_eq!(first_study.children.len(), 1, "one series");
        assert_eq!(first_study.children[0].children.len(), 2, "two instances");

        assert_eq!(set.instances()[1].file_id[3], "IM000001");
    }

    #[test]
    fn a_single_level_instance_gets_one_record() {
        let mut ds = DataSet::new();
        ds.set_string(tags::SOP_CLASS_UID, Vr::Ui, "1.2.840.10008.5.1.4.39.1");
        ds.set_string(tags::SOP_INSTANCE_UID, Vr::Ui, "1.2.3.4.5");
        let file = DicomFile::new(ds, TransferSyntax::ExplicitVrLittleEndian).expect("file");

        let mut set = FileSet::new("SET");
        set.add(file).expect("add");
        let records = set.records().expect("records");
        assert_eq!(records.len(), 1);
        assert_eq!(
            text(&records[0].record, tags::DIRECTORY_RECORD_TYPE).as_deref(),
            Some("PALETTE")
        );
        assert_eq!(set.instances()[0].file_id, vec!["PA000000"]);
    }

    #[test]
    fn adding_the_same_instance_twice_is_rejected() {
        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        let error = set
            .add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect_err("duplicate");
        assert!(error.to_string().contains("already in the File-set"));
    }

    #[test]
    fn removing_and_clearing_work() {
        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.6", "CT"))
            .expect("add");
        assert_eq!(set.len(), 2);
        assert!(set.remove("1.2.3.4.5"));
        assert!(!set.remove("9.9.9"));
        assert_eq!(set.len(), 1);
        set.clear();
        assert!(set.is_empty());
    }

    #[test]
    fn additions_and_removals_are_staged_until_a_write() {
        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        assert!(set.instances()[0].for_addition());
        assert!(set.instances()[0].is_staged());

        // A write commits the addition; the instance is no longer staged.
        set.records().expect("records");
        assert!(!set.instances()[0].is_staged());
        assert_eq!(set.len(), 1);

        // A removal leaves the instance out of the records at once.
        assert!(set.remove("1.2.3.4.5"));
        assert!(set.instances().is_empty());
        assert!(set.records().expect("records").is_empty());
        assert!(set.is_empty(), "the removal was committed by the write");

        // Adding it again is a new addition, since the removal is already applied.
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("re-add");
        assert_eq!(set.len(), 1);
        assert!(set.instances()[0].for_addition());
    }

    #[test]
    fn re_adding_a_staged_removal_cancels_it() {
        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        set.records().expect("records");
        assert!(set.remove("1.2.3.4.5"));
        // The removal has not been applied yet, so adding the instance back cancels it.
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("re-add");
        assert_eq!(set.len(), 1);
        assert!(!set.instances()[0].is_staged());
        assert_eq!(set.records().expect("records").len(), 1);
    }

    #[test]
    fn clearing_staged_changes_keeps_the_file_set_as_it_was() {
        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        set.records().expect("records");
        assert!(!set.is_staged());

        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.6", "CT"))
            .expect("add");
        assert!(set.remove("1.2.3.4.5"));
        assert!(set.is_staged());

        // Cancelling the staged changes leaves the committed instance and drops the addition.
        set.clear_staged();
        assert!(!set.is_staged());
        assert_eq!(set.len(), 1);
        // The instance is back in the File-set, so removing it again stages a removal afresh.
        assert!(set.remove("1.2.3.4.5"));
        assert!(set.is_staged());
    }

    #[test]
    fn cancelling_an_addition_removes_the_instance() {
        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        assert!(set.remove("1.2.3.4.5"));
        // It was never part of the File-set, so nothing is left staged.
        assert!(set.instances().is_empty());
        assert!(set.records().expect("records").is_empty());
    }

    #[test]
    fn a_custom_record_chain_is_stored_as_given() {
        let mut set = FileSet::new("SET");
        let mut patient = DataSet::new();
        patient.set_string(tags::PATIENT_ID, Vr::Lo, "P1");
        patient.set_string(tags::DIRECTORY_RECORD_TYPE, Vr::Cs, "PATIENT");
        let mut leaf = DataSet::new();
        leaf.set_string(tags::DIRECTORY_RECORD_TYPE, Vr::Cs, "PRIVATE");

        set.add_custom(
            instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"),
            vec![patient, leaf],
        )
        .expect("add_custom");

        let records = set.records().expect("records");
        assert_eq!(records.len(), 1, "the custom PATIENT record is the root");
        assert_eq!(
            text(&records[0].record, tags::DIRECTORY_RECORD_TYPE).as_deref(),
            Some("PATIENT")
        );
        assert_eq!(records[0].children.len(), 1);
        let stored = &records[0].children[0].record;
        assert_eq!(
            text(stored, tags::DIRECTORY_RECORD_TYPE).as_deref(),
            Some("PRIVATE")
        );
        // The leaf gains the referenced instance elements even though the caller left them out.
        assert_eq!(
            text(stored, tags::REFERENCED_SOP_INSTANCE_UID_IN_FILE).as_deref(),
            Some("1.2.3.4.5")
        );
        assert!(stored.contains(tags::REFERENCED_TRANSFER_SYNTAX_UID_IN_FILE));

        let error = set
            .add_custom(
                instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.6", "CT"),
                Vec::new(),
            )
            .expect_err("empty chain");
        assert!(error.to_string().contains("at least one"));
    }

    #[test]
    fn a_file_set_writes_its_files_and_dicomdir() {
        let root = std::env::temp_dir().join(format!("dcm4rs-fileset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("root");

        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        let directory = set.write(&root).expect("write");

        assert!(root.join("DICOMDIR").is_file());
        assert!(root
            .join("PT000000")
            .join("ST000000")
            .join("SE000000")
            .join("IM000000")
            .is_file());

        let read = DicomDir::read_file(root.join("DICOMDIR")).expect("read back");
        assert_eq!(read.file_set_id().expect("id"), Some("SET"));
        assert_eq!(directory.file_set_id().expect("id"), Some("SET"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn writing_needs_an_existing_directory() {
        let mut set = FileSet::new("SET");
        set.add(instance("P1", "1.2.3", "1.2.3.4", "1.2.3.4.5", "CT"))
            .expect("add");
        let error = set
            .write(std::env::temp_dir().join("dcm4rs-does-not-exist-xyz"))
            .expect_err("missing directory");
        assert!(matches!(error, Error::Io(_)));
    }
}
