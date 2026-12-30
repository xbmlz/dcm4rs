//! C-GET: retrieve instances from the SCP over the same association and save them locally.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scu_get -- 127.0.0.1:11112 /path/to/output 1.2.3.4
//! ```
//!
//! Omit the Study Instance UID to retrieve all studies.

use std::path::PathBuf;

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, DicomFile, Tag, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    uid, ContextProposal, Scu, ScuConfig, StoreRequest, StoreResponse, SUPPORTED_TRANSFER_SYNTAXES,
};

const QUERY_LEVEL: Tag = Tag::new(0x0008, 0x0052);

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_get <host:port> <output-dir> [study-instance-uid]");
        std::process::exit(2);
    });
    let output = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_get <host:port> <output-dir> [study-instance-uid]");
        std::process::exit(2);
    });
    let study_uid = args.next();
    std::fs::create_dir_all(&output)?;

    let mut query = DataSet::new();
    let _ = query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("STUDY"));
    if let Some(uid) = &study_uid {
        let _ = query.set(tags::STUDY_INSTANCE_UID, Vr::Ui, Value::from_str(uid));
    }

    let mut proposals = vec![ContextProposal::new(
        1,
        uid::VERIFICATION,
        &[uid::EXPLICIT_VR_LITTLE_ENDIAN],
    )];
    proposals.push(ContextProposal::new(
        3,
        uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_GET,
        &[uid::EXPLICIT_VR_LITTLE_ENDIAN],
    ));
    // Propose storage contexts so the SCP knows which SOP Classes we can receive.
    for (id, sop_class) in [
        uid::CT_IMAGE_STORAGE,
        uid::MR_IMAGE_STORAGE,
        uid::SECONDARY_CAPTURE_IMAGE_STORAGE,
        uid::COMPUTED_RADIOGRAPHY_IMAGE_STORAGE,
        uid::ULTRASOUND_IMAGE_STORAGE,
    ]
    .iter()
    .enumerate()
    {
        proposals.push(ContextProposal::new(
            5 + (id as u8) * 2,
            *sop_class,
            SUPPORTED_TRANSFER_SYNTAXES,
        ));
    }

    let mut scu = Scu::connect_with_contexts(&addr, &ScuConfig::default(), &proposals)?;
    let result = scu.get(
        uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_GET,
        &query,
        |request: StoreRequest<'_>| {
            let syntax = TransferSyntax::from_uid(request.transfer_syntax)
                .ok_or_else(|| dcm4rs_net::Error::Dimse("unknown transfer syntax".to_owned()))?;
            let mut dataset = DataSet::read(request.data, syntax)?;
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
            let path = PathBuf::from(&output).join(format!("{}.dcm", request.sop_instance));
            DicomFile::new(dataset, syntax)?.write_file(&path)?;
            println!("received {path:?}");
            Ok(StoreResponse::success())
        },
    )?;
    println!(
        "C-GET status 0x{:04X}: {} completed, {} failed, {} warnings",
        result.status, result.completed, result.failed, result.warning
    );
    scu.release()?;
    Ok(())
}
