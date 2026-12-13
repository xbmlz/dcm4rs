//! Provider-side service handlers and the C-CANCEL polling they share.

use super::*;

mod c_move;
mod find;
mod get;
mod n_services;
mod storage_commitment;

pub(crate) use c_move::*;
pub(crate) use find::*;
pub(crate) use get::*;
pub(crate) use n_services::*;
pub(crate) use storage_commitment::*;

/// How many pending C-FIND responses a provider sends between checks for a C-CANCEL.
pub(crate) const CANCEL_CHECK_INTERVAL: usize = 16;

/// How long a provider waits for a C-CANCEL when it checks between pending responses.
pub(crate) const CANCEL_POLL_TIMEOUT: Duration = Duration::from_millis(2);

/// Whether a C-CANCEL-RQ for `message_id` has arrived.
///
/// The read is given at most [`CANCEL_POLL_TIMEOUT`]. A timeout leaves the stream usable as
/// long as no bytes had arrived; if data was arriving at the boundary the association is
/// already ambiguous, and the error surfaces on the next read.
pub(crate) fn poll_cancel(stream: &mut Stream, message_id: u16) -> Result<bool> {
    let previous = stream.read_timeout()?;
    stream.set_read_timeout(Some(CANCEL_POLL_TIMEOUT))?;
    let pdu = read_pdu(stream);
    let _ = stream.set_read_timeout(previous);
    let pdu = match pdu {
        Ok(pdu) => pdu,
        Err(Error::Io(error))
            if matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            return Ok(false)
        }
        Err(error) => return Err(error),
    };
    match pdu {
        Pdu::PData(pdvs) => {
            let (command, _) = read_command_pdvs(stream, pdvs)?;
            match dimse::parse_command(&command)? {
                Command::Cancel {
                    message_id: cancelled,
                } => Ok(cancelled == message_id),
                other => Err(Error::Dimse(format!(
                    "unexpected command while sending C-FIND responses: {other:?}"
                ))),
            }
        }
        Pdu::ReleaseRequest => {
            let _ = write_pdu(stream, &Pdu::ReleaseResponse);
            Err(Error::Dimse(
                "the peer released the association during a request".to_owned(),
            ))
        }
        Pdu::Abort { source, reason } => Err(Error::Dimse(format!(
            "the peer aborted (source {source}, reason {reason})"
        ))),
        other => Err(Error::Pdu(format!(
            "unexpected PDU while sending C-FIND responses: {other:?}"
        ))),
    }
}
