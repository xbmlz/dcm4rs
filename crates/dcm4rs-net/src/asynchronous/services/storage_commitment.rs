//! Storage Commitment on the provider side.

use super::*;

pub(crate) struct StorageAction<'a> {
    pub(crate) context_id: u8,
    pub(crate) message_id: u16,
    pub(crate) sop_class: &'a str,
    pub(crate) sop_instance: &'a str,
    pub(crate) has_data: bool,
}

pub(crate) async fn handle_storage_commitment(
    stream: &mut AsyncStream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    action: StorageAction<'_>,
    next_message_id: &mut u16,
    timeout: Option<Duration>,
) -> Result<()> {
    let StorageAction {
        context_id,
        message_id,
        sop_class,
        sop_instance,
        has_data,
    } = action;
    let data = if has_data {
        read_data(stream, timeout).await?
    } else {
        Vec::new()
    };
    let (transaction_uid, event_type, report_bytes) =
        match commit_instances(handler, accepted, context_id, sop_class, &data) {
            Ok(report) => report,
            Err(status) => {
                let response =
                    dimse::n_action_response(sop_class, sop_instance, message_id, status, false)?;
                send_command(
                    stream,
                    context_id,
                    &response,
                    config.max_pdu_length,
                    timeout,
                )
                .await?;
                return Ok(());
            }
        };

    let response = dimse::n_action_response(
        sop_class,
        sop_instance,
        message_id,
        dimse::STATUS_SUCCESS,
        false,
    )?;
    send_command(
        stream,
        context_id,
        &response,
        config.max_pdu_length,
        timeout,
    )
    .await?;

    let report_message_id = take_message_id(next_message_id);
    let command =
        dimse::n_event_report_request(sop_class, &transaction_uid, event_type, report_message_id)?;
    send_command(stream, context_id, &command, config.max_pdu_length, timeout).await?;
    send_data(
        stream,
        context_id,
        &report_bytes,
        config.max_pdu_length,
        timeout,
    )
    .await?;
    let _ = read_n_event_report_response(stream, context_id, report_message_id, timeout).await?;
    Ok(())
}

pub(crate) fn commit_instances(
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    context_id: u8,
    sop_class: &str,
    data: &[u8],
) -> std::result::Result<(String, u16, Vec<u8>), u16> {
    let context = accepted
        .iter()
        .find(|context| context.id == context_id)
        .ok_or(dimse::STATUS_CANNOT_UNDERSTAND)?;
    if context.abstract_syntax != sop_class {
        return Err(dimse::STATUS_SOP_CLASS_NOT_SUPPORTED);
    }
    if !context.scp_role {
        return Err(dimse::STATUS_CANNOT_UNDERSTAND);
    }
    let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let dataset =
        DataSet::read(data, transfer_syntax).map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let (transaction_uid, instances) = protocol::parse_storage_commitment_request(&dataset)
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let failed = handler
        .storage_commitment(StorageCommitmentRequest {
            transaction_uid: &transaction_uid,
            instances: &instances,
        })
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let committed: Vec<StorageCommitmentItem> = instances
        .iter()
        .filter(|instance| {
            !failed.iter().any(|failure| {
                failure.sop_class == instance.sop_class
                    && failure.sop_instance == instance.sop_instance
            })
        })
        .cloned()
        .collect();
    let event_type = if failed.is_empty() {
        dimse::EVENT_TYPE_STORAGE_COMMITMENT_SUCCESS
    } else {
        dimse::EVENT_TYPE_STORAGE_COMMITMENT_FAILURES
    };
    let report = protocol::storage_commitment_report_dataset(&transaction_uid, &committed, &failed);
    let report_bytes = report
        .write(transfer_syntax)
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    Ok((transaction_uid, event_type, report_bytes))
}

pub(crate) async fn read_n_event_report_response(
    stream: &mut AsyncStream,
    context_id: u8,
    message_id: u16,
    timeout: Option<Duration>,
) -> Result<u16> {
    match read_pdu(stream, timeout).await? {
        Pdu::PData(pdvs) => {
            let (command, response_context) = read_command_pdvs(stream, pdvs, timeout).await?;
            if response_context != context_id {
                return Err(Error::Dimse(format!(
                    "N-EVENT-REPORT-RSP on context {response_context}, expected {context_id}"
                )));
            }
            dimse::check_n_event_report_response(&command, message_id)
                .map(|response| response.status)
        }
        Pdu::ReleaseRequest => {
            let _ = write_pdu(stream, &Pdu::ReleaseResponse, timeout).await;
            Err(Error::Dimse(
                "the peer released the association during a request".to_owned(),
            ))
        }
        Pdu::Abort { source, reason } => Err(Error::Dimse(format!(
            "the peer aborted (source {source}, reason {reason})"
        ))),
        other => Err(Error::Pdu(format!(
            "unexpected PDU while reading an N-EVENT-REPORT response: {other:?}"
        ))),
    }
}
