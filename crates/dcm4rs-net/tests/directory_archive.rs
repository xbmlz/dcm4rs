//! End-to-end test of the out-of-the-box directory-backed SCP.

use std::sync::Arc;
use std::thread;

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    ContextProposal, DirectoryArchive, Scp, ScpConfig, Scu, ScuConfig, StorageCommitmentItem,
    StoreResponse, PATIENT_ROOT_FIND, PATIENT_ROOT_GET, PATIENT_ROOT_MOVE,
    STORAGE_COMMITMENT_PUSH_MODEL, STUDY_ROOT_FIND,
};

const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const VERIFICATION: &str = "1.2.840.10008.5.1.4.1.1.1";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const QUERY_LEVEL: Tag = Tag::new(0x0008, 0x0052);
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);
const PATIENT_ID: Tag = Tag::new(0x0010, 0x0020);
const STUDY_UID: Tag = Tag::new(0x0020, 0x000D);
const SERIES_UID: Tag = Tag::new(0x0020, 0x000E);

fn instance(sop_instance: &str, patient: &str) -> DataSet {
    let mut set = DataSet::new();
    let _ = set.set(tags::SOP_CLASS_UID, Vr::Ui, Value::from_str(CT));
    let _ = set.set(
        tags::SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(PATIENT_NAME, Vr::Pn, Value::from_str(patient));
    let _ = set.set(PATIENT_ID, Vr::Lo, Value::from_str("ID-1"));
    let _ = set.set(STUDY_UID, Vr::Ui, Value::from_str("1.2.3.4"));
    let _ = set.set(SERIES_UID, Vr::Ui, Value::from_str("1.2.3.4.1"));
    let _ = set.set(tags::MODALITY, Vr::Cs, Value::from_str("CT"));
    let _ = set.set(tags::PIXEL_DATA, Vr::Ow, Value::from_u16s(&[1, 2, 3, 4]));
    set
}

fn proposals() -> [ContextProposal; 7] {
    [
        ContextProposal::new(1, VERIFICATION, &[EXPLICIT_LE]),
        ContextProposal::new(3, CT, &[EXPLICIT_LE]),
        ContextProposal::new(5, PATIENT_ROOT_FIND, &[EXPLICIT_LE]),
        ContextProposal::new(7, PATIENT_ROOT_GET, &[EXPLICIT_LE]),
        ContextProposal::new(9, PATIENT_ROOT_MOVE, &[EXPLICIT_LE]),
        ContextProposal::new(11, STUDY_ROOT_FIND, &[EXPLICIT_LE]),
        ContextProposal::new_with_roles(
            13,
            STORAGE_COMMITMENT_PUSH_MODEL,
            &[EXPLICIT_LE],
            true,
            true,
        ),
    ]
}

#[test]
fn directory_archive_serves_store_find_get_move_and_commitment() {
    let dir = std::env::temp_dir().join(format!("dcm4rs-archive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let archive = Arc::new(DirectoryArchive::new(&dir).expect("archive"));
    let config = ScpConfig {
        timeout: Some(std::time::Duration::from_secs(10)),
        ..ScpConfig::default()
    };
    let scp = Scp::bind_with(
        "127.0.0.1:0",
        config,
        Arc::clone(&archive) as Arc<dyn dcm4rs_net::ScpHandler>,
    )
    .expect("bind");
    let addr = scp.local_addr().expect("addr");
    archive.set_move_destination("SELF", addr.to_string());
    let _server =
        thread::spawn(move || scp.serve(|error| eprintln!("archive association: {error:?}")));
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals()).expect("associate");
    scu.echo().expect("echo");
    let response = scu
        .store(CT, "1.2.3.4.5.1", &instance("1.2.3.4.5.1", "ALPHA^ONE"))
        .expect("store first");
    assert_eq!(response.status, 0);
    let response = scu
        .store(CT, "1.2.3.4.5.2", &instance("1.2.3.4.5.2", "BETA^TWO"))
        .expect("store second");
    assert_eq!(response.status, 0);
    assert!(dir.join("1.2.3.4.5.1.dcm").exists());
    assert!(dir.join("1.2.3.4.5.2.dcm").exists());

    // C-FIND with a wildcard on Patient Name and a PATIENT-level query.
    let mut query = DataSet::new();
    let _ = query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("PATIENT"));
    let _ = query.set(PATIENT_NAME, Vr::Pn, Value::from_str("ALPHA*"));
    let mut names = Vec::new();
    let status = scu
        .find(PATIENT_ROOT_FIND, &query, |response| {
            names.push(response.string(PATIENT_NAME)?.to_string());
            Ok(())
        })
        .expect("find");
    assert_eq!(status, 0);
    assert_eq!(names, vec!["ALPHA^ONE"]);

    // Study Root FIND at IMAGE level returns the matching instance.
    let mut study_query = DataSet::new();
    let _ = study_query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("IMAGE"));
    let _ = study_query.set(STUDY_UID, Vr::Ui, Value::from_str("1.2.3.4"));
    let mut instances = Vec::new();
    let status = scu
        .find(STUDY_ROOT_FIND, &study_query, |response| {
            instances.push(response.string(tags::SOP_INSTANCE_UID)?.to_string());
            Ok(())
        })
        .expect("study find");
    assert_eq!(status, 0);
    assert_eq!(instances, vec!["1.2.3.4.5.1", "1.2.3.4.5.2"]);

    // C-GET retrieves both instances.
    let mut query = DataSet::new();
    let _ = query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("STUDY"));
    let _ = query.set(STUDY_UID, Vr::Ui, Value::from_str("1.2.3.4"));
    let mut received = Vec::new();
    let result = scu
        .get(PATIENT_ROOT_GET, &query, |request| {
            let data = DataSet::read(request.data, TransferSyntax::ExplicitVrLittleEndian)?;
            received.push(data.string(PATIENT_NAME)?.to_string());
            Ok(StoreResponse::success())
        })
        .expect("get");
    assert_eq!(result.status, 0);
    assert_eq!(result.completed, 2);
    assert_eq!(received, vec!["ALPHA^ONE", "BETA^TWO"]);

    // C-MOVE to SELF (the same provider), using the registered destination address.
    let result = scu
        .move_to(PATIENT_ROOT_MOVE, "SELF", &query)
        .expect("move");
    assert_eq!(result.status, 0);
    assert_eq!(result.completed, 2);

    // Storage Commitment: one stored instance, one missing.
    let commitment = scu
        .storage_commitment(&[
            StorageCommitmentItem {
                sop_class: CT.to_owned(),
                sop_instance: "1.2.3.4.5.1".to_owned(),
            },
            StorageCommitmentItem {
                sop_class: CT.to_owned(),
                sop_instance: "1.2.3.4.5.99".to_owned(),
            },
        ])
        .expect("commitment");
    assert_eq!(commitment.committed.len(), 1);
    assert_eq!(commitment.failed.len(), 1);

    scu.release().expect("release");
    let _ = std::fs::remove_dir_all(&dir);
}
