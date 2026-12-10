//! Transport-independent association negotiation and Verification helpers.

use std::time::Duration;

use crate::dimse;
use crate::error::{Error, Result};
use crate::pdu::{Associate, Pdu, Pdv, PresentationContext};

pub(crate) const APPLICATION_CONTEXT: &str = "1.2.840.10008.3.1.1.1";
pub(crate) const IMPLEMENTATION_CLASS_UID: &str = "2.25.101434506383359568524238503030854870362";
pub(crate) const IMPLEMENTATION_VERSION: &str = "DCM4RS_NET_0.4";
pub(crate) const MAX_PDU_LENGTH: u32 = 16384;
pub(crate) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const CONTEXT_ID: u8 = 1;
pub(crate) const SUPPORTED_TRANSFER_SYNTAXES: [&str; 2] =
    ["1.2.840.10008.1.2.1", "1.2.840.10008.1.2"];

pub(crate) const CONTEXT_ACCEPTED: u8 = 0;
pub(crate) const CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED: u8 = 3;
pub(crate) const CONTEXT_TRANSFER_SYNTAXES_NOT_SUPPORTED: u8 = 4;

pub(crate) const REJECTED_PERMANENT: u8 = 1;
pub(crate) const SOURCE_UL_SERVICE_USER: u8 = 1;
pub(crate) const REASON_APPLICATION_CONTEXT_NOT_SUPPORTED: u8 = 7;

/// Configuration for a Verification requestor.
#[derive(Clone, Debug)]
pub struct ScuConfig {
    /// Calling AE title; at most 16 characters.
    pub calling_ae: String,
    /// Called AE title; at most 16 characters.
    pub called_ae: String,
    /// Socket read and write timeout; `None` waits forever.
    pub timeout: Option<Duration>,
}

impl Default for ScuConfig {
    fn default() -> Self {
        Self {
            calling_ae: "DCM4RS_SCU".to_owned(),
            called_ae: "ANY-SCP".to_owned(),
            timeout: Some(DEFAULT_TIMEOUT),
        }
    }
}

/// Configuration for a Verification provider.
#[derive(Clone, Debug)]
pub struct ScpConfig {
    /// Socket read and write timeout; `None` waits forever.
    pub timeout: Option<Duration>,
    /// Maximum PDU length advertised in the A-ASSOCIATE-AC user information.
    pub max_pdu_length: u32,
}

impl Default for ScpConfig {
    fn default() -> Self {
        Self {
            timeout: Some(DEFAULT_TIMEOUT),
            max_pdu_length: MAX_PDU_LENGTH,
        }
    }
}

/// Build the A-ASSOCIATE-RQ for the Verification context.
pub(crate) fn associate_request(config: &ScuConfig) -> Pdu {
    Pdu::AssociateRequest(Associate {
        called_ae: config.called_ae.clone(),
        calling_ae: config.calling_ae.clone(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: CONTEXT_ID,
            abstract_syntax: dimse::VERIFICATION_SOP_CLASS.to_owned(),
            transfer_syntaxes: SUPPORTED_TRANSFER_SYNTAXES
                .iter()
                .map(|syntax| (*syntax).to_owned())
                .collect(),
            result: 0,
        }],
        max_pdu_length: MAX_PDU_LENGTH,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    })
}

