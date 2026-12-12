//! Blocking `std::net` association negotiation, Verification, C-STORE, C-FIND, C-GET and C-MOVE
//! (PS3.8, PS3.7).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use dcm4rs::uid::generate_uid;
use dcm4rs::{DataSet, Tag};

use crate::dimse::{self, Command};
use crate::error::{Error, Result};
use crate::pdu::{read_pdu, write_pdu, Pdu, Pdv};
use crate::protocol::{
    self, AcceptedContext, ContextProposal, Continue, FindRequest, GetRequest, GetResult,
    MoveRequest, MoveResult, NActionRequest, NCreateRequest, NDeleteRequest, NEventReportRequest,
    NGetRequest, NResponse, NSetRequest, ScpConfig, ScpHandler, ScuConfig, StorageCommitmentItem,
    StorageCommitmentRequest, StorageCommitmentResult, StoreRequest, StoreResponse,
};

/// The stream behind an association: plain TCP, or TLS with rustls (PS3.15 B.10).
#[derive(Debug)]
enum Stream {
    Plain(TcpStream),
    #[cfg(feature = "tls")]
    Client(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
    #[cfg(feature = "tls")]
    Server(Box<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>),
}

impl Stream {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> std::io::Result<()> {
        match self {
            Self::Plain(stream) => stream.set_read_timeout(timeout),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.sock.set_read_timeout(timeout),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.sock.set_read_timeout(timeout),
        }
    }

    fn read_timeout(&self) -> std::io::Result<Option<Duration>> {
        match self {
            Self::Plain(stream) => stream.read_timeout(),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.sock.read_timeout(),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.sock.read_timeout(),
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buf),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.read(buf),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(buf),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.write(buf),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            #[cfg(feature = "tls")]
            Self::Client(stream) => stream.flush(),
            #[cfg(feature = "tls")]
            Self::Server(stream) => stream.flush(),
        }
    }
}

/// A DIMSE requestor for Verification, C-STORE, C-FIND, C-GET and C-MOVE.
///
/// [`Scu::connect`] proposes the Verification context; [`Scu::connect_with_contexts`] proposes
/// arbitrary presentation contexts, such as a Storage SOP Class next to Verification.
#[derive(Debug)]
pub struct Scu {
    stream: Stream,
    contexts: Vec<AcceptedContext>,
    max_pdu_length: usize,
    async_operations_window: Option<protocol::AsyncOperationsWindow>,
    sop_class_extended: Vec<protocol::SopClassExtendedNegotiation>,
    user_identity_response: Option<protocol::UserIdentityResponse>,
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
        let stream = TcpStream::connect(addr)?;
        stream.set_read_timeout(config.timeout)?;
        stream.set_write_timeout(config.timeout)?;
        #[cfg(feature = "tls")]
        let mut stream = match &config.tls {
            Some(tls) => {
                let server_name =
                    rustls::pki_types::ServerName::IpAddress(stream.peer_addr()?.ip().into());
                Stream::Client(Box::new(crate::tls::connect(stream, tls, server_name)?))
            }
            None => Stream::Plain(stream),
        };
        #[cfg(not(feature = "tls"))]
        let mut stream = Stream::Plain(stream);

