use super::*;

#[test]
fn data_pdvs_split_and_mark_the_last_fragment() {
    let pdvs = data_pdvs(&[1, 2, 3, 4, 5], 20, CONTEXT_ID);
    assert_eq!(pdvs.len(), 1);
    assert!(!pdvs[0].command);
    assert!(pdvs[0].last);

    let pdvs = data_pdvs(&[1, 2, 3, 4, 5], 14, CONTEXT_ID);
    assert_eq!(pdvs.len(), 3);
    assert!(!pdvs[0].last);
    assert!(!pdvs[1].last);
    assert!(pdvs[2].last);
}

#[test]
fn empty_data_has_one_last_pdv() {
    let pdvs = data_pdvs(&[], 20, CONTEXT_ID);
    assert_eq!(pdvs.len(), 1);
    assert!(pdvs[0].last);
    assert!(pdvs[0].data.is_empty());
}

#[test]
fn the_default_handler_rejects_store() {
    let request = StoreRequest {
        sop_class: "1.2.3",
        sop_instance: "1.2.3.4",
        transfer_syntax: SUPPORTED_TRANSFER_SYNTAXES[0],
        data: &[],
    };
    assert!(matches!(
        ScpHandler::store(&(), request),
        Err(Error::Dimse(_))
    ));
}

#[test]
fn negotiate_contexts_rejects_an_unknown_context() {
    let accept = Pdu::AssociateAccept(Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: 9,
            abstract_syntax: String::new(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: CONTEXT_ACCEPTED,
        }],
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: MAX_PDU_LENGTH,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    });
    let proposals = [verification_context()];
    assert!(matches!(
        negotiate_contexts(accept, &proposals),
        Err(Error::Pdu(_))
    ));
}

#[test]
fn the_default_get_is_rejected() {
    let query = DataSet::new();
    let error = ()
        .get(GetRequest {
            sop_class: "1.2.3",
            query: &query,
        })
        .unwrap_err();
    assert!(matches!(error, Error::Dimse(message) if message.contains("C-GET")));
}

#[test]
fn a_failed_get_result_is_not_success() {
    let result = GetResult {
        status: 0xC000,
        completed: 0,
        failed: 1,
        warning: 0,
    };
    assert!(!result.is_success());
}
