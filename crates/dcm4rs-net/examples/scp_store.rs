//! A custom store-only SCP: implement `ScpHandler` to decide where and how instances are saved.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scp_store -- /path/to/archive 0.0.0.0:11112
//! ```
//!
//! For a provider that also answers C-FIND / C-GET / C-MOVE, use `DirectoryArchive` instead
//! (see `scp_directory.rs`).

use std::path::PathBuf;
use std::sync::Arc;

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, DicomFile, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    uid, Scp, ScpConfig, ScpHandler, StoreRequest, StoreResponse, SUPPORTED_TRANSFER_SYNTAXES,
};

struct StoreOnly {
    root: PathBuf,
}

impl ScpHandler for StoreOnly {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        // Accept Verification plus any Storage SOP Class; reject service classes we don't handle.
        abstract_syntax == uid::VERIFICATION
            || !matches!(
                abstract_syntax,
                uid::PATIENT_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND
                    | uid::PATIENT_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_MOVE
                    | uid::PATIENT_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_GET
                    | uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND
                    | uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_MOVE
                    | uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_GET
                    | uid::MODALITY_WORKLIST_INFORMATION_MODEL_FIND
                    | uid::MODALITY_PERFORMED_PROCEDURE_STEP
                    | uid::STORAGE_COMMITMENT_PUSH_MODEL
            )
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax)
            && SUPPORTED_TRANSFER_SYNTAXES.contains(&transfer_syntax)
    }

    fn store(&self, request: StoreRequest<'_>) -> dcm4rs_net::Result<StoreResponse> {
        // DICOM UIDs are digits and dots; this also keeps the path inside `root`.
        if request.sop_instance.is_empty()
            || request.sop_instance.len() > 64
            || !request
                .sop_instance
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'.')
        {
            return Ok(StoreResponse::failure(0xC000));
        }
        let Some(syntax) = TransferSyntax::from_uid(request.transfer_syntax) else {
            return Ok(StoreResponse::failure(0xC000));
        };
        // The command set carries no Part 10 header: `request.data` is a bare data set.
        let Ok(mut dataset) = DataSet::read(request.data, syntax) else {
            return Ok(StoreResponse::failure(0xC000));
        };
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
        DicomFile::new(dataset, syntax)?
            .write_file(self.root.join(format!("{}.dcm", request.sop_instance)))?;
        Ok(StoreResponse::success())
    }
}

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let directory = args.next().unwrap_or_else(|| {
        eprintln!("usage: scp_store <archive-dir> [listen-addr]");
        std::process::exit(2);
    });
    let listen = args.next().unwrap_or_else(|| "0.0.0.0:11112".to_owned());
    std::fs::create_dir_all(&directory)?;

    let scp = Scp::bind_with(
        &listen,
        ScpConfig::default(),
        Arc::new(StoreOnly {
            root: directory.into(),
        }),
    )?;
    eprintln!("store SCP listening on {}", scp.local_addr()?);
    scp.serve(|error| eprintln!("association: {error}"))
}
