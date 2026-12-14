use super::*;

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
            id: CONTEXT_ID,
            abstract_syntax: abstract_syntax.to_owned(),
            transfer_syntaxes: transfer_syntaxes
                .iter()
                .map(|syntax| (*syntax).to_owned())
                .collect(),
            result: 0,
        }],
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: MAX_PDU_LENGTH,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    }
}

#[test]
fn a_wrong_application_context_is_rejected() {
    let request = request(
        "1.2.3",
        dimse::VERIFICATION_SOP_CLASS,
        &["1.2.840.10008.1.2.1"],
    );
    match accept_association(&request, &ScpConfig::default(), &()).0 {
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
    let request = request(APPLICATION_CONTEXT, "1.2.3", &["1.2.840.10008.1.2.1"]);
    match accept_association(&request, &ScpConfig::default(), &()).0 {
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
    let request = request(
        APPLICATION_CONTEXT,
        dimse::VERIFICATION_SOP_CLASS,
        &["1.2.3"],
    );
    match accept_association(&request, &ScpConfig::default(), &()).0 {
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
    let request = request(
        APPLICATION_CONTEXT,
        dimse::VERIFICATION_SOP_CLASS,
        &["1.2.3", "1.2.840.10008.1.2"],
    );
    match accept_association(&request, &ScpConfig::default(), &()).0 {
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

#[test]
fn negotiate_reports_a_rejection() {
    let rejection = Pdu::AssociateReject {
        result: 1,
        source: 1,
        reason: 2,
    };
    let proposals = [verification_context()];
    assert!(matches!(
        negotiate_contexts(rejection, &proposals),
        Err(Error::Rejected { .. })
    ));
}

#[test]
fn negotiate_accepts_the_context() {
    let accept = Pdu::AssociateAccept(Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: CONTEXT_ID,
            abstract_syntax: String::new(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: CONTEXT_ACCEPTED,
        }],
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: 4096,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    });
    let proposals = [verification_context()];
    let negotiation = negotiate_contexts(accept, &proposals).expect("accept");
    let contexts = negotiation.contexts;
    let max_pdu_length = negotiation.max_pdu_length;
    assert_eq!(contexts.len(), 1);
    assert_eq!(contexts[0].transfer_syntax, "1.2.840.10008.1.2.1");
    assert_eq!(max_pdu_length, 4096);
}

#[test]
fn the_associate_request_carries_the_configured_maximum() {
    let config = ScuConfig {
        max_pdu_length: 4096,
        ..ScuConfig::default()
    };
    let proposals = [verification_context()];
    match associate_request_with_contexts(&config, &proposals) {
        Pdu::AssociateRequest(request) => assert_eq!(request.max_pdu_length, 4096),
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn the_sending_limit_follows_the_requestor_maximum() {
    assert_eq!(sending_pdu_length(0, 16384), 16384);
    assert_eq!(sending_pdu_length(4096, 16384), 4096);
    assert_eq!(sending_pdu_length(65536, 16384), 16384);
}

struct StorageCommitmentScp;

impl ScpHandler for StorageCommitmentScp {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == STORAGE_COMMITMENT_PUSH_MODEL
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax)
            && SUPPORTED_TRANSFER_SYNTAXES.contains(&transfer_syntax)
    }

    fn supports_scu_role(&self, abstract_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax)
    }
}

struct IdentityScp;

impl ScpHandler for IdentityScp {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == dimse::VERIFICATION_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == "1.2.840.10008.1.2.1"
    }

    fn user_identity(&self, request: UserIdentityRequest<'_>) -> Result<UserIdentityResponse> {
        assert_eq!(request.identity_type, 2);
        assert_eq!(request.primary, b"user");
        assert_eq!(request.secondary, b"secret");
        Ok(UserIdentityResponse {
            positive: true,
            reason: 0,
            response: Vec::new(),
        })
    }
}

fn identity_request() -> Associate {
    Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: CONTEXT_ID,
            abstract_syntax: dimse::VERIFICATION_SOP_CLASS.to_owned(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: 0,
        }],
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: Some(PduUserIdentity {
            identity_type: 2,
            positive_response_requested: true,
            primary: b"user".to_vec(),
            secondary: b"secret".to_vec(),
        }),
        user_identity_response: None,
        max_pdu_length: MAX_PDU_LENGTH,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    }
}

