//! The blocking DIMSE provider.

use super::*;

/// A DIMSE provider for Verification and whatever services its [`ScpHandler`] supports.
pub struct Scp {
    listener: TcpListener,
    config: ScpConfig,
    handler: Arc<dyn ScpHandler>,
}

impl Scp {
    /// Bind to `addr` with the default Verification handler.
    pub fn bind(addr: impl ToSocketAddrs) -> Result<Self> {
        Self::bind_with(addr, ScpConfig::default(), Arc::new(()))
    }

    /// Bind to `addr` with explicit timeout and PDU-length settings and the default handler.
    pub fn bind_with_config(addr: impl ToSocketAddrs, config: ScpConfig) -> Result<Self> {
        Self::bind_with(addr, config, Arc::new(()))
    }

    /// Bind to `addr` with an explicit provider handler.
    pub fn bind_with(
        addr: impl ToSocketAddrs,
        config: ScpConfig,
        handler: Arc<dyn ScpHandler>,
    ) -> Result<Self> {
        let listener = TcpListener::bind(addr)?;
        Ok(Self {
            listener,
            config,
            handler,
        })
    }

    /// The address the listener is bound to.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        Ok(self.listener.local_addr()?)
    }

    /// Accept one connection and serve its association.
    pub fn serve_one(&self) -> Result<()> {
        let (stream, _) = self.listener.accept()?;
        stream.set_read_timeout(self.config.timeout)?;
        stream.set_write_timeout(self.config.timeout)?;
        #[cfg(feature = "tls")]
        let mut stream = match &self.config.tls {
            Some(tls) => Stream::Server(Box::new(crate::tls::accept(stream, tls)?)),
            None => Stream::Plain(stream),
        };
        #[cfg(not(feature = "tls"))]
        let mut stream = Stream::Plain(stream);
        serve_connection(&mut stream, &self.config, self.handler.as_ref())
    }
}
