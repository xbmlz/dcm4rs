//! TLS for the upper layer (PS3.15 B.10), built on rustls.
//!
//! Enable the `tls` feature for the blocking transport and `tokio-tls` for the Tokio one. A
//! requestor sets [`ScuConfig::tls`](crate::ScuConfig) and a provider [`ScpConfig::tls`](crate::ScpConfig).
//!
//! DICOM leaves the TLS version, cipher suites and certificate profiles to the implementation;
//! this module uses rustls with the `ring` provider and TLS 1.2 and 1.3.

use std::io::{BufReader, ErrorKind};
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, ServerConfig, SignatureScheme};

use crate::error::{Error, Result};

/// The rustls `ring` provider, used for both TLS 1.2 and 1.3.
///
/// rustls marks `ring::default_provider` deprecated in favour of `aws-lc-rs` because only the
/// latter supports post-quantum key exchange; this crate deliberately keeps the portable
/// `ring` provider, so the deprecation is acknowledged here rather than at each call site.
#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Checks the peer's certificate chain after the TLS handshake.
///
/// The chain is DER-encoded, end entity first. Returning an error aborts the association.
pub type VerifyPeer = Arc<dyn Fn(&[Vec<u8>]) -> std::result::Result<(), String> + Send + Sync>;

/// TLS settings for a requestor.
///
/// By default the provider is verified against the built-in webpki root store. Use
/// [`TlsClient::with_roots_pem`] to trust a private CA, or [`TlsClient::unverified`] /
/// [`TlsClient::unverified_with`] to accept any certificate (the latter still runs the
/// `verify_peer` hook, which is the equivalent of pynetdicom's `verify_peer` flag).
#[derive(Clone)]
pub struct TlsClient {
    /// Trust anchors in addition to the webpki roots; empty with `use_webpki_roots` false means
    /// no chain validation at all.
    pub(crate) ca_certificates: Vec<CertificateDer<'static>>,
    pub(crate) use_webpki_roots: bool,
    /// Whether the handshake must validate a chain at all.
    pub(crate) validate: bool,
    pub(crate) client_auth: Option<(Vec<CertificateDer<'static>>, Arc<PrivateKeyDer<'static>>)>,
    pub(crate) verify_peer: Option<VerifyPeer>,
}

impl std::fmt::Debug for TlsClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TlsClient")
    }
}

impl TlsClient {
    /// Verify the provider against the built-in webpki root store.
    pub fn with_webpki_roots() -> Self {
        Self {
            ca_certificates: Vec::new(),
            use_webpki_roots: true,
            validate: true,
            client_auth: None,
            verify_peer: None,
        }
    }

    /// Verify the provider against the given PEM-encoded CA certificates.
    pub fn with_roots_pem(ca_certificates_pem: &[u8]) -> Result<Self> {
        let ca_certificates = pem_certificates(ca_certificates_pem)?;
        if ca_certificates.is_empty() {
            return Err(input_error("no CA certificate in the PEM data"));
        }
        Ok(Self {
            ca_certificates,
            use_webpki_roots: false,
            validate: true,
            client_auth: None,
            verify_peer: None,
        })
    }

    /// Accept any provider certificate without verifying its chain.
    pub fn unverified() -> Self {
        Self {
            ca_certificates: Vec::new(),
            use_webpki_roots: false,
            validate: false,
            client_auth: None,
            verify_peer: None,
        }
    }

    /// Accept any provider certificate at the TLS level, then call `verify_peer` with its
    /// DER-encoded chain; returning an error aborts the association.
    pub fn unverified_with(verify_peer: VerifyPeer) -> Self {
        Self {
            verify_peer: Some(verify_peer),
            ..Self::unverified()
        }
    }

    /// Also run `verify_peer` over the provider's certificate chain after the handshake, in
    /// addition to whatever validation the settings already perform.
    ///
    /// Returning an error aborts the association. This is the equivalent of pynetdicom's
    /// `verify_peer` callback: it sees the chain even when the TLS-level verification passed.
    pub fn verify_peer(mut self, verify: VerifyPeer) -> Self {
        self.verify_peer = Some(verify);
        self
    }

