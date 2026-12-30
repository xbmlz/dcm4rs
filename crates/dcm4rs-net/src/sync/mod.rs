//! Blocking `std::net` association negotiation, Verification, C-STORE, C-FIND, C-GET and C-MOVE
//! (PS3.8, PS3.7).

mod scp;
mod scu;
mod serve;
mod services;
mod session;
mod stream;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use dcm4rs::uid::generate_uid;
use dcm4rs::{DataSet, Tag};

use crate::dimse::{self, Command};
use crate::error::{Error, Result};
use crate::pdu::{read_pdu, write_pdu, Pdu, Pdv};
use crate::protocol::{
    self, AcceptedContext, ContextProposal, Continue, FindRequest, GetRequest, GetResult,
    MoveRequest, MoveResult, NActionRequest, NCreateRequest, NDeleteRequest, NEventReportRequest,
    NGetRequest, NResponse, NSetRequest, ScpConfig, ScpHandler, ScuConfig, StorageCommitmentItem,
    StorageCommitmentRequest, StorageCommitmentResult, StoreRequest, StoreResponse,
};

pub use scp::*;
pub use scu::*;
pub(crate) use serve::*;
pub(crate) use services::*;
pub(crate) use session::*;
pub(crate) use stream::*;

#[cfg(test)]
mod tests;
