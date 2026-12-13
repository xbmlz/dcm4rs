//! Storage Commitment Push Model data set construction and parsing.

use super::*;
const TRANSACTION_UID: Tag = Tag::new(0x0008, 0x1195);
const REFERENCED_SOP_SEQUENCE: Tag = Tag::new(0x0008, 0x1199);
const FAILED_SOP_SEQUENCE: Tag = Tag::new(0x0008, 0x1198);
const REFERENCED_SOP_CLASS_UID: Tag = Tag::new(0x0008, 0x1150);
const REFERENCED_SOP_INSTANCE_UID: Tag = Tag::new(0x0008, 0x1155);
const FAILURE_REASON: Tag = Tag::new(0x0008, 0x1197);

/// Build the attribute list of a Storage Commitment N-ACTION request.
pub(crate) fn storage_commitment_request_dataset(
    transaction_uid: &str,
    instances: &[StorageCommitmentItem],
) -> DataSet {
    let mut set = DataSet::new();
    set.set_string(TRANSACTION_UID, Vr::Ui, transaction_uid);
    set.set_sequence(REFERENCED_SOP_SEQUENCE, instance_items(instances));
    set
}

/// Parse the attribute list of a Storage Commitment N-ACTION request.
pub(crate) fn parse_storage_commitment_request(
    dataset: &DataSet,
) -> Result<(String, Vec<StorageCommitmentItem>)> {
    let transaction_uid = dataset.string(TRANSACTION_UID)?.into_owned();
    let instances = referenced_instances(dataset, REFERENCED_SOP_SEQUENCE)?;
    Ok((transaction_uid, instances))
}

fn instance_items(instances: &[StorageCommitmentItem]) -> Vec<DataSet> {
    instances
        .iter()
        .map(|instance| {
            let mut item = DataSet::new();
            item.set_string(REFERENCED_SOP_CLASS_UID, Vr::Ui, &instance.sop_class);
            item.set_string(REFERENCED_SOP_INSTANCE_UID, Vr::Ui, &instance.sop_instance);
            item
        })
        .collect()
}

fn referenced_instances(dataset: &DataSet, tag: Tag) -> Result<Vec<StorageCommitmentItem>> {
    let mut instances = Vec::new();
    for item in dataset.sequence(tag)? {
        instances.push(StorageCommitmentItem {
            sop_class: item.string(REFERENCED_SOP_CLASS_UID)?.into_owned(),
            sop_instance: item.string(REFERENCED_SOP_INSTANCE_UID)?.into_owned(),
        });
    }
    Ok(instances)
}

/// Build the attribute list of a Storage Commitment N-EVENT-REPORT.
pub(crate) fn storage_commitment_report_dataset(
    transaction_uid: &str,
    committed: &[StorageCommitmentItem],
    failed: &[StorageCommitmentFailure],
) -> DataSet {
    let mut set = DataSet::new();
    set.set_string(TRANSACTION_UID, Vr::Ui, transaction_uid);
    if !committed.is_empty() {
        set.set_sequence(REFERENCED_SOP_SEQUENCE, instance_items(committed));
    }
    if !failed.is_empty() {
        let items = failed
            .iter()
            .map(|failure| {
                let mut item = DataSet::new();
                item.set_string(REFERENCED_SOP_CLASS_UID, Vr::Ui, &failure.sop_class);
                item.set_string(REFERENCED_SOP_INSTANCE_UID, Vr::Ui, &failure.sop_instance);
                item.set_u16(FAILURE_REASON, failure.reason);
                item
            })
            .collect();
        set.set_sequence(FAILED_SOP_SEQUENCE, items);
    }
    set
}

/// Parse the attribute list of a Storage Commitment N-EVENT-REPORT.
pub(crate) fn parse_storage_commitment_report(
    dataset: &DataSet,
    event_type: u16,
) -> Result<StorageCommitmentResult> {
    let transaction_uid = dataset.string(TRANSACTION_UID)?.into_owned();
    let committed = if dataset.contains(REFERENCED_SOP_SEQUENCE) {
        referenced_instances(dataset, REFERENCED_SOP_SEQUENCE)?
    } else {
        Vec::new()
    };
    let failed = if dataset.contains(FAILED_SOP_SEQUENCE) {
        let mut failures = Vec::new();
        for item in dataset.sequence(FAILED_SOP_SEQUENCE)? {
            failures.push(StorageCommitmentFailure {
                sop_class: item.string(REFERENCED_SOP_CLASS_UID)?.into_owned(),
                sop_instance: item.string(REFERENCED_SOP_INSTANCE_UID)?.into_owned(),
                reason: item.u16(FAILURE_REASON)?,
            });
        }
        failures
    } else {
        Vec::new()
    };
    Ok(StorageCommitmentResult {
        transaction_uid,
        event_type,
        committed,
        failed,
    })
}
