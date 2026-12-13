//! The provider association loop shared by every service.

use super::*;

/// Wrap an accepted connection in TLS when the provider is configured for it.
pub(crate) async fn secure(stream: TcpStream, config: &ScpConfig) -> Result<AsyncStream> {
    #[cfg(feature = "tokio-tls")]
    if let Some(tls) = &config.tls {
        return Ok(AsyncStream::Server(Box::new(
            crate::tls::accept_async(stream, tls, config.timeout).await?,
        )));
    }
    let _ = config;
    Ok(AsyncStream::Plain(stream))
}

pub(crate) async fn serve_connection(
    stream: &mut AsyncStream,
    config: ScpConfig,
    handler: Arc<dyn ScpHandler>,
) -> Result<()> {
    let request = match read_pdu(stream, config.timeout).await? {
        Pdu::AssociateRequest(request) => request,
        other => {
            return Err(Error::Pdu(format!(
                "expected an A-ASSOCIATE-RQ, got {other:?}"
            )))
        }
    };
    let (response, accepted) = protocol::accept_association(&request, &config, handler.as_ref());
    write_pdu(stream, &response, config.timeout).await?;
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
    let mut config = config;
    config.max_pdu_length =
        protocol::sending_pdu_length(request.max_pdu_length, config.max_pdu_length) as u32;
    serve_commands(stream, config, &accepted, handler.as_ref()).await
}

pub(crate) async fn serve_commands(
    stream: &mut AsyncStream,
    config: ScpConfig,
    accepted: &[AcceptedContext],
    handler: &dyn ScpHandler,
) -> Result<()> {
    let mut next_message_id = 1u16;
    loop {
        match read_pdu(stream, config.timeout).await? {
            Pdu::PData(pdvs) => {
                let (command, context_id) = read_command_pdvs(stream, pdvs, config.timeout).await?;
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
                        send_command(
                            stream,
                            context_id,
                            &response,
                            config.max_pdu_length,
                            config.timeout,
                        )
                        .await?;
                    }
                    Command::Store {
                        message_id,
                        sop_class,
                        sop_instance,
                        has_data,
                    } => {
                        let data = if has_data {
                            read_data(stream, config.timeout).await?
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
                        send_command(
                            stream,
                            context_id,
                            &response,
                            config.max_pdu_length,
                            config.timeout,
                        )
                        .await?;
                    }
                    Command::Find {
                        message_id,
                        sop_class,
                        has_data,
                    } => {
                        let status = handle_find(
                            stream,
                            &config,
                            handler,
                            accepted,
                            dimse::RequestInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                has_data,
                            },
                            config.timeout,
                        )
                        .await?;
                        let response = dimse::find_response(&sop_class, message_id, status, false)?;
                        send_command(
                            stream,
                            context_id,
                            &response,
                            config.max_pdu_length,
                            config.timeout,
                        )
                        .await?;
                    }
                    Command::Get {
                        message_id,
                        sop_class,
                        has_data,
                    } => {
                        let result = handle_get(
                            stream,
                            &config,
                            handler,
                            accepted,
                            dimse::RequestInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                has_data,
                            },
                            &mut next_message_id,
                            config.timeout,
                        )
                        .await?;
                        let response = dimse::get_response(
                            &sop_class,
                            message_id,
                            result.status,
                            result.completed,
                            result.failed,
                            result.warning,
                        )?;
                        send_command(
                            stream,
                            context_id,
                            &response,
                            config.max_pdu_length,
                            config.timeout,
                        )
                        .await?;
                    }
                    Command::Move {
                        message_id,
                        sop_class,
                        destination,
                        has_data,
                    } => {
                        let result = handle_move(
                            stream,
                            &config,
                            handler,
                            accepted,
                            dimse::MoveInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                destination: &destination,
                                has_data,
                            },
                            config.timeout,
                        )
                        .await?;
                        let response = dimse::move_response(
                            &sop_class,
                            message_id,
                            result.status,
                            result.completed,
                            result.failed,
                            result.warning,
                        )?;
                        send_command(
                            stream,
                            context_id,
                            &response,
                            config.max_pdu_length,
                            config.timeout,
                        )
                        .await?;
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
                                &config,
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
                                config.timeout,
                            )
                            .await?;
                        } else {
                            handle_n_request(
                                stream,
                                &config,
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
                                config.timeout,
                            )
                            .await?;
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
                            &config,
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
                            config.timeout,
                        )
                        .await?;
                    }
                    Command::NCreate {
                        message_id,
                        sop_class,
                        sop_instance,
                        has_data,
                    } => {
                        handle_n_request(
                            stream,
                            &config,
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
                            config.timeout,
                        )
                        .await?;
                    }
                    Command::NSet {
                        message_id,
                        sop_class,
                        sop_instance,
                        has_data,
                    } => {
                        handle_n_request(
                            stream,
                            &config,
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
                            config.timeout,
                        )
                        .await?;
                    }
                    Command::NGet {
                        message_id,
                        sop_class,
                        sop_instance,
                        attribute_identifiers,
                    } => {
                        handle_n_request(
                            stream,
                            &config,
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
                            config.timeout,
                        )
                        .await?;
                    }
                    Command::NDelete {
                        message_id,
                        sop_class,
                        sop_instance,
                    } => {
                        handle_n_request(
                            stream,
                            &config,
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
                            config.timeout,
                        )
                        .await?;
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
                write_pdu(stream, &Pdu::ReleaseResponse, config.timeout).await?;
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
