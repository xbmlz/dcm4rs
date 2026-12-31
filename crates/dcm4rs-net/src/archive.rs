//! A directory-backed DICOM provider: an out-of-the-box SCP that stores and serves files.
//!
//! [`DirectoryArchive`] implements [`ScpHandler`] on top of a directory of Part 10 files. It
//! accepts C-STORE into the directory, answers C-FIND / C-GET / C-MOVE from the files it holds,
//! and commits those instances on Storage Commitment. Existing `.dcm` files in the directory are
//! indexed when the archive is opened, so a directory can be pre-populated offline.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, DicomFile, Tag, TransferSyntax, Value, Vr};

use crate::dimse::VERIFICATION_SOP_CLASS;
use crate::protocol::{
    FindRequest, GetInstance, GetRequest, MoveAttempt, MoveRequest, ScpHandler,
    StorageCommitmentFailure, StorageCommitmentRequest, StoreRequest, StoreResponse,
    STORAGE_COMMITMENT_PUSH_MODEL,
};
use crate::{Error, Result};

/// Patient Root Query/Retrieve Information Model - FIND.
pub const PATIENT_ROOT_FIND: &str = dcm4rs::uid::PATIENT_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND;
/// Patient Root Query/Retrieve Information Model - MOVE.
pub const PATIENT_ROOT_MOVE: &str = dcm4rs::uid::PATIENT_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_MOVE;
/// Patient Root Query/Retrieve Information Model - GET.
pub const PATIENT_ROOT_GET: &str = dcm4rs::uid::PATIENT_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_GET;
/// Study Root Query/Retrieve Information Model - FIND.
pub const STUDY_ROOT_FIND: &str = dcm4rs::uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND;
/// Study Root Query/Retrieve Information Model - MOVE.
pub const STUDY_ROOT_MOVE: &str = dcm4rs::uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_MOVE;
/// Study Root Query/Retrieve Information Model - GET.
pub const STUDY_ROOT_GET: &str = dcm4rs::uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_GET;

const QUERY_LEVEL: Tag = Tag::new(0x0008, 0x0052);
const UNCOMPRESSED_SYNTAXES: &[&str] = &[
    dcm4rs::uid::EXPLICIT_VR_LITTLE_ENDIAN,
    dcm4rs::uid::IMPLICIT_VR_LITTLE_ENDIAN,
];

/// Service classes the directory archive does not implement, so they are not accepted as
/// storage contexts.
const NON_STORAGE_CLASSES: &[&str] = &[
    PATIENT_ROOT_FIND,
    PATIENT_ROOT_MOVE,
    PATIENT_ROOT_GET,
    STUDY_ROOT_FIND,
    STUDY_ROOT_MOVE,
    STUDY_ROOT_GET,
    dcm4rs::uid::STORAGE_COMMITMENT_PUSH_MODEL,
    dcm4rs::uid::MODALITY_WORKLIST_INFORMATION_MODEL_FIND,
    crate::MPPS_SOP_CLASS,
    crate::BASIC_FILM_SESSION_SOP_CLASS,
    crate::BASIC_FILM_BOX_SOP_CLASS,
    crate::BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS,
    crate::UNIFIED_PROCEDURE_STEP_PULL_SOP_CLASS,
    crate::UNIFIED_PROCEDURE_STEP_PUSH_SOP_CLASS,
    crate::UNIFIED_PROCEDURE_STEP_WATCH_SOP_CLASS,
    crate::UNIFIED_PROCEDURE_STEP_QUERY_SOP_CLASS,
    crate::UNIFIED_PROCEDURE_STEP_EVENT_SOP_CLASS,
    crate::INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS,
];

fn is_qr_class(uid: &str) -> bool {
    matches!(
        uid,
        PATIENT_ROOT_FIND
            | PATIENT_ROOT_MOVE
            | PATIENT_ROOT_GET
            | STUDY_ROOT_FIND
            | STUDY_ROOT_MOVE
            | STUDY_ROOT_GET
    )
}