    /// Present this requestor's client certificate chain and private key, both PEM-encoded.
    pub fn with_client_certificate(
        mut self,
        certificate_pem: &[u8],
        key_pem: &[u8],
    ) -> Result<Self> {
        self.client_auth = Some((
            pem_certificates(certificate_pem)?,
            Arc::new(pem_private_key(key_pem)?),
        ));
        Ok(self)
    }

    /// Build the rustls client configuration this settings object describes.
    pub(crate) fn config(&self) -> Result<ClientConfig> {
        let provider = provider();
        let algorithms = provider.signature_verification_algorithms;
        let builder = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(rustls_error)?;
        let builder = if self.validate {
            let mut roots = RootCertStore::empty();
            if self.use_webpki_roots {
                roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            }
            for certificate in &self.ca_certificates {
                roots
                    .add(certificate.clone())
                    .map_err(|error| Error::Pdu(format!("invalid CA certificate: {error}")))?;
            }
            if roots.is_empty() {
                return Err(input_error("no trust anchor to verify the provider"));
            }
            builder.with_root_certificates(roots)
        } else {
            builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(AcceptAnyCertificate { algorithms }))
        };
        Ok(match &self.client_auth {
            Some((chain, key)) => builder
                .with_client_auth_cert(chain.clone(), key.clone_key())
                .map_err(rustls_error)?,
            None => builder.with_no_client_auth(),
        })
    }

    /// Run the `verify_peer` hook, if any, against the peer's certificate chain.
    pub(crate) fn check_peer_chain(&self, chain: Option<&[CertificateDer<'static>]>) -> Result<()> {
        if let Some(verify) = &self.verify_peer {
            let der: Vec<Vec<u8>> = chain
                .map(|certificates| certificates.iter().map(|c| c.to_vec()).collect())
                .unwrap_or_default();
            verify(&der)
                .map_err(|reason| Error::Io(std::io::Error::new(ErrorKind::InvalidData, reason)))?;
        }
        Ok(())
    }
}

/// TLS settings for a provider.
///
/// [`TlsServer::from_pem`] takes the provider's certificate chain and private key. Client
/// certificates are only requested with [`TlsServer::require_client_certificate`]; use
/// [`TlsServer::verify_client`] to run a callback over the presented chain instead.
#[derive(Clone)]
pub struct TlsServer {
    pub(crate) certificate_chain: Vec<CertificateDer<'static>>,
    pub(crate) private_key: Arc<PrivateKeyDer<'static>>,
    pub(crate) client_auth_roots: Option<Vec<CertificateDer<'static>>>,
    pub(crate) verify_client: Option<VerifyPeer>,
}

impl std::fmt::Debug for TlsServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TlsServer")
    }
}

impl TlsServer {
    /// Use the given PEM-encoded certificate chain and private key.
    pub fn from_pem(certificate_pem: &[u8], key_pem: &[u8]) -> Result<Self> {
        let certificate_chain = pem_certificates(certificate_pem)?;
        if certificate_chain.is_empty() {
            return Err(input_error("no certificate in the PEM data"));
        }
        Ok(Self {
            certificate_chain,
            private_key: Arc::new(pem_private_key(key_pem)?),
            client_auth_roots: None,
            verify_client: None,
        })
    }

    /// Require the requestor to present a client certificate, verified against the given
    /// PEM-encoded CA certificates.
    pub fn require_client_certificate(mut self, ca_certificates_pem: &[u8]) -> Result<Self> {
        let roots = pem_certificates(ca_certificates_pem)?;
        if roots.is_empty() {
            return Err(input_error("no CA certificate in the PEM data"));
        }
        self.client_auth_roots = Some(roots);
        Ok(self)
    }