        write_pdu(
            &mut stream,
            &protocol::associate_request_with_contexts(config, proposals),
        )?;
        let negotiation = protocol::negotiate_contexts(read_pdu(&mut stream)?, proposals)?;
        Ok(Self {
            stream,
            contexts: negotiation.contexts,
            max_pdu_length: negotiation.max_pdu_length,
            async_operations_window: negotiation.async_operations_window,
            sop_class_extended: negotiation.sop_class_extended,
            user_identity_response: negotiation.user_identity_response,
            next_message_id: 1,
        })
    }

    /// The presentation contexts the peer accepted.
    pub fn contexts(&self) -> &[AcceptedContext] {
        &self.contexts
    }

    /// The Asynchronous Operations Window the peer granted, if it answered the proposal.
    pub fn async_operations_window(&self) -> Option<protocol::AsyncOperationsWindow> {
        self.async_operations_window
    }

    /// The SOP Class Extended Negotiations the peer answered.
    pub fn sop_class_extended(&self) -> &[protocol::SopClassExtendedNegotiation] {
        &self.sop_class_extended
    }

    /// The provider's answer to the user identity sent in the A-ASSOCIATE-RQ, if it answered.
    pub fn user_identity_response(&self) -> Option<&protocol::UserIdentityResponse> {
        self.user_identity_response.as_ref()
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
        let data = protocol::encode_dataset(dataset, transfer_syntax)?;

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
        self.find_core(sop_class, query, |dataset| {
            on_response(dataset)?;
            Ok(true)
        })
    }

    /// Send C-FIND-RQ and invoke `keep_going` for each pending response.
    ///
    /// Returning `false` sends a C-CANCEL-RQ for the outstanding request (PS3.7 9.3.2.3) and
    /// drains the responses the provider had already sent. The final status is the provider's
    /// answer, which is `0xFE00` (Cancel) when it honoured the cancel.
    pub fn find_until<F>(&mut self, sop_class: &str, query: &DataSet, keep_going: F) -> Result<u16>
    where
        F: FnMut(&DataSet) -> Result<bool>,
    {
        self.find_core(sop_class, query, keep_going)
    }

    fn find_core<F>(&mut self, sop_class: &str, query: &DataSet, mut keep_going: F) -> Result<u16>
    where
        F: FnMut(&DataSet) -> Result<bool>,
    {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        let context_id = context.id;
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        let query_bytes = protocol::encode_dataset(query, transfer_syntax)?;

        let message_id = self.next_message_id();
        let command = dimse::find_request(sop_class, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &query_bytes)?;

        let mut callback_error = None;
        let mut cancelled = false;
        loop {
            let command = self.read_command(context_id)?;
            let response = dimse::parse_response(&command)?;
            if response.has_data {
                let data = self.read_data(context_id)?;
                let dataset = DataSet::read(&data, transfer_syntax)?;
                if callback_error.is_none() && !cancelled {
                    match keep_going(&dataset) {
                        Ok(true) => {}
                        Ok(false) => {
                            let cancel = dimse::cancel_request(message_id)?;
                            self.send_command(context_id, &cancel)?;
                            cancelled = true;
                        }
                        Err(error) => callback_error = Some(error),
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
        self.get_until(sop_class, query, |request| {
            on_store(request).map(|response| (response, Continue::Yes))
        })
    }

    /// Send C-GET-RQ and invoke `on_store` for each C-STORE-RQ.
    ///
    /// Returning [`Continue::Cancel`] sends a C-CANCEL-RQ (PS3.7 9.3.2.3) and answers the
    /// sub-operations already in flight; the final status is then the provider's answer, which is
    /// `0xFE00` (Cancel) when it honoured the cancel.
    pub fn get_until<F>(
        &mut self,
        sop_class: &str,
        query: &DataSet,
        mut on_store: F,
    ) -> Result<GetResult>
    where
        F: FnMut(StoreRequest<'_>) -> Result<(StoreResponse, Continue)>,
    {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        let context_id = context.id;
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        let query_bytes = protocol::encode_dataset(query, transfer_syntax)?;

        let message_id = self.next_message_id();
        let command = dimse::get_request(sop_class, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &query_bytes)?;

        let mut callback_error = None;
        let mut cancel_requested = false;
        let mut cancelled = false;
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
                                    Ok((response, Continue::Yes)) => response.status,
                                    Ok((response, decision)) => {
                                        if decision == Continue::Cancel {
                                            cancel_requested = true;
                                        }
                                        response.status
                                    }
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
                    if cancel_requested && !cancelled {
                        let cancel = dimse::cancel_request(message_id)?;
                        self.send_command(context_id, &cancel)?;
                        cancelled = true;
                    }
                }
                other => {
                    return Err(Error::Dimse(format!(
                        "unexpected command during C-GET: {other:?}"
                    )))
                }
            }
        }
    }

    /// Send C-MOVE-RQ and wait for the final C-MOVE-RSP.
    ///
    /// `destination` is the move destination AE title. The provider sends the instances through
    /// its own association to the destination; this requestor only receives the final counts.
    pub fn move_to(
        &mut self,
        sop_class: &str,
        destination: &str,
        query: &DataSet,
    ) -> Result<MoveResult> {
        self.move_until(sop_class, destination, query, |_| Continue::Yes)
    }

    /// Send C-MOVE-RQ and invoke `on_response` for each pending C-MOVE-RSP.
    ///
    /// Returning [`Continue::Cancel`] sends a C-CANCEL-RQ (PS3.7 9.3.2.3) and stops after the
    /// responses in flight; the final status is then the provider's answer, `0xFE00` (Cancel) when
    /// it honoured the cancel.
    pub fn move_until<F>(
        &mut self,
        sop_class: &str,
        destination: &str,
        query: &DataSet,
        mut on_response: F,
    ) -> Result<MoveResult>
    where
        F: FnMut(&MoveResult) -> Continue,
    {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        let context_id = context.id;
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        let query_bytes = protocol::encode_dataset(query, transfer_syntax)?;

        let message_id = self.next_message_id();
        let command = dimse::move_request(sop_class, destination, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &query_bytes)?;

        let mut cancelled = false;
        loop {
            let command = self.read_command(context_id)?;
            let response = dimse::check_move_response(&command, message_id)?;
            let result = MoveResult {
                status: response.status,
                completed: response.completed,
                failed: response.failed,
                warning: response.warning,
            };
            if !dimse::is_pending(response.status) {
                return Ok(result);
            }
            if !cancelled && on_response(&result) == Continue::Cancel {
                let cancel = dimse::cancel_request(message_id)?;
                self.send_command(context_id, &cancel)?;
                cancelled = true;
            }
        }
    }

    /// Send N-ACTION-RQ for a Storage Commitment request and wait for the N-EVENT-REPORT.
    ///
    /// The association must propose [`STORAGE_COMMITMENT_PUSH_MODEL`] with both roles, such as
    /// `ContextProposal::new_with_roles(id, STORAGE_COMMITMENT_PUSH_MODEL, &[...], true, true)`,
    /// so the provider can answer on the same association. Returns the instances the provider
    /// committed to and the instances it could not commit.
    pub fn storage_commitment(
        &mut self,
        instances: &[StorageCommitmentItem],
    ) -> Result<StorageCommitmentResult> {
        let sop_class = protocol::STORAGE_COMMITMENT_PUSH_MODEL;
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        let context_id = context.id;
        if !context.scp_role {
            return Err(Error::Dimse(
                "the peer did not grant the SCP role for the Storage Commitment context".to_owned(),
            ));
        }
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        let transaction_uid = generate_uid()?.as_str().to_owned();
        let dataset = protocol::storage_commitment_request_dataset(&transaction_uid, instances);
        let dataset_bytes = protocol::encode_dataset(&dataset, transfer_syntax)?;

        let message_id = self.next_message_id();
        let command = dimse::n_action_request(
            sop_class,
            &transaction_uid,
            dimse::ACTION_TYPE_STORAGE_COMMITMENT_REQUEST,
            message_id,
        )?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &dataset_bytes)?;

        let command = self.read_command(context_id)?;
        let response = dimse::check_n_action_response(&command, message_id)?;
        if response.has_data {
            let _ = self.read_data(context_id)?;
        }
        if response.status != dimse::STATUS_SUCCESS {
            return Err(Error::Dimse(format!(
                "N-ACTION failed with status 0x{:04X}",
                response.status
            )));
        }

        let command = self.read_command(context_id)?;
        match dimse::parse_command(&command)? {
            Command::NEventReport {
                message_id: report_message_id,
                sop_class: report_sop_class,
                sop_instance,
                event_type,
                has_data,
            } => {
                let data = if has_data {
                    self.read_data(context_id)?
                } else {
                    Vec::new()
                };
                let dataset = DataSet::read(&data, transfer_syntax)?;
                let response = dimse::n_event_report_response(
                    &report_sop_class,
                    &sop_instance,
                    report_message_id,
                    dimse::STATUS_SUCCESS,
                    false,
                )?;
                self.send_command(context_id, &response)?;
                protocol::parse_storage_commitment_report(&dataset, event_type)
            }
            other => Err(Error::Dimse(format!(
                "unexpected command during Storage Commitment: {other:?}"
            ))),
        }
    }

    /// Send N-CREATE-RQ and wait for the N-CREATE-RSP.
    pub fn n_create(
        &mut self,
        sop_class: &str,
        sop_instance: &str,
        dataset: &DataSet,
    ) -> Result<NResponse> {
        let (context_id, transfer_syntax) = self.service_context(sop_class)?;
        let dataset_bytes = protocol::encode_dataset(dataset, transfer_syntax)?;
        let message_id = self.next_message_id();
        let command = dimse::n_create_request(sop_class, sop_instance, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &dataset_bytes)?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_create_response,
        )
    }

    /// Send N-SET-RQ and wait for the N-SET-RSP.
    pub fn n_set(
        &mut self,
        sop_class: &str,
        sop_instance: &str,
        dataset: &DataSet,
    ) -> Result<NResponse> {
        let (context_id, transfer_syntax) = self.service_context(sop_class)?;
        let dataset_bytes = protocol::encode_dataset(dataset, transfer_syntax)?;
        let message_id = self.next_message_id();
        let command = dimse::n_set_request(sop_class, sop_instance, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &dataset_bytes)?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_set_response,
        )
    }

    /// Send N-GET-RQ and wait for the N-GET-RSP.
    ///
    /// `attribute_identifiers` names the attributes to read; `None` asks for all of them.
    pub fn n_get(
        &mut self,
        sop_class: &str,
        sop_instance: &str,
        attribute_identifiers: Option<&[Tag]>,
    ) -> Result<NResponse> {
        let (context_id, transfer_syntax) = self.service_context(sop_class)?;
        let message_id = self.next_message_id();
        let command =
            dimse::n_get_request(sop_class, sop_instance, attribute_identifiers, message_id)?;
        self.send_command(context_id, &command)?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_get_response,
        )
    }

    /// Send N-DELETE-RQ and wait for the N-DELETE-RSP, returning its status.
    pub fn n_delete(&mut self, sop_class: &str, sop_instance: &str) -> Result<u16> {
        let (context_id, transfer_syntax) = self.service_context(sop_class)?;
        let message_id = self.next_message_id();
        let command = dimse::n_delete_request(sop_class, sop_instance, message_id)?;
        self.send_command(context_id, &command)?;
        Ok(self
            .read_n_response(
                context_id,
                transfer_syntax,
                message_id,
                dimse::check_n_delete_response,
            )?
            .status)
    }

    /// Send N-ACTION-RQ and wait for the N-ACTION-RSP.
    pub fn n_action(
        &mut self,
        sop_class: &str,
        sop_instance: &str,
        action_type: u16,
        dataset: &DataSet,
    ) -> Result<NResponse> {
        let (context_id, transfer_syntax) = self.service_context(sop_class)?;
        let dataset_bytes = protocol::encode_dataset(dataset, transfer_syntax)?;
        let message_id = self.next_message_id();
        let command = dimse::n_action_request(sop_class, sop_instance, action_type, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &dataset_bytes)?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_action_response,
        )
    }

    /// Send N-EVENT-REPORT-RQ and wait for the N-EVENT-REPORT-RSP.
    ///
    /// The association must grant the SCP role for `sop_class`: an event report travels from the
    /// SCP to the SCU.
    pub fn n_event_report(
        &mut self,
        sop_class: &str,
        sop_instance: &str,
        event_type: u16,
        dataset: &DataSet,
    ) -> Result<NResponse> {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        if !context.scp_role {
            return Err(Error::Dimse(format!(
                "the peer did not grant the SCP role for the {sop_class} context"
            )));
        }
        let context_id = context.id;
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        let dataset_bytes = protocol::encode_dataset(dataset, transfer_syntax)?;
        let message_id = self.next_message_id();
        let command =
            dimse::n_event_report_request(sop_class, sop_instance, event_type, message_id)?;
        self.send_command(context_id, &command)?;
        self.send_data(context_id, &dataset_bytes)?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_event_report_response,
        )
    }

    fn read_n_response(
        &mut self,
        context_id: u8,
        transfer_syntax: dcm4rs::TransferSyntax,
        message_id: u16,
        check: fn(&[u8], u16) -> Result<dimse::Response>,
    ) -> Result<NResponse> {
        let command = self.read_command(context_id)?;
        let response = check(&command, message_id)?;
        let dataset = if response.has_data {
            let data = self.read_data(context_id)?;
            Some(DataSet::read(&data, transfer_syntax)?)
        } else {
            None
        };
        Ok(NResponse {
            status: response.status,
            dataset,
        })
    }

    fn service_context(&self, sop_class: &str) -> Result<(u8, dcm4rs::TransferSyntax)> {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == sop_class)
            .ok_or_else(|| Error::Dimse(format!("the peer accepted no context for {sop_class}")))?;
        let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)?;
        Ok((context.id, transfer_syntax))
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

