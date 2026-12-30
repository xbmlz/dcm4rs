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

    /// Accept connections forever, spawning one thread per association.
    ///
    /// Errors from an individual association are passed to `on_error`; the accept loop keeps
    /// running. Concurrent associations are required by C-MOVE, which opens a second association
    /// to the move destination while the original C-MOVE association is still active.
    pub fn serve<F>(self, on_error: F) -> Result<()>
    where
        F: Fn(Error) + Send + Sync + 'static,
    {
        let on_error = Arc::new(on_error);
        loop {
            let (stream, _) = self.listener.accept()?;
            let config = self.config.clone();
            let handler = Arc::clone(&self.handler);
            let on_error = Arc::clone(&on_error);
            thread::spawn(move || {
                if let Err(error) = serve_stream(stream, &config, handler.as_ref()) {
                    on_error(error);
                }
            });
        }
    }

    /// Accept one connection and serve its association.
    pub fn serve_one(&self) -> Result<()> {
        let (stream, _) = self.listener.accept()?;
        serve_stream(stream, &self.config, self.handler.as_ref())
    }
}

fn serve_stream(stream: TcpStream, config: &ScpConfig, handler: &dyn ScpHandler) -> Result<()> {
    stream.set_read_timeout(config.timeout)?;
    stream.set_write_timeout(config.timeout)?;
    #[cfg(feature = "tls")]
    let mut stream = match &config.tls {
        Some(tls) => Stream::Server(Box::new(crate::tls::accept(stream, tls)?)),
        None => Stream::Plain(stream),
    };
    #[cfg(not(feature = "tls"))]
    let mut stream = Stream::Plain(stream);
    serve_connection(&mut stream, config, handler)
}
