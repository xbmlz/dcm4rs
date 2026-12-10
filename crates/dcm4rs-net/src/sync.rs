//! Blocking `std::net` association negotiation and the Verification service (PS3.8).

use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};

use crate::dimse;
use crate::error::{Error, Result};
use crate::pdu::{read_pdu, write_pdu, Associate, Pdu};
use crate::protocol::{self, ScpConfig, ScuConfig, CONTEXT_ID};

/// A Verification requestor (SCU).
///
/// [`Scu::connect`] performs the association negotiation; the peer must accept a presentation
/// context of the Verification SOP Class with Explicit VR Little Endian or Implicit VR Little
/// Endian.
#[derive(Debug)]
pub struct Scu {
    stream: TcpStream,
    transfer_syntax: String,
    max_pdu_length: usize,
    next_message_id: u16,
}

impl Scu {
    /// Connect to `addr` and negotiate an association for the Verification service.
    ///
    /// This blocks until the peer answers with A-ASSOCIATE-AC or A-ASSOCIATE-RJ.
    pub fn connect(addr: impl ToSocketAddrs, config: &ScuConfig) -> Result<Self> {
        let mut stream = TcpStream::connect(addr)?;
        stream.set_read_timeout(config.timeout)?;
        stream.set_write_timeout(config.timeout)?;

        write_pdu(&mut stream, &protocol::associate_request(config))?;
        let negotiated = protocol::negotiate(read_pdu(&mut stream)?)?;
        Ok(Self {
            stream,
            transfer_syntax: negotiated.transfer_syntax,
            max_pdu_length: negotiated.max_pdu_length,
            next_message_id: 1,
        })
    }

    /// The transfer syntax the peer accepted for the Verification context.
    pub fn transfer_syntax(&self) -> &str {
        &self.transfer_syntax
    }

    /// Send C-ECHO-RQ and wait for the C-ECHO-RSP.
    ///
    /// Returns an error when the status is not success.
    pub fn echo(&mut self) -> Result<()> {
        let message_id = self.next_message_id;
        self.next_message_id = self.next_message_id.wrapping_add(1);
        let command = dimse::echo_request(message_id)?;
        self.send_command(&command)?;

        let response = self.read_command()?;
        protocol::check_echo_response(&response, message_id)
    }

    /// Send A-RELEASE-RQ and wait for A-RELEASE-RP.
    pub fn release(&mut self) -> Result<()> {
        write_pdu(&mut self.stream, &Pdu::ReleaseRequest)?;
        match read_pdu(&mut self.stream)? {
            Pdu::ReleaseResponse => Ok(()),
            Pdu::Abort { source, reason } => Err(Error::Dimse(format!(
                "the peer aborted (source {source}, reason {reason})"
            ))),
            other => Err(Error::Pdu(format!(
                "expected an A-RELEASE-RP, got {other:?}"
            ))),
        }
    }

    fn send_command(&mut self, command: &[u8]) -> Result<()> {
        for pdv in protocol::command_pdvs(command, self.max_pdu_length, CONTEXT_ID)? {
            write_pdu(&mut self.stream, &Pdu::PData(vec![pdv]))?;
        }
        Ok(())
    }