fn serve_connection(
    stream: &mut Stream,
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
    // The AC has already been written, so narrowing `max_pdu_length` now only limits how large a
    // PDU this provider sends: it must not exceed what the requestor said it can receive.
    let mut config = config.clone();
    config.max_pdu_length =
        protocol::sending_pdu_length(request.max_pdu_length, config.max_pdu_length) as u32;
    serve_commands(stream, &config, &accepted, handler)
}

fn serve_commands(
    stream: &mut Stream,
    config: &ScpConfig,
    accepted: &[AcceptedContext],
    handler: &dyn ScpHandler,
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
                        destination,
                        has_data,
                    } => {
                        let result = handle_move(
                            stream,
                            config,
                            handler,
                            accepted,
                            dimse::MoveInvocation {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                destination: &destination,
                                has_data,
                            },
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
                    Command::NAction {
                        message_id,
                        sop_class,
                        sop_instance,
                        action_type,
                        has_data,
                    } => {
                        if sop_class == protocol::STORAGE_COMMITMENT_PUSH_MODEL
                            && action_type == dimse::ACTION_TYPE_STORAGE_COMMITMENT_REQUEST
                        {
                            handle_storage_commitment(
                                stream,
                                config,
                                handler,
                                accepted,
                                StorageAction {
                                    context_id,
                                    message_id,
                                    sop_class: &sop_class,
                                    sop_instance: &sop_instance,
                                    has_data,
                                },
                                &mut next_message_id,
                            )?;
                        } else {
                            handle_n_request(
                                stream,
                                config,
                                handler,
                                accepted,
                                NRequest {
                                    context_id,
                                    message_id,
                                    sop_class: &sop_class,
                                    sop_instance: &sop_instance,
                                    has_data,
                                    kind: NRequestKind::Action(action_type),
                                },
                            )?;
                        }
                    }
                    Command::NEventReport {
                        message_id,
                        sop_class,
                        sop_instance,
                        event_type,
                        has_data,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data,
                                kind: NRequestKind::EventReport(event_type),
                            },
                        )?;
                    }
                    Command::NCreate {
                        message_id,
                        sop_class,
                        sop_instance,
                        has_data,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data,
                                kind: NRequestKind::Create,
                            },
                        )?;
                    }
                    Command::NSet {
                        message_id,
                        sop_class,
                        sop_instance,
                        has_data,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data,
                                kind: NRequestKind::Set,
                            },
                        )?;
                    }
                    Command::NGet {
                        message_id,
                        sop_class,
                        sop_instance,
                        attribute_identifiers,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data: false,
                                kind: NRequestKind::Get(attribute_identifiers),
                            },
                        )?;
                    }
                    Command::NDelete {
                        message_id,
                        sop_class,
                        sop_instance,
                    } => {
                        handle_n_request(
                            stream,
                            config,
                            handler,
                            accepted,
                            NRequest {
                                context_id,
                                message_id,
                                sop_class: &sop_class,
                                sop_instance: &sop_instance,
                                has_data: false,
                                kind: NRequestKind::Delete,
                            },
                        )?;
                    }
                    Command::Cancel { message_id } => {
                        // A C-CANCEL for an operation that is not being processed is ignored
                        // (PS3.7 9.3.2.3.4). A C-CANCEL during a C-FIND is read by that operation.
                        let _ = message_id;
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

fn read_command_pdvs(stream: &mut Stream, mut pdvs: Vec<Pdv>) -> Result<(Vec<u8>, u8)> {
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

fn read_data(stream: &mut Stream) -> Result<Vec<u8>> {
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
    stream: &mut Stream,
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
    for (sent, response) in responses.into_iter().enumerate() {
        if sent.is_multiple_of(CANCEL_CHECK_INTERVAL) && poll_cancel(stream, message_id)? {
            return Ok(dimse::STATUS_CANCEL);
        }
        let encoded = match protocol::encode_dataset(&response, transfer_syntax) {
            Ok(encoded) => encoded,
            Err(_) => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
        };
        let command = dimse::find_response(sop_class, message_id, dimse::STATUS_PENDING, true)?;
        send_command(stream, context_id, &command, config.max_pdu_length)?;
        send_data(stream, context_id, &encoded, config.max_pdu_length)?;
    }
    if poll_cancel(stream, message_id)? {
        return Ok(dimse::STATUS_CANCEL);
    }
    Ok(dimse::STATUS_SUCCESS)
}

/// How many pending C-FIND responses a provider sends between checks for a C-CANCEL.
const CANCEL_CHECK_INTERVAL: usize = 16;

/// How long a provider waits for a C-CANCEL when it checks between pending responses.
const CANCEL_POLL_TIMEOUT: Duration = Duration::from_millis(2);

/// Whether a C-CANCEL-RQ for `message_id` has arrived.
///
/// The read is given at most [`CANCEL_POLL_TIMEOUT`]. A timeout leaves the stream usable as
/// long as no bytes had arrived; if data was arriving at the boundary the association is
/// already ambiguous, and the error surfaces on the next read.
fn poll_cancel(stream: &mut Stream, message_id: u16) -> Result<bool> {
    let previous = stream.read_timeout()?;
    stream.set_read_timeout(Some(CANCEL_POLL_TIMEOUT))?;
    let pdu = read_pdu(stream);
    let _ = stream.set_read_timeout(previous);
    let pdu = match pdu {
        Ok(pdu) => pdu,
        Err(Error::Io(error))
            if matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            return Ok(false)
        }
        Err(error) => return Err(error),
    };
    match pdu {
        Pdu::PData(pdvs) => {
            let (command, _) = read_command_pdvs(stream, pdvs)?;
            match dimse::parse_command(&command)? {
                Command::Cancel {
                    message_id: cancelled,
                } => Ok(cancelled == message_id),
                other => Err(Error::Dimse(format!(
                    "unexpected command while sending C-FIND responses: {other:?}"
                ))),
            }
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
            "unexpected PDU while sending C-FIND responses: {other:?}"
        ))),
    }
}

