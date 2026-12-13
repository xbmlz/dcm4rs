//! The provider association loop shared by every service.

use super::*;

pub(crate) fn serve_connection(
    stream: &mut Stream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
) -> Result<()> {
    let request = match read_pdu(stream)? {
        Pdu::AssociateRequest(request) => request,
        other => {
            return Err(Error::Pdu(format!(
                "expected an A-ASSOCIATE-RQ, got {other:?}"
            )))
        }
    };
    let (response, accepted) = protocol::accept_association(&request, config, handler);
    write_pdu(stream, &response)?;
    if let Pdu::AssociateReject {
        result,
        source,
        reason,
    } = response
    {
        return Err(Error::Rejected {
            result,
            source,
            reason,
        });
    }
    // The AC has already been written, so narrowing `max_pdu_length` now only limits how large a
    // PDU this provider sends: it must not exceed what the requestor said it can receive.
    let mut config = config.clone();
    config.max_pdu_length =
        protocol::sending_pdu_length(request.max_pdu_length, config.max_pdu_length) as u32;
    serve_commands(stream, &config, &accepted, handler)
}

pub(crate) fn serve_commands(
    stream: &mut Stream,
    config: &ScpConfig,
    accepted: &[AcceptedContext],
    handler: &dyn ScpHandler,
) -> Result<()> {
    let mut next_message_id = 1u16;
    loop {
        match read_pdu(stream)? {
            Pdu::PData(pdvs) => {
                let (command, context_id) = read_command_pdvs(stream, pdvs)?;
                match dimse::parse_command(&command)? {
                    Command::Echo { message_id } => {
                        let is_verification = accepted.iter().any(|context| {
                            context.id == context_id
                                && context.abstract_syntax == dimse::VERIFICATION_SOP_CLASS
                        });
                        if !is_verification {
                            return Err(Error::Dimse(format!(
                                "C-ECHO on context {context_id} is not Verification"
                            )));
                        }
                        let response = dimse::echo_response(message_id)?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::Store {
                        message_id,
                        sop_class,
                        sop_instance,
                        has_data,
                    } => {
                        let data = if has_data {
                            read_data(stream)?
                        } else {
                            Vec::new()
                        };
                        let status = match accepted.iter().find(|context| context.id == context_id)
                        {
                            None => dimse::STATUS_CANNOT_UNDERSTAND,
                            Some(context) if context.abstract_syntax != sop_class => {
                                dimse::STATUS_SOP_CLASS_NOT_SUPPORTED
                            }
                            Some(_) if !has_data => dimse::STATUS_CANNOT_UNDERSTAND,
                            Some(context) => {
                                let request = StoreRequest {
                                    sop_class: &sop_class,
                                    sop_instance: &sop_instance,
                                    transfer_syntax: &context.transfer_syntax,
                                    data: &data,
                                };
                                match handler.store(request) {
                                    Ok(response) => response.status,
                                    Err(_) => dimse::STATUS_CANNOT_UNDERSTAND,
                                }
                            }
                        };
                        let response =
                            dimse::store_response(&sop_class, &sop_instance, message_id, status)?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::Find {
                        message_id,
                        sop_class,
                        has_data,
                    } => {
                        let status = handle_find(
                            stream,
                            config,
                            handler,
                            accepted,
                            dimse::RequestInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                has_data,
                            },
                        )?;
                        let response = dimse::find_response(&sop_class, message_id, status, false)?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::Get {
                        message_id,
                        sop_class,
                        has_data,
                    } => {
                        let result = handle_get(
                            stream,
                            config,
                            handler,
                            accepted,
                            dimse::RequestInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                has_data,
                            },
                            &mut next_message_id,
                        )?;
                        let response = dimse::get_response(
                            &sop_class,
                            message_id,
                            result.status,
                            result.completed,
                            result.failed,
                            result.warning,
                        )?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::Move {
                        message_id,
                        sop_class,
                        destination,
                        has_data,
                    } => {
                        let result = handle_move(
                            stream,
                            config,
                            handler,
                            accepted,
                            dimse::MoveInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                destination: &destination,
                                has_data,
                            },
                        )?;
                        let response = dimse::move_response(
                            &sop_class,
                            message_id,
                            result.status,
                            result.completed,
                            result.failed,
                            result.warning,
                        )?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::NAction {
                        message_id,
                        sop_class,
                        sop_instance,
                        action_type,
                        has_data,
                    } => {
                        if sop_class == protocol::STORAGE_COMMITMENT_PUSH_MODEL
                            && action_type == dimse::ACTION_TYPE_STORAGE_COMMITMENT_REQUEST
                        {
                            handle_storage_commitment(
                                stream,
                                config,
                                handler,
                                accepted,
                                StorageAction {
                                    context_id,
                                    message_id,
                                    sop_class: &sop_class,
                                    sop_instance: &sop_instance,
                                    has_data,
                                },
                                &mut next_message_id,
                            )?;
                        } else {
                            handle_n_request(
                                stream,
                                config,
                                handler,
                                accepted,
                                NRequest {
                                    context_id,
                                    message_id,
                                    sop_class: &sop_class,
                                    sop_instance: &sop_instance,
                                    has_data,
                                    kind: NRequestKind::Action(action_type),
                                },
                            )?;
                        }
                    }
                    Command::NEventReport {
                        message_id,
                        sop_class,
                        sop_instance,
                        event_type,
                        has_data,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data,
                                kind: NRequestKind::EventReport(event_type),
                            },
                        )?;
                    }
                    Command::NCreate {
                        message_id,
                        sop_class,
                        sop_instance,
                        has_data,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data,
                                kind: NRequestKind::Create,
                            },
                        )?;
                    }
                    Command::NSet {
                        message_id,
                        sop_class,
                        sop_instance,
                        has_data,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data,
                                kind: NRequestKind::Set,
                            },
                        )?;
                    }
                    Command::NGet {
                        message_id,
                        sop_class,
                        sop_instance,
                        attribute_identifiers,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data: false,
                                kind: NRequestKind::Get(attribute_identifiers),
                            },
                        )?;
                    }
                    Command::NDelete {
                        message_id,
                        sop_class,
                        sop_instance,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data: false,
                                kind: NRequestKind::Delete,
                            },
                        )?;
                    }
                    Command::Cancel { message_id } => {
                        // A C-CANCEL for an operation that is not being processed is ignored
                        // (PS3.7 9.3.2.3.4). A C-CANCEL during a C-FIND is read by that operation.
                        let _ = message_id;
                    }
                    Command::Unsupported { field } => {
                        return Err(Error::Dimse(format!(
                            "unsupported command field 0x{field:04X}"
                        )))
                    }
                }
            }
            Pdu::ReleaseRequest => {
                write_pdu(stream, &Pdu::ReleaseResponse)?;
                return Ok(());
            }
            Pdu::Abort { .. } => return Ok(()),
            other => {
                return Err(Error::Pdu(format!(
                    "unexpected PDU during an association: {other:?}"
                )))
            }
        }
    }
}
