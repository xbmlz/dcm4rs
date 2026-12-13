use super::*;

#[test]
fn a_store_command_round_trips() {
    let command = store_request("1.2.3", "1.2.3.4", 7).expect("request");
    match parse_command(&command).expect("parse") {
        Command::Store {
            message_id,
            sop_class,
            sop_instance,
            has_data,
        } => {
            assert_eq!(message_id, 7);
            assert_eq!(sop_class, "1.2.3");
            assert_eq!(sop_instance, "1.2.3.4");
            assert!(has_data);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    let response = store_response("1.2.3", "1.2.3.4", 7, 0x0000).expect("response");
    assert_eq!(check_store_response(&response, 7).expect("check"), 0x0000);
}

#[test]
fn a_wrong_store_response_is_rejected() {
    let response = echo_response(7).expect("echo response");
    assert!(matches!(
        check_store_response(&response, 7),
        Err(Error::Dimse(_))
    ));

    let response = store_response("1.2.3", "1.2.3.4", 7, 0).expect("store response");
    assert!(matches!(
        check_store_response(&response, 8),
        Err(Error::Dimse(_))
    ));
}

#[test]
fn a_get_command_round_trips() {
    let command = get_request("1.2.3", 7).expect("request");
    match parse_command(&command).expect("parse") {
        Command::Get {
            message_id,
            sop_class,
            has_data,
        } => {
            assert_eq!(message_id, 7);
            assert_eq!(sop_class, "1.2.3");
            assert!(has_data);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    let response = get_response("1.2.3", 7, STATUS_SUCCESS, 2, 1, 0).expect("response");
    let response = check_get_response(&response, 7).expect("check");
    assert_eq!(response.status, STATUS_SUCCESS);
    assert_eq!(response.completed, 2);
    assert_eq!(response.failed, 1);
    assert_eq!(response.warning, 0);
    assert_eq!(command_field(&command).expect("field"), C_GET_REQUEST);
}

#[test]
fn a_move_command_round_trips() {
    let command = move_request("1.2.3", "DEST", 9).expect("request");
    match parse_command(&command).expect("parse") {
        Command::Move {
            message_id,
            sop_class,
            destination,
            has_data,
        } => {
            assert_eq!(message_id, 9);
            assert_eq!(sop_class, "1.2.3");
            assert_eq!(destination, "DEST");
            assert!(has_data);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    let response = move_response("1.2.3", 9, STATUS_SUCCESS, 2, 1, 0).expect("response");
    let response = check_move_response(&response, 9).expect("check");
    assert_eq!(response.status, STATUS_SUCCESS);
    assert_eq!(response.completed, 2);
    assert_eq!(response.failed, 1);
}

#[test]
fn an_n_action_command_round_trips() {
    let command = n_action_request("1.2.3", "2.25.1", 1, 9).expect("request");
    match parse_command(&command).expect("parse") {
        Command::NAction {
            message_id,
            sop_class,
            sop_instance,
            action_type,
            has_data,
        } => {
            assert_eq!(message_id, 9);
            assert_eq!(sop_class, "1.2.3");
            assert_eq!(sop_instance, "2.25.1");
            assert_eq!(action_type, 1);
            assert!(has_data);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    let response =
        n_action_response("1.2.3", "2.25.1", 9, STATUS_SUCCESS, false).expect("response");
    let response = check_n_action_response(&response, 9).expect("check");
    assert_eq!(response.status, STATUS_SUCCESS);
    assert!(!response.has_data);
}

#[test]
fn an_n_event_report_command_round_trips() {
    let command = n_event_report_request("1.2.3", "2.25.1", 1, 9).expect("request");
    match parse_command(&command).expect("parse") {
        Command::NEventReport {
            message_id,
            sop_class,
            sop_instance,
            event_type,
            has_data,
        } => {
            assert_eq!(message_id, 9);
            assert_eq!(sop_class, "1.2.3");
            assert_eq!(sop_instance, "2.25.1");
            assert_eq!(event_type, 1);
            assert!(has_data);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    let response =
        n_event_report_response("1.2.3", "2.25.1", 9, STATUS_SUCCESS, false).expect("response");
    assert_eq!(
        check_n_event_report_response(&response, 9)
            .expect("check")
            .status,
        STATUS_SUCCESS
    );
}

#[test]
fn wrong_n_responses_are_rejected() {
    let response =
        n_event_report_response("1.2.3", "2.25.1", 8, STATUS_SUCCESS, false).expect("response");
    assert!(matches!(
        check_n_action_response(&response, 9),
        Err(Error::Dimse(_))
    ));

    let response =
        n_action_response("1.2.3", "2.25.1", 7, STATUS_SUCCESS, false).expect("response");
    assert!(matches!(
        check_n_action_response(&response, 9),
        Err(Error::Dimse(_))
    ));
    assert!(matches!(
        check_n_event_report_response(&response, 7),
        Err(Error::Dimse(_))
    ));
}

#[test]
fn command_data_set_type_uses_the_standard_values() {
    assert_eq!(NO_DATA_SET, 0x0101);
    assert_eq!(DATA_SET_PRESENT, 0x0102);
}

#[test]
fn an_n_action_request_carries_the_requested_uids() {
    let command = n_action_request("1.2.3", "2.25.1", 1, 7).expect("request");
    match parse_command(&command).expect("parse") {
        Command::NAction {
            message_id,
            sop_class,
            sop_instance,
            action_type,
            has_data,
        } => {
            assert_eq!(message_id, 7);
            assert_eq!(sop_class, "1.2.3");
            assert_eq!(sop_instance, "2.25.1");
            assert_eq!(action_type, 1);
            assert!(has_data);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn an_n_get_request_carries_the_attribute_identifier_list() {
    let command = n_get_request(
        "1.2.3",
        "2.25.1",
        Some(&[Tag::new(0x0008, 0x0050), Tag::new(0x0008, 0x0060)]),
        7,
    )
    .expect("request");
    match parse_command(&command).expect("parse") {
        Command::NGet {
            message_id,
            sop_class,
            sop_instance,
            attribute_identifiers,
        } => {
            assert_eq!(message_id, 7);
            assert_eq!(sop_class, "1.2.3");
            assert_eq!(sop_instance, "2.25.1");
            assert_eq!(
                attribute_identifiers,
                Some(vec![Tag::new(0x0008, 0x0050), Tag::new(0x0008, 0x0060)])
            );
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn an_n_get_request_without_identifiers_asks_for_all_attributes() {
    let command = n_get_request("1.2.3", "2.25.1", None, 7).expect("request");
    match parse_command(&command).expect("parse") {
        Command::NGet {
            attribute_identifiers,
            ..
        } => assert_eq!(attribute_identifiers, None),
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn an_n_delete_request_round_trips() {
    let command = n_delete_request("1.2.3", "2.25.1", 7).expect("request");
    match parse_command(&command).expect("parse") {
        Command::NDelete {
            message_id,
            sop_class,
            sop_instance,
        } => {
            assert_eq!(message_id, 7);
            assert_eq!(sop_class, "1.2.3");
            assert_eq!(sop_instance, "2.25.1");
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn a_cancel_request_round_trips() {
    let command = cancel_request(7).expect("request");
    match parse_command(&command).expect("parse") {
        Command::Cancel { message_id } => assert_eq!(message_id, 7),
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn n_get_responses_say_whether_an_attribute_list_follows() {
    let with_data = n_get_response("1.2.3", "2.25.1", 7, STATUS_SUCCESS, true).expect("response");
    assert!(check_n_get_response(&with_data, 7).expect("check").has_data);

    let without = n_get_response("1.2.3", "2.25.1", 7, STATUS_WARNING, false).expect("response");
    let response = check_n_get_response(&without, 7).expect("check");
    assert_eq!(response.status, STATUS_WARNING);
    assert!(!response.has_data);
}

#[test]
fn a_wrong_move_response_is_rejected() {
    let response = get_response("1.2.3", 9, STATUS_SUCCESS, 0, 0, 0).expect("get response");
    assert!(matches!(
        check_move_response(&response, 9),
        Err(Error::Dimse(_))
    ));
}

#[test]
fn a_wrong_get_response_is_rejected() {
    let response = echo_response(7).expect("echo response");
    assert!(matches!(
        check_get_response(&response, 7),
        Err(Error::Dimse(_))
    ));

    let response = get_response("1.2.3", 7, STATUS_SUCCESS, 0, 0, 0).expect("get response");
    assert!(matches!(
        check_get_response(&response, 8),
        Err(Error::Dimse(_))
    ));
}

#[test]
fn store_outcomes_are_classified() {
    assert_eq!(store_outcome(STATUS_SUCCESS), StoreOutcome::Success);
    assert_eq!(store_outcome(0x0001), StoreOutcome::Warning);
    assert_eq!(store_outcome(0xB000), StoreOutcome::Warning);
    assert_eq!(
        store_outcome(STATUS_CANNOT_UNDERSTAND),
        StoreOutcome::Failure
    );
}

#[test]
fn pending_statuses_are_recognized() {
    assert!(is_pending(STATUS_PENDING));
    assert!(is_pending(STATUS_PENDING_WARNING));
    assert!(!is_pending(STATUS_SUCCESS));
    assert!(!is_pending(STATUS_CANNOT_UNDERSTAND));
}

#[test]
fn an_unsupported_command_is_reported() {
    let mut set = DataSet::new();
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[0x7777]));
    let command = encode(&set).expect("encode");
    assert!(matches!(
        parse_command(&command),
        Ok(Command::Unsupported { field: 0x7777 })
    ));
}
