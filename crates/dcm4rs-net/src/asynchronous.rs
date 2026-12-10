//! Tokio-based Verification requestor and provider.

use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, ToSocketAddrs};

use crate::dimse;
use crate::error::{Error, Result};
use crate::pdu::{decode_pdu, encode_pdu, parse_header, Pdu};
use crate::protocol::{self, ScpConfig, ScuConfig, CONTEXT_ID};

fn timed_out(what: &str) -> Error {
    Error::Io(std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        format!("timed out {what}"),
    ))
}

async fn read_pdu(stream: &mut (impl AsyncRead + Unpin), timeout: Option<Duration>) -> Result<Pdu> {
    let read = async {
        let mut header = [0u8; 6];
        stream.read_exact(&mut header).await?;
        let (_, length) = parse_header(&header)?;
        let mut bytes = vec![0u8; length + 6];
        bytes[..6].copy_from_slice(&header);
        stream.read_exact(&mut bytes[6..]).await?;
        decode_pdu(&bytes)
    };
    match timeout {
        Some(duration) => tokio::time::timeout(duration, read)
            .await
            .map_err(|_| timed_out("waiting for a PDU"))?,
        None => read.await,
    }
}

async fn write_pdu(
    stream: &mut (impl AsyncWrite + Unpin),
    pdu: &Pdu,
    timeout: Option<Duration>,
) -> Result<()> {
    let bytes = encode_pdu(pdu)?;
    let write = async {
        stream.write_all(&bytes).await?;
        Ok::<(), std::io::Error>(())
    };
    match timeout {
        Some(duration) => tokio::time::timeout(duration, write)
            .await
            .map_err(|_| timed_out("writing a PDU"))??,
        None => write.await?,
    }
    Ok(())
}

/// A Tokio Verification requestor (SCU).
///
/// [`AsyncScu::connect`] performs the association negotiation; the peer must accept the
/// Verification SOP Class with Explicit VR Little Endian or Implicit VR Little Endian.
#[derive(Debug)]
pub struct AsyncScu {
    stream: TcpStream,
    transfer_syntax: String,
    max_pdu_length: usize,
    next_message_id: u16,
    timeout: Option<Duration>,
}

impl AsyncScu {
    /// Connect to `addr` and negotiate an association for the Verification service.
    pub async fn connect(addr: impl ToSocketAddrs, config: &ScuConfig) -> Result<Self> {
        let mut stream = TcpStream::connect(addr).await?;
        write_pdu(
            &mut stream,
            &protocol::associate_request(config),
            config.timeout,
        )
        .await?;
        let negotiated = protocol::negotiate(read_pdu(&mut stream, config.timeout).await?)?;
        Ok(Self {
            stream,
            transfer_syntax: negotiated.transfer_syntax,
            max_pdu_length: negotiated.max_pdu_length,
            next_message_id: 1,
            timeout: config.timeout,
        })
    }

    /// The transfer syntax the peer accepted for the Verification context.
    pub fn transfer_syntax(&self) -> &str {
        &self.transfer_syntax
    }

    /// Send C-ECHO-RQ and wait for the C-ECHO-RSP.
    pub async fn echo(&mut self) -> Result<()> {
        let message_id = self.next_message_id;
        self.next_message_id = self.next_message_id.wrapping_add(1);
        let command = dimse::echo_request(message_id)?;
        for pdv in protocol::command_pdvs(&command, self.max_pdu_length, CONTEXT_ID)? {
            write_pdu(&mut self.stream, &Pdu::PData(vec![pdv]), self.timeout).await?;
        }
        let response = self.read_command().await?;
        protocol::check_echo_response(&response, message_id)
    }

    /// Send A-RELEASE-RQ and wait for A-RELEASE-RP.
    pub async fn release(&mut self) -> Result<()> {
        write_pdu(&mut self.stream, &Pdu::ReleaseRequest, self.timeout).await?;
        match read_pdu(&mut self.stream, self.timeout).await? {
            Pdu::ReleaseResponse => Ok(()),
            Pdu::Abort { source, reason } => Err(Error::Dimse(format!(
                "the peer aborted (source {source}, reason {reason})"
            ))),
            other => Err(Error::Pdu(format!(
                "expected an A-RELEASE-RP, got {other:?}"
            ))),
        }
    }