    fn read_command(&mut self) -> Result<Vec<u8>> {
        let mut command = Vec::new();
        loop {
            match read_pdu(&mut self.stream)? {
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
                    let _ = write_pdu(&mut self.stream, &Pdu::ReleaseResponse);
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

/// A Verification provider (SCP).
///
/// [`Scp::serve_one`] accepts one TCP connection and serves its association until the peer
/// releases it or aborts. Call it in a loop (or from a thread per connection) to serve more.
#[derive(Debug)]
pub struct Scp {
    listener: TcpListener,
    config: ScpConfig,
}

impl Scp {
    /// Bind to `addr`; port zero asks the operating system for a free port.
    pub fn bind(addr: impl ToSocketAddrs) -> Result<Self> {
        Self::bind_with_config(addr, ScpConfig::default())
    }

    /// Bind to `addr` with explicit timeout and PDU-length settings.
    pub fn bind_with_config(addr: impl ToSocketAddrs, config: ScpConfig) -> Result<Self> {
        let listener = TcpListener::bind(addr)?;
        Ok(Self { listener, config })
    }

    /// The address the listener is bound to.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        Ok(self.listener.local_addr()?)
    }

    /// Accept one connection and serve its Verification association.
    pub fn serve_one(&self) -> Result<()> {
        let (mut stream, _) = self.listener.accept()?;
        stream.set_read_timeout(self.config.timeout)?;
        stream.set_write_timeout(self.config.timeout)?;
        self.handle(&mut stream)
    }

    fn handle(&self, stream: &mut TcpStream) -> Result<()> {
        let request = match read_pdu(stream)? {
            Pdu::AssociateRequest(request) => request,
            other => {
                return Err(Error::Pdu(format!(
                    "expected an A-ASSOCIATE-RQ, got {other:?}"
                )))
            }
        };
        self.negotiate(stream, &request)?;
        self.serve(stream)
    }

    fn negotiate(&self, stream: &mut TcpStream, request: &Associate) -> Result<()> {
        let response = protocol::accept_association(request, &self.config);
        write_pdu(stream, &response)?;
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
        Ok(())
    }

    fn serve(&self, stream: &mut TcpStream) -> Result<()> {
        let mut command = Vec::new();
        let mut context_id = 0u8;
        loop {
            match read_pdu(stream)? {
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
                        write_pdu(stream, &Pdu::PData(vec![pdv]))?;
                    }
                }
                Pdu::ReleaseRequest => {
                    write_pdu(stream, &Pdu::ReleaseResponse)?;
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

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    use dcm4rs::DataSet;

    use super::*;
    use crate::pdu::{Pdv, PresentationContext};
    use crate::protocol::{
        APPLICATION_CONTEXT, CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED, CONTEXT_ACCEPTED,
        IMPLEMENTATION_CLASS_UID, IMPLEMENTATION_VERSION, MAX_PDU_LENGTH,
    };

    fn fake_server<F>(handler: F) -> (SocketAddr, std::thread::JoinHandle<()>)
    where
        F: FnOnce(&mut TcpStream) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("address");
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("timeout");
            handler(&mut stream);
        });
        (addr, handle)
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

    #[test]
    fn an_association_rejection_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream);
            write_pdu(
                stream,
                &Pdu::AssociateReject {
                    result: 1,
                    source: 1,
                    reason: 2,
                },
            )
            .expect("reject");
        });
        let error = Scu::connect(addr, &ScuConfig::default()).unwrap_err();
        assert!(matches!(error, Error::Rejected { .. }));
        handle.join().expect("server thread");
    }

    #[test]
    fn an_accept_without_the_context_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream);
            write_pdu(stream, &acceptance(Vec::new())).expect("accept");
        });
        match Scu::connect(addr, &ScuConfig::default()).unwrap_err() {
            Error::Pdu(message) => assert!(message.contains("presentation context")),
            other => panic!("unexpected error: {other:?}"),
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn a_rejected_context_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream);
            let mut context = accepted_context();
            context.result = CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED;
            context.transfer_syntaxes.clear();
            write_pdu(stream, &acceptance(vec![context])).expect("accept");
        });
        match Scu::connect(addr, &ScuConfig::default()).unwrap_err() {
            Error::Dimse(message) => assert!(message.contains("rejected presentation context")),
            other => panic!("unexpected error: {other:?}"),
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn an_unexpected_association_response_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream);
            write_pdu(stream, &Pdu::ReleaseResponse).expect("release response");
        });
        match Scu::connect(addr, &ScuConfig::default()).unwrap_err() {
            Error::Pdu(message) => assert!(message.contains("expected an A-ASSOCIATE-AC")),
            other => panic!("unexpected error: {other:?}"),
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn a_failed_echo_status_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream).expect("association request");
            write_pdu(stream, &acceptance(vec![accepted_context()])).expect("accept");
            let command = command_bytes(read_pdu(stream).expect("command"));
            let set = dimse::decode(&command).expect("decode command");
            let message_id = set.u16(dimse::MESSAGE_ID).expect("message id");
            let response = response(message_id, dimse::C_ECHO_RESPONSE, 0xC000);
            write_pdu(
                stream,
                &Pdu::PData(vec![Pdv {
                    context_id: CONTEXT_ID,
                    command: true,
                    last: true,
                    data: response,
                }]),
            )
            .expect("response");
        });
        let mut scu = Scu::connect(addr, &ScuConfig::default()).expect("associate");
        match scu.echo() {
            Err(Error::Dimse(message)) => assert!(message.contains("0xC000"), "{message}"),
            other => panic!("unexpected result: {other:?}"),
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn a_release_during_echo_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream).expect("association request");
            write_pdu(stream, &acceptance(vec![accepted_context()])).expect("accept");
            let _ = read_pdu(stream).expect("command");
            write_pdu(stream, &Pdu::ReleaseRequest).expect("release request");
            let _ = read_pdu(stream).expect("release response");
        });
        let mut scu = Scu::connect(addr, &ScuConfig::default()).expect("associate");
        match scu.echo() {
            Err(Error::Dimse(message)) => assert!(message.contains("released")),
            other => panic!("unexpected result: {other:?}"),
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn an_abort_during_release_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream).expect("association request");
            write_pdu(stream, &acceptance(vec![accepted_context()])).expect("accept");
            let _ = read_pdu(stream).expect("release request");
            write_pdu(
                stream,
                &Pdu::Abort {
                    source: 2,
                    reason: 0,
                },
            )
            .expect("abort");
        });
        let mut scu = Scu::connect(addr, &ScuConfig::default()).expect("associate");
        match scu.release() {
            Err(Error::Dimse(message)) => assert!(message.contains("aborted")),
            other => panic!("unexpected result: {other:?}"),
        }
        handle.join().expect("server thread");
    }
}
