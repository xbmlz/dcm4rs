//! DICOM upper layer (PS3.8) and DIMSE (PS3.7) over TCP.
//!
//! This is the first slice of the package the README has always promised: association
//! negotiation, the Verification service (C-ECHO), C-STORE, C-FIND, C-GET and C-MOVE, as both
//! requestor and provider, plus the Storage Commitment Push Model N-ACTION / N-EVENT-REPORT pair.
//!
//! Two transports share the same protocol code:
//!
//! - the blocking [`Scu`] and [`Scp`] are always available and use [`std::net`];
//! - the `tokio` feature adds [`AsyncScu`] and [`AsyncScp`] for Tokio-based async use.
//!
//! ```no_run
//! use dcm4rs_net::{Scu, ScuConfig};
//!
//! let mut scu = Scu::connect("127.0.0.1:11112", &ScuConfig::default())?;
//! scu.echo()?;
//! scu.release()?;
//! # Ok::<(), dcm4rs_net::Error>(())
//! ```

#![forbid(unsafe_code)]
#![deny(rust_2018_idioms)]
#![warn(missing_docs)]

pub mod archive;

/// PS3.6 SOP Class and Transfer Syntax UID constants, re-exported from [`dcm4rs::uid`].
pub use dcm4rs::uid;

/// The transfer syntaxes this crate can accept and produce by default: uncompressed little-endian
/// plus the encapsulated syntaxes `dcm4rs` can encode.
pub const SUPPORTED_TRANSFER_SYNTAXES: &[&str] = &[
    uid::EXPLICIT_VR_LITTLE_ENDIAN,
    uid::IMPLICIT_VR_LITTLE_ENDIAN,
    uid::RLE_LOSSLESS,
    uid::JPEG_BASELINE8_BIT,
    uid::JPEGLS_LOSSLESS,
    uid::JPEG2000_LOSSLESS,
    uid::JPEGXL_LOSSLESS,
];

mod dimse;
mod error;
mod pdu;
mod protocol;

#[cfg(feature = "tls")]
pub mod tls;

mod sync;

#[cfg(feature = "tokio")]
mod asynchronous;

pub use archive::{
    DirectoryArchive, PATIENT_ROOT_FIND, PATIENT_ROOT_GET, PATIENT_ROOT_MOVE, STUDY_ROOT_FIND,
    STUDY_ROOT_GET, STUDY_ROOT_MOVE,
};
pub use error::{Error, Result};
pub use protocol::{
    image_box_uids, AcceptedContext, AsyncOperationsWindow, ContextProposal, Continue, FilmBox,
    FilmOrientation, FilmSession, FindRequest, GetInstance, GetRequest, GetResult, GrayscaleImage,
    GrayscaleImageBox, InstanceAvailability, InstanceAvailabilityItem,
    InstanceAvailabilityNotification, MagnificationType, MoveAttempt, MoveRequest, MoveResult,
    NActionRequest, NCreateRequest, NDeleteRequest, NEventReportRequest, NGetRequest, NResponse,
    NSetRequest, Polarity, PrintPriority, ScpConfig, ScpHandler, ScuConfig, SeriesAvailability,
    SopClassExtendedNegotiation, StorageCommitmentFailure, StorageCommitmentItem,
    StorageCommitmentRequest, StorageCommitmentResult, StoreRequest, StoreResponse,
    StudyAvailability, UserIdentity, UserIdentityRequest, UserIdentityResponse,
    BASIC_FILM_BOX_SOP_CLASS, BASIC_FILM_SESSION_SOP_CLASS, BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS,
    BREAST_IMAGING_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS,
    CARDIAC_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS, COLOR_PALETTE_FIND_SOP_CLASS,
    COLOR_PALETTE_GET_SOP_CLASS, COLOR_PALETTE_MOVE_SOP_CLASS,
    DEFINED_PROCEDURE_PROTOCOL_FIND_SOP_CLASS, DEFINED_PROCEDURE_PROTOCOL_GET_SOP_CLASS,
    DEFINED_PROCEDURE_PROTOCOL_MOVE_SOP_CLASS, DEFORMABLE_SPATIAL_REGISTRATION_STORAGE_SOP_CLASS,
    GENERAL_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS, GENERIC_IMPLANT_TEMPLATE_FIND_SOP_CLASS,
    GENERIC_IMPLANT_TEMPLATE_GET_SOP_CLASS, GENERIC_IMPLANT_TEMPLATE_MOVE_SOP_CLASS,
    HANGING_PROTOCOL_FIND_SOP_CLASS, HANGING_PROTOCOL_GET_SOP_CLASS,
    HANGING_PROTOCOL_MOVE_SOP_CLASS, HEIGHT_MAP_SEGMENTATION_STORAGE_SOP_CLASS,
    IMPLANT_TEMPLATE_GROUP_FIND_SOP_CLASS, IMPLANT_TEMPLATE_GROUP_GET_SOP_CLASS,
    IMPLANT_TEMPLATE_GROUP_MOVE_SOP_CLASS, INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS,
    INVENTORY_FIND_SOP_CLASS, INVENTORY_GET_SOP_CLASS, INVENTORY_MOVE_SOP_CLASS,
    LABEL_MAP_SEGMENTATION_STORAGE_SOP_CLASS, MODALITY_WORKLIST_SOP_CLASS, MPPS_SOP_CLASS,
    PRODUCT_CHARACTERISTICS_QUERY_SOP_CLASS, PROTOCOL_APPROVAL_FIND_SOP_CLASS,
    PROTOCOL_APPROVAL_GET_SOP_CLASS, PROTOCOL_APPROVAL_MOVE_SOP_CLASS, RAW_DATA_STORAGE_SOP_CLASS,
    SEGMENTATION_STORAGE_SOP_CLASS, SPATIAL_FIDUCIALS_STORAGE_SOP_CLASS,
    SPATIAL_REGISTRATION_STORAGE_SOP_CLASS, STORAGE_COMMITMENT_PUSH_MODEL,
    SUBSTANCE_APPROVAL_QUERY_SOP_CLASS, SURFACE_SEGMENTATION_STORAGE_SOP_CLASS,
    TRACTOGRAPHY_RESULTS_STORAGE_SOP_CLASS, UNIFIED_PROCEDURE_STEP_EVENT_SOP_CLASS,
    UNIFIED_PROCEDURE_STEP_PULL_SOP_CLASS, UNIFIED_PROCEDURE_STEP_PUSH_SOP_CLASS,
    UNIFIED_PROCEDURE_STEP_QUERY_SOP_CLASS, UNIFIED_PROCEDURE_STEP_WATCH_SOP_CLASS,
};
pub use sync::{Scp, Scu};

#[cfg(feature = "tls")]
pub use tls::{TlsClient, TlsServer, VerifyPeer};

#[cfg(feature = "tokio")]
pub use asynchronous::{AsyncScp, AsyncScu};
