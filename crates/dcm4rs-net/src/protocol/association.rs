//! A-ASSOCIATE-RQ/AC construction and presentation context negotiation.

use super::*;
/// The default Verification presentation context.
pub(crate) fn verification_context() -> ContextProposal {
    ContextProposal::new(
        CONTEXT_ID,
        dimse::VERIFICATION_SOP_CLASS,
        SUPPORTED_TRANSFER_SYNTAXES,
    )
}

/// Build the A-ASSOCIATE-RQ for a set of presentation contexts.
pub(crate) fn associate_request_with_contexts(
    config: &ScuConfig,
    contexts: &[ContextProposal],
) -> Pdu {
    Pdu::AssociateRequest(Associate {
        called_ae: config.called_ae.clone(),
        calling_ae: config.calling_ae.clone(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: contexts
            .iter()
            .map(|context| PresentationContext {
                id: context.id,
                abstract_syntax: context.abstract_syntax.clone(),
                transfer_syntaxes: context.transfer_syntaxes.clone(),
                result: 0,
            })
            .collect(),
        role_selections: contexts
            .iter()
            .filter(|context| context.scp_role || !context.scu_role)
            .map(|context| RoleSelection {
                abstract_syntax: context.abstract_syntax.clone(),
                scu: context.scu_role,
                scp: context.scp_role,
            })
            .collect(),
        async_operations_window: config.async_operations_window.map(|window| PduAsyncWindow {
            invoked: window.invoked,
            performed: window.performed,
        }),
        sop_class_extended: config
            .sop_class_extended
            .iter()
            .map(|extended| PduSopClassExtended {
                sop_class: extended.sop_class.clone(),
                information: extended.information.clone(),
            })
            .collect(),
        user_identity: config
            .user_identity
            .as_ref()
            .map(|identity| PduUserIdentity {
                identity_type: identity.identity_type,
                positive_response_requested: identity.positive_response_requested,
                primary: identity.primary.clone(),
                secondary: identity.secondary.clone(),
            }),
        user_identity_response: None,
        max_pdu_length: config.max_pdu_length,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    })
}

/// Answer an A-ASSOCIATE-RQ with an accept or a reject.
///
/// The returned contexts are the ones the handler accepted, which the provider then uses to
/// interpret P-DATA-TF PDVs.
pub(crate) fn accept_association(
    request: &Associate,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
) -> (Pdu, Vec<AcceptedContext>) {
    if request.application_context != APPLICATION_CONTEXT {
        return (
            Pdu::AssociateReject {
                result: REJECTED_PERMANENT,
                source: SOURCE_UL_SERVICE_USER,
                reason: REASON_APPLICATION_CONTEXT_NOT_SUPPORTED,
            },
            Vec::new(),
        );
    }

    let mut contexts = Vec::new();
    let mut accepted_contexts = Vec::new();
    let mut role_selections = Vec::new();
    for proposed in &request.presentation_contexts {
        let abstract_supported = handler.supports_abstract(&proposed.abstract_syntax);
        let accepted_transfer_syntax = if abstract_supported {
            proposed
                .transfer_syntaxes
                .iter()
                .find(|syntax| {
                    SUPPORTED_TRANSFER_SYNTAXES.contains(&syntax.as_str())
                        && handler.supports(&proposed.abstract_syntax, syntax)
                })
                .cloned()
        } else {
            None
        };
        let (result, transfer_syntaxes) = match accepted_transfer_syntax {
            Some(syntax) => {
                let granted = request
                    .role_selections
                    .iter()
                    .find(|role| role.abstract_syntax == proposed.abstract_syntax)
                    .map(|role| RoleSelection {
                        abstract_syntax: proposed.abstract_syntax.clone(),
                        scu: role.scu,
                        scp: role.scp && handler.supports_scu_role(&proposed.abstract_syntax),
                    });
                let (scu_role, scp_role) = match &granted {
                    Some(granted) => (granted.scu, granted.scp),
                    None => (true, false),
                };
                if let Some(granted) = granted {
                    role_selections.push(granted);
                }
                accepted_contexts.push(AcceptedContext {
                    id: proposed.id,
                    abstract_syntax: proposed.abstract_syntax.clone(),
                    transfer_syntax: syntax.clone(),
                    scu_role,
                    scp_role,
                });
                (CONTEXT_ACCEPTED, vec![syntax])
            }
            None if !abstract_supported => (CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED, Vec::new()),
            None => (CONTEXT_TRANSFER_SYNTAXES_NOT_SUPPORTED, Vec::new()),
        };
        contexts.push(PresentationContext {
            id: proposed.id,
            abstract_syntax: proposed.abstract_syntax.clone(),
            transfer_syntaxes,
            result,
        });
    }

    let user_identity_response = request.user_identity.as_ref().map(|identity| {
        let answer = handler
            .user_identity(UserIdentityRequest {
                identity_type: identity.identity_type,
                positive_response_requested: identity.positive_response_requested,
                primary: &identity.primary,
                secondary: &identity.secondary,
            })
            .unwrap_or_else(|_| UserIdentityResponse {
                positive: false,
                reason: 2,
                response: Vec::new(),
            });
        PduUserIdentityResponse {
            positive: answer.positive,
            reason: answer.reason,
            response: answer.response,
        }
    });

    let async_operations_window = handler
        .async_operations_window(request.async_operations_window.map(|window| {
            AsyncOperationsWindow {
                invoked: window.invoked,
                performed: window.performed,
            }
        }))
        .map(|window| PduAsyncWindow {
            invoked: window.invoked,
            performed: window.performed,
        });
    let mut sop_class_extended = Vec::new();
    for extended in &request.sop_class_extended {
        if let Some(information) =
            handler.sop_class_extended(&extended.sop_class, &extended.information)
        {
            sop_class_extended.push(PduSopClassExtended {
                sop_class: extended.sop_class.clone(),
                information,
            });
        }
    }

    let accept = Pdu::AssociateAccept(Associate {
        called_ae: request.called_ae.clone(),
        calling_ae: request.calling_ae.clone(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: contexts,
        role_selections,
        async_operations_window,
        sop_class_extended,
        user_identity: None,
        user_identity_response,
        max_pdu_length: config.max_pdu_length,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    });
    (accept, accepted_contexts)
}

/// Validate the peer's response and extract every accepted context.
pub(crate) fn negotiate_contexts(pdu: Pdu, proposals: &[ContextProposal]) -> Result<Negotiation> {
    match pdu {
        Pdu::AssociateAccept(accept) => {
            let mut contexts = Vec::new();
            for context in &accept.presentation_contexts {
                if context.result != CONTEXT_ACCEPTED {
                    continue;
                }
                let proposal = proposals
                    .iter()
                    .find(|proposal| proposal.id == context.id)
                    .ok_or_else(|| {
                        Error::Pdu(format!(
                            "the accept names an unknown presentation context {}",
                            context.id
                        ))
                    })?;
                let transfer_syntax =
                    context.transfer_syntaxes.first().cloned().ok_or_else(|| {
                        Error::Pdu("the accepted context names no transfer syntax".to_owned())
                    })?;
                let (scu_role, scp_role) = accept
                    .role_selections
                    .iter()
                    .find(|role| role.abstract_syntax == proposal.abstract_syntax)
                    .map(|role| (role.scu, role.scp))
                    .unwrap_or((true, false));
                contexts.push(AcceptedContext {
                    id: context.id,
                    abstract_syntax: proposal.abstract_syntax.clone(),
                    transfer_syntax,
                    scu_role,
                    scp_role,
                });
            }
            if contexts.is_empty() {
                return Err(Error::Dimse(
                    "the peer accepted no presentation context".to_owned(),
                ));
            }
            let max_pdu_length = if accept.max_pdu_length == 0 {
                MAX_PDU_LENGTH as usize
            } else {
                (accept.max_pdu_length as usize).min(MAX_PDU_LENGTH as usize)
            };
            let user_identity_response =
                accept
                    .user_identity_response
                    .as_ref()
                    .map(|response| UserIdentityResponse {
                        positive: response.positive,
                        reason: response.reason,
                        response: response.response.clone(),
                    });
            Ok(Negotiation {
                contexts,
                max_pdu_length,
                async_operations_window: accept.async_operations_window.map(|window| {
                    AsyncOperationsWindow {
                        invoked: window.invoked,
                        performed: window.performed,
                    }
                }),
                sop_class_extended: accept
                    .sop_class_extended
                    .iter()
                    .map(|extended| SopClassExtendedNegotiation {
                        sop_class: extended.sop_class.clone(),
                        information: extended.information.clone(),
                    })
                    .collect(),
                user_identity_response,
            })
        }
        Pdu::AssociateReject {
            result,
            source,
            reason,
        } => Err(Error::Rejected {
            result,
            source,
            reason,
        }),
        other => Err(Error::Pdu(format!(
            "expected an A-ASSOCIATE-AC, got {other:?}"
        ))),
    }
}

/// The largest PDU an SCP may send: what the requestor advertised it can receive in
/// A-ASSOCIATE-RQ (PS3.8 9.3.2.3), limited by the provider's own configuration. A requestor
/// maximum of zero means no maximum.
pub(crate) fn sending_pdu_length(request_max: u32, own_max: u32) -> usize {
    let limit = if request_max == 0 {
        own_max
    } else {
        request_max.min(own_max)
    };
    limit as usize
}