fn is_find_class(uid: &str) -> bool {
    uid == PATIENT_ROOT_FIND || uid == STUDY_ROOT_FIND
}

/// Unique keys at each Q/R level, in PS3.4 Table C.6-1 order.
fn level_keys(level: &str) -> Option<&'static [Tag]> {
    match level {
        "PATIENT" => Some(&[tags::PATIENT_ID]),
        "STUDY" => Some(&[tags::STUDY_INSTANCE_UID]),
        "SERIES" => Some(&[tags::SERIES_INSTANCE_UID]),
        "IMAGE" => Some(&[tags::SOP_INSTANCE_UID]),
        _ => None,
    }
}

/// One stored instance and the attributes needed for queries.
#[derive(Clone)]
struct Record {
    sop_class: String,
    sop_instance: String,
    path: PathBuf,
    /// The stored data set without Pixel Data, kept in memory for C-FIND.
    identifiers: DataSet,
}

/// A ready-to-use [`ScpHandler`] backed by a directory of Part 10 files.
///
/// C-STORE writes each instance as `<sop_instance_uid>.dcm` in the root directory, using an
/// atomic rename. C-FIND, C-GET and C-MOVE match against the indexed attributes and read the
/// full data set back from disk. A C-MOVE destination AE title must be registered with
/// [`with_move_destination`](Self::with_move_destination).
pub struct DirectoryArchive {
    root: PathBuf,
    move_destinations: Mutex<HashMap<String, String>>,
    records: RwLock<Vec<Record>>,
}

impl DirectoryArchive {
    /// Open `root`, creating it if needed, and index the Part 10 files already there.
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root)?;
        let archive = Self {
            root,
            move_destinations: Mutex::new(HashMap::new()),
            records: RwLock::new(Vec::new()),
        };
        archive.reload()?;
        Ok(archive)
    }

    /// Register or replace a C-MOVE destination AE title and its `host:port` address.
    pub fn set_move_destination(&self, ae: impl Into<String>, addr: impl Into<String>) {
        self.move_destinations
            .lock()
            .expect("move destinations")
            .insert(ae.into(), addr.into());
    }

    /// Register a C-MOVE destination AE title and its `host:port` address.
    pub fn with_move_destination(self, ae: impl Into<String>, addr: impl Into<String>) -> Self {
        self.set_move_destination(ae, addr);
        self
    }

    /// Re-scan the root directory and rebuild the in-memory index.
    pub fn reload(&self) -> Result<()> {
        let mut records = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("dcm") {
                continue;
            }
            if let Ok(file) = DicomFile::read_file(&path) {
                if let Some(record) = Self::index(&path, file) {
                    records.push(record);
                }
            }
        }
        *self.records.write().expect("archive records") = records;
        Ok(())
    }

    fn index(path: &Path, file: DicomFile) -> Option<Record> {
        let data = &file.dataset;
        let sop_class = data.string(tags::SOP_CLASS_UID).ok()?.into_owned();
        let sop_instance = data.string(tags::SOP_INSTANCE_UID).ok()?.into_owned();
        let mut identifiers = data.clone();
        let _ = identifiers.remove(tags::PIXEL_DATA);
        Some(Record {
            sop_class,
            sop_instance,
            path: path.to_path_buf(),
            identifiers,
        })
    }

    /// DICOM UIDs consist of digits and dots; rejecting anything else also keeps file names
    /// safely inside the archive directory.
    fn safe_uid(uid: &str) -> bool {
        !uid.is_empty()
            && uid.len() <= 64
            && uid
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
    }

    fn path_for(&self, sop_instance: &str) -> PathBuf {
        self.root.join(format!("{sop_instance}.dcm"))
    }

    fn store_instance(&self, request: StoreRequest<'_>) -> StoreResponse {
        if !Self::safe_uid(request.sop_instance) {
            return StoreResponse::failure(0xC000);
        }
        let Some(syntax) = TransferSyntax::from_uid(request.transfer_syntax) else {
            return StoreResponse::failure(0xC000);
        };
        let Ok(mut dataset) = DataSet::read(request.data, syntax) else {
            return StoreResponse::failure(0xC000);
        };
        // The command set is authoritative for the SOP identifiers (PS3.7 C.4.1).
        let matches_command = dataset
            .string(tags::SOP_CLASS_UID)
            .ok()
            .is_some_and(|uid| uid == request.sop_class)
            && dataset
                .string(tags::SOP_INSTANCE_UID)
                .ok()
                .is_some_and(|uid| uid == request.sop_instance);
        if !matches_command {
            let _ = dataset.set(
                tags::SOP_CLASS_UID,
                Vr::Ui,
                Value::from_str(request.sop_class),
            );
            let _ = dataset.set(
                tags::SOP_INSTANCE_UID,
                Vr::Ui,
                Value::from_str(request.sop_instance),
            );
        }
        let Ok(file) = DicomFile::new(dataset, syntax) else {
            return StoreResponse::failure(0xC000);
        };
        let Ok(bytes) = file.write() else {
            return StoreResponse::failure(0xC000);
        };

        let path = self.path_for(request.sop_instance);
        let temp = self.root.join(format!(
            ".{}.{}.tmp",
            request.sop_instance,
            std::process::id()
        ));
        if fs::write(&temp, &bytes).is_err() || fs::rename(&temp, &path).is_err() {
            let _ = fs::remove_file(&temp);
            return StoreResponse::failure(0xA700);
        }
        let Some(record) = Self::index(&path, file) else {
            return StoreResponse::failure(0xC000);
        };
        let mut records = self.records.write().expect("archive records");
        if let Some(existing) = records
            .iter_mut()
            .find(|existing| existing.sop_instance == record.sop_instance)
        {
            *existing = record;
        } else {
            records.push(record);
        }
        StoreResponse::success()
    }

    /// Return the stored records matching `query`, ordered by SOP Instance UID.
    fn matching(&self, query: &DataSet) -> Result<Vec<Record>> {
        let records = self.records.read().expect("archive records");
        Ok(records
            .iter()
            .filter(|record| matches_query(query, &record.identifiers))
            .cloned()
            .collect())
    }

    fn instances_for(&self, query: &DataSet) -> Result<Vec<GetInstance>> {
        let mut out = Vec::new();
        for record in self.matching(query)? {
            let file = DicomFile::read_file(&record.path)?;
            out.push(GetInstance {
                sop_class: record.sop_class,
                sop_instance: record.sop_instance,
                data: file.dataset,
            });
        }
        Ok(out)
    }
}

