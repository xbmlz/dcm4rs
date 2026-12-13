//! The N-services on the provider side.

use super::*;

/// Which N-service a request asks for, alongside the fields all of them share.
pub(crate) enum NRequestKind {
    Create,
    Set,
    Get(Option<Vec<Tag>>),
    Delete,
    EventReport(u16),
    Action(u16),
}

pub(crate) struct NRequest<'a> {
    pub(crate) context_id: u8,
    pub(crate) message_id: u16,
    pub(crate) sop_class: &'a str,
    pub(crate) sop_instance: &'a str,
    pub(crate) has_data: bool,
    pub(crate) kind: NRequestKind,
}

pub(crate) async fn handle_n_request(
    stream: &mut AsyncStream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    request: NRequest<'_>,
    timeout: Option<Duration>,
) -> Result<()> {
    let NRequest {
        context_id,
        message_id,
        sop_class,
        sop_instance,
        has_data,
        kind,
    } = request;
    let data = request_data(stream, has_data, timeout).await?;
    let (status, response) = n_service_result(
        handler,
        accepted,
        context_id,
        sop_class,
        sop_instance,
        &data,
        &kind,
    )
    .unwrap_or_else(|status| (status, None));
    let context = accepted.iter().find(|context| context.id == context_id);
    let transfer_syntax =
        context.and_then(|context| protocol::parse_transfer_syntax(&context.transfer_syntax).ok());
    let response_bytes = match (&response, transfer_syntax) {
        (Some(dataset), Some(syntax)) => Some(protocol::encode_dataset(dataset, syntax)?),
        _ => None,
    };
    let has_data = response_bytes.is_some();
    let command = match kind {
        NRequestKind::Create => {
            dimse::n_create_response(sop_class, sop_instance, message_id, status, has_data)?
        }
        NRequestKind::Set => {
            dimse::n_set_response(sop_class, sop_instance, message_id, status, has_data)?
        }
        NRequestKind::Get(_) => {
            dimse::n_get_response(sop_class, sop_instance, message_id, status, has_data)?
        }
        NRequestKind::Delete => {
            dimse::n_delete_response(sop_class, sop_instance, message_id, status)?
        }
        NRequestKind::EventReport(_) => {
            dimse::n_event_report_response(sop_class, sop_instance, message_id, status, has_data)?
        }
        NRequestKind::Action(_) => {
            dimse::n_action_response(sop_class, sop_instance, message_id, status, has_data)?
        }
    };
    send_command(stream, context_id, &command, config.max_pdu_length, timeout).await?;
    if let Some(bytes) = response_bytes {
        send_data(stream, context_id, &bytes, config.max_pdu_length, timeout).await?;
    }
    Ok(())
}

pub(crate) fn n_service_result(
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    context_id: u8,
    sop_class: &str,
    sop_instance: &str,
    data: &[u8],
    kind: &NRequestKind,
) -> std::result::Result<(u16, Option<DataSet>), u16> {
    let context = accepted
        .iter()
        .find(|context| context.id == context_id)
        .ok_or(dimse::STATUS_CANNOT_UNDERSTAND)?;
    if context.abstract_syntax != sop_class {
        return Err(dimse::STATUS_SOP_CLASS_NOT_SUPPORTED);
    }
    let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let dataset =
        DataSet::read(data, transfer_syntax).map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let response = match kind {
        NRequestKind::Create => handler.n_create(NCreateRequest {
            sop_class,
            sop_instance,
            dataset: &dataset,
        }),
        NRequestKind::Set => handler.n_set(NSetRequest {
            sop_class,
            sop_instance,
            dataset: &dataset,
        }),
        NRequestKind::Get(identifiers) => handler.n_get(NGetRequest {
            sop_class,
            sop_instance,
            attribute_identifiers: identifiers.as_deref(),
        }),
        NRequestKind::Delete => handler
            .n_delete(NDeleteRequest {
                sop_class,
                sop_instance,
            })
            .map(|status| NResponse {
                status,
                dataset: None,
            }),
        NRequestKind::EventReport(event_type) => handler.n_event_report(NEventReportRequest {
            sop_class,
            sop_instance,
            event_type: *event_type,
            dataset: &dataset,
        }),
        NRequestKind::Action(action_type) => handler.n_action(NActionRequest {
            sop_class,
            sop_instance,
            action_type: *action_type,
            dataset: &dataset,
        }),
    };
    match response {
        Ok(response) => Ok((response.status, response.dataset)),
        Err(_) => Err(dimse::STATUS_CANNOT_UNDERSTAND),
    }
}
