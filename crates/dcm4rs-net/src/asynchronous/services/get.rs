//! C-GET on the provider side.

use super::*;

pub(crate) async fn handle_get(
    stream: &mut AsyncStream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    invocation: dimse::RequestInvocation<'_>,
    next_message_id: &mut u16,
    timeout: Option<Duration>,
) -> Result<GetResult> {
    let dimse::RequestInvocation {
        context_id,
        message_id,
        sop_class,
        has_data,
    } = invocation;
    let context = match accepted.iter().find(|context| context.id == context_id) {
        Some(context) if context.abstract_syntax == sop_class => context,
        Some(_) => {
            return Ok(GetResult {
                status: dimse::STATUS_SOP_CLASS_NOT_SUPPORTED,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
        None => {
            return Ok(GetResult {
                status: dimse::STATUS_CANNOT_UNDERSTAND,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };
    let transfer_syntax = match protocol::parse_transfer_syntax(&context.transfer_syntax) {
        Ok(syntax) => syntax,
        Err(_) => {
            return Ok(GetResult {
                status: dimse::STATUS_CANNOT_UNDERSTAND,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };
    let query = if has_data {
        let data = read_data(stream, timeout).await?;
        match DataSet::read(&data, transfer_syntax) {
            Ok(query) => query,
            Err(_) => {
                return Ok(GetResult {
                    status: dimse::STATUS_CANNOT_UNDERSTAND,
                    completed: 0,
                    failed: 0,
                    warning: 0,
                })
            }
        }
    } else {
        DataSet::new()
    };

    let instances = match handler.get(GetRequest {
        sop_class,
        query: &query,
    }) {
        Ok(instances) => instances,
        Err(_) => {
            return Ok(GetResult {
                status: dimse::STATUS_CANNOT_UNDERSTAND,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };

    let mut result = GetResult {
        status: dimse::STATUS_SUCCESS,
        completed: 0,
        failed: 0,
        warning: 0,
    };
    let mut cancelled = false;
    for instance in instances {
        if cancelled || poll_cancel(stream, message_id, timeout).await? {
            result.status = dimse::STATUS_CANCEL;
            return Ok(result);
        }
        let (store_context, store_syntax) = match accepted.iter().find_map(|context| {
            if context.abstract_syntax != instance.sop_class {
                return None;
            }
            protocol::parse_transfer_syntax(&context.transfer_syntax)
                .ok()
                .map(|syntax| (context, syntax))
        }) {
            Some(pair) => pair,
            None => {
                result.failed = result.failed.saturating_add(1);
                continue;
            }
        };
        let data = match protocol::encode_dataset(&instance.data, store_syntax) {
            Ok(data) => data,
            Err(_) => {
                result.failed = result.failed.saturating_add(1);
                continue;
            }
        };
        let store_message_id = take_message_id(next_message_id);
        let command = dimse::store_request(
            &instance.sop_class,
            &instance.sop_instance,
            store_message_id,
        )?;
        send_command(
            stream,
            store_context.id,
            &command,
            config.max_pdu_length,
            timeout,
        )
        .await?;
        send_data(
            stream,
            store_context.id,
            &data,
            config.max_pdu_length,
            timeout,
        )
        .await?;

        let status = loop {
            match read_pdu(stream, timeout).await? {
                Pdu::PData(pdvs) => {
                    let (command, response_context) =
                        read_command_pdvs(stream, pdvs, timeout).await?;
                    match dimse::parse_command(&command)? {
                        Command::Cancel {
                            message_id: cancelled_id,
                        } if cancelled_id == message_id => {
                            cancelled = true;
                        }
                        _ => {
                            if response_context != store_context.id {
                                return Err(Error::Dimse(format!(
                                    "C-STORE-RSP on context {response_context}, expected {}",
                                    store_context.id
                                )));
                            }
                            break dimse::check_store_response(&command, store_message_id)?;
                        }
                    }
                }
                Pdu::ReleaseRequest => {
                    let _ = write_pdu(stream, &Pdu::ReleaseResponse, timeout).await;
                    return Err(Error::Dimse(
                        "the peer released the association during a request".to_owned(),
                    ));
                }
                Pdu::Abort { source, reason } => {
                    return Err(Error::Dimse(format!(
                        "the peer aborted (source {source}, reason {reason})"
                    )))
                }
                other => {
                    return Err(Error::Pdu(format!(
                        "unexpected PDU during C-GET: {other:?}"
                    )))
                }
            }
        };
        match dimse::store_outcome(status) {
            dimse::StoreOutcome::Success => result.completed = result.completed.saturating_add(1),
            dimse::StoreOutcome::Warning => result.warning = result.warning.saturating_add(1),
            dimse::StoreOutcome::Failure => result.failed = result.failed.saturating_add(1),
        }
    }

    if cancelled {
        result.status = dimse::STATUS_CANCEL;
        return Ok(result);
    }

    result.status = if result.failed > 0 {
        dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS
    } else if result.warning > 0 {
        dimse::STATUS_WARNING
    } else {
        dimse::STATUS_SUCCESS
    };
    Ok(result)
}
