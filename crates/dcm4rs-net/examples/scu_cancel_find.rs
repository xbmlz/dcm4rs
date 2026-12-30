//! C-CANCEL-FIND-RQ: stop a C-FIND after the first few responses.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scu_cancel_find -- 127.0.0.1:11112 [limit]
//! ```

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, Tag, Value, Vr};
use dcm4rs_net::{uid, ContextProposal, Scu, ScuConfig};

const QUERY_LEVEL: Tag = Tag::new(0x0008, 0x0052);

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_cancel_find <host:port> [limit]");
        std::process::exit(2);
    });
    let limit: usize = args
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3);

    let mut query = DataSet::new();
    let _ = query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("STUDY"));
    let _ = query.set(tags::PATIENT_NAME, Vr::Pn, Value::empty());

    let proposals = [
        ContextProposal::new(1, uid::VERIFICATION, &[uid::EXPLICIT_VR_LITTLE_ENDIAN]),
        ContextProposal::new(
            3,
            uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND,
            &[uid::EXPLICIT_VR_LITTLE_ENDIAN],
        ),
    ];
    let mut scu = Scu::connect_with_contexts(&addr, &ScuConfig::default(), &proposals)?;
    let mut seen = 0usize;
    let status = scu.find_until(
        uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_FIND,
        &query,
        |response| {
            seen += 1;
            println!(
                "{}",
                response.string(tags::PATIENT_NAME).unwrap_or_default()
            );
            Ok(seen < limit)
        },
    )?;
    println!("C-FIND final status: 0x{status:04X} ({seen} responses)");
    scu.release()?;
    Ok(())
}