/// Answer an A-ASSOCIATE-RQ with an accept or a reject.
pub(crate) fn accept_association(request: &Associate, config: &ScpConfig) -> Pdu {
    if request.application_context != APPLICATION_CONTEXT {
        return Pdu::AssociateReject {
            result: REJECTED_PERMANENT,
            source: SOURCE_UL_SERVICE_USER,
            reason: REASON_APPLICATION_CONTEXT_NOT_SUPPORTED,
        };
    }

    let mut contexts = Vec::new();
    for proposed in &request.presentation_contexts {
        let accepted_transfer_syntax = if proposed.abstract_syntax == dimse::VERIFICATION_SOP_CLASS
        {
            proposed
                .transfer_syntaxes
                .iter()
                .find(|syntax| SUPPORTED_TRANSFER_SYNTAXES.contains(&syntax.as_str()))
                .cloned()
        } else {
            None
        };
        let (result, transfer_syntaxes) = match accepted_transfer_syntax {
            Some(syntax) => (CONTEXT_ACCEPTED, vec![syntax]),
            None if proposed.abstract_syntax != dimse::VERIFICATION_SOP_CLASS => {
                (CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED, Vec::new())
            }
            None => (CONTEXT_TRANSFER_SYNTAXES_NOT_SUPPORTED, Vec::new()),
        };
        contexts.push(PresentationContext {
            id: proposed.id,
            abstract_syntax: proposed.abstract_syntax.clone(),
            transfer_syntaxes,
            result,
        });
    }

    Pdu::AssociateAccept(Associate {
        called_ae: request.called_ae.clone(),
        calling_ae: request.calling_ae.clone(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: contexts,
        max_pdu_length: config.max_pdu_length,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    })
}

/// What a requestor keeps after the peer answers the association request.
pub(crate) struct Negotiated {
    pub(crate) transfer_syntax: String,
    pub(crate) max_pdu_length: usize,
}

/// Validate the peer's response and extract the accepted context.
pub(crate) fn negotiate(pdu: Pdu) -> Result<Negotiated> {
    match pdu {
        Pdu::AssociateAccept(accept) => {
            let context = accept
                .presentation_contexts
                .iter()
                .find(|context| context.id == CONTEXT_ID)
                .ok_or_else(|| {
                    Error::Pdu("the accept carries no presentation context".to_owned())
                })?;
            if context.result != CONTEXT_ACCEPTED {
                return Err(Error::Dimse(format!(
                    "the peer rejected presentation context {CONTEXT_ID} (result {})",
                    context.result
                )));
            }
            let transfer_syntax = context.transfer_syntaxes.first().cloned().ok_or_else(|| {
                Error::Pdu("the accepted context names no transfer syntax".to_owned())
            })?;
            let max_pdu_length = if accept.max_pdu_length == 0 {
                MAX_PDU_LENGTH as usize
            } else {
                (accept.max_pdu_length as usize).min(MAX_PDU_LENGTH as usize)
            };
            Ok(Negotiated {
                transfer_syntax,
                max_pdu_length,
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

/// Check a C-ECHO-RSP command set against the request.
pub(crate) fn check_echo_response(command: &[u8], message_id: u16) -> Result<()> {
    let set = dimse::decode(command)?;
    let field = set.u16(dimse::COMMAND_FIELD)?;
    if field != dimse::C_ECHO_RESPONSE {
        return Err(Error::Dimse(format!(
            "expected C-ECHO-RSP, got command field 0x{field:04X}"
        )));
    }
    let responded = set.u16(dimse::MESSAGE_ID_BEING_RESPONDED_TO)?;
    if responded != message_id {
        return Err(Error::Dimse(format!(
            "the response answers message {responded}, expected {message_id}"
        )));
    }
    let status = set.u16(dimse::STATUS)?;
    if status != dimse::STATUS_SUCCESS {
        return Err(Error::Dimse(format!(
            "C-ECHO failed with status 0x{status:04X}"
        )));
    }
    Ok(())
}

/// Split a command set into PDVs that each fit one PDU.
pub(crate) fn command_pdvs(
    command: &[u8],
    max_pdu_length: usize,
    context_id: u8,
) -> Result<Vec<Pdv>> {
    if command.is_empty() {
        return Err(Error::Dimse(
            "refusing to send an empty command set".to_owned(),
        ));
    }
    let chunk = max_pdu_length.saturating_sub(12).max(1);
    let mut pdvs = Vec::new();
    let mut offset = 0;
    while offset < command.len() {
        let end = (offset + chunk).min(command.len());
        pdvs.push(Pdv {
            context_id,
            command: true,
            last: end == command.len(),
            data: command[offset..end].to_vec(),
        });
        offset = end;
    }
    Ok(pdvs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(
        application_context: &str,
        abstract_syntax: &str,
        transfer_syntaxes: &[&str],
    ) -> Associate {
        Associate {
            called_ae: "DCM4RS_SCP".to_owned(),
            calling_ae: "DCM4RS_SCU".to_owned(),
            application_context: application_context.to_owned(),
            presentation_contexts: vec![PresentationContext {
                id: CONTEXT_ID,
                abstract_syntax: abstract_syntax.to_owned(),
                transfer_syntaxes: transfer_syntaxes
                    .iter()
                    .map(|syntax| (*syntax).to_owned())
                    .collect(),
                result: 0,
            }],
            max_pdu_length: MAX_PDU_LENGTH,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        }
    }

    #[test]
    fn a_wrong_application_context_is_rejected() {
        let request = request(
            "1.2.3",
            dimse::VERIFICATION_SOP_CLASS,
            &["1.2.840.10008.1.2.1"],
        );
        match accept_association(&request, &ScpConfig::default()) {
            Pdu::AssociateReject {
                result,
                source,
                reason,
            } => assert_eq!(
                (result, source, reason),
                (
                    REJECTED_PERMANENT,
                    SOURCE_UL_SERVICE_USER,
                    REASON_APPLICATION_CONTEXT_NOT_SUPPORTED
                )
            ),
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn an_unsupported_abstract_syntax_is_not_accepted() {
        let request = request(APPLICATION_CONTEXT, "1.2.3", &["1.2.840.10008.1.2.1"]);
        match accept_association(&request, &ScpConfig::default()) {
            Pdu::AssociateAccept(accept) => {
                assert_eq!(
                    accept.presentation_contexts[0].result,
                    CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED
                );
                assert!(accept.presentation_contexts[0].transfer_syntaxes.is_empty());
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn an_unsupported_transfer_syntax_is_not_accepted() {
        let request = request(
            APPLICATION_CONTEXT,
            dimse::VERIFICATION_SOP_CLASS,
            &["1.2.3"],
        );
        match accept_association(&request, &ScpConfig::default()) {
            Pdu::AssociateAccept(accept) => {
                assert_eq!(
                    accept.presentation_contexts[0].result,
                    CONTEXT_TRANSFER_SYNTAXES_NOT_SUPPORTED
                );
                assert!(accept.presentation_contexts[0].transfer_syntaxes.is_empty());
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn the_first_supported_transfer_syntax_is_accepted() {
        let request = request(
            APPLICATION_CONTEXT,
            dimse::VERIFICATION_SOP_CLASS,
            &["1.2.3", "1.2.840.10008.1.2"],
        );
        match accept_association(&request, &ScpConfig::default()) {
            Pdu::AssociateAccept(accept) => {
                assert_eq!(accept.presentation_contexts[0].result, CONTEXT_ACCEPTED);
                assert_eq!(
                    accept.presentation_contexts[0].transfer_syntaxes,
                    vec!["1.2.840.10008.1.2"]
                );
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn negotiate_reports_a_rejection() {
        let rejection = Pdu::AssociateReject {
            result: 1,
            source: 1,
            reason: 2,
        };
        assert!(matches!(negotiate(rejection), Err(Error::Rejected { .. })));
    }

    #[test]
    fn negotiate_accepts_the_context() {
        let accept = Pdu::AssociateAccept(Associate {
            called_ae: "DCM4RS_SCP".to_owned(),
            calling_ae: "DCM4RS_SCU".to_owned(),
            application_context: APPLICATION_CONTEXT.to_owned(),
            presentation_contexts: vec![PresentationContext {
                id: CONTEXT_ID,
                abstract_syntax: String::new(),
                transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
                result: CONTEXT_ACCEPTED,
            }],
            max_pdu_length: 4096,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        });
        let negotiated = negotiate(accept).expect("accept");
        assert_eq!(negotiated.transfer_syntax, "1.2.840.10008.1.2.1");
        assert_eq!(negotiated.max_pdu_length, 4096);
    }

    #[test]
    fn command_pdvs_marks_the_last_fragment() {
        let pdvs = command_pdvs(&[1, 2, 3, 4, 5], 20, CONTEXT_ID).expect("pdvs");
        assert_eq!(pdvs.len(), 1);
        assert!(pdvs[0].last);
        assert!(pdvs[0].command);
    }
}
