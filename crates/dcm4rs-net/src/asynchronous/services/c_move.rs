//! C-MOVE on the provider side.

use super::*;

pub(crate) async fn handle_move(
    stream: &mut AsyncStream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    invocation: dimse::MoveInvocation<'_>,
    timeout: Option<Duration>,
) -> Result<MoveResult> {
    let dimse::MoveInvocation {
        context_id,
        message_id,
        sop_class,
        destination,
        has_data,
    } = invocation;
    let context = match accepted.iter().find(|context| context.id == context_id) {
        Some(context) if context.abstract_syntax == sop_class => context,
        Some(_) => return Ok(move_failure(dimse::STATUS_SOP_CLASS_NOT_SUPPORTED)),
        None => return Ok(move_failure(dimse::STATUS_CANNOT_UNDERSTAND)),
    };
    let transfer_syntax = match protocol::parse_transfer_syntax(&context.transfer_syntax) {
        Ok(syntax) => syntax,
        Err(_) => return Ok(move_failure(dimse::STATUS_CANNOT_UNDERSTAND)),
    };
    let query = if has_data {
        let data = read_data(stream, timeout).await?;
        match DataSet::read(&data, transfer_syntax) {
            Ok(query) => query,
            Err(_) => return Ok(move_failure(dimse::STATUS_CANNOT_UNDERSTAND)),
        }
    } else {
        DataSet::new()
    };

    let attempt = match handler.move_to(MoveRequest {
        sop_class,
        destination,
        query: &query,
    }) {
        Ok(attempt) => attempt,
        Err(_) => return Ok(move_failure(dimse::STATUS_CANNOT_UNDERSTAND)),
    };

    let mut result = MoveResult {
        status: dimse::STATUS_SUCCESS,
        completed: 0,
        failed: 0,
        warning: 0,
    };
    if attempt.instances.is_empty() {
        return Ok(result);
    }

    let outbound_config = ScuConfig {
        calling_ae: "DCM4RS_SCP".to_owned(),
        called_ae: attempt.destination_ae.clone(),
        timeout: config.timeout,
        max_pdu_length: config.max_pdu_length,
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        #[cfg(feature = "tls")]
        tls: None,
    };
    let mut proposals: Vec<ContextProposal> = Vec::new();
    for instance in &attempt.instances {
        if proposals
            .iter()
            .any(|proposal| proposal.abstract_syntax == instance.sop_class)
        {
            continue;
        }
        let context_id = (proposals.len() * 2 + 1) as u8;
        proposals.push(ContextProposal::new(
            context_id,
            instance.sop_class.clone(),
            protocol::SUPPORTED_TRANSFER_SYNTAXES,
        ));
    }

    let mut scu = match AsyncScu::connect_with_contexts(
        attempt.destination_addr.as_str(),
        &outbound_config,
        &proposals,
    )
    .await
    {
        Ok(scu) => scu,
        Err(_) => {
            result.failed = u16::try_from(attempt.instances.len()).unwrap_or(u16::MAX);
            result.status = dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS;
            return Ok(result);
        }
    };

    for instance in &attempt.instances {
        if poll_cancel(stream, message_id, timeout).await? {
            result.status = dimse::STATUS_CANCEL;
            let _ = scu.release().await;
            return Ok(result);
        }
        let status = match scu
            .store(&instance.sop_class, &instance.sop_instance, &instance.data)
            .await
        {
            Ok(response) => response.status,
            Err(_) => {
                result.failed = result.failed.saturating_add(1);
                continue;
            }
        };
        match dimse::store_outcome(status) {
            dimse::StoreOutcome::Success => result.completed = result.completed.saturating_add(1),
            dimse::StoreOutcome::Warning => result.warning = result.warning.saturating_add(1),
            dimse::StoreOutcome::Failure => result.failed = result.failed.saturating_add(1),
        }
    }

    let _ = scu.release().await;

    result.status = if result.failed > 0 {
        dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS
    } else if result.warning > 0 {
        dimse::STATUS_WARNING
    } else {
        dimse::STATUS_SUCCESS
    };
    Ok(result)
}

pub(crate) fn move_failure(status: u16) -> MoveResult {
    MoveResult {
        status,
        completed: 0,
        failed: 0,
        warning: 0,
    }
}