    /// Call `verify_client` with the requestor's DER-encoded certificate chain after the
    /// handshake; returning an error aborts the association.
    pub fn verify_client(mut self, verify: VerifyPeer) -> Self {
        self.verify_client = Some(verify);
        self
    }

    /// Build the rustls server configuration this settings object describes.
    pub(crate) fn config(&self) -> Result<ServerConfig> {
        let provider = provider();
        let builder = ServerConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(rustls_error)?;
        let builder = match &self.client_auth_roots {
            Some(roots) => {
                let mut store = RootCertStore::empty();
                for certificate in roots {
                    store
                        .add(certificate.clone())
                        .map_err(|error| Error::Pdu(format!("invalid CA certificate: {error}")))?;
                }
                builder.with_client_cert_verifier(
                    rustls::server::WebPkiClientVerifier::builder_with_provider(
                        Arc::new(store),
                        provider,
                    )
                    .build()
                    .map_err(rustls_error)?,
                )
            }
            None => builder.with_no_client_auth(),
        };
        builder
            .with_single_cert(self.certificate_chain.clone(), self.private_key.clone_key())
            .map_err(rustls_error)
    }

    /// Run the `verify_client` hook, if any, against the requestor's certificate chain.
    pub(crate) fn check_client_chain(
        &self,
        chain: Option<&[CertificateDer<'static>]>,
    ) -> Result<()> {
        if let Some(verify) = &self.verify_client {
            let der: Vec<Vec<u8>> = chain
                .map(|certificates| certificates.iter().map(|c| c.to_vec()).collect())
                .unwrap_or_default();
            verify(&der)
                .map_err(|reason| Error::Io(std::io::Error::new(ErrorKind::InvalidData, reason)))?;
        }
        Ok(())
    }
}

/// A verifier that accepts any certificate, for the `unverified` modes.
#[derive(Debug)]
struct AcceptAnyCertificate {
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for AcceptAnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

fn pem_certificates(pem: &[u8]) -> Result<Vec<CertificateDer<'static>>> {
    let mut reader = BufReader::new(pem);
    Ok(rustls_pemfile::certs(&mut reader).collect::<std::io::Result<Vec<_>>>()?)
}

fn pem_private_key(pem: &[u8]) -> Result<PrivateKeyDer<'static>> {
    let mut reader = BufReader::new(pem);
    rustls_pemfile::private_key(&mut reader)?
        .ok_or_else(|| input_error("no private key in the PEM data"))
}

fn input_error(message: &str) -> Error {
    Error::Io(std::io::Error::new(
        ErrorKind::InvalidInput,
        message.to_owned(),
    ))
}

pub(crate) fn rustls_error(error: impl std::fmt::Display) -> Error {
    Error::Io(std::io::Error::new(
        ErrorKind::InvalidData,
        error.to_string(),
    ))
}

/// Connect a blocking stream and complete the TLS handshake.
pub(crate) fn connect(
    mut stream: std::net::TcpStream,
    tls: &TlsClient,
    server_name: ServerName<'static>,
) -> Result<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>> {
    let connection = rustls::ClientConnection::new(Arc::new(tls.config()?), server_name)
        .map_err(rustls_error)?;
    let mut connection = connection;
    connection.complete_io(&mut stream).map_err(rustls_error)?;
    tls.check_peer_chain(connection.peer_certificates())?;
    Ok(rustls::StreamOwned::new(connection, stream))
}

/// Accept a blocking stream and complete the TLS handshake.
pub(crate) fn accept(
    mut stream: std::net::TcpStream,
    tls: &TlsServer,
) -> Result<rustls::StreamOwned<rustls::ServerConnection, std::net::TcpStream>> {
    let connection =
        rustls::ServerConnection::new(Arc::new(tls.config()?)).map_err(rustls_error)?;
    let mut connection = connection;
    connection.complete_io(&mut stream).map_err(rustls_error)?;
    tls.check_client_chain(connection.peer_certificates())?;
    Ok(rustls::StreamOwned::new(connection, stream))
}

