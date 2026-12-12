//! Transport-independent association negotiation and DIMSE service helpers.

use std::time::Duration;

use dcm4rs::{DataSet, DicomFile, Tag, TransferSyntax, Vr};

use crate::dimse;
use crate::error::{Error, Result};
use crate::pdu::{
    Associate, AsyncOperationsWindow as PduAsyncWindow, Pdu, Pdv, PresentationContext,
    RoleSelection, SopClassExtended as PduSopClassExtended, UserIdentity as PduUserIdentity,
    UserIdentityResponse as PduUserIdentityResponse,
};

pub(crate) const APPLICATION_CONTEXT: &str = "1.2.840.10008.3.1.1.1";
pub(crate) const IMPLEMENTATION_CLASS_UID: &str = "2.25.101434506383359568524238503030854870362";
pub(crate) const IMPLEMENTATION_VERSION: &str = "DCM4RS_NET_0.4";
pub(crate) const MAX_PDU_LENGTH: u32 = 16384;
pub(crate) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const CONTEXT_ID: u8 = 1;
/// The transfer syntaxes proposed by default and accepted by the default handler: the
/// uncompressed little-endian syntaxes and the encapsulated ones this crate can produce.
pub(crate) const SUPPORTED_TRANSFER_SYNTAXES: &[&str] = &[
    "1.2.840.10008.1.2.1",     // Explicit VR Little Endian
    "1.2.840.10008.1.2",       // Implicit VR Little Endian
    "1.2.840.10008.1.2.5",     // RLE Lossless
    "1.2.840.10008.1.2.4.50",  // JPEG Baseline
    "1.2.840.10008.1.2.4.80",  // JPEG-LS Lossless
    "1.2.840.10008.1.2.4.90",  // JPEG 2000 Lossless
    "1.2.840.10008.1.2.4.110", // JPEG XL Lossless
];

pub(crate) const CONTEXT_ACCEPTED: u8 = 0;
pub(crate) const CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED: u8 = 3;
pub(crate) const CONTEXT_TRANSFER_SYNTAXES_NOT_SUPPORTED: u8 = 4;

pub(crate) const REJECTED_PERMANENT: u8 = 1;
pub(crate) const SOURCE_UL_SERVICE_USER: u8 = 1;
pub(crate) const REASON_APPLICATION_CONTEXT_NOT_SUPPORTED: u8 = 7;

/// The Storage Commitment Push Model SOP Class (`1.2.840.10008.5.1.4.1.1.20.1`).
pub const STORAGE_COMMITMENT_PUSH_MODEL: &str = "1.2.840.10008.5.1.4.1.1.20.1";

/// The Modality Performed Procedure Step SOP Class (`1.2.840.10008.3.1.2.3.3`).
pub const MPPS_SOP_CLASS: &str = "1.2.840.10008.3.1.2.3.3";

/// Whether a DIMSE-C sub-operation loop should keep going.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Continue {
    /// Keep processing sub-operations.
    Yes,
    /// Send a C-CANCEL-RQ for the outstanding message and stop after the responses in flight.
    Cancel,
}

/// A user identity presented in the A-ASSOCIATE-RQ (PS3.8 9.3.3.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserIdentity {
    /// User Identity Type: 1 username, 2 username and password, 3 Kerberos, 4 SAML,
    /// 5 JSON Web Token.
    pub identity_type: u8,
    /// Whether the requestor asks the provider to answer with a positive response.
    pub positive_response_requested: bool,
    /// Primary identity field: the username, or the Kerberos ticket and so on.
    pub primary: Vec<u8>,
    /// Secondary identity field: the password for type 2.
    pub secondary: Vec<u8>,
}

impl UserIdentity {
    /// A username (User Identity Type 1).
    pub fn username(username: &str) -> Self {
        Self {
            identity_type: 1,
            positive_response_requested: false,
            primary: username.as_bytes().to_vec(),
            secondary: Vec::new(),
        }
    }

    /// A username and password (User Identity Type 2).
    pub fn username_password(username: &str, password: &str) -> Self {
        Self {
            identity_type: 2,
            positive_response_requested: false,
            primary: username.as_bytes().to_vec(),
            secondary: password.as_bytes().to_vec(),
        }
    }
}

