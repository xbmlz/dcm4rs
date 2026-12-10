//! DICOM upper layer (PS3.8) and DIMSE (PS3.7) over TCP.
//!
//! This is the first slice of the package the README has always promised: association
//! negotiation and the Verification service (C-ECHO), as both requestor and provider.
//!
//! Two transports share the same protocol code:
//!
//! - the blocking [`Scu`] and [`Scp`] are always available and use [`std::net`];
//! - the `tokio` feature adds [`AsyncScu`] and [`AsyncScp`], which can share a runtime with
//!   axum or another web framework.
//!
//! ```no_run
//! use dcm4rs_net::{Scu, ScuConfig};
//!
//! let mut scu = Scu::connect("127.0.0.1:11112", &ScuConfig::default())?;
//! scu.echo()?;
//! scu.release()?;
//! # Ok::<(), dcm4rs_net::Error>(())
//! ```
//!
//! C-FIND, C-GET and C-MOVE are not implemented yet.

#![forbid(unsafe_code)]
#![deny(rust_2018_idioms)]
#![warn(missing_docs)]

mod dimse;
mod error;
mod pdu;
mod protocol;

mod sync;

#[cfg(feature = "tokio")]
mod asynchronous;

pub use error::{Error, Result};
pub use protocol::{
    AcceptedContext, ContextProposal, ScpConfig, ScpHandler, ScuConfig, StoreRequest, StoreResponse,
};
pub use sync::{Scp, Scu};

#[cfg(feature = "tokio")]
pub use asynchronous::{AsyncScp, AsyncScu};