#[test]
fn accept_answers_a_user_identity() {
    let (accept, _) = accept_association(&identity_request(), &ScpConfig::default(), &IdentityScp);
    match accept {
        Pdu::AssociateAccept(accept) => {
            let response = accept.user_identity_response.expect("response");
            assert!(response.positive);
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn the_default_handler_rejects_a_user_identity() {
    let (accept, _) = accept_association(&identity_request(), &ScpConfig::default(), &());
    match accept {
        Pdu::AssociateAccept(accept) => {
            let response = accept.user_identity_response.expect("response");
            assert!(!response.positive);
            assert_eq!(response.reason, 2);
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

struct ExtendedScp;

impl ScpHandler for ExtendedScp {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == dimse::VERIFICATION_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == "1.2.840.10008.1.2.1"
    }

    fn async_operations_window(
        &self,
        proposed: Option<AsyncOperationsWindow>,
    ) -> Option<AsyncOperationsWindow> {
        let proposed = proposed.expect("window proposed");
        Some(AsyncOperationsWindow {
            invoked: proposed.performed,
            performed: proposed.invoked,
        })
    }

    fn sop_class_extended(&self, sop_class: &str, information: &[u8]) -> Option<Vec<u8>> {
        assert_eq!(sop_class, dimse::VERIFICATION_SOP_CLASS);
        Some(information.to_vec())
    }
}

fn extended_request() -> Associate {
    let mut request = identity_request();
    request.async_operations_window = Some(PduAsyncWindow {
        invoked: 1,
        performed: 2,
    });
    request.sop_class_extended = vec![PduSopClassExtended {
        sop_class: dimse::VERIFICATION_SOP_CLASS.to_owned(),
        information: vec![1, 0],
    }];
    request
}

#[test]
fn the_associate_request_carries_the_extended_negotiations() {
    let config = ScuConfig {
        async_operations_window: Some(AsyncOperationsWindow {
            invoked: 1,
            performed: 2,
        }),
        sop_class_extended: vec![SopClassExtendedNegotiation {
            sop_class: dimse::VERIFICATION_SOP_CLASS.to_owned(),
            information: vec![1, 0],
        }],
        ..ScuConfig::default()
    };
    let proposals = [verification_context()];
    match associate_request_with_contexts(&config, &proposals) {
        Pdu::AssociateRequest(request) => {
            let window = request.async_operations_window.expect("window");
            assert_eq!((window.invoked, window.performed), (1, 2));
            assert_eq!(request.sop_class_extended.len(), 1);
            assert_eq!(
                request.sop_class_extended[0].sop_class,
                dimse::VERIFICATION_SOP_CLASS
            );
            assert_eq!(request.sop_class_extended[0].information, vec![1, 0]);
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn accept_answers_the_extended_negotiations() {
    let (accept, _) = accept_association(&extended_request(), &ScpConfig::default(), &ExtendedScp);
    match accept {
        Pdu::AssociateAccept(accept) => {
            let window = accept.async_operations_window.expect("window");
            assert_eq!((window.invoked, window.performed), (2, 1));
            assert_eq!(accept.sop_class_extended.len(), 1);
            assert_eq!(accept.sop_class_extended[0].information, vec![1, 0]);
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn the_default_handler_grants_synchronous_operations_only() {
    let (accept, _) = accept_association(&extended_request(), &ScpConfig::default(), &());
    match accept {
        Pdu::AssociateAccept(accept) => {
            assert!(accept.async_operations_window.is_none());
            assert!(accept.sop_class_extended.is_empty());
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn negotiate_contexts_reports_the_granted_negotiations() {
    let (accept, _) = accept_association(&extended_request(), &ScpConfig::default(), &ExtendedScp);
    let proposals = [verification_context()];
    let negotiation = negotiate_contexts(accept, &proposals).expect("accept");
    assert_eq!(negotiation.contexts.len(), 1);
    let window = negotiation.async_operations_window.expect("window");
    assert_eq!((window.invoked, window.performed), (2, 1));
    assert_eq!(negotiation.sop_class_extended.len(), 1);
    assert_eq!(
        negotiation.sop_class_extended[0].sop_class,
        dimse::VERIFICATION_SOP_CLASS
    );
    assert_eq!(negotiation.sop_class_extended[0].information, vec![1, 0]);
}

#[test]
fn accept_grants_the_requested_scp_role() {
    let request = Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: 1,
            abstract_syntax: STORAGE_COMMITMENT_PUSH_MODEL.to_owned(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: 0,
        }],
        role_selections: vec![RoleSelection {
            abstract_syntax: STORAGE_COMMITMENT_PUSH_MODEL.to_owned(),
            scu: true,
            scp: true,
        }],
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: MAX_PDU_LENGTH,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    };
    let (accept, contexts) =
        accept_association(&request, &ScpConfig::default(), &StorageCommitmentScp);
    assert_eq!(contexts.len(), 1);
    assert!(contexts[0].scu_role);
    assert!(contexts[0].scp_role);
    match accept {
        Pdu::AssociateAccept(accept) => {
            assert_eq!(accept.role_selections.len(), 1);
            assert!(accept.role_selections[0].scp);
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn the_default_handler_rejects_the_n_services() {
    let dataset = DataSet::new();
    assert!(()
        .n_get(NGetRequest {
            sop_class: "1.2.3",
            sop_instance: "2.25.1",
            attribute_identifiers: None,
        })
        .is_err());
    assert!(()
        .n_delete(NDeleteRequest {
            sop_class: "1.2.3",
            sop_instance: "2.25.1",
        })
        .is_err());
    assert!(()
        .n_event_report(NEventReportRequest {
            sop_class: "1.2.3",
            sop_instance: "2.25.1",
            event_type: 1,
            dataset: &dataset,
        })
        .is_err());
    assert!(()
        .n_action(NActionRequest {
            sop_class: "1.2.3",
            sop_instance: "2.25.1",
            action_type: 1,
            dataset: &dataset,
        })
        .is_err());
}

#[test]
fn accept_withholds_the_scp_role_when_the_provider_cannot_initiate() {
    let request = Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: 1,
            abstract_syntax: dimse::VERIFICATION_SOP_CLASS.to_owned(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: 0,
        }],
        role_selections: vec![RoleSelection {
            abstract_syntax: dimse::VERIFICATION_SOP_CLASS.to_owned(),
            scu: true,
            scp: true,
        }],
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: MAX_PDU_LENGTH,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    };
    let (_, contexts) = accept_association(&request, &ScpConfig::default(), &());
    assert_eq!(contexts.len(), 1);
    assert!(contexts[0].scu_role);
    assert!(!contexts[0].scp_role);
}

#[test]
fn storage_commitment_datasets_round_trip() {
    let instances = vec![
        StorageCommitmentItem {
            sop_class: "1.2.3".to_owned(),
            sop_instance: "2.25.1".to_owned(),
        },
        StorageCommitmentItem {
            sop_class: "1.2.3".to_owned(),
            sop_instance: "2.25.2".to_owned(),
        },
    ];
    let dataset = storage_commitment_request_dataset("2.25.3", &instances);
    let (transaction_uid, parsed) = parse_storage_commitment_request(&dataset).expect("request");
    assert_eq!(transaction_uid, "2.25.3");
    assert_eq!(parsed, instances);

    let failed = vec![StorageCommitmentFailure {
        sop_class: "1.2.3".to_owned(),
        sop_instance: "2.25.2".to_owned(),
        reason: 0x0110,
    }];
    let committed = vec![instances[0].clone()];
    let dataset = storage_commitment_report_dataset("2.25.3", &committed, &failed);
    let result = parse_storage_commitment_report(&dataset, 2).expect("report");
    assert_eq!(result.transaction_uid, "2.25.3");
    assert_eq!(result.event_type, 2);
    assert_eq!(result.committed, committed);
    assert_eq!(result.failed, failed);
}

#[test]
fn storage_commitment_report_parses_without_committed_instances() {
    let failed = vec![StorageCommitmentFailure {
        sop_class: "1.2.3".to_owned(),
        sop_instance: "2.25.1".to_owned(),
        reason: 0x0110,
    }];
    let dataset = storage_commitment_report_dataset("2.25.9", &[], &failed);
    let result = parse_storage_commitment_report(&dataset, 2).expect("report");
    assert!(result.committed.is_empty());
    assert_eq!(result.failed, failed);
}

#[test]
fn storage_commitment_datasets_reject_missing_fields() {
    let empty = DataSet::new();
    assert!(parse_storage_commitment_request(&empty).is_err());
    assert!(parse_storage_commitment_report(&empty, 1).is_err());
}

#[test]
fn encapsulated_syntaxes_are_supported_and_compress_on_send() {
    assert!(parse_transfer_syntax("1.2.840.10008.1.2.5").is_ok());
    assert!(parse_transfer_syntax("1.2.840.10008.1.2.4.90").is_ok());
    assert!(parse_transfer_syntax("1.2.3").is_err());

    let mut image = DataSet::new();
    image.set_string(
        Tag::new(0x0008, 0x0016),
        Vr::Ui,
        dimse::VERIFICATION_SOP_CLASS,
    );
    image.set_string(Tag::new(0x0008, 0x0018), Vr::Ui, "1.2.3");
    image.set_u16(Tag::new(0x0028, 0x0002), 1);
    image.set_string(Tag::new(0x0028, 0x0004), Vr::Cs, "MONOCHROME2");
    image.set_u16(Tag::new(0x0028, 0x0010), 2);
    image.set_u16(Tag::new(0x0028, 0x0011), 2);
    image.set_u16(Tag::new(0x0028, 0x0100), 8);
    image.set_u16(Tag::new(0x0028, 0x0101), 8);
    image.set_u16(Tag::new(0x0028, 0x0102), 7);
    image.set_u16(Tag::new(0x0028, 0x0103), 0);
    let _ = image.set(
        Tag::new(0x7fe0, 0x0010),
        Vr::Ob,
        dcm4rs::Value::from_bytes(vec![1u8, 2, 3, 4]),
    );

    let syntax = TransferSyntax::Encapsulated("1.2.840.10008.1.2.5");
    let bytes = encode_dataset(&image, syntax).expect("encode");
    let read = DataSet::read(&bytes, syntax).expect("read");
    assert!(!read.encapsulated_frames().expect("frames").is_empty());

    let empty = DataSet::new();
    assert!(encode_dataset(&empty, syntax).is_ok());
}

#[test]
fn command_pdvs_marks_the_last_fragment() {
    let pdvs = command_pdvs(&[1, 2, 3, 4, 5], 20, CONTEXT_ID).expect("pdvs");
    assert_eq!(pdvs.len(), 1);
    assert!(pdvs[0].last);
    assert!(pdvs[0].command);
}

fn pixel_image() -> DataSet {
    let mut image = DataSet::new();
    image.set_string(
        Tag::new(0x0008, 0x0016),
        Vr::Ui,
        dimse::VERIFICATION_SOP_CLASS,
    );
    image.set_string(Tag::new(0x0008, 0x0018), Vr::Ui, "1.2.3");
    image.set_u16(Tag::new(0x0028, 0x0002), 1);
    image.set_string(Tag::new(0x0028, 0x0004), Vr::Cs, "MONOCHROME2");
    image.set_u16(Tag::new(0x0028, 0x0010), 2);
    image.set_u16(Tag::new(0x0028, 0x0011), 2);
    image.set_u16(Tag::new(0x0028, 0x0100), 8);
    image.set_u16(Tag::new(0x0028, 0x0101), 8);
    image.set_u16(Tag::new(0x0028, 0x0102), 7);
    image.set_u16(Tag::new(0x0028, 0x0103), 0);
    let _ = image.set(
        Tag::new(0x7fe0, 0x0010),
        Vr::Ob,
        dcm4rs::Value::from_bytes(vec![1u8, 2, 3, 4]),
    );
    image
}

#[test]
fn a_data_set_is_compressed_to_j2k() {
    let syntax = TransferSyntax::Encapsulated("1.2.840.10008.1.2.4.90");
    let bytes = encode_dataset(&pixel_image(), syntax).expect("encode");
    let read = DataSet::read(&bytes, syntax).expect("read");
    assert!(!read.encapsulated_frames().expect("frames").is_empty());
}

#[test]
fn a_data_set_is_compressed_to_jxl() {
    let syntax = TransferSyntax::Encapsulated("1.2.840.10008.1.2.4.110");
    let bytes = encode_dataset(&pixel_image(), syntax).expect("encode");
    let read = DataSet::read(&bytes, syntax).expect("read");
    assert!(!read.encapsulated_frames().expect("frames").is_empty());
}

#[test]
fn an_unproducible_encapsulated_syntax_is_rejected() {
    let error = encode_dataset(&pixel_image(), TransferSyntax::Encapsulated("1.2.3"))
        .expect_err("unsupported");
    assert!(error.to_string().contains("cannot produce"));
}

#[test]
fn instance_availability_notification_round_trips() {
    let notification = InstanceAvailabilityNotification {
        studies: vec![StudyAvailability {
            study_instance_uid: "1.2.3".to_owned(),
            series: vec![SeriesAvailability {
                series_instance_uid: "1.2.3.4".to_owned(),
                instances: vec![
                    InstanceAvailabilityItem {
                        sop_class: "1.2.840.10008.5.1.4.1.1.2".to_owned(),
                        sop_instance: "1.2.3.4.5".to_owned(),
                        availability: InstanceAvailability::Online,
                    },
                    InstanceAvailabilityItem {
                        sop_class: "1.2.840.10008.5.1.4.1.1.2".to_owned(),
                        sop_instance: "1.2.3.4.6".to_owned(),
                        availability: InstanceAvailability::Nearline,
                    },
                ],
            }],
        }],
    };
    let dataset = notification.to_dataset().expect("dataset");
    assert_eq!(
        InstanceAvailabilityNotification::from_dataset(&dataset).expect("parse"),
        notification
    );
}

#[test]
fn instance_availability_rejects_an_unknown_value() {
    let mut instance = DataSet::new();
    instance.set_string(
        Tag::new(0x0008, 0x1150),
        Vr::Ui,
        "1.2.840.10008.5.1.4.1.1.2",
    );
    instance.set_string(Tag::new(0x0008, 0x1155), Vr::Ui, "1.2.3.4.5");
    instance.set_string(Tag::new(0x0008, 0x0056), Vr::Cs, "SOMEDAY");
    let mut series = DataSet::new();
    series.set_string(Tag::new(0x0020, 0x000e), Vr::Ui, "1.2.3.4");
    series.set_sequence(Tag::new(0x0008, 0x1140), vec![instance]);
    let mut study = DataSet::new();
    study.set_string(Tag::new(0x0020, 0x000d), Vr::Ui, "1.2.3");
    study.set_sequence(Tag::new(0x0008, 0x1115), vec![series]);
    let mut dataset = DataSet::new();
    dataset.set_sequence(Tag::new(0x0008, 0x1190), vec![study]);
    assert!(InstanceAvailabilityNotification::from_dataset(&dataset).is_err());
}

#[test]
fn instance_availability_requires_the_studies_sequence() {
    assert!(InstanceAvailabilityNotification::from_dataset(&DataSet::new()).is_err());
}

#[test]
fn instance_availability_values_round_trip() {
    for (availability, code) in [
        (InstanceAvailability::Online, "ONLINE"),
        (InstanceAvailability::Nearline, "NEARLINE"),
        (InstanceAvailability::Offline, "OFFLINE"),
        (InstanceAvailability::Unavailable, "UNAVAILABLE"),
    ] {
        assert_eq!(availability.code(), code);
        assert_eq!(
            InstanceAvailability::parse(code).expect("parse"),
            availability
        );
    }
}

#[test]
fn print_attribute_lists_round_trip() {
    let session = FilmSession {
        copies: Some(2),
        priority: Some(PrintPriority::High),
        medium_type: Some("BLUE FILM".to_owned()),
        destination: Some("MAGAZINE".to_owned()),
        label: Some("QA".to_owned()),
        memory_allocation: Some(512),
    };
    assert_eq!(
        FilmSession::from_dataset(&session.to_dataset()).expect("session"),
        session
    );

    let film_box = FilmBox {
        image_display_format: "STANDARD\\1,1".to_owned(),
        orientation: Some(FilmOrientation::Landscape),
        size_id: Some("8INX10IN".to_owned()),
        magnification: Some(MagnificationType::Cubic),
        smoothing: Some("MEDIUM".to_owned()),
        border_density: Some("BLACK".to_owned()),
        empty_image_density: Some("WHITE".to_owned()),
        min_density: Some(0),
        max_density: Some(300),
        trim: Some(true),
        configuration_information: Some("FINAL".to_owned()),
    };
    let dataset = film_box.to_dataset("1.2.3").expect("dataset");
    assert_eq!(FilmBox::from_dataset(&dataset).expect("film box"), film_box);

    let image_box = GrayscaleImageBox {
        position: 1,
        polarity: Polarity::Reverse,
        magnification: Some(MagnificationType::Replicate),
        smoothing: Some("LOW".to_owned()),
        image: GrayscaleImage {
            rows: 2,
            columns: 2,
            bits_allocated: 8,
            bits_stored: 8,
            high_bit: 7,
            pixel_representation: 0,
            samples_per_pixel: 1,
            photometric_interpretation: "MONOCHROME2".to_owned(),
            pixel_data: vec![1, 2, 3, 4],
        },
    };
    assert_eq!(
        GrayscaleImageBox::from_dataset(&image_box.to_dataset()).expect("image box"),
        image_box
    );
}

#[test]
fn a_film_box_needs_an_image_display_format() {
    assert!(FilmBox::default().to_dataset("1.2.3").is_err());
}

#[test]
fn image_box_uids_are_parsed_from_the_response() {
    let mut item = DataSet::new();
    item.set_string(
        Tag::new(0x0008, 0x1150),
        Vr::Ui,
        BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS,
    );
    item.set_string(Tag::new(0x0008, 0x1155), Vr::Ui, "1.2.3.4");
    let mut dataset = DataSet::new();
    dataset.set_sequence(Tag::new(0x2010, 0x0510), vec![item]);
    assert_eq!(
        image_box_uids(&dataset).expect("uids"),
        vec!["1.2.3.4".to_owned()]
    );
    assert!(image_box_uids(&DataSet::new()).expect("uids").is_empty());
}

#[test]
fn print_enumerated_values_round_trip() {
    for (priority, code) in [
        (PrintPriority::High, "HIGH"),
        (PrintPriority::Medium, "MED"),
        (PrintPriority::Low, "LOW"),
    ] {
        assert_eq!(priority.code(), code);
        assert_eq!(PrintPriority::parse(code).expect("parse"), priority);
    }
    for (orientation, code) in [
        (FilmOrientation::Portrait, "PORTRAIT"),
        (FilmOrientation::Landscape, "LANDSCAPE"),
    ] {
        assert_eq!(orientation.code(), code);
        assert_eq!(FilmOrientation::parse(code).expect("parse"), orientation);
    }
    for (magnification, code) in [
        (MagnificationType::Replicate, "REPLICATE"),
        (MagnificationType::Bilinear, "BILINEAR"),
        (MagnificationType::Cubic, "CUBIC"),
    ] {
        assert_eq!(magnification.code(), code);
        assert_eq!(
            MagnificationType::parse(code).expect("parse"),
            magnification
        );
    }
    for (polarity, code) in [(Polarity::Normal, "NORMAL"), (Polarity::Reverse, "REVERSE")] {
        assert_eq!(polarity.code(), code);
        assert_eq!(Polarity::parse(code).expect("parse"), polarity);
    }
    assert!(PrintPriority::parse("X").is_err());
    assert!(FilmOrientation::parse("X").is_err());
    assert!(MagnificationType::parse("X").is_err());
    assert!(Polarity::parse("X").is_err());
}

#[test]
fn print_attribute_lists_omit_absent_attributes() {
    assert_eq!(
        FilmSession::from_dataset(&DataSet::new()).expect("session"),
        FilmSession::default()
    );

    let mut minimal_film_box = DataSet::new();
    minimal_film_box.set_string(Tag::new(0x2010, 0x0010), Vr::St, "STANDARD\\1,1");
    assert_eq!(
        FilmBox::from_dataset(&minimal_film_box).expect("film box"),
        FilmBox {
            image_display_format: "STANDARD\\1,1".to_owned(),
            ..FilmBox::default()
        }
    );

    let mut image = DataSet::new();
    image.set_u16(Tag::new(0x0028, 0x0002), 1);
    image.set_string(Tag::new(0x0028, 0x0004), Vr::Cs, "MONOCHROME2");
    image.set_u16(Tag::new(0x0028, 0x0010), 2);
    image.set_u16(Tag::new(0x0028, 0x0011), 2);
    image.set_u16(Tag::new(0x0028, 0x0100), 8);
    image.set_u16(Tag::new(0x0028, 0x0101), 8);
    image.set_u16(Tag::new(0x0028, 0x0102), 7);
    image.set_u16(Tag::new(0x0028, 0x0103), 0);
    let _ = image.set(
        Tag::new(0x7fe0, 0x0010),
        Vr::Ob,
        dcm4rs::Value::from_bytes(vec![1, 2, 3, 4]),
    );
    let mut minimal_image_box = DataSet::new();
    minimal_image_box.set_string(Tag::new(0x2020, 0x0010), Vr::Is, "1");
    minimal_image_box.set_string(Tag::new(0x2020, 0x0020), Vr::Cs, "NORMAL");
    minimal_image_box.set_sequence(Tag::new(0x2020, 0x0110), vec![image]);
    let parsed = GrayscaleImageBox::from_dataset(&minimal_image_box).expect("image box");
    assert_eq!(parsed.magnification, None);
    assert_eq!(parsed.smoothing, None);
}

#[test]
fn a_failed_print_response_is_reported() {
    let response = NResponse {
        status: 0x0107,
        dataset: None,
    };
    let error = check_print_response("Basic Film Box N-CREATE", &response).expect_err("status");
    assert!(error.to_string().contains("0x0107"));
}