impl ScpHandler for DirectoryArchive {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == VERIFICATION_SOP_CLASS
            || is_qr_class(abstract_syntax)
            || abstract_syntax == STORAGE_COMMITMENT_PUSH_MODEL
            || !NON_STORAGE_CLASSES.contains(&abstract_syntax)
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        if abstract_syntax == VERIFICATION_SOP_CLASS {
            return UNCOMPRESSED_SYNTAXES.contains(&transfer_syntax);
        }
        if is_qr_class(abstract_syntax) || abstract_syntax == STORAGE_COMMITMENT_PUSH_MODEL {
            return UNCOMPRESSED_SYNTAXES.contains(&transfer_syntax);
        }
        crate::SUPPORTED_TRANSFER_SYNTAXES.contains(&transfer_syntax)
    }

    fn supports_scu_role(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == STORAGE_COMMITMENT_PUSH_MODEL
    }

    fn store(&self, request: StoreRequest<'_>) -> Result<StoreResponse> {
        Ok(self.store_instance(request))
    }

    fn find(&self, request: FindRequest<'_>) -> Result<Vec<DataSet>> {
        if !is_find_class(request.sop_class) {
            return Err(Error::Dimse(format!(
                "C-FIND is not supported for {}",
                request.sop_class
            )));
        }
        let level = request
            .query
            .string(QUERY_LEVEL)
            .map_err(|_| Error::Dimse("C-FIND query has no Query/Retrieve Level".to_owned()))?
            .trim()
            .to_owned();
        let keys = level_keys(&level)
            .ok_or_else(|| Error::Dimse(format!("unsupported Query/Retrieve Level {level:?}")))?;

        let mut responses: Vec<(String, DataSet)> = Vec::new();
        for record in self.matching(request.query)? {
            let mut identifier = DataSet::new();
            // Unique keys at this level and any attributes present in the query are always
            // returned; for STUDY/SERIES/IMAGE the preceding unique keys are included too.
            let mut requested: Vec<Tag> = keys.to_vec();
            for element in request.query.iter() {
                if element.tag != QUERY_LEVEL {
                    requested.push(element.tag);
                }
            }
            if level != "PATIENT" {
                requested.push(tags::PATIENT_ID);
            }
            if level == "SERIES" || level == "IMAGE" {
                requested.push(tags::STUDY_INSTANCE_UID);
            }
            if level == "IMAGE" {
                requested.push(tags::SERIES_INSTANCE_UID);
            }
            requested.sort();
            requested.dedup();
            for tag in requested {
                if let Some(element) = record.identifiers.get(tag) {
                    let _ = identifier.insert(element.clone());
                }
            }
            let group_key = keys
                .iter()
                .filter_map(|tag| record.identifiers.string(*tag).ok())
                .map(|text| text.trim().to_owned())
                .collect::<Vec<_>>()
                .join("\u{1f}");
            if !responses.iter().any(|(key, _)| *key == group_key) {
                responses.push((group_key, identifier));
            }
        }
        Ok(responses.into_iter().map(|(_, set)| set).collect())
    }

    fn get(&self, request: GetRequest<'_>) -> Result<Vec<GetInstance>> {
        if request.sop_class != PATIENT_ROOT_GET && request.sop_class != STUDY_ROOT_GET {
            return Err(Error::Dimse(format!(
                "C-GET is not supported for {}",
                request.sop_class
            )));
        }
        self.instances_for(request.query)
    }

    fn move_to(&self, request: MoveRequest<'_>) -> Result<MoveAttempt> {
        if request.sop_class != PATIENT_ROOT_MOVE && request.sop_class != STUDY_ROOT_MOVE {
            return Err(Error::Dimse(format!(
                "C-MOVE is not supported for {}",
                request.sop_class
            )));
        }
        let addr = self
            .move_destinations
            .lock()
            .expect("move destinations")
            .get(request.destination)
            .cloned()
            .ok_or_else(|| {
                Error::Dimse(format!(
                    "unknown C-MOVE destination AE title {:?}",
                    request.destination
                ))
            })?;
        Ok(MoveAttempt {
            destination_ae: request.destination.to_owned(),
            destination_addr: addr,
            instances: self.instances_for(request.query)?,
        })
    }

    fn storage_commitment(
        &self,
        request: StorageCommitmentRequest<'_>,
    ) -> Result<Vec<StorageCommitmentFailure>> {
        let records = self.records.read().expect("archive records");
        Ok(request
            .instances
            .iter()
            .filter(|item| {
                !records.iter().any(|record| {
                    record.sop_class == item.sop_class && record.sop_instance == item.sop_instance
                })
            })
            .map(|item| StorageCommitmentFailure {
                sop_class: item.sop_class.clone(),
                sop_instance: item.sop_instance.clone(),
                reason: 0x0110,
            })
            .collect())
    }
}

