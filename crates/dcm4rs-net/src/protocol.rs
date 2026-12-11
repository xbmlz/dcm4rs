//! Transport-independent association negotiation, Verification and C-STORE helpers.

use std::net::SocketAddr;
use std::time::Duration;

use dcm4rs::{DataSet, TransferSyntax};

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

/// Configuration for a DIMSE provider.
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

/// A presentation context proposed by a requestor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextProposal {
    /// Identifier within the association; odd values are conventional for proposals.
    pub id: u8,
    /// Abstract syntax (SOP Class UID).
    pub abstract_syntax: String,
    /// Transfer syntaxes the requestor accepts, in preference order.
    pub transfer_syntaxes: Vec<String>,
}

impl ContextProposal {
    /// Build a proposal from string literals.
    pub fn new(id: u8, abstract_syntax: impl Into<String>, transfer_syntaxes: &[&str]) -> Self {
        Self {
            id,
            abstract_syntax: abstract_syntax.into(),
            transfer_syntaxes: transfer_syntaxes
                .iter()
                .map(|syntax| (*syntax).to_owned())
                .collect(),
        }
    }
}

/// A presentation context accepted by the peer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptedContext {
    /// Identifier assigned in the association.
    pub id: u8,
    /// Abstract syntax (SOP Class UID).
    pub abstract_syntax: String,
    /// Transfer syntax the peer accepted.
    pub transfer_syntax: String,
}

/// A C-STORE request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct StoreRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// SOP Instance UID from the command set.
    pub sop_instance: &'a str,
    /// Transfer syntax negotiated for the presentation context.
    pub transfer_syntax: &'a str,
    /// The encoded data set, in `transfer_syntax`.
    pub data: &'a [u8],
}

/// A C-FIND request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct FindRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The parsed identifier data set.
    pub query: &'a DataSet,
}

/// A C-GET request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct GetRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The parsed identifier data set.
    pub query: &'a DataSet,
}

/// A C-MOVE request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct MoveRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The parsed identifier data set.
    pub query: &'a DataSet,
    /// The Move Destination AE title from the command set.
    pub destination: &'a str,
}

/// One instance a [`ScpHandler`] returns for a C-GET or C-MOVE.
#[derive(Clone, Debug)]
pub struct GetInstance {
    /// SOP Class UID of the instance.
    pub sop_class: String,
    /// SOP Instance UID of the instance.
    pub sop_instance: String,
    /// The instance data set; it is encoded in the accepted transfer syntax before sending.
    pub data: DataSet,
}

/// The final status and sub-operation counts of a C-GET.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GetResult {
    /// DIMSE status (PS3.7 C.4); `0x0000` is success.
    pub status: u16,
    /// Instances stored successfully.
    pub completed: u16,
    /// Instances that could not be stored.
    pub failed: u16,
    /// Instances stored with a warning.
    pub warning: u16,
}

impl GetResult {
    /// Whether the status is success.
    pub fn is_success(&self) -> bool {
        self.status == dimse::STATUS_SUCCESS
    }
}

/// The final status and sub-operation counts of a C-MOVE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveResult {
    /// DIMSE status (PS3.7 C.4); `0x0000` is success and `0xA801` means the destination is
    /// unknown.
    pub status: u16,
    /// Instances stored successfully.
    pub completed: u16,
    /// Instances that could not be stored.
    pub failed: u16,
    /// Instances stored with a warning.
    pub warning: u16,
}

impl MoveResult {
    /// Whether the status is success.
    pub fn is_success(&self) -> bool {
        self.status == dimse::STATUS_SUCCESS
    }
}

/// The status a [`ScpHandler`] returns for a C-STORE request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreResponse {
    /// DIMSE status (PS3.7 C.4); `0x0000` is success.
    pub status: u16,
}

impl StoreResponse {
    /// A successful response (`0x0000`).
    pub fn success() -> Self {
        Self {
            status: dimse::STATUS_SUCCESS,
        }
    }

    /// A failure response with an explicit status.
    pub fn failure(status: u16) -> Self {
        Self { status }
    }

    /// Whether the status is success.
    pub fn is_success(&self) -> bool {
        self.status == dimse::STATUS_SUCCESS
    }
}

/// The services a provider accepts and handles on an association.
pub trait ScpHandler: Send + Sync {
    /// Whether this abstract syntax is supported at all.
    fn supports_abstract(&self, abstract_syntax: &str) -> bool;

