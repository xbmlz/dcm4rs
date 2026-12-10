//! Association negotiation and the Verification service (PS3.8 Sections 7 to 9).

use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::time::Duration;

use dcm4rs::DataSet;

use crate::dimse;
use crate::error::{Error, Result};
use crate::pdu::{read_pdu, write_pdu, Associate, Pdu, Pdv, PresentationContext};

const APPLICATION_CONTEXT: &str = "1.2.840.10008.3.1.1.1";
const IMPLEMENTATION_CLASS_UID: &str = "2.25.101434506383359568524238503030854870362";
const IMPLEMENTATION_VERSION: &str = "DCM4RS_NET_0.4";
const MAX_PDU_LENGTH: u32 = 16384;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const CONTEXT_ID: u8 = 1;
const SUPPORTED_TRANSFER_SYNTAXES: [&str; 2] = ["1.2.840.10008.1.2.1", "1.2.840.10008.1.2"];

const CONTEXT_ACCEPTED: u8 = 0;
const CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED: u8 = 3;
const CONTEXT_TRANSFER_SYNTAXES_NOT_SUPPORTED: u8 = 4;

const REJECTED_PERMANENT: u8 = 1;
const SOURCE_UL_SERVICE_USER: u8 = 1;
const REASON_APPLICATION_CONTEXT_NOT_SUPPORTED: u8 = 7;

/// Configuration for a Verification requestor.
#[derive(Clone, Debug)]
pub struct ScuConfig {
    /// Calling AE title; at most 16 characters.
    pub calling_ae: String,
    /// Called AE title; at most 16 characters.
    pub called_ae: String,
    /// Socket read and write timeout; `None` waits forever.
    pub timeout: Option<Duration>,
}

impl Default for ScuConfig {
    fn default() -> Self {
        Self {
            calling_ae: "DCM4RS_SCU".to_owned(),
            called_ae: "ANY-SCP".to_owned(),
            timeout: Some(DEFAULT_TIMEOUT),
        }
    }
}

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

        let request = Pdu::AssociateRequest(Associate {
            called_ae: config.called_ae.clone(),
            calling_ae: config.calling_ae.clone(),
            application_context: APPLICATION_CONTEXT.to_owned(),
            presentation_contexts: vec![PresentationContext {
                id: CONTEXT_ID,
                abstract_syntax: dimse::VERIFICATION_SOP_CLASS.to_owned(),
                transfer_syntaxes: SUPPORTED_TRANSFER_SYNTAXES
                    .iter()
                    .map(|syntax| (*syntax).to_owned())
                    .collect(),
                result: 0,
            }],
            max_pdu_length: MAX_PDU_LENGTH,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        });
        write_pdu(&mut stream, &request)?;

        match read_pdu(&mut stream)? {
            Pdu::AssociateAccept(accept) => {
                let context = accept
                    .presentation_contexts
                    .iter()
                    .find(|context| context.id == CONTEXT_ID)
                    .ok_or_else(|| {
                        Error::Pdu("the accept carries no presentation context".to_owned())
                    })?;
                if context.result != CONTEXT_ACCEPTED {
                    return Err(Error::Dimse(format!(
                        "the peer rejected presentation context {CONTEXT_ID} (result {})",
                        context.result
                    )));
                }
                let transfer_syntax =
                    context.transfer_syntaxes.first().cloned().ok_or_else(|| {
                        Error::Pdu("the accepted context names no transfer syntax".to_owned())
                    })?;
                let max_pdu_length = if accept.max_pdu_length == 0 {
                    MAX_PDU_LENGTH as usize
                } else {
                    (accept.max_pdu_length as usize).min(MAX_PDU_LENGTH as usize)
                };
                Ok(Self {
                    stream,
                    transfer_syntax,
                    max_pdu_length,
                    next_message_id: 1,
                })
            }
            Pdu::AssociateReject {
                result,
                source,
                reason,
            } => Err(Error::Rejected {
                result,
                source,
                reason,
            }),
            other => Err(Error::Pdu(format!(
                "expected an A-ASSOCIATE-AC, got {other:?}"
            ))),
        }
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
        let field = response.u16(dimse::COMMAND_FIELD)?;
        if field != dimse::C_ECHO_RESPONSE {
            return Err(Error::Dimse(format!(
                "expected C-ECHO-RSP, got command field 0x{field:04X}"
            )));
        }
        let responded = response.u16(dimse::MESSAGE_ID_BEING_RESPONDED_TO)?;
        if responded != message_id {
            return Err(Error::Dimse(format!(
                "the response answers message {responded}, expected {message_id}"
            )));
        }
        let status = response.u16(dimse::STATUS)?;
        if status != dimse::STATUS_SUCCESS {
            return Err(Error::Dimse(format!(
                "C-ECHO failed with status 0x{status:04X}"
            )));
        }
        Ok(())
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
        if command.is_empty() {
            return Err(Error::Dimse(
                "refusing to send an empty command set".to_owned(),
            ));
        }
        let chunk = self.max_pdu_length.saturating_sub(12).max(1);
        let mut offset = 0;
        while offset < command.len() {
            let end = (offset + chunk).min(command.len());
            let last = end == command.len();
            write_pdu(
                &mut self.stream,
                &Pdu::PData(vec![Pdv {
                    context_id: CONTEXT_ID,
                    command: true,
                    last,
                    data: command[offset..end].to_vec(),
                }]),
            )?;
            offset = end;
        }
        Ok(())
    }

    fn read_command(&mut self) -> Result<DataSet> {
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
                        return dimse::decode(&command);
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
    timeout: Option<Duration>,
    max_pdu_length: u32,
}