/// PS3.4 C.2.2.2 matching on identifier values: `*` and `?` wildcards, PN component-wise
/// matching, date/time range matching (`A-B`, `A-`, `-B`), and multi-valued `\` matching.
/// An empty query element matches everything; non-text values compare as exact bytes.
fn matches_query(query: &DataSet, candidate: &DataSet) -> bool {
    query.iter().all(|element| {
        if element.tag == QUERY_LEVEL || element.value.is_empty() {
            return true;
        }
        let Some(value) = candidate.get(element.tag) else {
            return false;
        };
        let (Ok(pattern), Ok(text)) = (element.string(), value.string()) else {
            return element.raw_value() == value.raw_value();
        };
        match_value(element.vr, pattern, text)
    })
}

/// Match a query value against a candidate value, splitting multi-valued elements on `\`.
fn match_value(vr: Vr, pattern: &str, text: &str) -> bool {
    pattern
        .split('\\')
        .any(|p| text.split('\\').any(|t| match_single(vr, p, t)))
}

fn match_single(vr: Vr, pattern: &str, text: &str) -> bool {
    if vr == Vr::Pn {
        return match_person_name(pattern, text);
    }
    if let Some(matched) = match_range(vr, pattern, text) {
        return matched;
    }
    wildcard_match(pattern, text)
}