#[cfg(feature = "tokio-tls")]
/// Connect a Tokio stream and complete the TLS handshake.
pub(crate) async fn connect_async(
    stream: tokio::net::TcpStream,
    tls: &TlsClient,
    server_name: ServerName<'static>,
    timeout: Option<std::time::Duration>,
) -> Result<tokio_rustls::client::TlsStream<tokio::net::TcpStream>> {
    let connector = tokio_rustls::TlsConnector::from(Arc::new(tls.config()?));
    let handshake = connector.connect(server_name, stream);
    let stream = match timeout {
        Some(duration) => tokio::time::timeout(duration, handshake)
            .await
            .map_err(|_| handshake_timeout("waiting for the TLS handshake"))?,
        None => handshake.await,
    }
    .map_err(rustls_error)?;
    tls.check_peer_chain(stream.get_ref().1.peer_certificates())?;
    Ok(stream)
}

#[cfg(feature = "tokio-tls")]
/// Accept a Tokio stream and complete the TLS handshake.
pub(crate) async fn accept_async(
    stream: tokio::net::TcpStream,
    tls: &TlsServer,
    timeout: Option<std::time::Duration>,
) -> Result<tokio_rustls::server::TlsStream<tokio::net::TcpStream>> {
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(tls.config()?));
    let handshake = acceptor.accept(stream);
    let stream = match timeout {
        Some(duration) => tokio::time::timeout(duration, handshake)
            .await
            .map_err(|_| handshake_timeout("waiting for the TLS handshake"))?,
        None => handshake.await,
    }
    .map_err(rustls_error)?;
    tls.check_client_chain(stream.get_ref().1.peer_certificates())?;
    Ok(stream)
}

#[cfg(feature = "tokio-tls")]
fn handshake_timeout(what: &str) -> Error {
    Error::Io(std::io::Error::new(
        ErrorKind::TimedOut,
        format!("timed out {what}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pem(kind: &str, body: &str) -> String {
        format!("-----BEGIN {kind}-----\n{body}\n-----END {kind}-----\n")
    }

    #[test]
    fn a_roots_file_without_a_certificate_is_refused() {
        assert!(TlsClient::with_roots_pem(b"not a certificate").is_err());
    }

    #[test]
    fn a_provider_without_a_certificate_is_refused() {
        assert!(TlsServer::from_pem(b"not a certificate", b"not a key").is_err());
    }

    #[test]
    fn a_provider_without_a_private_key_is_refused() {
        let certificate = pem("CERTIFICATE", "AAAA");
        assert!(TlsServer::from_pem(certificate.as_bytes(), b"").is_err());
    }

    #[test]
    fn client_roots_without_a_certificate_are_refused() {
        let certificate = pem("CERTIFICATE", "AAAA");
        let key = pem("PRIVATE KEY", "AAAA");
        assert!(TlsServer::from_pem(certificate.as_bytes(), key.as_bytes())
            .unwrap()
            .require_client_certificate(b"not a certificate")
            .is_err());
    }

    #[test]
    fn a_client_without_a_private_key_is_refused() {
        let certificate = pem("CERTIFICATE", "AAAA");
        assert!(TlsClient::with_roots_pem(certificate.as_bytes())
            .unwrap()
            .with_client_certificate(certificate.as_bytes(), b"")
            .is_err());
    }

    #[test]
    fn an_unreachable_trust_anchor_is_reported() {
        let client = TlsClient {
            ca_certificates: Vec::new(),
            use_webpki_roots: false,
            validate: true,
            client_auth: None,
            verify_peer: None,
        };
        assert!(client.config().is_err());
    }

    #[test]
    fn an_invalid_ca_certificate_is_reported() {
        let certificate = pem("CERTIFICATE", "AAAA");
        let client = TlsClient::with_roots_pem(certificate.as_bytes()).unwrap();
        assert!(client.config().is_err());
    }
}