    async fn read_command(&mut self) -> Result<Vec<u8>> {
        let mut command = Vec::new();
        loop {
            match read_pdu(&mut self.stream, self.timeout).await? {
                Pdu::PData(pdvs) => {
                    let mut last = false;
                    for pdv in pdvs {
                        if pdv.context_id != CONTEXT_ID {
                            continue;
                        }
                        if !pdv.command {
                            return Err(Error::Dimse(
                                "the peer sent a data set during a C-ECHO".to_owned(),
                            ));
                        }
                        command.extend_from_slice(&pdv.data);
                        last |= pdv.last;
                    }
                    if last {
                        return Ok(command);
                    }
                }
                Pdu::ReleaseRequest => {
                    let _ = write_pdu(&mut self.stream, &Pdu::ReleaseResponse, self.timeout).await;
                    return Err(Error::Dimse(
                        "the peer released the association during C-ECHO".to_owned(),
                    ));
                }
                Pdu::Abort { source, reason } => {
                    return Err(Error::Dimse(format!(
                        "the peer aborted (source {source}, reason {reason})"
                    )))
                }
                other => {
                    return Err(Error::Pdu(format!(
                        "unexpected PDU during C-ECHO: {other:?}"
                    )))
                }
            }
        }
    }
}

/// A Tokio Verification provider (SCP).
///
/// Use [`AsyncScp::serve_one`] in a loop, spawning a task per accepted connection, to run the
/// provider alongside an HTTP server on the same Tokio runtime.
#[derive(Debug)]
pub struct AsyncScp {
    listener: TcpListener,
    config: ScpConfig,
}

impl AsyncScp {
    /// Bind to `addr`; port zero asks the operating system for a free port.
    pub async fn bind(addr: impl ToSocketAddrs) -> Result<Self> {
        Self::bind_with_config(addr, ScpConfig::default()).await
    }

    /// Bind to `addr` with explicit timeout and PDU-length settings.
    pub async fn bind_with_config(addr: impl ToSocketAddrs, config: ScpConfig) -> Result<Self> {
        let listener = TcpListener::bind(addr).await?;
        Ok(Self { listener, config })
    }

    /// The address the listener is bound to.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        Ok(self.listener.local_addr()?)
    }

    /// Accept one connection and serve its Verification association.
    pub async fn serve_one(&self) -> Result<()> {
        let (stream, _) = self.listener.accept().await?;
        serve_connection(stream, self.config.clone()).await
    }

    /// Accept associations forever, spawning one Tokio task per connection.
    ///
    /// Errors from an individual association are passed to `on_error`; the accept loop keeps
    /// running. This is the method to spawn alongside an HTTP server on the same runtime.
    pub async fn serve<F>(self, on_error: F) -> Result<()>
    where
        F: Fn(Error) + Send + Sync + 'static,
    {
        let on_error = std::sync::Arc::new(on_error);
        loop {
            let (stream, _) = self.listener.accept().await?;
            let config = self.config.clone();
            let on_error = std::sync::Arc::clone(&on_error);
            tokio::spawn(async move {
                if let Err(error) = serve_connection(stream, config).await {
                    on_error(error);
                }
            });
        }
    }
}

async fn serve_connection(mut stream: TcpStream, config: ScpConfig) -> Result<()> {
    let request = match read_pdu(&mut stream, config.timeout).await? {
        Pdu::AssociateRequest(request) => request,
        other => {
            return Err(Error::Pdu(format!(
                "expected an A-ASSOCIATE-RQ, got {other:?}"
            )))
        }
    };
    let response = protocol::accept_association(&request, &config);
    write_pdu(&mut stream, &response, config.timeout).await?;
    if let Pdu::AssociateReject {
        result,
        source,
        reason,
    } = response
    {
        return Err(Error::Rejected {
            result,
            source,
            reason,
        });
    }
    serve_commands(stream, config).await
}

