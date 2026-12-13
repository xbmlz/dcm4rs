//! The transport behind an association: plain TCP or TLS.

use super::*;

/// The transport underneath an association: plain TCP, or TLS when the transport features
/// allow it.
#[derive(Debug)]
pub(crate) enum AsyncStream {
    Plain(TcpStream),
    #[cfg(feature = "tokio-tls")]
    Client(Box<tokio_rustls::client::TlsStream<TcpStream>>),
    #[cfg(feature = "tokio-tls")]
    Server(Box<tokio_rustls::server::TlsStream<TcpStream>>),
}

impl AsyncRead for AsyncStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_read(cx, buf),
            #[cfg(feature = "tokio-tls")]
            Self::Client(stream) => Pin::new(stream).poll_read(cx, buf),
            #[cfg(feature = "tokio-tls")]
            Self::Server(stream) => Pin::new(stream).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for AsyncStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_write(cx, buf),
            #[cfg(feature = "tokio-tls")]
            Self::Client(stream) => Pin::new(stream).poll_write(cx, buf),
            #[cfg(feature = "tokio-tls")]
            Self::Server(stream) => Pin::new(stream).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_flush(cx),
            #[cfg(feature = "tokio-tls")]
            Self::Client(stream) => Pin::new(stream).poll_flush(cx),
            #[cfg(feature = "tokio-tls")]
            Self::Server(stream) => Pin::new(stream).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_shutdown(cx),
            #[cfg(feature = "tokio-tls")]
            Self::Client(stream) => Pin::new(stream).poll_shutdown(cx),
            #[cfg(feature = "tokio-tls")]
            Self::Server(stream) => Pin::new(stream).poll_shutdown(cx),
        }
    }
}

impl AsyncStream {
    /// Wait until at least one byte can be read, without consuming it.
    ///
    /// Returns the number of buffered bytes, which is zero at end of stream. Cancelling the
    /// future loses nothing: any byte already read stays buffered in the transport.
    pub(crate) async fn wait_readable(&mut self) -> Result<usize> {
        match self {
            Self::Plain(stream) => {
                let mut probe = [0u8; 1];
                Ok(stream.peek(&mut probe).await?)
            }
            #[cfg(feature = "tokio-tls")]
            Self::Client(stream) => buffered(stream).await,
            #[cfg(feature = "tokio-tls")]
            Self::Server(stream) => buffered(stream).await,
        }
    }
}

#[cfg(feature = "tokio-tls")]
pub(crate) async fn buffered(stream: &mut (impl tokio::io::AsyncBufRead + Unpin)) -> Result<usize> {
    let length = std::future::poll_fn(|cx| {
        tokio::io::AsyncBufRead::poll_fill_buf(Pin::new(&mut *stream), cx)
            .map(|buffer| buffer.map(<[u8]>::len))
    })
    .await?;
    Ok(length)
}
