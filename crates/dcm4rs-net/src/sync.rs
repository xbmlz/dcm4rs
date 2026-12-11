//! Blocking `std::net` association negotiation, Verification, C-STORE, C-FIND, C-GET and C-MOVE
//! (PS3.8, PS3.7).

use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::Arc;

use dcm4rs::DataSet;

use crate::dimse::{self, Command};
use crate::error::{Error, Result};
use crate::pdu::{read_pdu, write_pdu, Pdu, Pdv};
use crate::protocol::{
    self, AcceptedContext, ContextProposal, FindRequest, GetRequest, GetResult, MoveRequest,
    MoveResult, ScpConfig, ScpHandler, ScuConfig, StoreRequest, StoreResponse,
};

/// A DIMSE requestor for Verification, C-STORE, C-FIND, C-GET and C-MOVE.
///
/// [`Scu::connect`] proposes the Verification context; [`Scu::connect_with_contexts`] proposes
/// arbitrary presentation contexts, such as a Storage SOP Class next to Verification.
#[derive(Debug)]
pub struct Scu {
    stream: TcpStream,
    contexts: Vec<AcceptedContext>,
    max_pdu_length: usize,
    next_message_id: u16,
}

impl Scu {
    /// Connect to `addr` and negotiate a Verification association.
    pub fn connect(addr: impl ToSocketAddrs, config: &ScuConfig) -> Result<Self> {
        let proposals = [protocol::verification_context()];
        Self::connect_with_contexts(addr, config, &proposals)
    }

    /// Connect to `addr` and negotiate the supplied presentation contexts.
    pub fn connect_with_contexts(
        addr: impl ToSocketAddrs,
        config: &ScuConfig,
        proposals: &[ContextProposal],
    ) -> Result<Self> {
        let mut stream = TcpStream::connect(addr)?;
        stream.set_read_timeout(config.timeout)?;
        stream.set_write_timeout(config.timeout)?;

        write_pdu(
            &mut stream,
            &protocol::associate_request_with_contexts(config, proposals),
        )?;
        let (contexts, max_pdu_length) =
            protocol::negotiate_contexts(read_pdu(&mut stream)?, proposals)?;
        Ok(Self {
            stream,
            contexts,
            max_pdu_length,
            next_message_id: 1,
        })
    }

    /// The presentation contexts the peer accepted.
    pub fn contexts(&self) -> &[AcceptedContext] {
        &self.contexts
    }

    /// The transfer syntax accepted for Verification, or for the first context when the
    /// association has no Verification context.
    pub fn transfer_syntax(&self) -> &str {
        self.contexts
            .iter()
            .find(|context| context.abstract_syntax == dimse::VERIFICATION_SOP_CLASS)
            .or_else(|| self.contexts.first())
            .map(|context| context.transfer_syntax.as_str())
            .unwrap_or("")
    }

