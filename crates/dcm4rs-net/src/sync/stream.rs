//! The stream behind an association: plain TCP or TLS.

use super::*;

/// The stream behind an association: plain TCP, or TLS with rustls (PS3.15 B.10).
#[derive(Debug)]
pub(crate) enum Stream {
    Plain(TcpStream),
    #[cfg(feature = "tls")]
    Client(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
    #[cfg(feature = "tls")]
    Server(Box<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>),
}

impl Stream {
    pub(crate) fn set_read_timeout(&mut self, timeout: Option<Duration>) -> std::io::Result<()> {
        match self {
            Self::Plain(stream) => stream.set_read_timeout(timeout),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.sock.set_read_timeout(timeout),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.sock.set_read_timeout(timeout),
        }
    }

    pub(crate) fn read_timeout(&self) -> std::io::Result<Option<Duration>> {
        match self {
            Self::Plain(stream) => stream.read_timeout(),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.sock.read_timeout(),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.sock.read_timeout(),
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buf),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.read(buf),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(buf),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.write(buf),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.flush(),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.flush(),
        }
    }
}