async fn serve_commands(mut stream: TcpStream, config: ScpConfig) -> Result<()> {
    let mut command = Vec::new();
    let mut context_id = 0u8;
    loop {
        match read_pdu(&mut stream, config.timeout).await? {
            Pdu::PData(pdvs) => {
                let mut last = false;
                for pdv in pdvs {
                    if !pdv.command {
                        return Err(Error::Dimse("a data set arrived during C-ECHO".to_owned()));
                    }
                    context_id = pdv.context_id;
                    command.extend_from_slice(&pdv.data);
                    last |= pdv.last;
                }
                if !last {
                    continue;
                }
                let set = dimse::decode(&command)?;
                command.clear();
                let field = set.u16(dimse::COMMAND_FIELD)?;
                if field != dimse::C_ECHO_REQUEST {
                    return Err(Error::Dimse(format!(
                        "unsupported command field 0x{field:04X}"
                    )));
                }
                let message_id = set.u16(dimse::MESSAGE_ID)?;
                let response = dimse::echo_response(message_id)?;
                for pdv in
                    protocol::command_pdvs(&response, config.max_pdu_length as usize, context_id)?
                {
                    write_pdu(&mut stream, &Pdu::PData(vec![pdv]), config.timeout).await?;
                }
            }
            Pdu::ReleaseRequest => {
                write_pdu(&mut stream, &Pdu::ReleaseResponse, config.timeout).await?;
                return Ok(());
            }
            Pdu::Abort { .. } => return Ok(()),
            other => {
                return Err(Error::Pdu(format!(
                    "unexpected PDU during a C-ECHO association: {other:?}"
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use dcm4rs::DataSet;

    use super::*;
    use crate::pdu::{Associate, Pdv, PresentationContext};
    use crate::protocol::{
        APPLICATION_CONTEXT, CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED, CONTEXT_ACCEPTED,
        IMPLEMENTATION_CLASS_UID, IMPLEMENTATION_VERSION, MAX_PDU_LENGTH,
    };

    fn timeout() -> Option<Duration> {
        Some(Duration::from_secs(5))
    }

    fn accepted_context() -> PresentationContext {
        PresentationContext {
            id: CONTEXT_ID,
            abstract_syntax: String::new(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: CONTEXT_ACCEPTED,
        }
    }

    fn acceptance(contexts: Vec<PresentationContext>) -> Pdu {
        Pdu::AssociateAccept(Associate {
            called_ae: "DCM4RS_SCP".to_owned(),
            calling_ae: "DCM4RS_SCU".to_owned(),
            application_context: APPLICATION_CONTEXT.to_owned(),
            presentation_contexts: contexts,
            max_pdu_length: MAX_PDU_LENGTH,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        })
    }

    fn command_bytes(pdu: Pdu) -> Vec<u8> {
        match pdu {
            Pdu::PData(pdvs) => pdvs
                .into_iter()
                .filter(|pdv| pdv.command)
                .flat_map(|pdv| pdv.data)
                .collect(),
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    fn response(message_id: u16, field: u16, status: u16) -> Vec<u8> {
        use dcm4rs::{Value, Vr};

        let mut set = DataSet::new();
        let _ = set.set(
            dimse::AFFECTED_SOP_CLASS_UID,
            Vr::Ui,
            Value::from_str(dimse::VERIFICATION_SOP_CLASS),
        );
        let _ = set.set(dimse::COMMAND_FIELD, Vr::Us, Value::from_u16s(&[field]));
        let _ = set.set(
            dimse::MESSAGE_ID_BEING_RESPONDED_TO,
            Vr::Us,
            Value::from_u16s(&[message_id]),
        );
        let _ = set.set(
            dimse::COMMAND_DATA_SET_TYPE,
            Vr::Us,
            Value::from_u16s(&[dimse::NO_DATA_SET]),
        );
        let _ = set.set(dimse::STATUS, Vr::Us, Value::from_u16s(&[status]));
        dimse::encode(&set).expect("encode response")
    }

    async fn listener() -> (TcpListener, SocketAddr) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("address");
        (listener, addr)
    }

    #[tokio::test]
    async fn an_association_rejection_is_reported() {
        let (listener, addr) = listener().await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let _ = read_pdu(&mut stream, timeout()).await;
            write_pdu(
                &mut stream,
                &Pdu::AssociateReject {
                    result: 1,
                    source: 1,
                    reason: 2,
                },
                timeout(),
            )
            .await
            .expect("reject");
        });
        let error = AsyncScu::connect(addr, &ScuConfig::default())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Rejected { .. }));
        server.await.expect("server task");
    }

    #[tokio::test]
    async fn an_accept_without_the_context_is_reported() {
        let (listener, addr) = listener().await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let _ = read_pdu(&mut stream, timeout()).await;
            write_pdu(&mut stream, &acceptance(Vec::new()), timeout())
                .await
                .expect("accept");
        });
        match AsyncScu::connect(addr, &ScuConfig::default())
            .await
            .unwrap_err()
        {
            Error::Pdu(message) => assert!(message.contains("presentation context")),
            other => panic!("unexpected error: {other:?}"),
        }
        server.await.expect("server task");
    }

    #[tokio::test]
    async fn a_rejected_context_is_reported() {
        let (listener, addr) = listener().await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let _ = read_pdu(&mut stream, timeout()).await;
            let mut context = accepted_context();
            context.result = CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED;
            context.transfer_syntaxes.clear();
            write_pdu(&mut stream, &acceptance(vec![context]), timeout())
                .await
                .expect("accept");
        });
        match AsyncScu::connect(addr, &ScuConfig::default())
            .await
            .unwrap_err()
        {
            Error::Dimse(message) => assert!(message.contains("rejected presentation context")),
            other => panic!("unexpected error: {other:?}"),
        }
        server.await.expect("server task");
    }

    #[tokio::test]
    async fn an_unexpected_association_response_is_reported() {
        let (listener, addr) = listener().await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let _ = read_pdu(&mut stream, timeout()).await;
            write_pdu(&mut stream, &Pdu::ReleaseResponse, timeout())
                .await
                .expect("release response");
        });
        match AsyncScu::connect(addr, &ScuConfig::default())
            .await
            .unwrap_err()
        {
            Error::Pdu(message) => assert!(message.contains("expected an A-ASSOCIATE-AC")),
            other => panic!("unexpected error: {other:?}"),
        }
        server.await.expect("server task");
    }

    #[tokio::test]
    async fn a_failed_echo_status_is_reported() {
        let (listener, addr) = listener().await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let _ = read_pdu(&mut stream, timeout())
                .await
                .expect("association request");
            write_pdu(
                &mut stream,
                &acceptance(vec![accepted_context()]),
                timeout(),
            )
            .await
            .expect("accept");
            let command = command_bytes(read_pdu(&mut stream, timeout()).await.expect("command"));
            let set = dimse::decode(&command).expect("decode command");
            let message_id = set.u16(dimse::MESSAGE_ID).expect("message id");
            let response = response(message_id, dimse::C_ECHO_RESPONSE, 0xC000);
            write_pdu(
                &mut stream,
                &Pdu::PData(vec![Pdv {
                    context_id: CONTEXT_ID,
                    command: true,
                    last: true,
                    data: response,
                }]),
                timeout(),
            )
            .await
            .expect("response");
        });
        let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
            .await
            .expect("associate");
        match scu.echo().await {
            Err(Error::Dimse(message)) => assert!(message.contains("0xC000"), "{message}"),
            other => panic!("unexpected result: {other:?}"),
        }
        server.await.expect("server task");
    }

    #[tokio::test]
    async fn a_release_during_echo_is_reported() {
        let (listener, addr) = listener().await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let _ = read_pdu(&mut stream, timeout())
                .await
                .expect("association request");
            write_pdu(
                &mut stream,
                &acceptance(vec![accepted_context()]),
                timeout(),
            )
            .await
            .expect("accept");
            let _ = read_pdu(&mut stream, timeout()).await.expect("command");
            write_pdu(&mut stream, &Pdu::ReleaseRequest, timeout())
                .await
                .expect("release request");
            let _ = read_pdu(&mut stream, timeout())
                .await
                .expect("release response");
        });
        let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
            .await
            .expect("associate");
        match scu.echo().await {
            Err(Error::Dimse(message)) => assert!(message.contains("released")),
            other => panic!("unexpected result: {other:?}"),
        }
        server.await.expect("server task");
    }

    #[tokio::test]
    async fn an_abort_during_release_is_reported() {
        let (listener, addr) = listener().await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let _ = read_pdu(&mut stream, timeout())
                .await
                .expect("association request");
            write_pdu(
                &mut stream,
                &acceptance(vec![accepted_context()]),
                timeout(),
            )
            .await
            .expect("accept");
            let _ = read_pdu(&mut stream, timeout())
                .await
                .expect("release request");
            write_pdu(
                &mut stream,
                &Pdu::Abort {
                    source: 2,
                    reason: 0,
                },
                timeout(),
            )
            .await
            .expect("abort");
        });
        let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
            .await
            .expect("associate");
        match scu.release().await {
            Err(Error::Dimse(message)) => assert!(message.contains("aborted")),
            other => panic!("unexpected result: {other:?}"),
        }
        server.await.expect("server task");
    }
}
