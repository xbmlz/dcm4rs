//! DICOM upper layer (PS3.8) and DIMSE (PS3.7) over TCP.
//!
//! This is the first slice of the package the README has always promised: association
//! negotiation and the Verification service (C-ECHO), as both requestor and provider. The
//! transport is synchronous and uses [`std::net`], so the crate depends on `dcm4rs` alone.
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
//! C-FIND, C-GET, C-MOVE and C-STORE are not implemented yet.

#![forbid(unsafe_code)]
#![deny(rust_2018_idioms)]
#![warn(missing_docs)]

mod association;
mod dimse;
mod error;
mod pdu;

pub use association::{Scp, Scu, ScuConfig};
pub use error::{Error, Result};
