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

/// Whether a C-CANCEL-RQ for `message_id` has arrived, without consuming an unrelated PDU.
///
/// The wait is bounded by [`CANCEL_POLL_TIMEOUT`], but only the peek is timed: once data is
/// available the PDU is read under the session timeout, so a timer never cancels a half-read.
pub(crate) async fn poll_cancel(
    stream: &mut AsyncStream,
    message_id: u16,
    timeout: Option<Duration>,
) -> Result<bool> {
    match tokio::time::timeout(CANCEL_POLL_TIMEOUT, stream.wait_readable()).await {
        Err(_) => return Ok(false),
        Ok(Ok(0)) => {
            return Err(Error::Dimse(
                "the peer closed the association while sending responses".to_owned(),
            ))
        }
        Ok(Ok(_)) => {}
        Ok(Err(error)) => return Err(error),
    }
    match read_pdu(stream, timeout).await? {
        Pdu::PData(pdvs) => {
            let (command, _) = read_command_pdvs(stream, pdvs, timeout).await?;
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
            let _ = write_pdu(stream, &Pdu::ReleaseResponse, timeout).await;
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
