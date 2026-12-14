//! Association configuration, negotiation and DIMSE request and response types.

mod association;
mod config;
mod dataset;
mod handler;
mod identity;
mod instance_availability;
mod messages;
mod non_patient_storage;
mod print;
mod query;
mod storage_commitment;
mod unified_procedure_step;

use std::time::Duration;

use dcm4rs::{DataSet, DicomFile, Tag, TransferSyntax, Vr};

use crate::dimse;
use crate::error::{Error, Result};
use crate::pdu::{
    Associate, AsyncOperationsWindow as PduAsyncWindow, Pdu, Pdv, PresentationContext,
    RoleSelection, SopClassExtended as PduSopClassExtended, UserIdentity as PduUserIdentity,
    UserIdentityResponse as PduUserIdentityResponse,
};

pub(crate) use association::*;
pub use config::*;
pub(crate) use dataset::*;
pub use handler::*;
pub use identity::*;
pub use instance_availability::{
    InstanceAvailability, InstanceAvailabilityItem, InstanceAvailabilityNotification,
    SeriesAvailability, StudyAvailability, INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS,
};
pub(crate) use messages::*;
pub use non_patient_storage::*;
pub(crate) use print::check_print_response;
pub use print::{
    image_box_uids, FilmBox, FilmOrientation, FilmSession, GrayscaleImage, GrayscaleImageBox,
    MagnificationType, Polarity, PrintPriority, BASIC_FILM_BOX_SOP_CLASS,
    BASIC_FILM_SESSION_SOP_CLASS, BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS,
};
pub use query::*;
pub(crate) use storage_commitment::*;
pub use unified_procedure_step::*;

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

/// Whether a DIMSE-C sub-operation loop should keep going.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Continue {
    /// Keep processing sub-operations.
    Yes,
    /// Send a C-CANCEL-RQ for the outstanding message and stop after the responses in flight.
    Cancel,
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

#[cfg(test)]
mod tests;

#[cfg(test)]
mod extra_tests;