fn handle_get(
    stream: &mut Stream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    invocation: dimse::RequestInvocation<'_>,
    next_message_id: &mut u16,
) -> Result<GetResult> {
    let dimse::RequestInvocation {
        context_id,
        message_id,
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
    let mut cancelled = false;
    for instance in instances {
        if cancelled || poll_cancel(stream, message_id)? {
            result.status = dimse::STATUS_CANCEL;
            return Ok(result);
        }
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
        let data = match protocol::encode_dataset(&instance.data, store_syntax) {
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

        let status = loop {
            match read_pdu(stream)? {
                Pdu::PData(pdvs) => {
                    let (command, response_context) = read_command_pdvs(stream, pdvs)?;
                    match dimse::parse_command(&command)? {
                        Command::Cancel {
                            message_id: cancelled_id,
                        } if cancelled_id == message_id => {
                            cancelled = true;
                        }
                        _ => {
                            check_store_context(response_context, store_context.id)?;
                            break dimse::check_store_response(&command, store_message_id)?;
                        }
                    }
                }
                Pdu::ReleaseRequest => {
                    let _ = write_pdu(stream, &Pdu::ReleaseResponse);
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
                        "unexpected PDU during C-GET: {other:?}"
                    )))
                }
            }
        };
        match dimse::store_outcome(status) {
            dimse::StoreOutcome::Success => result.completed = result.completed.saturating_add(1),
            dimse::StoreOutcome::Warning => result.warning = result.warning.saturating_add(1),
            dimse::StoreOutcome::Failure => result.failed = result.failed.saturating_add(1),
        }
    }

    if cancelled {
        result.status = dimse::STATUS_CANCEL;
        return Ok(result);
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
    stream: &mut Stream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    invocation: dimse::MoveInvocation<'_>,
) -> Result<MoveResult> {
    let dimse::MoveInvocation {
        context_id,
        message_id,
        sop_class,
        destination,
        has_data,
    } = invocation;
    let context = match accepted.iter().find(|context| context.id == context_id) {
        Some(context) if context.abstract_syntax == sop_class => context,
        Some(_) => return Ok(move_failure(dimse::STATUS_SOP_CLASS_NOT_SUPPORTED)),
        None => return Ok(move_failure(dimse::STATUS_CANNOT_UNDERSTAND)),
    };
    let transfer_syntax = match protocol::parse_transfer_syntax(&context.transfer_syntax) {
        Ok(syntax) => syntax,
        Err(_) => return Ok(move_failure(dimse::STATUS_CANNOT_UNDERSTAND)),
    };
    let query = if has_data {
        let data = read_data(stream)?;
        match DataSet::read(&data, transfer_syntax) {
            Ok(query) => query,
            Err(_) => return Ok(move_failure(dimse::STATUS_CANNOT_UNDERSTAND)),
        }
    } else {
        DataSet::new()
    };

    let attempt = match handler.move_to(MoveRequest {
        sop_class,
        destination,
        query: &query,
    }) {
        Ok(attempt) => attempt,
        Err(_) => return Ok(move_failure(dimse::STATUS_CANNOT_UNDERSTAND)),
    };

    let mut result = MoveResult {
        status: dimse::STATUS_SUCCESS,
        completed: 0,
        failed: 0,
        warning: 0,
    };
    if attempt.instances.is_empty() {
        return Ok(result);
    }

    let outbound_config = ScuConfig {
        calling_ae: "DCM4RS_SCP".to_owned(),
        called_ae: attempt.destination_ae.clone(),
        timeout: config.timeout,
        max_pdu_length: config.max_pdu_length,
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        #[cfg(feature = "tls")]
        tls: None,
    };
    let mut proposals: Vec<ContextProposal> = Vec::new();
    for instance in &attempt.instances {
        if proposals
            .iter()
            .any(|proposal| proposal.abstract_syntax == instance.sop_class)
        {
            continue;
        }
        let context_id = (proposals.len() * 2 + 1) as u8;
        proposals.push(ContextProposal::new(
            context_id,
            instance.sop_class.clone(),
            protocol::SUPPORTED_TRANSFER_SYNTAXES,
        ));
    }

    let mut scu = match Scu::connect_with_contexts(
        attempt.destination_addr.as_str(),
        &outbound_config,
        &proposals,
    ) {
        Ok(scu) => scu,
        Err(_) => {
            result.failed = u16::try_from(attempt.instances.len()).unwrap_or(u16::MAX);
            result.status = dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS;
            return Ok(result);
        }
    };

    for instance in &attempt.instances {
        if poll_cancel(stream, message_id)? {
            result.status = dimse::STATUS_CANCEL;
            let _ = scu.release();
            return Ok(result);
        }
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

fn move_failure(status: u16) -> MoveResult {
    MoveResult {
        status,
        completed: 0,
        failed: 0,
        warning: 0,
    }
}

struct StorageAction<'a> {
    context_id: u8,
    message_id: u16,
    sop_class: &'a str,
    sop_instance: &'a str,
    has_data: bool,
}

fn handle_storage_commitment(
    stream: &mut Stream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    action: StorageAction<'_>,
    next_message_id: &mut u16,
) -> Result<()> {
    let StorageAction {
        context_id,
        message_id,
        sop_class,
        sop_instance,
        has_data,
    } = action;
    let data = if has_data {
        read_data(stream)?
    } else {
        Vec::new()
    };
    let (transaction_uid, event_type, report_bytes) =
        match commit_instances(handler, accepted, context_id, sop_class, &data) {
            Ok(report) => report,
            Err(status) => {
                let response =
                    dimse::n_action_response(sop_class, sop_instance, message_id, status, false)?;
                send_command(stream, context_id, &response, config.max_pdu_length)?;
                return Ok(());
            }
        };

    let response = dimse::n_action_response(
        sop_class,
        sop_instance,
        message_id,
        dimse::STATUS_SUCCESS,
        false,
    )?;
    send_command(stream, context_id, &response, config.max_pdu_length)?;

    let report_message_id = take_message_id(next_message_id);
    let command =
        dimse::n_event_report_request(sop_class, &transaction_uid, event_type, report_message_id)?;
    send_command(stream, context_id, &command, config.max_pdu_length)?;
    send_data(stream, context_id, &report_bytes, config.max_pdu_length)?;
    let _ = read_n_event_report_response(stream, context_id, report_message_id)?;
    Ok(())
}

fn commit_instances(
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    context_id: u8,
    sop_class: &str,
    data: &[u8],
) -> std::result::Result<(String, u16, Vec<u8>), u16> {
    let context = accepted
        .iter()
        .find(|context| context.id == context_id)
        .ok_or(dimse::STATUS_CANNOT_UNDERSTAND)?;
    if context.abstract_syntax != sop_class {
        return Err(dimse::STATUS_SOP_CLASS_NOT_SUPPORTED);
    }
    if !context.scp_role {
        return Err(dimse::STATUS_CANNOT_UNDERSTAND);
    }
    let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let dataset =
        DataSet::read(data, transfer_syntax).map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let (transaction_uid, instances) = protocol::parse_storage_commitment_request(&dataset)
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let failed = handler
        .storage_commitment(StorageCommitmentRequest {
            transaction_uid: &transaction_uid,
            instances: &instances,
        })
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let committed: Vec<StorageCommitmentItem> = instances
        .iter()
        .filter(|instance| {
            !failed.iter().any(|failure| {
                failure.sop_class == instance.sop_class
                    && failure.sop_instance == instance.sop_instance
            })
        })
        .cloned()
        .collect();
    let event_type = if failed.is_empty() {
        dimse::EVENT_TYPE_STORAGE_COMMITMENT_SUCCESS
    } else {
        dimse::EVENT_TYPE_STORAGE_COMMITMENT_FAILURES
    };
    let report = protocol::storage_commitment_report_dataset(&transaction_uid, &committed, &failed);
    let report_bytes = report
        .write(transfer_syntax)
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    Ok((transaction_uid, event_type, report_bytes))
}

fn read_n_event_report_response(
    stream: &mut Stream,
    context_id: u8,
    message_id: u16,
) -> Result<u16> {
    match read_pdu(stream)? {
        Pdu::PData(pdvs) => {
            let (command, response_context) = read_command_pdvs(stream, pdvs)?;
            if response_context != context_id {
                return Err(Error::Dimse(format!(
                    "N-EVENT-REPORT-RSP on context {response_context}, expected {context_id}"
                )));
            }
            dimse::check_n_event_report_response(&command, message_id)
                .map(|response| response.status)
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
            "unexpected PDU while reading an N-EVENT-REPORT response: {other:?}"
        ))),
    }
}

