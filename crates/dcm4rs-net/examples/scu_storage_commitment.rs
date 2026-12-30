//! Storage Commitment (N-ACTION + N-EVENT-REPORT) for one or more instances.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scu_storage_commitment -- 127.0.0.1:11112 <sop-class-uid> <sop-instance-uid> [...]
//! ```

use dcm4rs_net::{
    uid, ContextProposal, Scu, ScuConfig, StorageCommitmentItem, STORAGE_COMMITMENT_PUSH_MODEL,
};

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_storage_commitment <host:port> <sop-class> <sop-instance> [...]");
        std::process::exit(2);
    });
    let mut instances = Vec::new();
    while let (Some(sop_class), Some(sop_instance)) = (args.next(), args.next()) {
        instances.push(StorageCommitmentItem {
            sop_class,
            sop_instance,
        });
    }
    if instances.is_empty() {
        eprintln!("usage: scu_storage_commitment <host:port> <sop-class> <sop-instance> [...]");
        std::process::exit(2);
    }

    let proposals = [ContextProposal::new_with_roles(
        1,
        STORAGE_COMMITMENT_PUSH_MODEL,
        &[uid::EXPLICIT_VR_LITTLE_ENDIAN],
        true,
        true,
    )];
    let mut scu = Scu::connect_with_contexts(&addr, &ScuConfig::default(), &proposals)?;
    let result = scu.storage_commitment(&instances)?;
    println!(
        "transaction {}: event {}, {} committed, {} failed",
        result.transaction_uid,
        result.event_type,
        result.committed.len(),
        result.failed.len()
    );
    for failure in &result.failed {
        println!(
            "  failed: {} / {} (reason 0x{:04X})",
            failure.sop_class, failure.sop_instance, failure.reason
        );
    }
    scu.release()?;
    Ok(())
}