/// The requestor's identity as delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct UserIdentityRequest<'a> {
    /// User Identity Type: 1 username, 2 username and password, 3 Kerberos, 4 SAML,
    /// 5 JSON Web Token.
    pub identity_type: u8,
    /// Whether the requestor asks for a positive response.
    pub positive_response_requested: bool,
    /// Primary identity field.
    pub primary: &'a [u8],
    /// Secondary identity field.
    pub secondary: &'a [u8],
}

/// The provider's answer to a user identity (PS3.8 9.3.3.7.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserIdentityResponse {
    /// Whether the identity was accepted.
    pub positive: bool,
    /// Reason for a negative response: 1 no reason given, 2 authentication failure.
    pub reason: u8,
    /// Server response data.
    pub response: Vec<u8>,
}

/// The Asynchronous Operations Window (PS3.8 D.3.3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsyncOperationsWindow {
    /// Maximum number of operations the sender may invoke asynchronously.
    pub invoked: u16,
    /// Maximum number of operations the sender may perform asynchronously.
    pub performed: u16,
}

/// One SOP Class Extended Negotiation (PS3.8 D.3.3.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SopClassExtendedNegotiation {
    /// The SOP Class UID.
    pub sop_class: String,
    /// Service Class Application Information.
    pub information: Vec<u8>,
}

/// What the provider granted in an A-ASSOCIATE-AC.
#[derive(Clone, Debug, Default)]
pub struct Negotiation {
    pub(crate) contexts: Vec<AcceptedContext>,
    pub(crate) max_pdu_length: usize,
    pub(crate) async_operations_window: Option<AsyncOperationsWindow>,
    pub(crate) sop_class_extended: Vec<SopClassExtendedNegotiation>,
    pub(crate) user_identity_response: Option<UserIdentityResponse>,
}

/// Configuration for a Verification requestor.
#[derive(Clone, Debug)]
pub struct ScuConfig {
    /// Calling AE title; at most 16 characters.
    pub calling_ae: String,
    /// Called AE title; at most 16 characters.
    pub called_ae: String,
    /// Socket read and write timeout; `None` waits forever.
    pub timeout: Option<Duration>,
    /// Maximum PDU length this requestor advertises it can receive in the A-ASSOCIATE-RQ user
    /// information (PS3.8 9.3.2.3).
    pub max_pdu_length: u32,
    /// Asynchronous Operations Window proposed in the A-ASSOCIATE-RQ (PS3.8 D.3.3.3); `None`
    /// proposes none, which means synchronous operations only.
    pub async_operations_window: Option<AsyncOperationsWindow>,
    /// SOP Class Extended Negotiations proposed in the A-ASSOCIATE-RQ (PS3.8 D.3.3.5).
    pub sop_class_extended: Vec<SopClassExtendedNegotiation>,
    /// User identity presented in the A-ASSOCIATE-RQ (PS3.8 9.3.3.7); `None` sends none.
    pub user_identity: Option<UserIdentity>,
    /// TLS settings (PS3.15 B.10); `None` connects over plain TCP.
    #[cfg(feature = "tls")]
    pub tls: Option<crate::tls::TlsClient>,
}

