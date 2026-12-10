use std::fmt;

/// Errors the upper layer and the DIMSE services can produce.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// A socket or a file operation failed.
    Io(std::io::Error),
    /// A PDU is malformed or uses a value this implementation does not handle.
    Pdu(String),
    /// The peer rejected the association.
    Rejected {
        /// A-ASSOCIATE-RJ result code.
        result: u8,
        /// A-ASSOCIATE-RJ source code.
        source: u8,
        /// A-ASSOCIATE-RJ reason code.
        reason: u8,
    },
    /// A DIMSE message is malformed or reports a failure.
    Dimse(String),
    /// The data set layer reported an error.
    DataSet(dcm4rs::Error),
}

/// Convenience result alias.
pub type Result<T> = std::result::Result<T, Error>;

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<dcm4rs::Error> for Error {
    fn from(error: dcm4rs::Error) -> Self {
        Self::DataSet(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::Pdu(message) => write!(f, "PDU error: {message}"),
            Self::Rejected {
                result,
                source,
                reason,
            } => write!(
                f,
                "association rejected (result {result}, source {source}, reason {reason})"
            ),
            Self::Dimse(message) => write!(f, "DIMSE error: {message}"),
            Self::DataSet(error) => write!(f, "data set error: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::DataSet(error) => Some(error),
            _ => None,
        }
    }
}
