//! Tokio-based SCU: C-ECHO, C-STORE and C-FIND on one association.
//!
//! ```text
//! cargo run -p dcm4rs-net --features tokio --example async_scu -- 127.0.0.1:11112 [file.dcm]
//! ```

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, DicomFile, Tag, Value, Vr};
use dcm4rs_net::{uid, AsyncScu, ContextProposal, ScuConfig};

const QUERY_LEVEL: Tag = Tag::new(0x0008, 0x0052);

#[tokio::main]
async fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| {
        eprintln!("usage: async_scu <host:port> [file.dcm]");
        std::process::exit(2);
    });
    let file_path = args.next();

    let mut proposals = vec![
        ContextProposal::new(1, uid::VERIFICATION, &[uid::EXPLICIT_VR_LITTLE_ENDIAN]),
        ContextProposal::new(
            3,
            uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND,
            &[uid::EXPLICIT_VR_LITTLE_ENDIAN],
        ),
    ];
    if file_path.is_some() {
        proposals.push(ContextProposal::new(
            5,
            uid::CT_IMAGE_STORAGE,
            &[uid::EXPLICIT_VR_LITTLE_ENDIAN],
        ));
    }

    let mut scu = AsyncScu::connect_with_contexts(&addr, &ScuConfig::default(), &proposals).await?;
    scu.echo().await?;
    println!("C-ECHO succeeded");

    if let Some(path) = file_path {
        let file = DicomFile::read_file(&path)?;
        let sop_class = file.dataset.string(tags::SOP_CLASS_UID)?.into_owned();
        let sop_instance = file.dataset.string(tags::SOP_INSTANCE_UID)?.into_owned();
        let response = scu.store(&sop_class, &sop_instance, &file.dataset).await?;
        println!("C-STORE {sop_instance}: status 0x{:04X}", response.status);
    }

    let mut query = DataSet::new();
    let _ = query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("STUDY"));
    let _ = query.set(tags::PATIENT_NAME, Vr::Pn, Value::from_str("*"));
    let status = scu
        .find(
            uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND,
            &query,
            |response| {
                println!(
                    "{}",
                    response.string(tags::PATIENT_NAME).unwrap_or_default()
                );
                Ok(())
            },
        )
        .await?;
    println!("C-FIND final status: 0x{status:04X}");
    scu.release().await?;
    Ok(())
}
