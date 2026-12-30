//! C-MOVE: instruct the SCP to send matching instances to another AE title.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scu_move -- 127.0.0.1:11112 DEST 1.2.3.4
//! ```
//!
//! The destination AE must be registered on the SCP (e.g. `--move-dest DEST=127.0.0.1:11113`
//! for `scp_directory`). Run a store SCP on that address to receive the instances.

use dcm4rs::dictionary::tags;
use dcm4rs::{DataSet, Tag, Value, Vr};
use dcm4rs_net::{uid, ContextProposal, Scu, ScuConfig};

const QUERY_LEVEL: Tag = Tag::new(0x0008, 0x0052);

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_move <host:port> <destination-ae> [study-instance-uid]");
        std::process::exit(2);
    });
    let destination = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_move <host:port> <destination-ae> [study-instance-uid]");
        std::process::exit(2);
    });
    let study_uid = args.next();

    let mut query = DataSet::new();
    let _ = query.set(QUERY_LEVEL, Vr::Cs, Value::from_str("STUDY"));
    if let Some(uid) = &study_uid {
        let _ = query.set(tags::STUDY_INSTANCE_UID, Vr::Ui, Value::from_str(uid));
    }

    let proposals = [
        ContextProposal::new(1, uid::VERIFICATION, &[uid::EXPLICIT_VR_LITTLE_ENDIAN]),
        ContextProposal::new(
            3,
            uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_MOVE,
            &[uid::EXPLICIT_VR_LITTLE_ENDIAN],
        ),
    ];
    let mut scu = Scu::connect_with_contexts(&addr, &ScuConfig::default(), &proposals)?;
    let result = scu.move_to(
        uid::STUDY_ROOT_QUERY_RETRIEVE_INFORMATION_MODEL_MOVE,
        &destination,
        &query,
    )?;
    println!(
        "C-MOVE status 0x{:04X}: {} completed, {} failed, {} warnings",
        result.status, result.completed, result.failed, result.warning
    );
    scu.release()?;
    Ok(())
}