impl Default for ScuConfig {
    fn default() -> Self {
        Self {
            calling_ae: "DCM4RS_SCU".to_owned(),
            called_ae: "ANY-SCP".to_owned(),
            timeout: Some(DEFAULT_TIMEOUT),
            max_pdu_length: MAX_PDU_LENGTH,
            async_operations_window: None,
            sop_class_extended: Vec::new(),
            user_identity: None,
            #[cfg(feature = "tls")]
            tls: None,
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
    /// TLS settings (PS3.15 B.10); `None` serves over plain TCP.
    #[cfg(feature = "tls")]
    pub tls: Option<crate::tls::TlsServer>,
}

impl Default for ScpConfig {
    fn default() -> Self {
        Self {
            timeout: Some(DEFAULT_TIMEOUT),
            max_pdu_length: MAX_PDU_LENGTH,
            #[cfg(feature = "tls")]
            tls: None,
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
    /// Whether the requestor asks to act as an SCU for this SOP Class.
    pub scu_role: bool,
    /// Whether the requestor asks to act as an SCP for this SOP Class, so the provider may
    /// answer with an N-EVENT-REPORT on the same association.
    pub scp_role: bool,
}

impl ContextProposal {
    /// Build a proposal from string literals. The requestor takes the SCU role only.
    pub fn new(id: u8, abstract_syntax: impl Into<String>, transfer_syntaxes: &[&str]) -> Self {
        Self::new_with_roles(id, abstract_syntax, transfer_syntaxes, true, false)
    }

    /// Build a proposal that asks for explicit SCP/SCU roles (PS3.8 D.3.3.4).
    pub fn new_with_roles(
        id: u8,
        abstract_syntax: impl Into<String>,
        transfer_syntaxes: &[&str],
        scu_role: bool,
        scp_role: bool,
    ) -> Self {
        Self {
            id,
            abstract_syntax: abstract_syntax.into(),
            transfer_syntaxes: transfer_syntaxes
                .iter()
                .map(|syntax| (*syntax).to_owned())
                .collect(),
            scu_role,
            scp_role,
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
    /// Whether the requestor may act as an SCU for this SOP Class.
    pub scu_role: bool,
    /// Whether the requestor may act as an SCP for this SOP Class.
    pub scp_role: bool,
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

/// A C-MOVE request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct MoveRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The requested move destination AE title.
    pub destination: &'a str,
    /// The parsed identifier data set.
    pub query: &'a DataSet,
}

/// The destination association and instances a [`ScpHandler`] returns for a C-MOVE.
#[derive(Clone, Debug)]
pub struct MoveAttempt {
    /// Called AE title for the destination association.
    pub destination_ae: String,
    /// Destination TCP address, in `ToSocketAddrs` form.
    pub destination_addr: String,
    /// Instances to send as C-STORE sub-operations.
    pub instances: Vec<GetInstance>,
}

/// The final status and sub-operation counts of a C-MOVE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveResult {
    /// DIMSE status (PS3.7 C.4); `0x0000` is success.
    pub status: u16,
    /// Instances stored successfully at the destination.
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

/// A Storage Commitment request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct StorageCommitmentRequest<'a> {
    /// The Transaction UID from the N-ACTION command set.
    pub transaction_uid: &'a str,
    /// The instances the requestor asks to have committed.
    pub instances: &'a [StorageCommitmentItem],
}

/// One SOP Instance named in a Storage Commitment request or report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageCommitmentItem {
    /// SOP Class UID of the instance.
    pub sop_class: String,
    /// SOP Instance UID of the instance.
    pub sop_instance: String,
}

/// One instance a provider could not commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageCommitmentFailure {
    /// SOP Class UID of the instance.
    pub sop_class: String,
    /// SOP Instance UID of the instance.
    pub sop_instance: String,
    /// Failure Reason (PS3.4 K.2.2.3).
    pub reason: u16,
}

/// The Storage Commitment result a requestor receives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageCommitmentResult {
    /// The Transaction UID of the request.
    pub transaction_uid: String,
    /// Event Type ID: `1` when everything was committed, `2` when some instances failed.
    pub event_type: u16,
    /// Instances the provider committed to storing.
    pub committed: Vec<StorageCommitmentItem>,
    /// Instances the provider could not commit.
    pub failed: Vec<StorageCommitmentFailure>,
}

/// An N-CREATE request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct NCreateRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The SOP Instance UID to create.
    pub sop_instance: &'a str,
    /// The parsed attribute list.
    pub dataset: &'a DataSet,
}

/// An N-SET request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct NSetRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The SOP Instance UID to modify.
    pub sop_instance: &'a str,
    /// The parsed modification list.
    pub dataset: &'a DataSet,
}

/// An N-GET request delivered to a [`ScpHandler`].
#[derive(Clone, Debug)]
pub struct NGetRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The SOP Instance UID to read.
    pub sop_instance: &'a str,
    /// The Attribute Identifier List (0000,1005); `None` asks for every attribute.
    pub attribute_identifiers: Option<&'a [Tag]>,
}

/// An N-DELETE request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct NDeleteRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The SOP Instance UID to delete.
    pub sop_instance: &'a str,
}

/// An N-EVENT-REPORT request delivered to a [`ScpHandler`].
#[derive(Clone, Copy, Debug)]
pub struct NEventReportRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The SOP Instance the event report is about.
    pub sop_instance: &'a str,
    /// Event Type ID from the command set.
    pub event_type: u16,
    /// The parsed event information, when the request carried a data set.
    pub dataset: &'a DataSet,
}