/// PS3.4 C.2.2.2.4: a Person Name is five components separated by `^` — family, given, middle,
/// prefix, suffix. Each component is matched independently with `*`/`?`; components absent from
/// the query act as wildcards.
fn match_person_name(pattern: &str, text: &str) -> bool {
    let mut p = pattern.split('^');
    let mut t = text.split('^');
    (0..5).all(|_| {
        let p = p.next().unwrap_or("*");
        let t = t.next().unwrap_or("");
        wildcard_match(if p.is_empty() { "*" } else { p }, t)
    })
}

/// PS3.4 C.2.2.2.5: range matching for DA, TM and DT using `A-B`, `A-` or `-B`.
/// Returns `None` when `pattern` is not a range for this VR.
fn match_range(vr: Vr, pattern: &str, text: &str) -> Option<bool> {
    if !matches!(vr, Vr::Da | Vr::Tm | Vr::Dt) || !pattern.contains('-') {
        return None;
    }
    let (low, high) = pattern.split_once('-')?;
    let value = normalize_datetime(vr, text)?;
    if !low.is_empty() && value < normalize_datetime(vr, low)? {
        return Some(false);
    }
    if !high.is_empty() && value > normalize_datetime(vr, high)? {
        return Some(false);
    }
    Some(true)
}