/// Which N-service a request asks for, alongside the fields all of them share.
enum NRequestKind {
    Create,
    Set,
    Get(Option<Vec<Tag>>),
    Delete,
    EventReport(u16),
    Action(u16),
}

struct NRequest<'a> {
    context_id: u8,
    message_id: u16,
    sop_class: &'a str,
    sop_instance: &'a str,
    has_data: bool,
    kind: NRequestKind,
}

fn request_data(stream: &mut Stream, has_data: bool) -> Result<Vec<u8>> {
    if has_data {
        read_data(stream)
    } else {
        Ok(Vec::new())
    }
}

fn handle_n_request(
    stream: &mut Stream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    request: NRequest<'_>,
) -> Result<()> {
    let NRequest {
        context_id,
        message_id,
        sop_class,
        sop_instance,
        has_data,
        kind,
    } = request;
    let data = request_data(stream, has_data)?;
    let (status, response) = n_service_result(
        handler,
        accepted,
        context_id,
        sop_class,
        sop_instance,
        &data,
        &kind,
    )
    .unwrap_or_else(|status| (status, None));
    let context = accepted.iter().find(|context| context.id == context_id);
    let transfer_syntax =
        context.and_then(|context| protocol::parse_transfer_syntax(&context.transfer_syntax).ok());
    let response_bytes = match (&response, transfer_syntax) {
        (Some(dataset), Some(syntax)) => Some(protocol::encode_dataset(dataset, syntax)?),
        _ => None,
    };
    let has_data = response_bytes.is_some();
    let command = match kind {
        NRequestKind::Create => {
            dimse::n_create_response(sop_class, sop_instance, message_id, status, has_data)?
        }
        NRequestKind::Set => {
            dimse::n_set_response(sop_class, sop_instance, message_id, status, has_data)?
        }
        NRequestKind::Get(_) => {
            dimse::n_get_response(sop_class, sop_instance, message_id, status, has_data)?
        }
        NRequestKind::Delete => {
            dimse::n_delete_response(sop_class, sop_instance, message_id, status)?
        }
        NRequestKind::EventReport(_) => {
            dimse::n_event_report_response(sop_class, sop_instance, message_id, status, has_data)?
        }
        NRequestKind::Action(_) => {
            dimse::n_action_response(sop_class, sop_instance, message_id, status, has_data)?
        }
    };
    send_command(stream, context_id, &command, config.max_pdu_length)?;
    if let Some(bytes) = response_bytes {
        send_data(stream, context_id, &bytes, config.max_pdu_length)?;
    }
    Ok(())
}