    /// Send C-ECHO-RQ and wait for the C-ECHO-RSP.
    pub fn echo(&mut self) -> Result<()> {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == dimse::VERIFICATION_SOP_CLASS)
            .ok_or_else(|| Error::Dimse("the peer accepted no Verification context".to_owned()))?;
        let context_id = context.id;
        let message_id = self.next_message_id();
        let command = dimse::echo_request(message_id)?;
        self.send_command(context_id, &command)?;
        let response = self.read_command(context_id)?;
        protocol::check_echo_response(&response, message_id)
    }

    /// Send C-STORE-RQ for `dataset` and return the peer's status.
    ///
    /// The association must have an accepted context whose abstract syntax is `sop_class`.
    pub fn store(
        &mut self,
        sop_class: &str,
        sop_instance: &str,
        dataset: &DataSet,
    ) -> Result<StoreResponse> {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        let context_id = context.id;
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        let data = dataset.write(transfer_syntax)?;

        let message_id = self.next_message_id();
        let command = dimse::store_request(sop_class, sop_instance, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &data)?;

        let response = self.read_command(context_id)?;
        let status = dimse::check_store_response(&response, message_id)?;
        Ok(StoreResponse { status })
    }

    /// Send C-FIND-RQ and invoke `on_response` for each pending response.
    ///
    /// Returns the final status. Returning an error from `on_response` stops delivering further
    /// responses; the rest are drained so the association stays usable, and the error is returned
    /// in place of the final status.
    pub fn find<F>(&mut self, sop_class: &str, query: &DataSet, mut on_response: F) -> Result<u16>
    where
        F: FnMut(&DataSet) -> Result<()>,
    {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        let context_id = context.id;
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        let query_bytes = query.write(transfer_syntax)?;

        let message_id = self.next_message_id();
        let command = dimse::find_request(sop_class, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &query_bytes)?;

        let mut callback_error = None;
        loop {
            let command = self.read_command(context_id)?;
            let response = dimse::parse_response(&command)?;
            if response.has_data {
                let data = self.read_data(context_id)?;
                let dataset = DataSet::read(&data, transfer_syntax)?;
                if callback_error.is_none() {
                    if let Err(error) = on_response(&dataset) {
                        callback_error = Some(error);
                    }
                }
            }
            if !dimse::is_pending(response.status) {
                if let Some(error) = callback_error {
                    return Err(error);
                }
                return Ok(response.status);
            }
        }
    }

    /// Send C-GET-RQ and invoke `on_store` for each C-STORE-RQ the peer sends.
    ///
    /// The association must have an accepted context for `sop_class`, plus presentation contexts
    /// for the Storage SOP Classes the peer may send. Returns the final status and sub-operation
    /// counts.
    pub fn get<F>(&mut self, sop_class: &str, query: &DataSet, mut on_store: F) -> Result<GetResult>
    where
        F: FnMut(StoreRequest<'_>) -> Result<StoreResponse>,
    {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        let context_id = context.id;
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        let query_bytes = query.write(transfer_syntax)?;

        let message_id = self.next_message_id();
        let command = dimse::get_request(sop_class, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &query_bytes)?;

        let mut callback_error = None;
        loop {
            let (command, response_context) = self.read_any_command()?;
            let field = dimse::command_field(&command)?;
            if field == dimse::C_GET_RESPONSE {
                let response = dimse::check_get_response(&command, message_id)?;
                if !dimse::is_pending(response.status) {
                    if let Some(error) = callback_error {
                        return Err(error);
                    }
                    return Ok(GetResult {
                        status: response.status,
                        completed: response.completed,
                        failed: response.failed,
                        warning: response.warning,
                    });
                }
                continue;
            }

            match dimse::parse_command(&command)? {
                Command::Store {
                    message_id: store_message_id,
                    sop_class: store_sop_class,
                    sop_instance,
                    has_data,
                } => {
                    let data = if has_data {
                        self.read_data(response_context)?
                    } else {
                        Vec::new()
                    };
                    let status = match self
                        .contexts
                        .iter()
                        .find(|context| context.id == response_context)
                    {
                        None => dimse::STATUS_CANNOT_UNDERSTAND,
                        Some(context) if context.abstract_syntax != store_sop_class => {
                            dimse::STATUS_SOP_CLASS_NOT_SUPPORTED
                        }
                        Some(_) if !has_data => dimse::STATUS_CANNOT_UNDERSTAND,
                        Some(context) => {
                            let request = StoreRequest {
                                sop_class: &store_sop_class,
                                sop_instance: &sop_instance,
                                transfer_syntax: &context.transfer_syntax,
                                data: &data,
                            };
                            if callback_error.is_some() {
                                dimse::STATUS_CANNOT_UNDERSTAND
                            } else {
                                match on_store(request) {
                                    Ok(response) => response.status,
                                    Err(error) => {
                                        callback_error = Some(error);
                                        dimse::STATUS_CANNOT_UNDERSTAND
                                    }
                                }
                            }
                        }
                    };
                    let response = dimse::store_response(
                        &store_sop_class,
                        &sop_instance,
                        store_message_id,
                        status,
                    )?;
                    self.send_command(response_context, &response)?;
                }
                other => {
                    return Err(Error::Dimse(format!(
                        "unexpected command during C-GET: {other:?}"
                    )))
                }
            }
        }
    }

    /// Send C-MOVE-RQ and wait for the C-MOVE-RSPs.
    ///
    /// The peer sends the instances to the move destination AE, not on this association. To
    /// receive them, point `destination` at an [`Scp`] this process serves. The association must
    /// have an accepted context for `sop_class`. Returns the final status and sub-operation
    /// counts.
    pub fn send_move(
        &mut self,
        sop_class: &str,
        destination: &str,
        query: &DataSet,
    ) -> Result<MoveResult> {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        let context_id = context.id;
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        let query_bytes = query.write(transfer_syntax)?;

        let message_id = self.next_message_id();
        let command = dimse::move_request(sop_class, destination, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &query_bytes)?;

        loop {
            let command = self.read_command(context_id)?;
            let response = dimse::check_move_response(&command, message_id)?;
            if !dimse::is_pending(response.status) {
                return Ok(MoveResult {
                    status: response.status,
                    completed: response.completed,
                    failed: response.failed,
                    warning: response.warning,
                });
            }
        }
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

    fn next_message_id(&mut self) -> u16 {
        let message_id = self.next_message_id;
        self.next_message_id = self.next_message_id.wrapping_add(1);
        message_id
    }

    fn send_command(&mut self, context_id: u8, command: &[u8]) -> Result<()> {
        for pdv in protocol::command_pdvs(command, self.max_pdu_length, context_id)? {
            write_pdu(&mut self.stream, &Pdu::PData(vec![pdv]))?;
        }
        Ok(())
    }

    fn send_data(&mut self, context_id: u8, data: &[u8]) -> Result<()> {
        for pdv in protocol::data_pdvs(data, self.max_pdu_length, context_id) {
            write_pdu(&mut self.stream, &Pdu::PData(vec![pdv]))?;
        }
        Ok(())
    }

    fn read_data(&mut self, context_id: u8) -> Result<Vec<u8>> {
        let mut data = Vec::new();
        loop {
            match read_pdu(&mut self.stream)? {
                Pdu::PData(pdvs) => {
                    let mut last = false;
                    for pdv in pdvs {
                        if pdv.context_id != context_id {
                            continue;
                        }
                        if pdv.command {
                            return Err(Error::Dimse(
                                "the peer sent a command while a data set was expected".to_owned(),
                            ));
                        }
                        data.extend_from_slice(&pdv.data);
                        last |= pdv.last;
                    }
                    if last {
                        return Ok(data);
                    }
                }
                Pdu::ReleaseRequest => {
                    let _ = write_pdu(&mut self.stream, &Pdu::ReleaseResponse);
                    return Err(Error::Dimse(
                        "the peer released the association during a request".to_owned(),
                    ));
                }
                Pdu::Abort { source, reason } => {
                    return Err(Error::Dimse(format!(
                        "the peer aborted (source {source}, reason {reason})"
                    )))
                }
                other => {
                    return Err(Error::Pdu(format!(
                        "unexpected PDU while reading a data set: {other:?}"
                    )))
                }
            }
        }
    }

    fn read_command(&mut self, context_id: u8) -> Result<Vec<u8>> {
        let mut command = Vec::new();
        loop {
            match read_pdu(&mut self.stream)? {
                Pdu::PData(pdvs) => {
                    let mut last = false;
                    for pdv in pdvs {
                        if pdv.context_id != context_id {
                            continue;
                        }
                        if !pdv.command {
                            return Err(Error::Dimse(
                                "the peer sent a data set in a command response".to_owned(),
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
                        "the peer released the association during a request".to_owned(),
                    ));
                }
                Pdu::Abort { source, reason } => {
                    return Err(Error::Dimse(format!(
                        "the peer aborted (source {source}, reason {reason})"
                    )))
                }
                other => {
                    return Err(Error::Pdu(format!(
                        "unexpected PDU during a request: {other:?}"
                    )))
                }
            }
        }
    }

    fn read_any_command(&mut self) -> Result<(Vec<u8>, u8)> {
        let mut command = Vec::new();
        let mut context_id = 0u8;
        loop {
            match read_pdu(&mut self.stream)? {
                Pdu::PData(pdvs) => {
                    let mut last = false;
                    for pdv in pdvs {
                        if !pdv.command {
                            return Err(Error::Dimse(
                                "the peer sent a data set where a command was expected".to_owned(),
                            ));
                        }
                        context_id = pdv.context_id;
                        command.extend_from_slice(&pdv.data);
                        last |= pdv.last;
                    }
                    if last {
                        return Ok((command, context_id));
                    }
                }
                Pdu::ReleaseRequest => {
                    let _ = write_pdu(&mut self.stream, &Pdu::ReleaseResponse);
                    return Err(Error::Dimse(
                        "the peer released the association during a request".to_owned(),
                    ));
                }
                Pdu::Abort { source, reason } => {
                    return Err(Error::Dimse(format!(
                        "the peer aborted (source {source}, reason {reason})"
                    )))
                }
                other => {
                    return Err(Error::Pdu(format!(
                        "unexpected PDU during a request: {other:?}"
                    )))
                }
            }
        }
    }
}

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
        let (mut stream, _) = self.listener.accept()?;
        stream.set_read_timeout(self.config.timeout)?;
        stream.set_write_timeout(self.config.timeout)?;
        serve_connection(&mut stream, &self.config, self.handler.as_ref())
    }
}

fn serve_connection(
    stream: &mut TcpStream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
) -> Result<()> {
    let request = match read_pdu(stream)? {
        Pdu::AssociateRequest(request) => request,
        other => {
            return Err(Error::Pdu(format!(
                "expected an A-ASSOCIATE-RQ, got {other:?}"
            )))
        }
    };
    let (response, accepted) = protocol::accept_association(&request, config, handler);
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
    serve_commands(stream, config, &accepted, handler, &request.called_ae)
}

fn serve_commands(
    stream: &mut TcpStream,
    config: &ScpConfig,
    accepted: &[AcceptedContext],
    handler: &dyn ScpHandler,
    own_ae: &str,
) -> Result<()> {
    let mut next_message_id = 1u16;
    loop {
        match read_pdu(stream)? {
            Pdu::PData(pdvs) => {
                let (command, context_id) = read_command_pdvs(stream, pdvs)?;
                match dimse::parse_command(&command)? {
                    Command::Echo { message_id } => {
                        let is_verification = accepted.iter().any(|context| {
                            context.id == context_id
                                && context.abstract_syntax == dimse::VERIFICATION_SOP_CLASS
                        });
                        if !is_verification {
                            return Err(Error::Dimse(format!(
                                "C-ECHO on context {context_id} is not Verification"
                            )));
                        }
                        let response = dimse::echo_response(message_id)?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::Store {
                        message_id,
                        sop_class,
                        sop_instance,
                        has_data,
                    } => {
                        let data = if has_data {
                            read_data(stream)?
                        } else {
                            Vec::new()
                        };
                        let status = match accepted.iter().find(|context| context.id == context_id)
                        {
                            None => dimse::STATUS_CANNOT_UNDERSTAND,
                            Some(context) if context.abstract_syntax != sop_class => {
                                dimse::STATUS_SOP_CLASS_NOT_SUPPORTED
                            }
                            Some(_) if !has_data => dimse::STATUS_CANNOT_UNDERSTAND,
                            Some(context) => {
                                let request = StoreRequest {
                                    sop_class: &sop_class,
                                    sop_instance: &sop_instance,
                                    transfer_syntax: &context.transfer_syntax,
                                    data: &data,
                                };
                                match handler.store(request) {
                                    Ok(response) => response.status,
                                    Err(_) => dimse::STATUS_CANNOT_UNDERSTAND,
                                }
                            }
                        };
                        let response =
                            dimse::store_response(&sop_class, &sop_instance, message_id, status)?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::Find {
                        message_id,
                        sop_class,
                        has_data,
                    } => {
                        let status = handle_find(
                            stream,
                            config,
                            handler,
                            accepted,
                            dimse::RequestInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                has_data,
                            },
                        )?;
                        let response = dimse::find_response(&sop_class, message_id, status, false)?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::Get {
                        message_id,
                        sop_class,
                        has_data,
                    } => {
                        let result = handle_get(
                            stream,
                            config,
                            handler,
                            accepted,
                            dimse::RequestInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                has_data,
                            },
                            &mut next_message_id,
                        )?;
                        let response = dimse::get_response(
                            &sop_class,
                            message_id,
                            result.status,
                            result.completed,
                            result.failed,
                            result.warning,
                        )?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::Move {
                        message_id,
                        sop_class,
                        has_data,
                        destination,
                    } => {
                        let result = handle_move(
                            stream,
                            config,
                            handler,
                            accepted,
                            dimse::RequestInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                has_data,
                            },
                            &destination,
                            own_ae,
                        )?;
                        let response = dimse::move_response(
                            &sop_class,
                            message_id,
                            result.status,
                            result.completed,
                            result.failed,
                            result.warning,
                        )?;
                        send_command(stream, context_id, &response, config.max_pdu_length)?;
                    }
                    Command::Unsupported { field } => {
                        return Err(Error::Dimse(format!(
                            "unsupported command field 0x{field:04X}"
                        )))
                    }
                }
            }
            Pdu::ReleaseRequest => {
                write_pdu(stream, &Pdu::ReleaseResponse)?;
                return Ok(());
            }
            Pdu::Abort { .. } => return Ok(()),
            other => {
                return Err(Error::Pdu(format!(
                    "unexpected PDU during an association: {other:?}"
                )))
            }
        }
    }
}

fn read_command_pdvs(stream: &mut TcpStream, mut pdvs: Vec<Pdv>) -> Result<(Vec<u8>, u8)> {
    let mut command = Vec::new();
    let mut context_id = 0u8;
    loop {
        let mut last = false;
        for pdv in pdvs {
            if !pdv.command {
                return Err(Error::Dimse(
                    "a data set arrived before its command".to_owned(),
                ));
            }
            context_id = pdv.context_id;
            command.extend_from_slice(&pdv.data);
            last |= pdv.last;
        }
        if last {
            return Ok((command, context_id));
        }
        match read_pdu(stream)? {
            Pdu::PData(next) => pdvs = next,
            other => {
                return Err(Error::Pdu(format!(
                    "unexpected PDU while reading a command: {other:?}"
                )))
            }
        }
    }
}

fn read_data(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    loop {
        match read_pdu(stream)? {
            Pdu::PData(pdvs) => {
                let mut last = false;
                for pdv in pdvs {
                    if pdv.command {
                        return Err(Error::Dimse(
                            "a command arrived inside a data set".to_owned(),
                        ));
                    }
                    data.extend_from_slice(&pdv.data);
                    last |= pdv.last;
                }
                if last {
                    return Ok(data);
                }
            }
            other => {
                return Err(Error::Pdu(format!(
                    "unexpected PDU while reading a data set: {other:?}"
                )))
            }
        }
    }
}

fn handle_find(
    stream: &mut TcpStream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    invocation: dimse::RequestInvocation<'_>,
) -> Result<u16> {
    let dimse::RequestInvocation {
        context_id,
        message_id,
        sop_class,
        has_data,
    } = invocation;
    let context = match accepted.iter().find(|context| context.id == context_id) {
        Some(context) if context.abstract_syntax == sop_class => context,
        Some(_) => return Ok(dimse::STATUS_SOP_CLASS_NOT_SUPPORTED),
        None => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
    };
    let transfer_syntax = match protocol::parse_transfer_syntax(&context.transfer_syntax) {
        Ok(syntax) => syntax,
        Err(_) => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
    };
    let query = if has_data {
        let data = read_data(stream)?;
        match DataSet::read(&data, transfer_syntax) {
            Ok(query) => query,
            Err(_) => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
        }
    } else {
        DataSet::new()
    };

    let responses = match handler.find(FindRequest {
        sop_class,
        query: &query,
    }) {
        Ok(responses) => responses,
        Err(_) => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
    };
    for response in responses {
        let encoded = match response.write(transfer_syntax) {
            Ok(encoded) => encoded,
            Err(_) => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
        };
        let command = dimse::find_response(sop_class, message_id, dimse::STATUS_PENDING, true)?;
        send_command(stream, context_id, &command, config.max_pdu_length)?;
        send_data(stream, context_id, &encoded, config.max_pdu_length)?;
    }
    Ok(dimse::STATUS_SUCCESS)
}

fn handle_get(
    stream: &mut TcpStream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    invocation: dimse::RequestInvocation<'_>,
    next_message_id: &mut u16,
) -> Result<GetResult> {
    let dimse::RequestInvocation {
        context_id,
        message_id: _,
        sop_class,
        has_data,
    } = invocation;
    let context = match accepted.iter().find(|context| context.id == context_id) {
        Some(context) if context.abstract_syntax == sop_class => context,
        Some(_) => {
            return Ok(GetResult {
                status: dimse::STATUS_SOP_CLASS_NOT_SUPPORTED,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
        None => {
            return Ok(GetResult {
                status: dimse::STATUS_CANNOT_UNDERSTAND,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };
    let transfer_syntax = match protocol::parse_transfer_syntax(&context.transfer_syntax) {
        Ok(syntax) => syntax,
        Err(_) => {
            return Ok(GetResult {
                status: dimse::STATUS_CANNOT_UNDERSTAND,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };
    let query = if has_data {
        let data = read_data(stream)?;
        match DataSet::read(&data, transfer_syntax) {
            Ok(query) => query,
            Err(_) => {
                return Ok(GetResult {
                    status: dimse::STATUS_CANNOT_UNDERSTAND,
                    completed: 0,
                    failed: 0,
                    warning: 0,
                })
            }
        }
    } else {
        DataSet::new()
    };

    let instances = match handler.get(GetRequest {
        sop_class,
        query: &query,
    }) {
        Ok(instances) => instances,
        Err(_) => {
            return Ok(GetResult {
                status: dimse::STATUS_CANNOT_UNDERSTAND,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };

    let mut result = GetResult {
        status: dimse::STATUS_SUCCESS,
        completed: 0,
        failed: 0,
        warning: 0,
    };
    for instance in instances {
        let (store_context, store_syntax) = match accepted.iter().find_map(|context| {
            if context.abstract_syntax != instance.sop_class {
                return None;
            }
            protocol::parse_transfer_syntax(&context.transfer_syntax)
                .ok()
                .map(|syntax| (context, syntax))
        }) {
            Some(pair) => pair,
            None => {
                result.failed = result.failed.saturating_add(1);
                continue;
            }
        };
        let data = match instance.data.write(store_syntax) {
            Ok(data) => data,
            Err(_) => {
                result.failed = result.failed.saturating_add(1);
                continue;
            }
        };
        let store_message_id = take_message_id(next_message_id);
        let command = dimse::store_request(
            &instance.sop_class,
            &instance.sop_instance,
            store_message_id,
        )?;
        send_command(stream, store_context.id, &command, config.max_pdu_length)?;
        send_data(stream, store_context.id, &data, config.max_pdu_length)?;

        let status = read_store_response(stream, store_context.id, store_message_id)?;
        match dimse::store_outcome(status) {
            dimse::StoreOutcome::Success => result.completed = result.completed.saturating_add(1),
            dimse::StoreOutcome::Warning => result.warning = result.warning.saturating_add(1),
            dimse::StoreOutcome::Failure => result.failed = result.failed.saturating_add(1),
        }
    }

    result.status = if result.failed > 0 {
        dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS
    } else if result.warning > 0 {
        dimse::STATUS_WARNING
    } else {
        dimse::STATUS_SUCCESS
    };
    Ok(result)
}

fn handle_move(
    stream: &mut TcpStream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    invocation: dimse::RequestInvocation<'_>,
    destination: &str,
    own_ae: &str,
) -> Result<MoveResult> {
    let dimse::RequestInvocation {
        context_id,
        message_id: _,
        sop_class,
        has_data,
    } = invocation;
    let context = match accepted.iter().find(|context| context.id == context_id) {
        Some(context) if context.abstract_syntax == sop_class => context,
        Some(_) => {
            return Ok(MoveResult {
                status: dimse::STATUS_SOP_CLASS_NOT_SUPPORTED,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
        None => {
            return Ok(MoveResult {
                status: dimse::STATUS_CANNOT_UNDERSTAND,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };
    let transfer_syntax = match protocol::parse_transfer_syntax(&context.transfer_syntax) {
        Ok(syntax) => syntax,
        Err(_) => {
            return Ok(MoveResult {
                status: dimse::STATUS_CANNOT_UNDERSTAND,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };
    let query = if has_data {
        let data = read_data(stream)?;
        match DataSet::read(&data, transfer_syntax) {
            Ok(query) => query,
            Err(_) => {
                return Ok(MoveResult {
                    status: dimse::STATUS_CANNOT_UNDERSTAND,
                    completed: 0,
                    failed: 0,
                    warning: 0,
                })
            }
        }
    } else {
        DataSet::new()
    };

    let address = match handler.move_destination(destination) {
        Some(address) => address,
        None => {
            return Ok(MoveResult {
                status: dimse::STATUS_MOVE_DESTINATION_UNKNOWN,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };
    let instances = match handler.move_instances(MoveRequest {
        sop_class,
        query: &query,
        destination,
    }) {
        Ok(instances) => instances,
        Err(_) => {
            return Ok(MoveResult {
                status: dimse::STATUS_CANNOT_UNDERSTAND,
                completed: 0,
                failed: 0,
                warning: 0,
            })
        }
    };
    if instances.is_empty() {
        return Ok(MoveResult {
            status: dimse::STATUS_SUCCESS,
            completed: 0,
            failed: 0,
            warning: 0,
        });
    }

    // The sub-operations run over their own association to the destination, so propose one
    // presentation context per Storage SOP Class the handler returned.
    let proposals = {
        let mut classes: Vec<&str> = Vec::new();
        for instance in &instances {
            if !classes.contains(&instance.sop_class.as_str()) {
                classes.push(&instance.sop_class);
            }
        }
        let mut proposals = Vec::with_capacity(classes.len());
        let mut next_id = 1u8;
        for class in &classes {
            if next_id > 253 {
                break;
            }
            proposals.push(ContextProposal::new(
                next_id,
                *class,
                &protocol::SUPPORTED_TRANSFER_SYNTAXES,
            ));
            next_id = next_id.saturating_add(2);
        }
        proposals
    };

    let scu_config = ScuConfig {
        calling_ae: own_ae.to_owned(),
        called_ae: destination.to_owned(),
        timeout: config.timeout,
    };
    let mut scu = match Scu::connect_with_contexts(address, &scu_config, &proposals) {
        Ok(scu) => scu,
        Err(_) => {
            return Ok(MoveResult {
                status: dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS,
                completed: 0,
                failed: u16::try_from(instances.len()).unwrap_or(u16::MAX),
                warning: 0,
            })
        }
    };

    let mut result = MoveResult {
        status: dimse::STATUS_SUCCESS,
        completed: 0,
        failed: 0,
        warning: 0,
    };
    for instance in instances {
        let status = match scu.store(&instance.sop_class, &instance.sop_instance, &instance.data) {
            Ok(response) => response.status,
            Err(_) => {
                result.failed = result.failed.saturating_add(1);
                continue;
            }
        };
        match dimse::store_outcome(status) {
            dimse::StoreOutcome::Success => result.completed = result.completed.saturating_add(1),
            dimse::StoreOutcome::Warning => result.warning = result.warning.saturating_add(1),
            dimse::StoreOutcome::Failure => result.failed = result.failed.saturating_add(1),
        }
    }
    // The sub-association is finished; a failed release does not change the counts.
    let _ = scu.release();

    result.status = if result.failed > 0 {
        dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS
    } else if result.warning > 0 {
        dimse::STATUS_WARNING
    } else {
        dimse::STATUS_SUCCESS
    };
    Ok(result)
}

fn read_store_response(stream: &mut TcpStream, context_id: u8, message_id: u16) -> Result<u16> {
    match read_pdu(stream)? {
        Pdu::PData(pdvs) => {
            let (command, response_context) = read_command_pdvs(stream, pdvs)?;
            if response_context != context_id {
                return Err(Error::Dimse(format!(
                    "C-STORE-RSP on context {response_context}, expected {context_id}"
                )));
            }
            dimse::check_store_response(&command, message_id)
        }
        Pdu::ReleaseRequest => {
            let _ = write_pdu(stream, &Pdu::ReleaseResponse);
            Err(Error::Dimse(
                "the peer released the association during a request".to_owned(),
            ))
        }
        Pdu::Abort { source, reason } => Err(Error::Dimse(format!(
            "the peer aborted (source {source}, reason {reason})"
        ))),
        other => Err(Error::Pdu(format!(
            "unexpected PDU while reading a C-STORE response: {other:?}"
        ))),
    }
}

fn take_message_id(next: &mut u16) -> u16 {
    let message_id = *next;
    *next = next.wrapping_add(1);
    message_id
}

fn send_data(
    stream: &mut TcpStream,
    context_id: u8,
    data: &[u8],
    max_pdu_length: u32,
) -> Result<()> {
    for pdv in protocol::data_pdvs(data, max_pdu_length as usize, context_id) {
        write_pdu(stream, &Pdu::PData(vec![pdv]))?;
    }
    Ok(())
}

fn send_command(
    stream: &mut TcpStream,
    context_id: u8,
    command: &[u8],
    max_pdu_length: u32,
) -> Result<()> {
    for pdv in protocol::command_pdvs(command, max_pdu_length as usize, context_id)? {
        write_pdu(stream, &Pdu::PData(vec![pdv]))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};

    use super::*;
    use crate::pdu::{Associate, PresentationContext};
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
            Error::Dimse(message) => assert!(message.contains("accepted no presentation context")),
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
            Error::Dimse(message) => assert!(message.contains("accepted no presentation context")),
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
                    context_id: 1,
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

    const CT: &str = "1.2.840.10008.5.1.4.1.1.2";

    fn context(id: u8, transfer_syntax: &str) -> PresentationContext {
        PresentationContext {
            id,
            abstract_syntax: String::new(),
            transfer_syntaxes: vec![transfer_syntax.to_owned()],
            result: CONTEXT_ACCEPTED,
        }
    }

    const GET: &str = "1.2.840.10008.5.1.4.1.2.2.3";
    const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

    fn connect_for_get(addr: SocketAddr) -> Scu {
        let proposals = [
            ContextProposal::new(1, GET, &[EXPLICIT_LE]),
            ContextProposal::new(3, CT, &[EXPLICIT_LE]),
        ];
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate")
    }

    fn get_setup(stream: &mut TcpStream) -> u16 {
        let _ = read_pdu(stream).expect("association request");
        write_pdu(
            stream,
            &acceptance(vec![context(1, EXPLICIT_LE), context(3, EXPLICIT_LE)]),
        )
        .expect("accept");
        let command = command_bytes(read_pdu(stream).expect("get command"));
        let set = dimse::decode(&command).expect("decode get command");
        let message_id = set.u16(dimse::MESSAGE_ID).expect("message id");
        let _ = read_pdu(stream).expect("query");
        message_id
    }

    fn c_store_command(message_id: u16, has_data: bool) -> Vec<u8> {
        let mut set = DataSet::new();
        let _ = set.set(dimse::AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(CT));
        let _ = set.set(
            dimse::AFFECTED_SOP_INSTANCE_UID,
            Vr::Ui,
            Value::from_str("1.2.3"),
        );
        let _ = set.set(
            dimse::COMMAND_FIELD,
            Vr::Us,
            Value::from_u16s(&[dimse::C_STORE_REQUEST]),
        );
        let _ = set.set(dimse::MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
        let _ = set.set(
            dimse::COMMAND_DATA_SET_TYPE,
            Vr::Us,
            Value::from_u16s(&[if has_data {
                dimse::DATA_SET_PRESENT
            } else {
                dimse::NO_DATA_SET
            }]),
        );
        dimse::encode(&set).expect("store command")
    }

    fn get_response_command(message_id: u16, status: u16) -> Vec<u8> {
        dimse::get_response("1.2.3", message_id, status, 0, 0, 0).expect("get response")
    }

    fn send_command_set(stream: &mut TcpStream, context_id: u8, data: Vec<u8>) {
        write_pdu(
            stream,
            &Pdu::PData(vec![Pdv {
                context_id,
                command: true,
                last: true,
                data,
            }]),
        )
        .expect("command");
    }

    fn send_data_set(stream: &mut TcpStream, context_id: u8, data: Vec<u8>) {
        write_pdu(
            stream,
            &Pdu::PData(vec![Pdv {
                context_id,
                command: false,
                last: true,
                data,
            }]),
        )
        .expect("data");
    }

    fn encoded_dataset() -> Vec<u8> {
        let mut dataset = DataSet::new();
        let _ = dataset.set(PATIENT_NAME, Vr::Pn, Value::from_str("GET^PATIENT"));
        dataset
            .write(TransferSyntax::ExplicitVrLittleEndian)
            .expect("data set")
    }

    #[test]
    fn a_pending_get_response_is_ignored() {
        let (addr, handle) = fake_server(|stream| {
            let message_id = get_setup(stream);
            send_command_set(
                stream,
                1,
                get_response_command(message_id, dimse::STATUS_PENDING),
            );
            send_command_set(
                stream,
                1,
                get_response_command(message_id, dimse::STATUS_SUCCESS),
            );
        });
        let mut scu = connect_for_get(addr);
        let result = scu
            .get(
                GET,
                &DataSet::new(),
                |_request| Ok(StoreResponse::success()),
            )
            .expect("get");
        assert!(result.is_success());
        handle.join().expect("server thread");
    }

    #[test]
    fn a_c_store_without_data_is_answered() {
        let (addr, handle) = fake_server(|stream| {
            let message_id = get_setup(stream);
            send_command_set(stream, 3, c_store_command(message_id, false));

            let response = command_bytes(read_pdu(stream).expect("c-store response"));
            let set = dimse::decode(&response).expect("decode c-store response");
            assert_eq!(
                set.u16(dimse::COMMAND_FIELD).expect("command field"),
                dimse::C_STORE_RESPONSE
            );
            assert_eq!(
                set.u16(dimse::STATUS).expect("status"),
                dimse::STATUS_CANNOT_UNDERSTAND
            );
            send_command_set(
                stream,
                1,
                get_response_command(message_id, dimse::STATUS_SUCCESS),
            );
        });
        let mut scu = connect_for_get(addr);
        let mut called = false;
        let result = scu
            .get(GET, &DataSet::new(), |_request| {
                called = true;
                Ok(StoreResponse::success())
            })
            .expect("get");
        assert!(!called);
        assert!(result.is_success());
        handle.join().expect("server thread");
    }

    #[test]
    fn a_second_c_store_after_a_callback_error_is_answered() {
        let (addr, handle) = fake_server(|stream| {
            let message_id = get_setup(stream);
            let data = encoded_dataset();
            send_command_set(stream, 3, c_store_command(10, true));
            send_data_set(stream, 3, data.clone());
            let _ = read_pdu(stream).expect("first c-store response");

            send_command_set(stream, 3, c_store_command(11, true));
            send_data_set(stream, 3, data);
            let _ = read_pdu(stream).expect("second c-store response");

            send_command_set(
                stream,
                1,
                get_response_command(message_id, dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS),
            );
        });
        let mut scu = connect_for_get(addr);
        let error = scu
            .get(GET, &DataSet::new(), |_request| {
                Err(Error::Dimse("stop storing".to_owned()))
            })
            .expect_err("the callback error");
        assert!(matches!(error, Error::Dimse(_)));
        handle.join().expect("server thread");
    }

    #[test]
    fn a_get_aborted_by_the_peer_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = get_setup(stream);
            write_pdu(
                stream,
                &Pdu::Abort {
                    source: 2,
                    reason: 0,
                },
            )
            .expect("abort");
        });
        let mut scu = connect_for_get(addr);
        let error = scu
            .get(
                GET,
                &DataSet::new(),
                |_request| Ok(StoreResponse::success()),
            )
            .expect_err("abort");
        assert!(matches!(error, Error::Dimse(message) if message.contains("aborted")));
        handle.join().expect("server thread");
    }

    #[test]
    fn a_get_released_by_the_peer_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = get_setup(stream);
            write_pdu(stream, &Pdu::ReleaseRequest).expect("release request");
            let _ = read_pdu(stream).expect("release response");
        });
        let mut scu = connect_for_get(addr);
        let error = scu
            .get(
                GET,
                &DataSet::new(),
                |_request| Ok(StoreResponse::success()),
            )
            .expect_err("release");
        assert!(matches!(error, Error::Dimse(message) if message.contains("released")));
        handle.join().expect("server thread");
    }

    #[test]
    fn a_data_set_where_a_command_is_expected_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = get_setup(stream);
            send_data_set(stream, 1, vec![0]);
        });
        let mut scu = connect_for_get(addr);
        let error = scu
            .get(
                GET,
                &DataSet::new(),
                |_request| Ok(StoreResponse::success()),
            )
            .expect_err("data set");
        assert!(matches!(error, Error::Dimse(message) if message.contains("data set")));
        handle.join().expect("server thread");
    }

    #[test]
    fn an_unexpected_command_during_get_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let message_id = get_setup(stream);
            send_command_set(
                stream,
                1,
                dimse::echo_request(message_id).expect("echo request"),
            );
        });
        let mut scu = connect_for_get(addr);
        let error = scu
            .get(
                GET,
                &DataSet::new(),
                |_request| Ok(StoreResponse::success()),
            )
            .expect_err("unexpected command");
        assert!(matches!(error, Error::Dimse(message) if message.contains("unexpected command")));
        handle.join().expect("server thread");
    }

    const MOVE: &str = GET;
    const DESTINATION: &str = "DESTINATION";

    fn move_response_command(message_id: u16, status: u16, completed: u16) -> Vec<u8> {
        dimse::move_response(MOVE, message_id, status, completed, 0, 0).expect("move response")
    }

    #[test]
    fn a_move_reports_the_sub_operation_counts() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream).expect("association request");
            write_pdu(stream, &acceptance(vec![accepted_context()])).expect("accept");
            let command = command_bytes(read_pdu(stream).expect("move command"));
            let set = dimse::decode(&command).expect("decode move command");
            assert_eq!(
                set.string(dimse::MOVE_DESTINATION)
                    .expect("destination")
                    .as_ref(),
                DESTINATION
            );
            let message_id = set.u16(dimse::MESSAGE_ID).expect("message id");
            let _ = read_pdu(stream).expect("query");
            send_command_set(stream, 1, move_response_command(message_id, 0x0000, 2));
        });
        let proposals = [ContextProposal::new(1, MOVE, &[EXPLICIT_LE])];
        let mut scu =
            Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");
        let result = scu
            .send_move(MOVE, DESTINATION, &DataSet::new())
            .expect("move");
        assert_eq!(result.status, dimse::STATUS_SUCCESS);
        assert_eq!(result.completed, 2);
        assert_eq!(result.failed, 0);
        assert_eq!(result.warning, 0);
        handle.join().expect("server thread");
    }

    #[test]
    fn a_pending_move_response_is_ignored() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream).expect("association request");
            write_pdu(stream, &acceptance(vec![accepted_context()])).expect("accept");
            let command = command_bytes(read_pdu(stream).expect("move command"));
            let message_id = dimse::decode(&command)
                .expect("decode move command")
                .u16(dimse::MESSAGE_ID)
                .expect("message id");
            let _ = read_pdu(stream).expect("query");
            send_command_set(
                stream,
                1,
                move_response_command(message_id, dimse::STATUS_PENDING, 1),
            );
            send_command_set(stream, 1, move_response_command(message_id, 0x0000, 1));
        });
        let proposals = [ContextProposal::new(1, MOVE, &[EXPLICIT_LE])];
        let mut scu =
            Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");
        let result = scu
            .send_move(MOVE, DESTINATION, &DataSet::new())
            .expect("move");
        assert!(result.is_success());
        assert_eq!(result.completed, 1);
        handle.join().expect("server thread");
    }

    #[test]
    fn a_move_without_an_accepted_context_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream);
            write_pdu(stream, &acceptance(vec![accepted_context()])).expect("accept");
        });
        let mut scu = Scu::connect(addr, &ScuConfig::default()).expect("associate");
        match scu.send_move("1.2.3", DESTINATION, &DataSet::new()) {
            Err(Error::Dimse(message)) => assert!(message.contains("accepted no context")),
            other => panic!("unexpected result: {other:?}"),
        }
        handle.join().expect("server thread");
    }

    const FIND: &str = "1.2.840.10008.5.1.4.1.2.2.1";
    const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

    #[test]
    fn a_find_continues_after_a_pending_warning() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream).expect("association request");
            write_pdu(stream, &acceptance(vec![accepted_context()])).expect("accept");
            let command = command_bytes(read_pdu(stream).expect("command"));
            let set = dimse::decode(&command).expect("decode command");
            let message_id = set.u16(dimse::MESSAGE_ID).expect("message id");
            let _ = read_pdu(stream).expect("query");

            let mut dataset = DataSet::new();
            let _ = dataset.set(PATIENT_NAME, Vr::Pn, Value::from_str("FOUND^PATIENT"));
            let data = dataset
                .write(TransferSyntax::ExplicitVrLittleEndian)
                .expect("find result");

            let pending =
                dimse::find_response(FIND, message_id, dimse::STATUS_PENDING_WARNING, true)
                    .expect("pending response");
            write_pdu(
                stream,
                &Pdu::PData(vec![Pdv {
                    context_id: 1,
                    command: true,
                    last: true,
                    data: pending,
                }]),
            )
            .expect("pending command");
            write_pdu(
                stream,
                &Pdu::PData(vec![Pdv {
                    context_id: 1,
                    command: false,
                    last: true,
                    data,
                }]),
            )
            .expect("pending data");

            let final_response =
                dimse::find_response(FIND, message_id, dimse::STATUS_SUCCESS, false)
                    .expect("final response");
            write_pdu(
                stream,
                &Pdu::PData(vec![Pdv {
                    context_id: 1,
                    command: true,
                    last: true,
                    data: final_response,
                }]),
            )
            .expect("final command");
        });

        let proposals = [ContextProposal::new(1, FIND, &["1.2.840.10008.1.2.1"])];
        let mut scu =
            Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");
        let mut names = Vec::new();
        let status = scu
            .find(FIND, &DataSet::new(), |response| {
                names.push(response.string(PATIENT_NAME)?.to_string());
                Ok(())
            })
            .expect("find");
        assert_eq!(status, dimse::STATUS_SUCCESS);
        assert_eq!(names, vec!["FOUND^PATIENT"]);
        handle.join().expect("server thread");
    }

    #[test]
    fn a_store_without_an_accepted_context_is_reported() {
        let (addr, handle) = fake_server(|stream| {
            let _ = read_pdu(stream);
            write_pdu(stream, &acceptance(vec![accepted_context()])).expect("accept");
        });
        let mut scu = Scu::connect(addr, &ScuConfig::default()).expect("associate");
        match scu.store(CT, "1.2.3", &DataSet::new()) {
            Err(Error::Dimse(message)) => assert!(message.contains("accepted no context")),
            other => panic!("unexpected result: {other:?}"),
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn a_store_with_an_encapsulated_transfer_syntax_is_reported() {
        let encapsulated = "1.2.840.10008.1.2.4.50";
        let (addr, handle) = fake_server(move |stream| {
            let _ = read_pdu(stream);
            write_pdu(stream, &acceptance(vec![context(3, encapsulated)])).expect("accept");
        });
        let proposals = [ContextProposal::new(3, CT, &[encapsulated])];
        let mut scu =
            Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");
        match scu.store(CT, "1.2.3", &DataSet::new()) {
            Err(Error::Dimse(message)) => assert!(message.contains("only uncompressed")),
            other => panic!("unexpected result: {other:?}"),
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn a_store_with_an_unknown_transfer_syntax_is_reported() {
        let unknown = "1.2.3";
        let (addr, handle) = fake_server(move |stream| {
            let _ = read_pdu(stream);
            write_pdu(stream, &acceptance(vec![context(3, unknown)])).expect("accept");
        });
        let proposals = [ContextProposal::new(3, CT, &[unknown])];
        let mut scu =
            Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");
        match scu.store(CT, "1.2.3", &DataSet::new()) {
            Err(Error::Dimse(message)) => assert!(message.contains("unknown transfer syntax")),
            other => panic!("unexpected result: {other:?}"),
        }
        handle.join().expect("server thread");
    }
}