/// An N-ACTION request delivered to a [`ScpHandler`], other than Storage Commitment.
#[derive(Clone, Copy, Debug)]
pub struct NActionRequest<'a> {
    /// SOP Class UID from the command set.
    pub sop_class: &'a str,
    /// The SOP Instance the action applies to.
    pub sop_instance: &'a str,
    /// Action Type ID from the command set.
    pub action_type: u16,
    /// The parsed action information, when the request carried a data set.
    pub dataset: &'a DataSet,
}

/// The status and optional attribute list of an N-service response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NResponse {
    /// DIMSE status (PS3.7 C.4); `0x0000` is success.
    pub status: u16,
    /// The attribute list to send with the response, if any.
    pub dataset: Option<DataSet>,
}

impl NResponse {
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

    /// Handle a C-MOVE request and return the destination and instances.
    fn move_to(&self, request: MoveRequest<'_>) -> Result<MoveAttempt> {
        let _ = request;
        Err(Error::Dimse("C-MOVE is not supported".to_owned()))
    }

    /// Whether this provider can act as an SCU for `abstract_syntax`, which lets a requestor
    /// that asked for the SCP role receive an N-EVENT-REPORT on the same association. The
    /// default is no.
    fn supports_scu_role(&self, abstract_syntax: &str) -> bool {
        let _ = abstract_syntax;
        false
    }

    /// Validate the user identity presented in the A-ASSOCIATE-RQ and answer it. The default
    /// rejects it with reason 2 (authentication failure); a handler that accepts identities
    /// should answer `positive: true`.
    fn user_identity(&self, request: UserIdentityRequest<'_>) -> Result<UserIdentityResponse> {
        let _ = request;
        Ok(UserIdentityResponse {
            positive: false,
            reason: 2,
            response: Vec::new(),
        })
    }

    /// Answer the Asynchronous Operations Window proposed by the requestor, or `None` to grant
    /// synchronous operations only. The default is `None`.
    fn async_operations_window(
        &self,
        proposed: Option<AsyncOperationsWindow>,
    ) -> Option<AsyncOperationsWindow> {
        let _ = proposed;
        None
    }

    /// Answer a SOP Class Extended Negotiation proposed by the requestor with the Service Class
    /// Application Information to return, or `None` when the SOP Class does not use extended
    /// negotiation. The default is `None`.
    fn sop_class_extended(&self, sop_class: &str, information: &[u8]) -> Option<Vec<u8>> {
        let _ = (sop_class, information);
        None
    }

    /// Report which instances of a Storage Commitment request could not be committed. The
    /// default commits every instance.
    fn storage_commitment(
        &self,
        request: StorageCommitmentRequest<'_>,
    ) -> Result<Vec<StorageCommitmentFailure>> {
        let _ = request;
        Ok(Vec::new())
    }

    /// Handle an N-CREATE request. The default rejects it.
    fn n_create(&self, request: NCreateRequest<'_>) -> Result<NResponse> {
        let _ = request;
        Err(Error::Dimse("N-CREATE is not supported".to_owned()))
    }

    /// Handle an N-SET request. The default rejects it.
    fn n_set(&self, request: NSetRequest<'_>) -> Result<NResponse> {
        let _ = request;
        Err(Error::Dimse("N-SET is not supported".to_owned()))
    }

    /// Handle an N-GET request. The default rejects it.
    fn n_get(&self, request: NGetRequest<'_>) -> Result<NResponse> {
        let _ = request;
        Err(Error::Dimse("N-GET is not supported".to_owned()))
    }

    /// Handle an N-DELETE request and return the status to respond with. The default rejects it.
    fn n_delete(&self, request: NDeleteRequest<'_>) -> Result<u16> {
        let _ = request;
        Err(Error::Dimse("N-DELETE is not supported".to_owned()))
    }

    /// Handle an N-EVENT-REPORT request. The default rejects it.
    fn n_event_report(&self, request: NEventReportRequest<'_>) -> Result<NResponse> {
        let _ = request;
        Err(Error::Dimse("N-EVENT-REPORT is not supported".to_owned()))
    }