    /// Whether this abstract syntax is supported with this transfer syntax.
    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool;

    /// Handle a C-STORE request. The default reports that C-STORE is unsupported.
    fn store(&self, request: StoreRequest<'_>) -> Result<StoreResponse> {
        let _ = request;
        Err(Error::Dimse("C-STORE is not supported".to_owned()))
    }

    /// Handle a C-FIND request and return the matching data sets. The default rejects it.
    fn find(&self, request: FindRequest<'_>) -> Result<Vec<DataSet>> {
        let _ = request;
        Err(Error::Dimse("C-FIND is not supported".to_owned()))
    }

    /// Handle a C-GET request and return the instances to store. The default rejects it.
    fn get(&self, request: GetRequest<'_>) -> Result<Vec<GetInstance>> {
        let _ = request;
        Err(Error::Dimse("C-GET is not supported".to_owned()))
    }

    /// Resolve a Move Destination AE title to the address the provider connects to. The default
    /// reports the destination as unknown, which becomes a `0xA801` response.
    fn move_destination(&self, ae: &str) -> Option<SocketAddr> {
        let _ = ae;
        None
    }

    /// Handle a C-MOVE request and return the instances to send to the destination. The default
    /// rejects it.
    fn move_instances(&self, request: MoveRequest<'_>) -> Result<Vec<GetInstance>> {
        let _ = request;
        Err(Error::Dimse("C-MOVE is not supported".to_owned()))
    }
}

impl ScpHandler for () {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == dimse::VERIFICATION_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax)
            && SUPPORTED_TRANSFER_SYNTAXES.contains(&transfer_syntax)
    }
}

/// Resolve a negotiated transfer syntax for uncompressed data sets.
pub(crate) fn parse_transfer_syntax(uid: &str) -> Result<TransferSyntax> {
    let syntax = TransferSyntax::from_uid(uid)
        .ok_or_else(|| Error::Dimse(format!("unknown transfer syntax {uid}")))?;
    match syntax {
        TransferSyntax::ExplicitVrLittleEndian | TransferSyntax::ImplicitVrLittleEndian => {
            Ok(syntax)
        }
        _ => Err(Error::Dimse(
            "only uncompressed little-endian data sets are supported".to_owned(),
        )),
    }
}