fn n_service_result(
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    context_id: u8,
    sop_class: &str,
    sop_instance: &str,
    data: &[u8],
    kind: &NRequestKind,
) -> std::result::Result<(u16, Option<DataSet>), u16> {
    let context = accepted
        .iter()
        .find(|context| context.id == context_id)
        .ok_or(dimse::STATUS_CANNOT_UNDERSTAND)?;
    if context.abstract_syntax != sop_class {
        return Err(dimse::STATUS_SOP_CLASS_NOT_SUPPORTED);
    }
    let transfer_syntax = protocol::parse_transfer_syntax(&context.transfer_syntax)
        .map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let dataset =
        DataSet::read(data, transfer_syntax).map_err(|_| dimse::STATUS_CANNOT_UNDERSTAND)?;
    let response = match kind {
        NRequestKind::Create => handler.n_create(NCreateRequest {
            sop_class,
            sop_instance,
            dataset: &dataset,
        }),
        NRequestKind::Set => handler.n_set(NSetRequest {
            sop_class,
            sop_instance,
            dataset: &dataset,
        }),
        NRequestKind::Get(identifiers) => handler.n_get(NGetRequest {
            sop_class,
            sop_instance,
            attribute_identifiers: identifiers.as_deref(),
        }),
        NRequestKind::Delete => handler
            .n_delete(NDeleteRequest {
                sop_class,
                sop_instance,
            })
            .map(|status| NResponse {
                status,
                dataset: None,
            }),
        NRequestKind::EventReport(event_type) => handler.n_event_report(NEventReportRequest {
            sop_class,
            sop_instance,
            event_type: *event_type,
            dataset: &dataset,
        }),
        NRequestKind::Action(action_type) => handler.n_action(NActionRequest {
            sop_class,
            sop_instance,
            action_type: *action_type,
            dataset: &dataset,
        }),
    };
    match response {
        Ok(response) => Ok((response.status, response.dataset)),
        Err(_) => Err(dimse::STATUS_CANNOT_UNDERSTAND),
    }
}

fn check_store_context(response_context: u8, context_id: u8) -> Result<()> {
    if response_context != context_id {
        return Err(Error::Dimse(format!(
            "C-STORE-RSP on context {response_context}, expected {context_id}"
        )));
    }
    Ok(())
}

fn take_message_id(next: &mut u16) -> u16 {
    let message_id = *next;
    *next = next.wrapping_add(1);
    message_id
}

fn send_data(stream: &mut Stream, context_id: u8, data: &[u8], max_pdu_length: u32) -> Result<()> {
    for pdv in protocol::data_pdvs(data, max_pdu_length as usize, context_id) {
        write_pdu(stream, &Pdu::PData(vec![pdv]))?;
    }
    Ok(())
}

