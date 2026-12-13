//! The Tokio DIMSE provider.

use super::*;

/// A Tokio DIMSE provider for Verification and whatever services its [`ScpHandler`] supports.
pub struct AsyncScp {
    listener: TcpListener,
    config: ScpConfig,
    handler: Arc<dyn ScpHandler>,
}

impl AsyncScp {
    /// Bind to `addr` with the default Verification handler.
    pub async fn bind(addr: impl ToSocketAddrs) -> Result<Self> {
        Self::bind_with(addr, ScpConfig::default(), Arc::new(())).await
    }

    /// Bind to `addr` with explicit timeout and PDU-length settings and the default handler.
    pub async fn bind_with_config(addr: impl ToSocketAddrs, config: ScpConfig) -> Result<Self> {
        Self::bind_with(addr, config, Arc::new(())).await
    }

    /// Bind to `addr` with an explicit provider handler.
    pub async fn bind_with(
        addr: impl ToSocketAddrs,
        config: ScpConfig,
        handler: Arc<dyn ScpHandler>,
    ) -> Result<Self> {
        let listener = TcpListener::bind(addr).await?;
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
    pub async fn serve_one(&self) -> Result<()> {
        let (stream, _) = self.listener.accept().await?;
        let mut stream = secure(stream, &self.config).await?;
        serve_connection(&mut stream, self.config.clone(), self.handler.clone()).await
    }

    /// Accept associations forever, spawning one Tokio task per connection.
    ///
    /// Errors from an individual association are passed to `on_error`; the accept loop keeps
    /// running. This is the method to spawn on a Tokio runtime.
    pub async fn serve<F>(self, on_error: F) -> Result<()>
    where
        F: Fn(Error) + Send + Sync + 'static,
    {
        let on_error = Arc::new(on_error);
        loop {
            let (stream, _) = self.listener.accept().await?;
            let config = self.config.clone();
            let handler = Arc::clone(&self.handler);
            let on_error = Arc::clone(&on_error);
            tokio::spawn(async move {
                let mut stream = match secure(stream, &config).await {
                    Ok(stream) => stream,
                    Err(error) => return on_error(error),
                };
                if let Err(error) = serve_connection(&mut stream, config, handler).await {
                    on_error(error);
                }
            });
        }
    }
}