    /// Handle an N-ACTION request other than Storage Commitment. The default rejects it.
    fn n_action(&self, request: NActionRequest<'_>) -> Result<NResponse> {
        let _ = request;
        Err(Error::Dimse("N-ACTION is not supported".to_owned()))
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
    TransferSyntax::from_uid(uid)
        .ok_or_else(|| Error::Dimse(format!("unknown transfer syntax {uid}")))
}

/// Encode a data set for the negotiated transfer syntax.
///
/// When the syntax is encapsulated and the data set still carries native Pixel Data, the frames
/// are compressed to that syntax first; a data set without Pixel Data (an identifier, an
/// attribute list) and one that already carries encapsulated Pixel Data are written as is.
pub(crate) fn encode_dataset(dataset: &DataSet, syntax: TransferSyntax) -> Result<Vec<u8>> {
    let TransferSyntax::Encapsulated(uid) = syntax else {
        return Ok(dataset.write(syntax)?);
    };
    let pixel_data = Tag::new(0x7fe0, 0x0010);
    if !dataset.contains(pixel_data) || dataset.encapsulated_frames().is_ok() {
        return Ok(dataset.write(syntax)?);
    }
    let mut file = DicomFile::new(dataset.clone(), TransferSyntax::ExplicitVrLittleEndian)?;
    match uid {
        "1.2.840.10008.1.2.5" => file.compress_rle()?,
        "1.2.840.10008.1.2.4.50" => file.compress_jpeg(90)?,
        "1.2.840.10008.1.2.4.80" => file.compress_jpegls()?,
        "1.2.840.10008.1.2.4.90" => file.compress_j2k()?,
        "1.2.840.10008.1.2.4.110" => file.compress_jxl()?,
        _ => {
            return Err(Error::Dimse(format!(
                "cannot produce the transfer syntax {uid}"
            )))
        }
    }
    Ok(file.dataset.write(syntax)?)
}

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
            role_selections: Vec::new(),
            async_operations_window: None,
            sop_class_extended: Vec::new(),
            user_identity: None,
            user_identity_response: None,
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
            role_selections: Vec::new(),
            async_operations_window: None,
            sop_class_extended: Vec::new(),
            user_identity: None,
            user_identity_response: None,
            max_pdu_length: 4096,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        });
        let proposals = [verification_context()];
        let negotiation = negotiate_contexts(accept, &proposals).expect("accept");
        let contexts = negotiation.contexts;
        let max_pdu_length = negotiation.max_pdu_length;
        assert_eq!(contexts.len(), 1);
        assert_eq!(contexts[0].transfer_syntax, "1.2.840.10008.1.2.1");
        assert_eq!(max_pdu_length, 4096);
    }

    #[test]
    fn the_associate_request_carries_the_configured_maximum() {
        let config = ScuConfig {
            max_pdu_length: 4096,
            ..ScuConfig::default()
        };
        let proposals = [verification_context()];
        match associate_request_with_contexts(&config, &proposals) {
            Pdu::AssociateRequest(request) => assert_eq!(request.max_pdu_length, 4096),
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn the_sending_limit_follows_the_requestor_maximum() {
        assert_eq!(sending_pdu_length(0, 16384), 16384);
        assert_eq!(sending_pdu_length(4096, 16384), 4096);
        assert_eq!(sending_pdu_length(65536, 16384), 16384);
    }

    struct StorageCommitmentScp;

    impl ScpHandler for StorageCommitmentScp {
        fn supports_abstract(&self, abstract_syntax: &str) -> bool {
            abstract_syntax == STORAGE_COMMITMENT_PUSH_MODEL
        }

        fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
            self.supports_abstract(abstract_syntax)
                && SUPPORTED_TRANSFER_SYNTAXES.contains(&transfer_syntax)
        }

        fn supports_scu_role(&self, abstract_syntax: &str) -> bool {
            self.supports_abstract(abstract_syntax)
        }
    }

    struct IdentityScp;

    impl ScpHandler for IdentityScp {
        fn supports_abstract(&self, abstract_syntax: &str) -> bool {
            abstract_syntax == dimse::VERIFICATION_SOP_CLASS
        }

        fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
            self.supports_abstract(abstract_syntax) && transfer_syntax == "1.2.840.10008.1.2.1"
        }

        fn user_identity(&self, request: UserIdentityRequest<'_>) -> Result<UserIdentityResponse> {
            assert_eq!(request.identity_type, 2);
            assert_eq!(request.primary, b"user");
            assert_eq!(request.secondary, b"secret");
            Ok(UserIdentityResponse {
                positive: true,
                reason: 0,
                response: Vec::new(),
            })
        }
    }

    fn identity_request() -> Associate {
        Associate {
            called_ae: "DCM4RS_SCP".to_owned(),
            calling_ae: "DCM4RS_SCU".to_owned(),
            application_context: APPLICATION_CONTEXT.to_owned(),
            presentation_contexts: vec![PresentationContext {
                id: CONTEXT_ID,
                abstract_syntax: dimse::VERIFICATION_SOP_CLASS.to_owned(),
                transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
                result: 0,
            }],
            role_selections: Vec::new(),
            async_operations_window: None,
            sop_class_extended: Vec::new(),
            user_identity: Some(PduUserIdentity {
                identity_type: 2,
                positive_response_requested: true,
                primary: b"user".to_vec(),
                secondary: b"secret".to_vec(),
            }),
            user_identity_response: None,
            max_pdu_length: MAX_PDU_LENGTH,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        }
    }

    #[test]
    fn accept_answers_a_user_identity() {
        let (accept, _) =
            accept_association(&identity_request(), &ScpConfig::default(), &IdentityScp);
        match accept {
            Pdu::AssociateAccept(accept) => {
                let response = accept.user_identity_response.expect("response");
                assert!(response.positive);
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn the_default_handler_rejects_a_user_identity() {
        let (accept, _) = accept_association(&identity_request(), &ScpConfig::default(), &());
        match accept {
            Pdu::AssociateAccept(accept) => {
                let response = accept.user_identity_response.expect("response");
                assert!(!response.positive);
                assert_eq!(response.reason, 2);
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    struct ExtendedScp;

    impl ScpHandler for ExtendedScp {
        fn supports_abstract(&self, abstract_syntax: &str) -> bool {
            abstract_syntax == dimse::VERIFICATION_SOP_CLASS
        }

        fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
            self.supports_abstract(abstract_syntax) && transfer_syntax == "1.2.840.10008.1.2.1"
        }

        fn async_operations_window(
            &self,
            proposed: Option<AsyncOperationsWindow>,
        ) -> Option<AsyncOperationsWindow> {
            let proposed = proposed.expect("window proposed");
            Some(AsyncOperationsWindow {
                invoked: proposed.performed,
                performed: proposed.invoked,
            })
        }

        fn sop_class_extended(&self, sop_class: &str, information: &[u8]) -> Option<Vec<u8>> {
            assert_eq!(sop_class, dimse::VERIFICATION_SOP_CLASS);
            Some(information.to_vec())
        }
    }

    fn extended_request() -> Associate {
        let mut request = identity_request();
        request.async_operations_window = Some(PduAsyncWindow {
            invoked: 1,
            performed: 2,
        });
        request.sop_class_extended = vec![PduSopClassExtended {
            sop_class: dimse::VERIFICATION_SOP_CLASS.to_owned(),
            information: vec![1, 0],
        }];
        request
    }

    #[test]
    fn the_associate_request_carries_the_extended_negotiations() {
        let config = ScuConfig {
            async_operations_window: Some(AsyncOperationsWindow {
                invoked: 1,
                performed: 2,
            }),
            sop_class_extended: vec![SopClassExtendedNegotiation {
                sop_class: dimse::VERIFICATION_SOP_CLASS.to_owned(),
                information: vec![1, 0],
            }],
            ..ScuConfig::default()
        };
        let proposals = [verification_context()];
        match associate_request_with_contexts(&config, &proposals) {
            Pdu::AssociateRequest(request) => {
                let window = request.async_operations_window.expect("window");
                assert_eq!((window.invoked, window.performed), (1, 2));
                assert_eq!(request.sop_class_extended.len(), 1);
                assert_eq!(
                    request.sop_class_extended[0].sop_class,
                    dimse::VERIFICATION_SOP_CLASS
                );
                assert_eq!(request.sop_class_extended[0].information, vec![1, 0]);
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn accept_answers_the_extended_negotiations() {
        let (accept, _) =
            accept_association(&extended_request(), &ScpConfig::default(), &ExtendedScp);
        match accept {
            Pdu::AssociateAccept(accept) => {
                let window = accept.async_operations_window.expect("window");
                assert_eq!((window.invoked, window.performed), (2, 1));
                assert_eq!(accept.sop_class_extended.len(), 1);
                assert_eq!(accept.sop_class_extended[0].information, vec![1, 0]);
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn the_default_handler_grants_synchronous_operations_only() {
        let (accept, _) = accept_association(&extended_request(), &ScpConfig::default(), &());
        match accept {
            Pdu::AssociateAccept(accept) => {
                assert!(accept.async_operations_window.is_none());
                assert!(accept.sop_class_extended.is_empty());
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn negotiate_contexts_reports_the_granted_negotiations() {
        let (accept, _) =
            accept_association(&extended_request(), &ScpConfig::default(), &ExtendedScp);
        let proposals = [verification_context()];
        let negotiation = negotiate_contexts(accept, &proposals).expect("accept");
        assert_eq!(negotiation.contexts.len(), 1);
        let window = negotiation.async_operations_window.expect("window");
        assert_eq!((window.invoked, window.performed), (2, 1));
        assert_eq!(negotiation.sop_class_extended.len(), 1);
        assert_eq!(
            negotiation.sop_class_extended[0].sop_class,
            dimse::VERIFICATION_SOP_CLASS
        );
        assert_eq!(negotiation.sop_class_extended[0].information, vec![1, 0]);
    }

    #[test]
    fn accept_grants_the_requested_scp_role() {
        let request = Associate {
            called_ae: "DCM4RS_SCP".to_owned(),
            calling_ae: "DCM4RS_SCU".to_owned(),
            application_context: APPLICATION_CONTEXT.to_owned(),
            presentation_contexts: vec![PresentationContext {
                id: 1,
                abstract_syntax: STORAGE_COMMITMENT_PUSH_MODEL.to_owned(),
                transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
                result: 0,
            }],
            role_selections: vec![RoleSelection {
                abstract_syntax: STORAGE_COMMITMENT_PUSH_MODEL.to_owned(),
                scu: true,
                scp: true,
            }],
            async_operations_window: None,
            sop_class_extended: Vec::new(),
            user_identity: None,
            user_identity_response: None,
            max_pdu_length: MAX_PDU_LENGTH,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        };
        let (accept, contexts) =
            accept_association(&request, &ScpConfig::default(), &StorageCommitmentScp);
        assert_eq!(contexts.len(), 1);
        assert!(contexts[0].scu_role);
        assert!(contexts[0].scp_role);
        match accept {
            Pdu::AssociateAccept(accept) => {
                assert_eq!(accept.role_selections.len(), 1);
                assert!(accept.role_selections[0].scp);
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn the_default_handler_rejects_the_n_services() {
        let dataset = DataSet::new();
        assert!(()
            .n_get(NGetRequest {
                sop_class: "1.2.3",
                sop_instance: "2.25.1",
                attribute_identifiers: None,
            })
            .is_err());
        assert!(()
            .n_delete(NDeleteRequest {
                sop_class: "1.2.3",
                sop_instance: "2.25.1",
            })
            .is_err());
        assert!(()
            .n_event_report(NEventReportRequest {
                sop_class: "1.2.3",
                sop_instance: "2.25.1",
                event_type: 1,
                dataset: &dataset,
            })
            .is_err());
        assert!(()
            .n_action(NActionRequest {
                sop_class: "1.2.3",
                sop_instance: "2.25.1",
                action_type: 1,
                dataset: &dataset,
            })
            .is_err());
    }

    #[test]
    fn accept_withholds_the_scp_role_when_the_provider_cannot_initiate() {
        let request = Associate {
            called_ae: "DCM4RS_SCP".to_owned(),
            calling_ae: "DCM4RS_SCU".to_owned(),
            application_context: APPLICATION_CONTEXT.to_owned(),
            presentation_contexts: vec![PresentationContext {
                id: 1,
                abstract_syntax: dimse::VERIFICATION_SOP_CLASS.to_owned(),
                transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
                result: 0,
            }],
            role_selections: vec![RoleSelection {
                abstract_syntax: dimse::VERIFICATION_SOP_CLASS.to_owned(),
                scu: true,
                scp: true,
            }],
            async_operations_window: None,
            sop_class_extended: Vec::new(),
            user_identity: None,
            user_identity_response: None,
            max_pdu_length: MAX_PDU_LENGTH,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        };
        let (_, contexts) = accept_association(&request, &ScpConfig::default(), &());
        assert_eq!(contexts.len(), 1);
        assert!(contexts[0].scu_role);
        assert!(!contexts[0].scp_role);
    }

    #[test]
    fn storage_commitment_datasets_round_trip() {
        let instances = vec![
            StorageCommitmentItem {
                sop_class: "1.2.3".to_owned(),
                sop_instance: "2.25.1".to_owned(),
            },
            StorageCommitmentItem {
                sop_class: "1.2.3".to_owned(),
                sop_instance: "2.25.2".to_owned(),
            },
        ];
        let dataset = storage_commitment_request_dataset("2.25.3", &instances);
        let (transaction_uid, parsed) =
            parse_storage_commitment_request(&dataset).expect("request");
        assert_eq!(transaction_uid, "2.25.3");
        assert_eq!(parsed, instances);

        let failed = vec![StorageCommitmentFailure {
            sop_class: "1.2.3".to_owned(),
            sop_instance: "2.25.2".to_owned(),
            reason: 0x0110,
        }];
        let committed = vec![instances[0].clone()];
        let dataset = storage_commitment_report_dataset("2.25.3", &committed, &failed);
        let result = parse_storage_commitment_report(&dataset, 2).expect("report");
        assert_eq!(result.transaction_uid, "2.25.3");
        assert_eq!(result.event_type, 2);
        assert_eq!(result.committed, committed);
        assert_eq!(result.failed, failed);
    }

    #[test]
    fn storage_commitment_report_parses_without_committed_instances() {
        let failed = vec![StorageCommitmentFailure {
            sop_class: "1.2.3".to_owned(),
            sop_instance: "2.25.1".to_owned(),
            reason: 0x0110,
        }];
        let dataset = storage_commitment_report_dataset("2.25.9", &[], &failed);
        let result = parse_storage_commitment_report(&dataset, 2).expect("report");
        assert!(result.committed.is_empty());
        assert_eq!(result.failed, failed);
    }

    #[test]
    fn storage_commitment_datasets_reject_missing_fields() {
        let empty = DataSet::new();
        assert!(parse_storage_commitment_request(&empty).is_err());
        assert!(parse_storage_commitment_report(&empty, 1).is_err());
    }

    #[test]
    fn encapsulated_syntaxes_are_supported_and_compress_on_send() {
        assert!(parse_transfer_syntax("1.2.840.10008.1.2.5").is_ok());
        assert!(parse_transfer_syntax("1.2.840.10008.1.2.4.90").is_ok());
        assert!(parse_transfer_syntax("1.2.3").is_err());

        let mut image = DataSet::new();
        image.set_string(
            Tag::new(0x0008, 0x0016),
            Vr::Ui,
            dimse::VERIFICATION_SOP_CLASS,
        );
        image.set_string(Tag::new(0x0008, 0x0018), Vr::Ui, "1.2.3");
        image.set_u16(Tag::new(0x0028, 0x0002), 1);
        image.set_string(Tag::new(0x0028, 0x0004), Vr::Cs, "MONOCHROME2");
        image.set_u16(Tag::new(0x0028, 0x0010), 2);
        image.set_u16(Tag::new(0x0028, 0x0011), 2);
        image.set_u16(Tag::new(0x0028, 0x0100), 8);
        image.set_u16(Tag::new(0x0028, 0x0101), 8);
        image.set_u16(Tag::new(0x0028, 0x0102), 7);
        image.set_u16(Tag::new(0x0028, 0x0103), 0);
        let _ = image.set(
            Tag::new(0x7fe0, 0x0010),
            Vr::Ob,
            dcm4rs::Value::from_bytes(vec![1u8, 2, 3, 4]),
        );

        let syntax = TransferSyntax::Encapsulated("1.2.840.10008.1.2.5");
        let bytes = encode_dataset(&image, syntax).expect("encode");
        let read = DataSet::read(&bytes, syntax).expect("read");
        assert!(!read.encapsulated_frames().expect("frames").is_empty());

        let empty = DataSet::new();
        assert!(encode_dataset(&empty, syntax).is_ok());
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
            role_selections: Vec::new(),
            async_operations_window: None,
            sop_class_extended: Vec::new(),
            user_identity: None,
            user_identity_response: None,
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
