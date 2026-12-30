//! C-FIND on the Modality Worklist Information Model.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scu_worklist -- 127.0.0.1:11112 [modality]
//! ```

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, Value, Vr};
use dcm4rs_net::{uid, ContextProposal, Scu, ScuConfig};

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_worklist <host:port> [modality]");
        std::process::exit(2);
    });
    let modality = args.next();

    let mut query = DataSet::new();
    let _ = query.set(tags::PATIENT_NAME, Vr::Pn, Value::from_str("*"));
    let _ = query.set(tags::MODALITY, Vr::Cs, Value::empty());
    if let Some(modality) = &modality {
        let _ = query.set(tags::MODALITY, Vr::Cs, Value::from_str(modality));
    }

    let proposals = [
        ContextProposal::new(1, uid::VERIFICATION, &[uid::EXPLICIT_VR_LITTLE_ENDIAN]),
        ContextProposal::new(
            3,
            uid::MODALITY_WORKLIST_INFORMATION_MODEL_FIND,
            &[uid::EXPLICIT_VR_LITTLE_ENDIAN],
        ),
    ];
    let mut scu = Scu::connect_with_contexts(&addr, &ScuConfig::default(), &proposals)?;
    let status = scu.worklist(&query, |response| {
        println!(
            "{} | {} | {} | {}",
            response.string(tags::PATIENT_NAME).unwrap_or_default(),
            response.string(tags::PATIENT_ID).unwrap_or_default(),
            response.string(tags::MODALITY).unwrap_or_default(),
            response.string(tags::ACCESSION_NUMBER).unwrap_or_default(),
        );
        Ok(())
    })?;
    println!("Modality Worklist final status: 0x{status:04X}");
    scu.release()?;
    Ok(())
}
