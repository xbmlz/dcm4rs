//! The Tokio DIMSE requestor.

use super::*;

/// A Tokio DIMSE requestor for Verification, C-STORE, C-FIND, C-GET and C-MOVE.
#[derive(Debug)]
pub struct AsyncScu {
    stream: AsyncStream,
    contexts: Vec<AcceptedContext>,
    max_pdu_length: usize,
    async_operations_window: Option<protocol::AsyncOperationsWindow>,
    sop_class_extended: Vec<protocol::SopClassExtendedNegotiation>,
    user_identity_response: Option<protocol::UserIdentityResponse>,
    next_message_id: u16,
    timeout: Option<Duration>,
}

impl AsyncScu {
    /// Connect to `addr` and negotiate a Verification association.
    pub async fn connect(addr: impl ToSocketAddrs, config: &ScuConfig) -> Result<Self> {
        let proposals = [protocol::verification_context()];
        Self::connect_with_contexts(addr, config, &proposals).await
    }

    /// Connect to `addr` and negotiate the supplied presentation contexts.
    pub async fn connect_with_contexts(
        addr: impl ToSocketAddrs,
        config: &ScuConfig,
        proposals: &[ContextProposal],
    ) -> Result<Self> {
        let stream = TcpStream::connect(addr).await?;
        #[cfg(feature = "tokio-tls")]
        let mut stream = match &config.tls {
            Some(tls) => {
                let server_name =
                    rustls::pki_types::ServerName::IpAddress(stream.peer_addr()?.ip().into());
                AsyncStream::Client(Box::new(
                    crate::tls::connect_async(stream, tls, server_name, config.timeout).await?,
                ))
            }
            None => AsyncStream::Plain(stream),
        };
        #[cfg(not(feature = "tokio-tls"))]
        let mut stream = AsyncStream::Plain(stream);
        write_pdu(
            &mut stream,
            &protocol::associate_request_with_contexts(config, proposals),
            config.timeout,
        )
        .await?;
        let negotiation =
            protocol::negotiate_contexts(read_pdu(&mut stream, config.timeout).await?, proposals)?;
        Ok(Self {
            stream,
            contexts: negotiation.contexts,
            max_pdu_length: negotiation.max_pdu_length,
            async_operations_window: negotiation.async_operations_window,
            sop_class_extended: negotiation.sop_class_extended,
            user_identity_response: negotiation.user_identity_response,
            next_message_id: 1,
            timeout: config.timeout,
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

    /// The transfer syntax accepted for Verification, or for the first context when there is no
    /// Verification context.
    pub fn transfer_syntax(&self) -> &str {
        self.contexts
            .iter()
            .find(|context| context.abstract_syntax == dimse::VERIFICATION_SOP_CLASS)
            .or_else(|| self.contexts.first())
            .map(|context| context.transfer_syntax.as_str())
            .unwrap_or("")
    }

    /// Send C-ECHO-RQ and wait for the C-ECHO-RSP.
    pub async fn echo(&mut self) -> Result<()> {
        let context = self
            .contexts
            .iter()
            .find(|context| context.abstract_syntax == dimse::VERIFICATION_SOP_CLASS)
            .ok_or_else(|| Error::Dimse("the peer accepted no Verification context".to_owned()))?;
        let context_id = context.id;
        let message_id = self.next_message_id();
        let command = dimse::echo_request(message_id)?;
        self.send_command(context_id, &command).await?;
        let response = self.read_command(context_id).await?;
        protocol::check_echo_response(&response, message_id)
    }

    /// Send C-STORE-RQ for `dataset` and return the peer's status.
    pub async fn store(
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
        self.send_command(context_id, &command).await?;
        self.send_data(context_id, &data).await?;

        let response = self.read_command(context_id).await?;
        let status = dimse::check_store_response(&response, message_id)?;
        Ok(StoreResponse { status })
    }

    /// Send C-FIND-RQ and invoke `on_response` for each pending response.
    ///
    /// Returns the final status. Returning an error from `on_response` stops delivering further
    /// responses; the rest are drained so the association stays usable, and the error is returned
    /// in place of the final status.
    pub async fn find<F>(
        &mut self,
        sop_class: &str,
        query: &DataSet,
        mut on_response: F,
    ) -> Result<u16>
    where
        F: FnMut(&DataSet) -> Result<()>,
    {
        self.find_core(sop_class, query, |dataset| {
            on_response(dataset)?;
            Ok(true)
        })
        .await
    }

    /// Send C-FIND-RQ and invoke `keep_going` for each pending response.
    ///
    /// Returning `false` sends a C-CANCEL-RQ for the outstanding request (PS3.7 9.3.2.3) and
    /// drains the responses the provider had already sent. The final status is the provider's
    /// answer, which is `0xFE00` (Cancel) when it honoured the cancel.
    pub async fn find_until<F>(
        &mut self,
        sop_class: &str,
        query: &DataSet,
        keep_going: F,
    ) -> Result<u16>
    where
        F: FnMut(&DataSet) -> Result<bool>,
    {
        self.find_core(sop_class, query, keep_going).await
    }

    /// Query the Modality Worklist and return the final status.
    pub async fn worklist<F>(&mut self, query: &DataSet, on_response: F) -> Result<u16>
    where
        F: FnMut(&DataSet) -> Result<()>,
    {
        self.find(protocol::MODALITY_WORKLIST_SOP_CLASS, query, on_response)
            .await
    }

    /// Query the Modality Worklist, stopping when the callback returns `false`.
    pub async fn worklist_until<F>(&mut self, query: &DataSet, keep_going: F) -> Result<u16>
    where
        F: FnMut(&DataSet) -> Result<bool>,
    {
        self.find_until(protocol::MODALITY_WORKLIST_SOP_CLASS, query, keep_going)
            .await
    }

    /// Query relevant patient information and return the final status.
    ///
    /// Pass one of the `GENERAL_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS`,
    /// `BREAST_IMAGING_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS` or
    /// `CARDIAC_RELEVANT_PATIENT_INFORMATION_QUERY_SOP_CLASS` constants.
    pub async fn relevant_patient_information<F>(
        &mut self,
        sop_class: &str,
        query: &DataSet,
        on_response: F,
    ) -> Result<u16>
    where
        F: FnMut(&DataSet) -> Result<()>,
    {
        self.find(sop_class, query, on_response).await
    }

    /// Query relevant patient information, stopping when the callback returns `false`.
    pub async fn relevant_patient_information_until<F>(
        &mut self,
        sop_class: &str,
        query: &DataSet,
        keep_going: F,
    ) -> Result<u16>
    where
        F: FnMut(&DataSet) -> Result<bool>,
    {
        self.find_until(sop_class, query, keep_going).await
    }

    async fn find_core<F>(
        &mut self,
        sop_class: &str,
        query: &DataSet,
        mut keep_going: F,
    ) -> Result<u16>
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
        self.send_command(context_id, &command).await?;
        self.send_data(context_id, &query_bytes).await?;

        let mut callback_error = None;
        let mut cancelled = false;
        loop {
            let command = self.read_command(context_id).await?;
            let response = dimse::parse_response(&command)?;
            if response.has_data {
                let data = self.read_data(context_id).await?;
                let dataset = DataSet::read(&data, transfer_syntax)?;
                if callback_error.is_none() && !cancelled {
                    match keep_going(&dataset) {
                        Ok(true) => {}
                        Ok(false) => {
                            let cancel = dimse::cancel_request(message_id)?;
                            self.send_command(context_id, &cancel).await?;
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
    pub async fn get<F>(
        &mut self,
        sop_class: &str,
        query: &DataSet,
        mut on_store: F,
    ) -> Result<GetResult>
    where
        F: FnMut(StoreRequest<'_>) -> Result<StoreResponse>,
    {
        self.get_until(sop_class, query, |request| {
            on_store(request).map(|response| (response, Continue::Yes))
        })
        .await
    }

    /// Send C-GET-RQ and invoke `on_store` for each C-STORE-RQ.
    ///
    /// Returning [`Continue::Cancel`] sends a C-CANCEL-RQ (PS3.7 9.3.2.3) and answers the
    /// sub-operations already in flight; the final status is then the provider's answer, which is
    /// `0xFE00` (Cancel) when it honoured the cancel.
    pub async fn get_until<F>(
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
        self.send_command(context_id, &command).await?;
        self.send_data(context_id, &query_bytes).await?;

        let mut callback_error = None;
        let mut cancel_requested = false;
        let mut cancelled = false;
        loop {
            let (command, response_context) = self.read_any_command().await?;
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
                        self.read_data(response_context).await?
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
                    self.send_command(response_context, &response).await?;
                    if cancel_requested && !cancelled {
                        let cancel = dimse::cancel_request(message_id)?;
                        self.send_command(context_id, &cancel).await?;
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
    pub async fn move_to(
        &mut self,
        sop_class: &str,
        destination: &str,
        query: &DataSet,
    ) -> Result<MoveResult> {
        self.move_until(sop_class, destination, query, |_| Continue::Yes)
            .await
    }

    /// Send C-MOVE-RQ and invoke `on_response` for each pending C-MOVE-RSP.
    ///
    /// Returning [`Continue::Cancel`] sends a C-CANCEL-RQ (PS3.7 9.3.2.3) and stops after the
    /// responses in flight; the final status is then the provider's answer, `0xFE00` (Cancel) when
    /// it honoured the cancel.
    pub async fn move_until<F>(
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
        self.send_command(context_id, &command).await?;
        self.send_data(context_id, &query_bytes).await?;

        let mut cancelled = false;
        loop {
            let command = self.read_command(context_id).await?;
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
                self.send_command(context_id, &cancel).await?;
                cancelled = true;
            }
        }
    }

    /// Send N-ACTION-RQ for a Storage Commitment request and wait for the N-EVENT-REPORT.
    ///
    /// The association must propose [`STORAGE_COMMITMENT_PUSH_MODEL`](crate::STORAGE_COMMITMENT_PUSH_MODEL) with both roles, such as
    /// `ContextProposal::new_with_roles(id, STORAGE_COMMITMENT_PUSH_MODEL, &[...], true, true)`,
    /// so the provider can answer on the same association.
    pub async fn storage_commitment(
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
        self.send_command(context_id, &command).await?;
        self.send_data(context_id, &dataset_bytes).await?;

        let command = self.read_command(context_id).await?;
        let response = dimse::check_n_action_response(&command, message_id)?;
        if response.has_data {
            let _ = self.read_data(context_id).await?;
        }
        if response.status != dimse::STATUS_SUCCESS {
            return Err(Error::Dimse(format!(
                "N-ACTION failed with status 0x{:04X}",
                response.status
            )));
        }

        let command = self.read_command(context_id).await?;
        match dimse::parse_command(&command)? {
            Command::NEventReport {
                message_id: report_message_id,
                sop_class: report_sop_class,
                sop_instance,
                event_type,
                has_data,
            } => {
                let data = if has_data {
                    self.read_data(context_id).await?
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
                self.send_command(context_id, &response).await?;
                protocol::parse_storage_commitment_report(&dataset, event_type)
            }
            other => Err(Error::Dimse(format!(
                "unexpected command during Storage Commitment: {other:?}"
            ))),
        }
    }

    /// Send N-CREATE-RQ and wait for the N-CREATE-RSP.
    pub async fn n_create(
        &mut self,
        sop_class: &str,
        sop_instance: &str,
        dataset: &DataSet,
    ) -> Result<NResponse> {
        let (context_id, transfer_syntax) = self.service_context(sop_class)?;
        let dataset_bytes = protocol::encode_dataset(dataset, transfer_syntax)?;
        let message_id = self.next_message_id();
        let command = dimse::n_create_request(sop_class, sop_instance, message_id)?;
        self.send_command(context_id, &command).await?;
        self.send_data(context_id, &dataset_bytes).await?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_create_response,
        )
        .await
    }

    /// Send N-SET-RQ and wait for the N-SET-RSP.
    pub async fn n_set(
        &mut self,
        sop_class: &str,
        sop_instance: &str,
        dataset: &DataSet,
    ) -> Result<NResponse> {
        let (context_id, transfer_syntax) = self.service_context(sop_class)?;
        let dataset_bytes = protocol::encode_dataset(dataset, transfer_syntax)?;
        let message_id = self.next_message_id();
        let command = dimse::n_set_request(sop_class, sop_instance, message_id)?;
        self.send_command(context_id, &command).await?;
        self.send_data(context_id, &dataset_bytes).await?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_set_response,
        )
        .await
    }

    /// Send N-GET-RQ and wait for the N-GET-RSP.
    ///
    /// `attribute_identifiers` names the attributes to read; `None` asks for all of them.
    pub async fn n_get(
        &mut self,
        sop_class: &str,
        sop_instance: &str,
        attribute_identifiers: Option<&[Tag]>,
    ) -> Result<NResponse> {
        let (context_id, transfer_syntax) = self.service_context(sop_class)?;
        let message_id = self.next_message_id();
        let command =
            dimse::n_get_request(sop_class, sop_instance, attribute_identifiers, message_id)?;
        self.send_command(context_id, &command).await?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_get_response,
        )
        .await
    }

    /// Send N-DELETE-RQ and wait for the N-DELETE-RSP, returning its status.
    pub async fn n_delete(&mut self, sop_class: &str, sop_instance: &str) -> Result<u16> {
        let (context_id, transfer_syntax) = self.service_context(sop_class)?;
        let message_id = self.next_message_id();
        let command = dimse::n_delete_request(sop_class, sop_instance, message_id)?;
        self.send_command(context_id, &command).await?;
        Ok(self
            .read_n_response(
                context_id,
                transfer_syntax,
                message_id,
                dimse::check_n_delete_response,
            )
            .await?
            .status)
    }

    /// Send N-ACTION-RQ and wait for the N-ACTION-RSP.
    pub async fn n_action(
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
        self.send_command(context_id, &command).await?;
        self.send_data(context_id, &dataset_bytes).await?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_action_response,
        )
        .await
    }

    /// Send N-EVENT-REPORT-RQ and wait for the N-EVENT-REPORT-RSP.
    ///
    /// The association must grant the SCP role for `sop_class`: an event report travels from the
    /// SCP to the SCU.
    pub async fn n_event_report(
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
        self.send_command(context_id, &command).await?;
        self.send_data(context_id, &dataset_bytes).await?;
        self.read_n_response(
            context_id,
            transfer_syntax,
            message_id,
            dimse::check_n_event_report_response,
        )
        .await
    }

    /// Send an Instance Availability Notification and return the response status.
    ///
    /// The association must propose the Instance Availability Notification SOP Class; the
    /// requestor generates the notification's SOP Instance UID.
    pub async fn notify_instance_availability(
        &mut self,
        notification: &protocol::InstanceAvailabilityNotification,
    ) -> Result<NResponse> {
        let dataset = notification.to_dataset()?;
        let sop_instance = generate_uid()?;
        self.n_create(
            protocol::INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS,
            sop_instance.as_str(),
            &dataset,
        )
        .await
    }

    /// Create a Basic Film Session and return its SOP Instance UID.
    pub async fn create_film_session(&mut self, session: &protocol::FilmSession) -> Result<String> {
        let sop_instance = generate_uid()?;
        let response = self
            .n_create(
                protocol::BASIC_FILM_SESSION_SOP_CLASS,
                sop_instance.as_str(),
                &session.to_dataset(),
            )
            .await?;
        protocol::check_print_response("Basic Film Session N-CREATE", &response)?;
        Ok(sop_instance.as_str().to_owned())
    }

    /// Create a Basic Film Box under a film session.
    ///
    /// Returns the film box SOP Instance UID and the image box UIDs the provider created.
    pub async fn create_film_box(
        &mut self,
        session_uid: &str,
        film_box: &protocol::FilmBox,
    ) -> Result<(String, Vec<String>)> {
        let sop_instance = generate_uid()?;
        let response = self
            .n_create(
                protocol::BASIC_FILM_BOX_SOP_CLASS,
                sop_instance.as_str(),
                &film_box.to_dataset(session_uid)?,
            )
            .await?;
        protocol::check_print_response("Basic Film Box N-CREATE", &response)?;
        let image_boxes = match response.dataset.as_ref() {
            Some(dataset) => protocol::image_box_uids(dataset)?,
            None => Vec::new(),
        };
        Ok((sop_instance.as_str().to_owned(), image_boxes))
    }

    /// Set a Basic Grayscale Image Box's attributes and pixels.
    pub async fn set_grayscale_image_box(
        &mut self,
        image_box_uid: &str,
        image_box: &protocol::GrayscaleImageBox,
    ) -> Result<NResponse> {
        self.n_set(
            protocol::BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS,
            image_box_uid,
            &image_box.to_dataset(),
        )
        .await
    }

    /// Print a film box (N-ACTION, action type 1).
    pub async fn print_film_box(&mut self, film_box_uid: &str) -> Result<NResponse> {
        self.n_action(
            protocol::BASIC_FILM_BOX_SOP_CLASS,
            film_box_uid,
            1,
            &DataSet::new(),
        )
        .await
    }

    /// Delete a Basic Film Box.
    pub async fn delete_film_box(&mut self, film_box_uid: &str) -> Result<u16> {
        self.n_delete(protocol::BASIC_FILM_BOX_SOP_CLASS, film_box_uid)
            .await
    }

    /// Delete a Basic Film Session.
    pub async fn delete_film_session(&mut self, session_uid: &str) -> Result<u16> {
        self.n_delete(protocol::BASIC_FILM_SESSION_SOP_CLASS, session_uid)
            .await
    }

    async fn read_n_response(
        &mut self,
        context_id: u8,
        transfer_syntax: dcm4rs::TransferSyntax,
        message_id: u16,
        check: fn(&[u8], u16) -> Result<dimse::Response>,
    ) -> Result<NResponse> {
        let command = self.read_command(context_id).await?;
        let response = check(&command, message_id)?;
        let dataset = if response.has_data {
            let data = self.read_data(context_id).await?;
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

    fn next_message_id(&mut self) -> u16 {
        let message_id = self.next_message_id;
        self.next_message_id = self.next_message_id.wrapping_add(1);
        message_id
    }

    async fn send_command(&mut self, context_id: u8, command: &[u8]) -> Result<()> {
        for pdv in protocol::command_pdvs(command, self.max_pdu_length, context_id)? {
            write_pdu(&mut self.stream, &Pdu::PData(vec![pdv]), self.timeout).await?;
        }
        Ok(())
    }

    async fn send_data(&mut self, context_id: u8, data: &[u8]) -> Result<()> {
        for pdv in protocol::data_pdvs(data, self.max_pdu_length, context_id) {
            write_pdu(&mut self.stream, &Pdu::PData(vec![pdv]), self.timeout).await?;
        }
        Ok(())
    }

    async fn read_data(&mut self, context_id: u8) -> Result<Vec<u8>> {
        let mut data = Vec::new();
        loop {
            match read_pdu(&mut self.stream, self.timeout).await? {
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
                    let _ = write_pdu(&mut self.stream, &Pdu::ReleaseResponse, self.timeout).await;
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

    async fn read_command(&mut self, context_id: u8) -> Result<Vec<u8>> {
        let mut command = Vec::new();
        loop {
            match read_pdu(&mut self.stream, self.timeout).await? {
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
                    let _ = write_pdu(&mut self.stream, &Pdu::ReleaseResponse, self.timeout).await;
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

    async fn read_any_command(&mut self) -> Result<(Vec<u8>, u8)> {
        let mut command = Vec::new();
        let mut context_id = 0u8;
        loop {
            match read_pdu(&mut self.stream, self.timeout).await? {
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
                    let _ = write_pdu(&mut self.stream, &Pdu::ReleaseResponse, self.timeout).await;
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
