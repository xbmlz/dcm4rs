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
        self.handle(stream).await
    }

    async fn handle(&self, mut stream: TcpStream) -> Result<()> {
        let request = match read_pdu(&mut stream, self.config.timeout).await? {
            Pdu::AssociateRequest(request) => request,
            other => {
                return Err(Error::Pdu(format!(
                    "expected an A-ASSOCIATE-RQ, got {other:?}"
                )))
            }
        };
        let response = protocol::accept_association(&request, &self.config);
        write_pdu(&mut stream, &response, self.config.timeout).await?;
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
        self.serve(stream).await
    }

    async fn serve(&self, mut stream: TcpStream) -> Result<()> {
        let mut command = Vec::new();
        let mut context_id = 0u8;
        loop {
            match read_pdu(&mut stream, self.config.timeout).await? {
                Pdu::PData(pdvs) => {
                    let mut last = false;
                    for pdv in pdvs {
                        if !pdv.command {
                            return Err(Error::Dimse(
                                "a data set arrived during C-ECHO".to_owned(),
                            ));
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
                    for pdv in protocol::command_pdvs(
                        &response,
                        self.config.max_pdu_length as usize,
                        context_id,
                    )? {
                        write_pdu(&mut stream, &Pdu::PData(vec![pdv]), self.config.timeout).await?;
                    }
                }
                Pdu::ReleaseRequest => {
                    write_pdu(&mut stream, &Pdu::ReleaseResponse, self.config.timeout).await?;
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
}
