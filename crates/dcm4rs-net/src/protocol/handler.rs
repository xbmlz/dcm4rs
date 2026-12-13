//! The provider handler trait and the request and response types passed to it.

use super::*;
/// The Storage Commitment Push Model SOP Class (`1.2.840.10008.5.1.4.1.1.20.1`).
pub const STORAGE_COMMITMENT_PUSH_MODEL: &str = "1.2.840.10008.5.1.4.1.1.20.1";

/// The Modality Performed Procedure Step SOP Class (`1.2.840.10008.3.1.2.3.3`).
pub const MPPS_SOP_CLASS: &str = "1.2.840.10008.3.1.2.3.3";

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
