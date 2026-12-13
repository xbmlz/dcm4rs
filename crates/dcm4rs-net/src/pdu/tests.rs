use std::io::Cursor;

use super::*;

fn round_trip(pdu: Pdu) -> Pdu {
    let mut bytes = Vec::new();
    write_pdu(&mut bytes, &pdu).expect("write");
    read_pdu(&mut Cursor::new(bytes)).expect("read")
}

#[test]
fn an_association_request_round_trips() {
    let request = Pdu::AssociateRequest(Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: "1.2.840.10008.3.1.1.1".to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: 1,
            abstract_syntax: "1.2.840.10008.5.1.4.1.1.1".to_owned(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: 0,
        }],
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: 16384,
        implementation_class_uid: "2.25.1".to_owned(),
        implementation_version: "TEST".to_owned(),
    });
    match round_trip(request) {
        Pdu::AssociateRequest(associate) => {
            assert_eq!(associate.called_ae, "DCM4RS_SCP");
            assert_eq!(associate.calling_ae, "DCM4RS_SCU");
            assert_eq!(associate.max_pdu_length, 16384);
            assert_eq!(associate.presentation_contexts.len(), 1);
            assert_eq!(
                associate.presentation_contexts[0].abstract_syntax,
                "1.2.840.10008.5.1.4.1.1.1"
            );
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn a_user_identity_round_trips() {
    let request = Pdu::AssociateRequest(Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: "1.2.840.10008.3.1.1.1".to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: 1,
            abstract_syntax: "1.2.840.10008.5.1.4.1.1.1".to_owned(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: 0,
        }],
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: Some(UserIdentity {
            identity_type: 2,
            positive_response_requested: true,
            primary: b"user".to_vec(),
            secondary: b"secret".to_vec(),
        }),
        user_identity_response: None,
        max_pdu_length: 16384,
        implementation_class_uid: "2.25.1".to_owned(),
        implementation_version: "TEST".to_owned(),
    });
    match round_trip(request) {
        Pdu::AssociateRequest(associate) => {
            let identity = associate.user_identity.expect("identity");
            assert_eq!(identity.identity_type, 2);
            assert!(identity.positive_response_requested);
            assert_eq!(identity.primary, b"user");
            assert_eq!(identity.secondary, b"secret");
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn a_negative_user_identity_response_round_trips() {
    let accept = Pdu::AssociateAccept(Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: "1.2.840.10008.3.1.1.1".to_owned(),
        presentation_contexts: Vec::new(),
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: Some(UserIdentityResponse {
            positive: false,
            reason: 2,
            response: b"denied".to_vec(),
        }),
        max_pdu_length: 16384,
        implementation_class_uid: "2.25.1".to_owned(),
        implementation_version: "TEST".to_owned(),
    });
    match round_trip(accept) {
        Pdu::AssociateAccept(associate) => {
            let response = associate.user_identity_response.expect("response");
            assert!(!response.positive);
            assert_eq!(response.reason, 2);
            assert_eq!(response.response, b"denied");
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn an_async_operations_window_round_trips() {
    let request = Pdu::AssociateRequest(Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: "1.2.840.10008.3.1.1.1".to_owned(),
        presentation_contexts: Vec::new(),
        role_selections: Vec::new(),
        async_operations_window: Some(AsyncOperationsWindow {
            invoked: 3,
            performed: 4,
        }),
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: 16384,
        implementation_class_uid: "2.25.1".to_owned(),
        implementation_version: "TEST".to_owned(),
    });
    match round_trip(request) {
        Pdu::AssociateRequest(associate) => {
            let window = associate.async_operations_window.expect("window");
            assert_eq!((window.invoked, window.performed), (3, 4));
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn a_sop_class_extended_negotiation_round_trips() {
    // An odd-length UID is padded with one NUL; an even-length one is not.
    for (sop_class, information) in [("1.2.3", vec![0, 1]), ("1.2.34", vec![0, 1])] {
        let request = Pdu::AssociateRequest(Associate {
            called_ae: "DCM4RS_SCP".to_owned(),
            calling_ae: "DCM4RS_SCU".to_owned(),
            application_context: "1.2.840.10008.3.1.1.1".to_owned(),
            presentation_contexts: Vec::new(),
            role_selections: Vec::new(),
            async_operations_window: None,
            sop_class_extended: vec![SopClassExtended {
                sop_class: sop_class.to_owned(),
                information: information.clone(),
            }],
            user_identity: None,
            user_identity_response: None,
            max_pdu_length: 16384,
            implementation_class_uid: "2.25.1".to_owned(),
            implementation_version: "TEST".to_owned(),
        });
        match round_trip(request) {
            Pdu::AssociateRequest(associate) => {
                assert_eq!(associate.sop_class_extended.len(), 1);
                assert_eq!(associate.sop_class_extended[0].sop_class, sop_class);
                assert_eq!(associate.sop_class_extended[0].information, information);
            }
            other => panic!("unexpected PDU: {other:?}"),
        }
    }
}

#[test]
fn a_role_selection_item_round_trips() {
    let request = Pdu::AssociateRequest(Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: "1.2.840.10008.3.1.1.1".to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: 1,
            abstract_syntax: "1.2.840.10008.5.1.4.1.1.20.1".to_owned(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: 0,
        }],
        role_selections: vec![RoleSelection {
            abstract_syntax: "1.2.840.10008.5.1.4.1.1.20.1".to_owned(),
            scu: true,
            scp: true,
        }],
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: 16384,
        implementation_class_uid: "2.25.1".to_owned(),
        implementation_version: "TEST".to_owned(),
    });
    match round_trip(request) {
        Pdu::AssociateRequest(associate) => {
            assert_eq!(associate.role_selections.len(), 1);
            let role = &associate.role_selections[0];
            assert_eq!(role.abstract_syntax, "1.2.840.10008.5.1.4.1.1.20.1");
            assert!(role.scu);
            assert!(role.scp);
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn a_short_role_selection_item_is_rejected() {
    assert!(matches!(
        parse_role_selection(&[0, 0]),
        Err(Error::Pdu(message)) if message.contains("shorter than three")
    ));
}

#[test]
fn pdata_round_trips_each_pdv() {
    let pdus = Pdu::PData(vec![
        Pdv {
            context_id: 3,
            command: true,
            last: false,
            data: vec![1, 2, 3],
        },
        Pdv {
            context_id: 5,
            command: false,
            last: true,
            data: vec![4, 5],
        },
    ]);
    match round_trip(pdus) {
        Pdu::PData(pdvs) => assert_eq!(
            pdvs,
            vec![
                Pdv {
                    context_id: 3,
                    command: true,
                    last: false,
                    data: vec![1, 2, 3],
                },
                Pdv {
                    context_id: 5,
                    command: false,
                    last: true,
                    data: vec![4, 5],
                }
            ]
        ),
        other => panic!("unexpected PDU: {other:?}"),
    }
}

fn pdu_bytes(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![kind, 0];
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
    out
}

#[test]
fn an_association_accept_round_trips() {
    let accept = Pdu::AssociateAccept(Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: "1.2.840.10008.3.1.1.1".to_owned(),
        presentation_contexts: vec![PresentationContext {
            id: 1,
            abstract_syntax: String::new(),
            transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
            result: 0,
        }],
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: 16384,
        implementation_class_uid: "2.25.1".to_owned(),
        implementation_version: "TEST".to_owned(),
    });
    match round_trip(accept) {
        Pdu::AssociateAccept(associate) => {
            assert_eq!(associate.presentation_contexts[0].result, 0);
            assert_eq!(
                associate.presentation_contexts[0].transfer_syntaxes.len(),
                1
            );
            assert!(associate.presentation_contexts[0]
                .abstract_syntax
                .is_empty());
        }
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn reject_and_abort_round_trip() {
    match round_trip(Pdu::AssociateReject {
        result: 1,
        source: 2,
        reason: 3,
    }) {
        Pdu::AssociateReject {
            result,
            source,
            reason,
        } => assert_eq!((result, source, reason), (1, 2, 3)),
        other => panic!("unexpected PDU: {other:?}"),
    }
    match round_trip(Pdu::Abort {
        source: 2,
        reason: 4,
    }) {
        Pdu::Abort { source, reason } => assert_eq!((source, reason), (2, 4)),
        other => panic!("unexpected PDU: {other:?}"),
    }
}

#[test]
fn an_unknown_pdu_type_is_rejected() {
    let result = read_pdu(&mut Cursor::new(pdu_bytes(0x7F, &[])));
    assert!(matches!(result, Err(Error::Pdu(_))));
}

#[test]
fn a_short_association_body_is_rejected() {
    match read_pdu(&mut Cursor::new(pdu_bytes(A_ASSOCIATE_RQ, &[0u8; 10]))) {
        Err(Error::Pdu(message)) => assert!(message.contains("at least 68")),
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn an_item_running_past_the_pdu_is_rejected() {
    let mut body = vec![0u8; 68];
    body.extend_from_slice(&[ITEM_APPLICATION_CONTEXT, 0, 0, 200]);
    match read_pdu(&mut Cursor::new(pdu_bytes(A_ASSOCIATE_RQ, &body))) {
        Err(Error::Pdu(message)) => assert!(message.contains("runs past")),
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn an_oversized_pdu_body_is_rejected() {
    // 0x01000001 is one byte over the 16 MiB cap, and has no body to read.
    let header = vec![A_ASSOCIATE_RQ, 0, 0x01, 0x00, 0x00, 0x01];
    match read_pdu(&mut Cursor::new(header)) {
        Err(Error::Pdu(message)) => assert!(message.contains("exceeds")),
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn a_malformed_pdv_is_rejected() {
    match read_pdu(&mut Cursor::new(pdu_bytes(P_DATA_TF, &[0, 0, 0, 1, 0, 0]))) {
        Err(Error::Pdu(message)) => assert!(message.contains("shorter than two")),
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn a_malformed_reject_is_rejected() {
    match read_pdu(&mut Cursor::new(pdu_bytes(A_ASSOCIATE_RJ, &[0, 0, 0]))) {
        Err(Error::Pdu(message)) => assert!(message.contains("expected 4")),
        other => panic!("unexpected result: {other:?}"),
    }
}