impl Scp {
    /// Bind to `addr`; port zero asks the operating system for a free port.
    pub fn bind(addr: impl ToSocketAddrs) -> Result<Self> {
        let listener = TcpListener::bind(addr)?;
        Ok(Self {
            listener,
            timeout: Some(DEFAULT_TIMEOUT),
            max_pdu_length: MAX_PDU_LENGTH,
        })
    }

    /// The address the listener is bound to.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        Ok(self.listener.local_addr()?)
    }

    /// Accept one connection and serve its Verification association.
    pub fn serve_one(&self) -> Result<()> {
        let (mut stream, _) = self.listener.accept()?;
        stream.set_read_timeout(self.timeout)?;
        stream.set_write_timeout(self.timeout)?;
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
        if request.application_context != APPLICATION_CONTEXT {
            let rejection = Pdu::AssociateReject {
                result: REJECTED_PERMANENT,
                source: SOURCE_UL_SERVICE_USER,
                reason: REASON_APPLICATION_CONTEXT_NOT_SUPPORTED,
            };
            write_pdu(stream, &rejection)?;
            return Err(Error::Rejected {
                result: REJECTED_PERMANENT,
                source: SOURCE_UL_SERVICE_USER,
                reason: REASON_APPLICATION_CONTEXT_NOT_SUPPORTED,
            });
        }

        let mut contexts = Vec::new();
        for proposed in &request.presentation_contexts {
            let accepted_transfer_syntax =
                if proposed.abstract_syntax == dimse::VERIFICATION_SOP_CLASS {
                    proposed
                        .transfer_syntaxes
                        .iter()
                        .find(|syntax| SUPPORTED_TRANSFER_SYNTAXES.contains(&syntax.as_str()))
                        .cloned()
                } else {
                    None
                };
            let (result, transfer_syntaxes) = match accepted_transfer_syntax {
                Some(syntax) => (CONTEXT_ACCEPTED, vec![syntax]),
                None if proposed.abstract_syntax != dimse::VERIFICATION_SOP_CLASS => {
                    (CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED, Vec::new())
                }
                None => (CONTEXT_TRANSFER_SYNTAXES_NOT_SUPPORTED, Vec::new()),
            };
            contexts.push(PresentationContext {
                id: proposed.id,
                abstract_syntax: proposed.abstract_syntax.clone(),
                transfer_syntaxes,
                result,
            });
        }

        let accept = Associate {
            called_ae: request.called_ae.clone(),
            calling_ae: request.calling_ae.clone(),
            application_context: APPLICATION_CONTEXT.to_owned(),
            presentation_contexts: contexts,
            max_pdu_length: self.max_pdu_length,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        };
        write_pdu(stream, &Pdu::AssociateAccept(accept))?;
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
                    let chunk = (self.max_pdu_length as usize).saturating_sub(12).max(1);
                    let mut offset = 0;
                    while offset < response.len() {
                        let end = (offset + chunk).min(response.len());
                        let last = end == response.len();
                        write_pdu(
                            stream,
                            &Pdu::PData(vec![Pdv {
                                context_id,
                                command: true,
                                last,
                                data: response[offset..end].to_vec(),
                            }]),
                        )?;
                        offset = end;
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

    use super::*;

    fn connected() -> (TcpStream, TcpStream, Scp) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("address");
        let client = TcpStream::connect(addr).expect("connect");
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        let (server, _) = listener.accept().expect("accept");
        let scp = Scp {
            listener,
            timeout: Some(DEFAULT_TIMEOUT),
            max_pdu_length: MAX_PDU_LENGTH,
        };
        (client, server, scp)
    }

    fn request(
        application_context: &str,
        abstract_syntax: &str,
        transfer_syntaxes: &[&str],
    ) -> Associate {
        Associate {
            called_ae: "DCM4RS_SCP".to_owned(),
            calling_ae: "DCM4RS_SCU".to_owned(),
            application_context: application_context.to_owned(),
            presentation_contexts: vec![PresentationContext {
                id: 1,
                abstract_syntax: abstract_syntax.to_owned(),
                transfer_syntaxes: transfer_syntaxes
                    .iter()
                    .map(|syntax| (*syntax).to_owned())
                    .collect(),
                result: 0,
            }],
            max_pdu_length: MAX_PDU_LENGTH,
            implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
            implementation_version: IMPLEMENTATION_VERSION.to_owned(),
        }
    }

    #[test]
    fn a_wrong_application_context_is_rejected() {
        let (mut client, mut server, scp) = connected();
        let request = request(
            "1.2.3",
            dimse::VERIFICATION_SOP_CLASS,
            &["1.2.840.10008.1.2.1"],
        );
        match scp.negotiate(&mut server, &request) {
            Err(Error::Rejected {
                result,
                source,
                reason,
            }) => assert_eq!(
                (result, source, reason),
                (
                    REJECTED_PERMANENT,
                    SOURCE_UL_SERVICE_USER,
                    REASON_APPLICATION_CONTEXT_NOT_SUPPORTED
                )
            ),
            other => panic!("unexpected result: {other:?}"),
        }
        match read_pdu(&mut client).expect("rejection") {
            Pdu::AssociateReject {
                result,
                source,
                reason,
            } => assert_eq!(
                (result, source, reason),
                (
                    REJECTED_PERMANENT,
                    SOURCE_UL_SERVICE_USER,
                    REASON_APPLICATION_CONTEXT_NOT_SUPPORTED
                )
            ),
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn an_unsupported_abstract_syntax_is_not_accepted() {
        let (mut client, mut server, scp) = connected();
        let request = request(APPLICATION_CONTEXT, "1.2.3", &["1.2.840.10008.1.2.1"]);
        scp.negotiate(&mut server, &request)
            .expect("accept association");
        match read_pdu(&mut client).expect("accept") {
            Pdu::AssociateAccept(accept) => {
                assert_eq!(
                    accept.presentation_contexts[0].result,
                    CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED
                );
                assert!(accept.presentation_contexts[0].transfer_syntaxes.is_empty());
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn an_unsupported_transfer_syntax_is_not_accepted() {
        let (mut client, mut server, scp) = connected();
        let request = request(
            APPLICATION_CONTEXT,
            dimse::VERIFICATION_SOP_CLASS,
            &["1.2.3"],
        );
        scp.negotiate(&mut server, &request)
            .expect("accept association");
        match read_pdu(&mut client).expect("accept") {
            Pdu::AssociateAccept(accept) => {
                assert_eq!(
                    accept.presentation_contexts[0].result,
                    CONTEXT_TRANSFER_SYNTAXES_NOT_SUPPORTED
                );
                assert!(accept.presentation_contexts[0].transfer_syntaxes.is_empty());
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

    #[test]
    fn the_first_supported_transfer_syntax_is_accepted() {
        let (mut client, mut server, scp) = connected();
        let request = request(
            APPLICATION_CONTEXT,
            dimse::VERIFICATION_SOP_CLASS,
            &["1.2.3", "1.2.840.10008.1.2"],
        );
        scp.negotiate(&mut server, &request)
            .expect("accept association");
        match read_pdu(&mut client).expect("accept") {
            Pdu::AssociateAccept(accept) => {
                assert_eq!(accept.presentation_contexts[0].result, CONTEXT_ACCEPTED);
                assert_eq!(
                    accept.presentation_contexts[0].transfer_syntaxes,
                    vec!["1.2.840.10008.1.2"]
                );
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }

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
            id: 1,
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