/// The default Verification presentation context.
pub(crate) fn verification_context() -> ContextProposal {
    ContextProposal::new(
        CONTEXT_ID,
        dimse::VERIFICATION_SOP_CLASS,
        &SUPPORTED_TRANSFER_SYNTAXES,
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
        max_pdu_length: MAX_PDU_LENGTH,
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
                accepted_contexts.push(AcceptedContext {
                    id: proposed.id,
                    abstract_syntax: proposed.abstract_syntax.clone(),
                    transfer_syntax: syntax.clone(),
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

    let accept = Pdu::AssociateAccept(Associate {
        called_ae: request.called_ae.clone(),
        calling_ae: request.calling_ae.clone(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: contexts,
        max_pdu_length: config.max_pdu_length,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    });
    (accept, accepted_contexts)
}

/// Validate the peer's response and extract every accepted context.
pub(crate) fn negotiate_contexts(
    pdu: Pdu,
    proposals: &[ContextProposal],
) -> Result<(Vec<AcceptedContext>, usize)> {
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
                contexts.push(AcceptedContext {
                    id: context.id,
                    abstract_syntax: proposal.abstract_syntax.clone(),
                    transfer_syntax,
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
            Ok((contexts, max_pdu_length))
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

/// Split a data set into PDVs that each fit one PDU.
pub(crate) fn data_pdvs(data: &[u8], max_pdu_length: usize, context_id: u8) -> Vec<Pdv> {
    let chunk = max_pdu_length.saturating_sub(12).max(1);
    if data.is_empty() {
        return vec![Pdv {
            context_id,
            command: false,
            last: true,
            data: Vec::new(),
        }];
    }
    let mut pdvs = Vec::new();
    let mut offset = 0;
    while offset < data.len() {
        let end = (offset + chunk).min(data.len());
        pdvs.push(Pdv {
            context_id,
            command: false,
            last: end == data.len(),
            data: data[offset..end].to_vec(),
        });
        offset = end;
    }
    pdvs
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
        match accept_association(&request, &ScpConfig::default(), &()).0 {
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
        match accept_association(&request, &ScpConfig::default(), &()).0 {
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
        match accept_association(&request, &ScpConfig::default(), &()).0 {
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
        match accept_association(&request, &ScpConfig::default(), &()).0 {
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
        let proposals = [verification_context()];
        assert!(matches!(
            negotiate_contexts(rejection, &proposals),
            Err(Error::Rejected { .. })
        ));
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
        let proposals = [verification_context()];
        let (contexts, max_pdu_length) = negotiate_contexts(accept, &proposals).expect("accept");
        assert_eq!(contexts.len(), 1);
        assert_eq!(contexts[0].transfer_syntax, "1.2.840.10008.1.2.1");
        assert_eq!(max_pdu_length, 4096);
    }

    #[test]
    fn command_pdvs_marks_the_last_fragment() {
        let pdvs = command_pdvs(&[1, 2, 3, 4, 5], 20, CONTEXT_ID).expect("pdvs");
        assert_eq!(pdvs.len(), 1);
        assert!(pdvs[0].last);
        assert!(pdvs[0].command);
    }
}

#[cfg(test)]
mod extra_tests {
    use super::*;

    #[test]
    fn data_pdvs_split_and_mark_the_last_fragment() {
        let pdvs = data_pdvs(&[1, 2, 3, 4, 5], 20, CONTEXT_ID);
        assert_eq!(pdvs.len(), 1);
        assert!(!pdvs[0].command);
        assert!(pdvs[0].last);

        let pdvs = data_pdvs(&[1, 2, 3, 4, 5], 14, CONTEXT_ID);
        assert_eq!(pdvs.len(), 3);
        assert!(!pdvs[0].last);
        assert!(!pdvs[1].last);
        assert!(pdvs[2].last);
    }

    #[test]
    fn empty_data_has_one_last_pdv() {
        let pdvs = data_pdvs(&[], 20, CONTEXT_ID);
        assert_eq!(pdvs.len(), 1);
        assert!(pdvs[0].last);
        assert!(pdvs[0].data.is_empty());
    }

    #[test]
    fn the_default_handler_rejects_store() {
        let request = StoreRequest {
            sop_class: "1.2.3",
            sop_instance: "1.2.3.4",
            transfer_syntax: SUPPORTED_TRANSFER_SYNTAXES[0],
            data: &[],
        };
        assert!(matches!(
            ScpHandler::store(&(), request),
            Err(Error::Dimse(_))
        ));
    }

    #[test]
    fn negotiate_contexts_rejects_an_unknown_context() {
        let accept = Pdu::AssociateAccept(Associate {
            called_ae: "DCM4RS_SCP".to_owned(),
            calling_ae: "DCM4RS_SCU".to_owned(),
            application_context: APPLICATION_CONTEXT.to_owned(),
            presentation_contexts: vec![PresentationContext {
                id: 9,
                abstract_syntax: String::new(),
                transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
                result: CONTEXT_ACCEPTED,
            }],
            max_pdu_length: MAX_PDU_LENGTH,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        });
        let proposals = [verification_context()];
        assert!(matches!(
            negotiate_contexts(accept, &proposals),
            Err(Error::Pdu(_))
        ));
    }

    #[test]
    fn the_default_get_is_rejected() {
        let query = DataSet::new();
        let error = ()
            .get(GetRequest {
                sop_class: "1.2.3",
                query: &query,
            })
            .unwrap_err();
        assert!(matches!(error, Error::Dimse(message) if message.contains("C-GET")));
    }

    #[test]
    fn the_default_move_is_rejected() {
        let query = DataSet::new();
        let error = ()
            .move_instances(MoveRequest {
                sop_class: "1.2.3",
                query: &query,
                destination: "DESTINATION",
            })
            .unwrap_err();
        assert!(matches!(error, Error::Dimse(message) if message.contains("C-MOVE")));
    }

    #[test]
    fn the_default_move_destination_is_unknown() {
        assert!(().move_destination("DESTINATION").is_none());
    }

    #[test]
    fn a_failed_get_result_is_not_success() {
        let result = GetResult {
            status: 0xC000,
            completed: 0,
            failed: 1,
            warning: 0,
        };
        assert!(!result.is_success());
    }
}