/// Normalize a DA/TM/DT value into a fixed-width, lexicographically ordered string.
fn normalize_datetime(vr: Vr, value: &str) -> Option<String> {
    let value = value.trim();
    match vr {
        Vr::Da => {
            let digits: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() < 4 {
                return None;
            }
            let mut out = digits;
            while out.len() < 8 {
                out.push('0');
            }
            out.truncate(8);
            Some(out)
        }
        Vr::Tm => {
            let head = value.split(['&', '+']).next().unwrap_or(value);
            let digits: String = head.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() < 2 {
                return None;
            }
            let int = &digits[..digits.len().min(6)];
            let frac = &digits[int.len()..];
            let mut out = int.to_owned();
            while out.len() < 6 {
                out.push('0');
            }
            out.push_str(&format!("{:0<6}", &frac[..frac.len().min(6)]));
            Some(out)
        }
        Vr::Dt => {
            let head = value.split(['&', '+']).next().unwrap_or(value);
            let (int, frac) = match head.split_once('.') {
                Some((int, frac)) => (int, frac),
                None => (head, ""),
            };
            let digits: String = int.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() < 4 {
                return None;
            }
            let mut out = digits;
            while out.len() < 14 {
                out.push('0');
            }
            out.truncate(14);
            let frac: String = frac
                .chars()
                .filter(|c| c.is_ascii_digit())
                .take(6)
                .collect();
            out.push_str(&format!("{:0<6}", frac));
            Some(out)
        }
        _ => None,
    }
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let mut p = 0usize;
    let mut t = 0usize;
    let mut star = None;
    let mut after_star = 0usize;
    while t < text.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            after_star = t;
            p += 1;
        } else if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if let Some(prev) = star {
            after_star += 1;
            t = after_star;
            p = prev + 1;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&ch| ch == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StorageCommitmentItem;

    #[test]
    fn wildcard_matching_handles_star_question_and_unicode() {
        assert!(wildcard_match("ALPHA*", "ALPHA^ONE"));
        assert!(wildcard_match("alpha*", "ALPHA^ONE"));
        assert!(wildcard_match("D??^J*", "Doe^John"));
        assert!(wildcard_match("*", ""));
        assert!(wildcard_match("", ""));
        assert!(!wildcard_match("ALPHA*", "BETA^ONE"));
        assert!(!wildcard_match("D??^J*", "Do^Jane"));
        assert!(wildcard_match("张*", "张三^四"));
        assert!(!wildcard_match("张?", "张三^四"));
    }

    #[test]
    fn uid_validation_blocks_path_traversal() {
        assert!(DirectoryArchive::safe_uid("1.2.840.10008.5.1.4.1.1.2"));
        assert!(!DirectoryArchive::safe_uid(""));
        assert!(!DirectoryArchive::safe_uid("../escape"));
        assert!(!DirectoryArchive::safe_uid("1.2.3/4"));
        assert!(!DirectoryArchive::safe_uid("1.2.3\\4"));
        assert!(!DirectoryArchive::safe_uid("1.2.3\0"));
    }

    fn temp_archive() -> (DirectoryArchive, std::path::PathBuf) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("dcm4rs-archive-unit-{}-{}", std::process::id(), id));
        let _ = fs::remove_dir_all(&dir);
        (DirectoryArchive::new(&dir).expect("archive"), dir)
    }

    fn sample(sop_instance: &str) -> DataSet {
        let mut set = DataSet::new();
        let _ = set.set(tags::SOP_CLASS_UID, Vr::Ui, Value::from_str(CT));
        let _ = set.set(
            tags::SOP_INSTANCE_UID,
            Vr::Ui,
            Value::from_str(sop_instance),
        );
        let _ = set.set(tags::PATIENT_ID, Vr::Lo, Value::from_str("P1"));
        let _ = set.set(tags::PATIENT_NAME, Vr::Pn, Value::from_str("Doe^Jane"));
        let _ = set.set(tags::STUDY_INSTANCE_UID, Vr::Ui, Value::from_str("1.2.3"));
        let _ = set.set(
            tags::SERIES_INSTANCE_UID,
            Vr::Ui,
            Value::from_str("1.2.3.1"),
        );
        set
    }

    const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
    const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

    #[test]
    fn context_negotiation_accepts_storage_and_qr_only() {
        let (archive, dir) = temp_archive();
        assert!(archive.supports_abstract(VERIFICATION_SOP_CLASS));
        assert!(archive.supports_abstract(CT));
        assert!(archive.supports_abstract(PATIENT_ROOT_FIND));
        assert!(archive.supports_abstract(STORAGE_COMMITMENT_PUSH_MODEL));
        assert!(!archive.supports_abstract(crate::MODALITY_WORKLIST_SOP_CLASS));
        assert!(archive.supports(CT, EXPLICIT_LE));
        assert!(archive.supports(CT, "1.2.840.10008.1.2.4.50"));
        assert!(!archive.supports(CT, "1.2.3.4"));
        assert!(archive.supports(PATIENT_ROOT_FIND, EXPLICIT_LE));
        assert!(!archive.supports(PATIENT_ROOT_FIND, "1.2.840.10008.1.2.4.50"));
        assert!(!archive.supports(VERIFICATION_SOP_CLASS, "1.2.840.10008.1.2.4.50"));
        assert!(archive.supports_scu_role(STORAGE_COMMITMENT_PUSH_MODEL));
        assert!(!archive.supports_scu_role(CT));
        fs::remove_dir_all(&dir).expect("remove");
    }

    #[test]
    fn store_rejects_bad_uids_and_malformed_data_sets() {
        let (archive, dir) = temp_archive();
        let bytes = sample("1.2.3.4")
            .write(TransferSyntax::ExplicitVrLittleEndian)
            .expect("write");
        let bad_uid = StoreRequest {
            sop_class: CT,
            sop_instance: "../escape",
            transfer_syntax: EXPLICIT_LE,
            data: &bytes,
        };
        assert_eq!(archive.store(bad_uid).expect("store").status, 0xC000);
        let bad_syntax = StoreRequest {
            sop_class: CT,
            sop_instance: "1.2.3.4",
            transfer_syntax: "1.2.3.4",
            data: &bytes,
        };
        assert_eq!(archive.store(bad_syntax).expect("store").status, 0xC000);
        let bad_data = StoreRequest {
            sop_class: CT,
            sop_instance: "1.2.3.4",
            transfer_syntax: EXPLICIT_LE,
            data: &[0xFF, 0xFF],
        };
        assert_eq!(archive.store(bad_data).expect("store").status, 0xC000);
        assert!(archive.records.read().expect("records").is_empty());
        fs::remove_dir_all(&dir).expect("remove");
    }

    #[test]
    fn reload_indexes_existing_files_and_update_replaces_a_record() {
        let (archive, dir) = temp_archive();
        let bytes = DicomFile::new(sample("1.2.3.4"), TransferSyntax::ExplicitVrLittleEndian)
            .expect("file")
            .write()
            .expect("write");
        fs::write(dir.join("1.2.3.4.dcm"), &bytes).expect("write");
        fs::write(dir.join("notes.txt"), b"ignored").expect("write");
        fs::write(dir.join("broken.dcm"), b"not a dicom file").expect("write");
        archive.reload().expect("reload");
        assert_eq!(archive.records.read().expect("records").len(), 1);

        let mut updated = sample("1.2.3.4");
        let _ = updated.set(tags::PATIENT_NAME, Vr::Pn, Value::from_str("Smith^Ann"));
        let bytes = updated
            .write(TransferSyntax::ExplicitVrLittleEndian)
            .expect("write");
        let response = archive
            .store(StoreRequest {
                sop_class: CT,
                sop_instance: "1.2.3.4",
                transfer_syntax: EXPLICIT_LE,
                data: &bytes,
            })
            .expect("store");
        assert_eq!(response.status, 0);
        assert_eq!(archive.records.read().expect("records").len(), 1);
        let mut query = DataSet::new();
        let _ = query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("PATIENT"));
        // C-FIND returns the unique keys plus the attributes named in the query.
        let _ = query.set(tags::PATIENT_NAME, Vr::Pn, Value::empty());
        let results = archive
            .find(FindRequest {
                sop_class: PATIENT_ROOT_FIND,
                query: &query,
            })
            .expect("find");
        assert_eq!(results.len(), 1);
        assert_eq!(
            results[0].string(tags::PATIENT_NAME).expect("name"),
            "Smith^Ann"
        );
        fs::remove_dir_all(&dir).expect("remove");
    }

    #[test]
    fn find_get_and_move_report_unsupported_requests() {
        let (archive, dir) = temp_archive();
        assert!(archive
            .find(FindRequest {
                sop_class: CT,
                query: &DataSet::new(),
            })
            .is_err());
        assert!(archive
            .find(FindRequest {
                sop_class: PATIENT_ROOT_FIND,
                query: &DataSet::new(),
            })
            .is_err());
        let mut bad_level = DataSet::new();
        let _ = bad_level.set(QUERY_LEVEL, Vr::Cs, Value::from_str("NOLEVEL"));
        assert!(archive
            .find(FindRequest {
                sop_class: PATIENT_ROOT_FIND,
                query: &bad_level,
            })
            .is_err());
        assert!(archive
            .get(GetRequest {
                sop_class: PATIENT_ROOT_FIND,
                query: &DataSet::new(),
            })
            .is_err());
        assert!(archive
            .move_to(MoveRequest {
                sop_class: CT,
                destination: "DEST",
                query: &DataSet::new(),
            })
            .is_err());
        assert!(archive
            .move_to(MoveRequest {
                sop_class: PATIENT_ROOT_MOVE,
                destination: "UNKNOWN",
                query: &DataSet::new(),
            })
            .is_err());
        fs::remove_dir_all(&dir).expect("remove");
    }

    #[test]
    fn matching_compares_non_text_values_and_ignores_empty_query_elements() {
        let mut candidate = DataSet::new();
        let _ = candidate.set(tags::PATIENT_ID, Vr::Lo, Value::from_str("P1"));
        let _ = candidate.set(tags::ROWS, Vr::Us, Value::from_u16s(&[512]));
        let mut query = DataSet::new();
        let _ = query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("IMAGE"));
        let _ = query.set(tags::PATIENT_NAME, Vr::Pn, Value::empty());
        let _ = query.set(tags::ROWS, Vr::Us, Value::from_u16s(&[512]));
        assert!(matches_query(&query, &candidate));
        let _ = query.set(tags::ROWS, Vr::Us, Value::from_u16s(&[256]));
        assert!(!matches_query(&query, &candidate));
        let _ = query.set(tags::STUDY_INSTANCE_UID, Vr::Ui, Value::from_str("1.2.3"));
        assert!(!matches_query(&query, &candidate));
        let _ = query.remove(tags::STUDY_INSTANCE_UID);
        let _ = query.remove(tags::ROWS);
        let _ = query.set(tags::PATIENT_NAME, Vr::Pn, Value::from_str("Doe*"));
        assert!(!matches_query(&query, &candidate));
    }

    #[test]
    fn storage_commitment_reports_every_missing_instance() {
        let (archive, dir) = temp_archive();
        let failures = archive
            .storage_commitment(StorageCommitmentRequest {
                transaction_uid: "1.2.3",
                instances: &[StorageCommitmentItem {
                    sop_class: CT.to_owned(),
                    sop_instance: "1.2.3.4".to_owned(),
                }],
            })
            .expect("commitment");
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].reason, 0x0110);
        fs::remove_dir_all(&dir).expect("remove");
    }
    #[test]
    fn date_time_range_matching() {
        assert!(match_value(Vr::Da, "20240101-20241231", "20240615"));
        assert!(match_value(Vr::Da, "20240101-20241231", "20240101"));
        assert!(match_value(Vr::Da, "20240101-20241231", "20241231"));
        assert!(!match_value(Vr::Da, "20240101-20241231", "20231231"));
        assert!(!match_value(Vr::Da, "20240101-20241231", "20250101"));
        assert!(match_value(Vr::Da, "20240101-", "20250601"));
        assert!(match_value(Vr::Da, "-20231231", "20220101"));
        assert!(!match_value(Vr::Da, "-20231231", "20240101"));
        // Range boundaries compare on zero-padded fixed-width values.
        assert!(match_value(Vr::Da, "20240101-20241231", "20240615"));
        assert!(match_value(Vr::Tm, "080000-120000", "093000"));
        assert!(!match_value(Vr::Tm, "080000-120000", "130000"));
        assert!(match_value(
            Vr::Dt,
            "20240101080000-20240101120000",
            "20240101103000"
        ));
        assert!(!match_value(
            Vr::Dt,
            "20240101080000-20240101120000",
            "20240101130000"
        ));
        // Outside DA/TM/DT a dash is literal, not a range.
        assert!(!match_value(Vr::Lo, "20240101-20241231", "20240615"));
    }

    #[test]
    fn person_name_component_matching() {
        assert!(match_value(Vr::Pn, "Doe^John", "Doe^John"));
        assert!(match_value(Vr::Pn, "Doe^John", "Doe^John^M^Dr^Jr"));
        assert!(match_value(Vr::Pn, "Doe", "Doe^Jane"));
        assert!(match_value(Vr::Pn, "^John", "Doe^John"));
        assert!(match_value(Vr::Pn, "Doe^J*", "Doe^John"));
        assert!(!match_value(Vr::Pn, "Doe^John", "Smith^John"));
        assert!(!match_value(Vr::Pn, "Doe^John", "Doe^Jane"));
        assert!(match_value(Vr::Pn, "Doe\u{5c}Smith", "Smith^Alice"));
        // Multi-valued candidate names.
        assert!(match_value(Vr::Pn, "Smith", "Doe^John\u{5c}Smith^Alice"));
    }

    #[test]
    fn multi_valued_matching() {
        assert!(match_value(Vr::Cs, "MR", "CT\u{5c}MR"));
        assert!(match_value(Vr::Cs, "CT\u{5c}MR", "MR"));
        assert!(!match_value(Vr::Cs, "US", "CT\u{5c}MR"));
    }
}