fn send_command(
    stream: &mut Stream,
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
        StorageCommitmentFailure, APPLICATION_CONTEXT, CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED,
        CONTEXT_ACCEPTED, IMPLEMENTATION_CLASS_UID, IMPLEMENTATION_VERSION, MAX_PDU_LENGTH,
    };

    fn peer_streams() -> (Stream, Stream) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("address");
        let client = TcpStream::connect(addr).expect("connect");
        let (server, _) = listener.accept().expect("accept");
        (Stream::Plain(server), Stream::Plain(client))
    }

    fn write_command(stream: &mut Stream, command: &[u8]) {
        let pdvs = protocol::command_pdvs(command, MAX_PDU_LENGTH as usize, 1).expect("pdvs");
        write_pdu(stream, &Pdu::PData(pdvs)).expect("write");
    }

    const GET_SOP_CLASS: &str = "1.2.840.10008.5.1.4.1.2.2.3";
    const CT_SOP_CLASS: &str = "1.2.840.10008.5.1.4.1.1.2";

    struct GetScp;

    impl ScpHandler for GetScp {
        fn supports_abstract(&self, abstract_syntax: &str) -> bool {
            abstract_syntax == GET_SOP_CLASS || abstract_syntax == CT_SOP_CLASS
        }

        fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
            self.supports_abstract(abstract_syntax) && transfer_syntax == "1.2.840.10008.1.2.1"
        }

        fn get(&self, request: GetRequest<'_>) -> Result<Vec<protocol::GetInstance>> {
            let _ = request;
            Ok(vec![protocol::GetInstance {
                sop_class: CT_SOP_CLASS.to_owned(),
                sop_instance: "2.25.1".to_owned(),
                data: DataSet::new(),
            }])
        }
    }

    fn get_accepted() -> [AcceptedContext; 2] {
        [
            AcceptedContext {
                id: 1,
                abstract_syntax: GET_SOP_CLASS.to_owned(),
                transfer_syntax: "1.2.840.10008.1.2.1".to_owned(),
                scu_role: true,
                scp_role: false,
            },
            AcceptedContext {
                id: 3,
                abstract_syntax: CT_SOP_CLASS.to_owned(),
                transfer_syntax: "1.2.840.10008.1.2.1".to_owned(),
                scu_role: true,
                scp_role: false,
            },
        ]
    }

    fn run_get(server: Stream) -> Result<GetResult> {
        let mut server = server;
        let config = ScpConfig::default();
        let accepted = get_accepted();
        let handler = GetScp;
        let mut next = 100;
        handle_get(
            &mut server,
            &config,
            &handler,
            &accepted,
            dimse::RequestInvocation {
                context_id: 1,
                message_id: 7,
                sop_class: GET_SOP_CLASS,
                has_data: false,
            },
            &mut next,
        )
    }

    fn get_then(peer: impl FnOnce(&mut Stream)) -> Result<GetResult> {
        let (server, mut client) = peer_streams();
        let thread = std::thread::spawn(move || run_get(server));
        let _ = read_pdu(&mut client).expect("store command");
        let _ = read_pdu(&mut client).expect("store data");
        peer(&mut client);
        thread.join().expect("thread")
    }

    #[test]
    fn a_c_get_release_during_a_sub_operation_is_reported() {
        assert!(get_then(|client| {
            write_pdu(client, &Pdu::ReleaseRequest).expect("release");
        })
        .is_err());
    }

    #[test]
    fn a_c_get_abort_during_a_sub_operation_is_reported() {
        assert!(get_then(|client| {
            write_pdu(
                client,
                &Pdu::Abort {
                    source: 1,
                    reason: 0,
                },
            )
            .expect("abort");
        })
        .is_err());
    }

    #[test]
    fn a_c_get_unexpected_pdu_during_a_sub_operation_is_reported() {
        assert!(get_then(|client| {
            write_pdu(client, &Pdu::ReleaseResponse).expect("release response");
        })
        .is_err());
    }

    #[test]
    fn a_c_get_store_response_on_the_wrong_context_is_reported() {
        assert!(get_then(|client| {
            let response =
                dimse::store_response(CT_SOP_CLASS, "2.25.1", 100, dimse::STATUS_SUCCESS)
                    .expect("response");
            let pdvs = protocol::command_pdvs(&response, MAX_PDU_LENGTH as usize, 5).expect("pdvs");
            write_pdu(client, &Pdu::PData(pdvs)).expect("write");
        })
        .is_err());
    }

    #[test]
    fn poll_cancel_reads_a_matching_cancel() {
        let (mut server, mut client) = peer_streams();
        write_command(&mut client, &dimse::cancel_request(7).expect("request"));
        assert!(poll_cancel(&mut server, 7).expect("poll"));
    }

    #[test]
    fn poll_cancel_ignores_a_cancel_for_another_message() {
        let (mut server, mut client) = peer_streams();
        write_command(&mut client, &dimse::cancel_request(8).expect("request"));
        assert!(!poll_cancel(&mut server, 7).expect("poll"));
    }

    #[test]
    fn poll_cancel_reports_nothing_when_the_socket_is_quiet() {
        let (mut server, _client) = peer_streams();
        assert!(!poll_cancel(&mut server, 7).expect("poll"));
    }

    #[test]
    fn poll_cancel_rejects_another_command() {
        let (mut server, mut client) = peer_streams();
        write_command(&mut client, &dimse::echo_request(3).expect("request"));
        assert!(poll_cancel(&mut server, 7).is_err());
    }

    #[test]
    fn poll_cancel_answers_a_release_request() {
        let (mut server, mut client) = peer_streams();
        write_pdu(&mut client, &Pdu::ReleaseRequest).expect("write");
        assert!(poll_cancel(&mut server, 7).is_err());
    }

    #[test]
    fn poll_cancel_rejects_an_abort() {
        let (mut server, mut client) = peer_streams();
        write_pdu(
            &mut client,
            &Pdu::Abort {
                source: 1,
                reason: 0,
            },
        )
        .expect("write");
        assert!(poll_cancel(&mut server, 7).is_err());
    }

    #[test]
    fn poll_cancel_rejects_an_unexpected_pdu() {
        let (mut server, mut client) = peer_streams();
        write_pdu(&mut client, &Pdu::ReleaseResponse).expect("write");
        assert!(poll_cancel(&mut server, 7).is_err());
    }

    #[test]
    fn a_stray_cancel_is_ignored() {
        let (mut server, mut client) = peer_streams();
        let thread = std::thread::spawn(move || {
            let config = ScpConfig::default();
            serve_commands(&mut server, &config, &[], &()).expect("serve");
        });
        write_command(&mut client, &dimse::cancel_request(3).expect("request"));
        write_pdu(&mut client, &Pdu::ReleaseRequest).expect("write");
        match read_pdu(&mut client).expect("response") {
            Pdu::ReleaseResponse => {}
            other => panic!("unexpected PDU: {other:?}"),
        }
        thread.join().expect("server thread");
    }

    struct CommitHandler {
        fail: bool,
    }

    impl ScpHandler for CommitHandler {
        fn supports_abstract(&self, abstract_syntax: &str) -> bool {
            abstract_syntax == protocol::STORAGE_COMMITMENT_PUSH_MODEL
        }

        fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
            self.supports_abstract(abstract_syntax) && transfer_syntax == "1.2.840.10008.1.2.1"
        }

        fn supports_scu_role(&self, abstract_syntax: &str) -> bool {
            self.supports_abstract(abstract_syntax)
        }

        fn storage_commitment(
            &self,
            request: StorageCommitmentRequest<'_>,
        ) -> Result<Vec<StorageCommitmentFailure>> {
            let _ = request;
            if self.fail {
                return Err(Error::Dimse("no storage".to_owned()));
            }
            Ok(Vec::new())
        }
    }

    fn accepted(scp_role: bool, abstract_syntax: &str) -> AcceptedContext {
        AcceptedContext {
            id: 1,
            abstract_syntax: abstract_syntax.to_owned(),
            transfer_syntax: "1.2.840.10008.1.2.1".to_owned(),
            scu_role: true,
            scp_role,
        }
    }

    #[test]
    fn commit_instances_rejects_unusable_requests() {
        let sop_class = protocol::STORAGE_COMMITMENT_PUSH_MODEL;
        let handler = CommitHandler { fail: false };
        let request = protocol::storage_commitment_request_dataset(
            "2.25.1",
            &[StorageCommitmentItem {
                sop_class: "1.2.3".to_owned(),
                sop_instance: "2.25.2".to_owned(),
            }],
        )
        .write(TransferSyntax::ExplicitVrLittleEndian)
        .expect("write");
        let empty = DataSet::new()
            .write(TransferSyntax::ExplicitVrLittleEndian)
            .expect("write");

        assert_eq!(
            commit_instances(&handler, &[], 1, sop_class, &request).unwrap_err(),
            dimse::STATUS_CANNOT_UNDERSTAND
        );
        assert_eq!(
            commit_instances(&handler, &[accepted(true, "1.2.3")], 1, sop_class, &request)
                .unwrap_err(),
            dimse::STATUS_SOP_CLASS_NOT_SUPPORTED
        );
        assert_eq!(
            commit_instances(
                &handler,
                &[accepted(false, sop_class)],
                1,
                sop_class,
                &request
            )
            .unwrap_err(),
            dimse::STATUS_CANNOT_UNDERSTAND
        );
        assert_eq!(
            commit_instances(
                &handler,
                &[accepted(true, sop_class)],
                1,
                sop_class,
                &[0xFF, 0xFF]
            )
            .unwrap_err(),
            dimse::STATUS_CANNOT_UNDERSTAND
        );
        assert_eq!(
            commit_instances(&handler, &[accepted(true, sop_class)], 1, sop_class, &empty)
                .unwrap_err(),
            dimse::STATUS_CANNOT_UNDERSTAND
        );
        let failing = CommitHandler { fail: true };
        assert_eq!(
            commit_instances(
                &failing,
                &[accepted(true, sop_class)],
                1,
                sop_class,
                &request
            )
            .unwrap_err(),
            dimse::STATUS_CANNOT_UNDERSTAND
        );
    }

    fn fake_server<F>(handler: F) -> (SocketAddr, std::thread::JoinHandle<()>)
    where
        F: FnOnce(&mut Stream) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("address");
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("timeout");
            let mut stream = Stream::Plain(stream);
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
            role_selections: Vec::new(),
            async_operations_window: None,
            sop_class_extended: Vec::new(),
            user_identity: None,
            user_identity_response: None,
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

    fn get_setup(stream: &mut Stream) -> u16 {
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

    fn send_command_set(stream: &mut Stream, context_id: u8, data: Vec<u8>) {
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

    fn send_data_set(stream: &mut Stream, context_id: u8, data: Vec<u8>) {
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
    fn a_store_with_an_encapsulated_transfer_syntax_is_sent() {
        let encapsulated = "1.2.840.10008.1.2.4.50";
        let (addr, handle) = fake_server(move |stream| {
            let _ = read_pdu(stream);
            write_pdu(stream, &acceptance(vec![context(3, encapsulated)])).expect("accept");
            let command = match read_pdu(stream) {
                Ok(Pdu::PData(pdvs)) => pdvs.into_iter().next().expect("command").data,
                other => panic!("unexpected PDU: {other:?}"),
            };
            let message_id = match dimse::parse_command(&command).expect("command") {
                Command::Store { message_id, .. } => message_id,
                other => panic!("unexpected command: {other:?}"),
            };
            let _ = read_pdu(stream);
            let response = dimse::store_response(CT, "1.2.3", message_id, dimse::STATUS_SUCCESS)
                .expect("response");
            write_pdu(
                stream,
                &Pdu::PData(vec![Pdv {
                    context_id: 3,
                    command: true,
                    last: true,
                    data: response,
                }]),
            )
            .expect("response");
        });
        let proposals = [ContextProposal::new(3, CT, &[encapsulated])];
        let mut scu =
            Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");
        let response = scu.store(CT, "1.2.3", &store_dataset()).expect("store");
        assert!(response.is_success());
        handle.join().expect("server thread");
    }

    fn store_dataset() -> DataSet {
        let mut dataset = DataSet::new();
        dataset.set_string(Tag::new(0x0008, 0x0016), Vr::Ui, CT);
        dataset.set_string(Tag::new(0x0008, 0x0018), Vr::Ui, "1.2.3");
        dataset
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
