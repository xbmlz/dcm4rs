//! C-FIND on the Patient Root or Study Root Query/Retrieve Information Model.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scu_find -- 127.0.0.1:11112 [study|patient] [name]
//! ```

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, Tag, Value, Vr};
use dcm4rs_net::{uid, ContextProposal, Scu, ScuConfig};

const QUERY_LEVEL: Tag = Tag::new(0x0008, 0x0052);

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_find <host:port> [study|patient] [patient-name]");
        std::process::exit(2);
    });
    let model = args.next().unwrap_or_else(|| "study".to_owned());
    let name = args.next().unwrap_or_else(|| "*".to_owned());
    let sop_class = match model.as_str() {
        "patient" => uid::PATIENT_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND,
        "study" => uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND,
        other => {
            eprintln!("unknown Q/R model {other:?}, expected study or patient");
            std::process::exit(2);
        }
    };

    let mut query = DataSet::new();
    let _ = query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("STUDY"));
    let _ = query.set(tags::PATIENT_NAME, Vr::Pn, Value::from_str(&name));
    let _ = query.set(tags::STUDY_INSTANCE_UID, Vr::Ui, Value::empty());
    let _ = query.set(tags::STUDY_DATE, Vr::Da, Value::empty());

    let proposals = [
        ContextProposal::new(1, uid::VERIFICATION, &[uid::EXPLICIT_VR_LITTLE_ENDIAN]),
        ContextProposal::new(3, sop_class, &[uid::EXPLICIT_VR_LITTLE_ENDIAN]),
    ];
    let mut scu = Scu::connect_with_contexts(&addr, &ScuConfig::default(), &proposals)?;
    let status = scu.find(sop_class, &query, |response| {
        println!(
            "{} | {} | {}",
            response.string(tags::PATIENT_NAME).unwrap_or_default(),
            response.string(tags::STUDY_DATE).unwrap_or_default(),
            response
                .string(tags::STUDY_INSTANCE_UID)
                .unwrap_or_default(),
        );
        Ok(())
    })?;
    println!("C-FIND final status: 0x{status:04X}");
    scu.release()?;
    Ok(())
}
