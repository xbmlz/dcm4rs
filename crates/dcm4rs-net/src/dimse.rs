//! DIMSE command sets (PS3.7 Section 6), Verification, C-STORE, C-FIND, C-GET and C-MOVE.

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};

use crate::error::{Error, Result};

/// Verification SOP Class (`1.2.840.10008.5.1.4.1.1.1`).
pub(crate) const VERIFICATION_SOP_CLASS: &str = "1.2.840.10008.5.1.4.1.1.1";

pub(crate) const AFFECTED_SOP_CLASS_UID: Tag = Tag::new(0x0000, 0x0002);
pub(crate) const COMMAND_FIELD: Tag = Tag::new(0x0000, 0x0100);
pub(crate) const MESSAGE_ID: Tag = Tag::new(0x0000, 0x0110);
pub(crate) const MESSAGE_ID_BEING_RESPONDED_TO: Tag = Tag::new(0x0000, 0x0120);
pub(crate) const MOVE_DESTINATION: Tag = Tag::new(0x0000, 0x0600);
pub(crate) const PRIORITY: Tag = Tag::new(0x0000, 0x0700);
pub(crate) const COMMAND_DATA_SET_TYPE: Tag = Tag::new(0x0000, 0x0800);
pub(crate) const STATUS: Tag = Tag::new(0x0000, 0x0900);
pub(crate) const AFFECTED_SOP_INSTANCE_UID: Tag = Tag::new(0x0000, 0x1000);
pub(crate) const NUMBER_OF_REMAINING_SUBOPERATIONS: Tag = Tag::new(0x0000, 0x1020);
pub(crate) const NUMBER_OF_COMPLETED_SUBOPERATIONS: Tag = Tag::new(0x0000, 0x1021);
pub(crate) const NUMBER_OF_FAILED_SUBOPERATIONS: Tag = Tag::new(0x0000, 0x1022);
pub(crate) const NUMBER_OF_WARNING_SUBOPERATIONS: Tag = Tag::new(0x0000, 0x1023);

pub(crate) const C_STORE_REQUEST: u16 = 0x0001;
pub(crate) const C_STORE_RESPONSE: u16 = 0x8001;
pub(crate) const C_GET_REQUEST: u16 = 0x0010;
pub(crate) const C_GET_RESPONSE: u16 = 0x8010;
pub(crate) const C_FIND_REQUEST: u16 = 0x0020;
pub(crate) const C_FIND_RESPONSE: u16 = 0x8020;
pub(crate) const C_MOVE_REQUEST: u16 = 0x0021;
pub(crate) const C_MOVE_RESPONSE: u16 = 0x8021;
pub(crate) const C_ECHO_REQUEST: u16 = 0x0030;
pub(crate) const C_ECHO_RESPONSE: u16 = 0x8030;
pub(crate) const STATUS_SUCCESS: u16 = 0x0000;
pub(crate) const STATUS_PENDING: u16 = 0xFF00;
pub(crate) const STATUS_PENDING_WARNING: u16 = 0xFF01;
pub(crate) const STATUS_SOP_CLASS_NOT_SUPPORTED: u16 = 0x0122;
pub(crate) const STATUS_CANNOT_UNDERSTAND: u16 = 0xC000;
pub(crate) const STATUS_WARNING: u16 = 0xB000;
pub(crate) const STATUS_MOVE_DESTINATION_UNKNOWN: u16 = 0xA801;
pub(crate) const STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS: u16 = 0xA702;
pub(crate) const NO_DATA_SET: u16 = 0x0101;
pub(crate) const DATA_SET_PRESENT: u16 = 0x0000;
pub(crate) const PRIORITY_MEDIUM: u16 = 0x0000;

/// A parsed command set, limited to the services this crate implements.
#[derive(Clone, Debug)]
pub(crate) enum Command {
    Echo {
        message_id: u16,
    },
    Store {
        message_id: u16,
        sop_class: String,
        sop_instance: String,
        has_data: bool,
    },
    Find {
        message_id: u16,
        sop_class: String,
        has_data: bool,
    },
    Get {
        message_id: u16,
        sop_class: String,
        has_data: bool,
    },
    Move {
        message_id: u16,
        sop_class: String,
        has_data: bool,
        destination: String,
    },
    Unsupported {
        field: u16,
    },
}

/// The fields of a pending or final C-FIND response this crate needs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Response {
    pub(crate) status: u16,
    pub(crate) has_data: bool,
}

/// The fields of a C-GET or C-MOVE response this crate needs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SubOperationResponse {
    pub(crate) status: u16,
    pub(crate) completed: u16,
    pub(crate) failed: u16,
    pub(crate) warning: u16,
}

/// The fields of a C-FIND, C-GET or C-MOVE request a provider needs to answer it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RequestInvocation<'a> {
    pub(crate) context_id: u8,
    pub(crate) message_id: u16,
    pub(crate) sop_class: &'a str,
    pub(crate) has_data: bool,
}

/// How a C-STORE sub-operation finished during a C-GET or C-MOVE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreOutcome {
    Success,
    Warning,
    Failure,
}

/// Build a C-ECHO-RQ command set.
pub(crate) fn echo_request(message_id: u16) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(
        AFFECTED_SOP_CLASS_UID,
        Vr::Ui,
        Value::from_str(VERIFICATION_SOP_CLASS),
    );
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_ECHO_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[NO_DATA_SET]),
    );
    encode(&set)
}

/// Build a successful C-ECHO-RSP command set.
pub(crate) fn echo_response(message_id: u16) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(
        AFFECTED_SOP_CLASS_UID,
        Vr::Ui,
        Value::from_str(VERIFICATION_SOP_CLASS),
    );
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_ECHO_RESPONSE]));
    let _ = set.set(
        MESSAGE_ID_BEING_RESPONDED_TO,
        Vr::Us,
        Value::from_u16s(&[message_id]),
    );
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[NO_DATA_SET]),
    );
    let _ = set.set(STATUS, Vr::Us, Value::from_u16s(&[STATUS_SUCCESS]));
    encode(&set)
}

/// Build a C-STORE-RQ command set. The data set follows the command on the association.
pub(crate) fn store_request(
    sop_class: &str,
    sop_instance: &str,
    message_id: u16,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        AFFECTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_STORE_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(PRIORITY, Vr::Us, Value::from_u16s(&[PRIORITY_MEDIUM]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[DATA_SET_PRESENT]),
    );
    encode(&set)
}

/// Build a C-STORE-RSP command set.
pub(crate) fn store_response(
    sop_class: &str,
    sop_instance: &str,
    message_id: u16,
    status: u16,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        AFFECTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_STORE_RESPONSE]));
    let _ = set.set(
        MESSAGE_ID_BEING_RESPONDED_TO,
        Vr::Us,
        Value::from_u16s(&[message_id]),
    );
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[NO_DATA_SET]),
    );
    let _ = set.set(STATUS, Vr::Us, Value::from_u16s(&[status]));
    encode(&set)
}

/// Validate a C-STORE-RSP and return its status.
pub(crate) fn check_store_response(command: &[u8], message_id: u16) -> Result<u16> {
    let set = decode(command)?;
    let field = set.u16(COMMAND_FIELD)?;
    if field != C_STORE_RESPONSE {
        return Err(Error::Dimse(format!(
            "expected C-STORE-RSP, got command field 0x{field:04X}"
        )));
    }
    let responded = set.u16(MESSAGE_ID_BEING_RESPONDED_TO)?;
    if responded != message_id {
        return Err(Error::Dimse(format!(
            "the response answers message {responded}, expected {message_id}"
        )));
    }
    Ok(set.u16(STATUS)?)
}

/// Build a C-FIND-RQ command set. The identifier follows the command on the association.
pub(crate) fn find_request(sop_class: &str, message_id: u16) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_FIND_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(PRIORITY, Vr::Us, Value::from_u16s(&[PRIORITY_MEDIUM]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[DATA_SET_PRESENT]),
    );
    encode(&set)
}

/// Build a C-FIND-RSP command set.
pub(crate) fn find_response(
    sop_class: &str,
    message_id: u16,
    status: u16,
    has_data: bool,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_FIND_RESPONSE]));
    let _ = set.set(
        MESSAGE_ID_BEING_RESPONDED_TO,
        Vr::Us,
        Value::from_u16s(&[message_id]),
    );
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[if has_data {
            DATA_SET_PRESENT
        } else {
            NO_DATA_SET
        }]),
    );
    let _ = set.set(STATUS, Vr::Us, Value::from_u16s(&[status]));
    encode(&set)
}

/// Parse a C-FIND response command set.
pub(crate) fn parse_response(command: &[u8]) -> Result<Response> {
    let set = decode(command)?;
    Ok(Response {
        status: set.u16(STATUS)?,
        has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
    })
}

/// Whether a C-FIND, C-GET or C-MOVE response status means more responses will follow.
pub(crate) fn is_pending(status: u16) -> bool {
    matches!(status, STATUS_PENDING | STATUS_PENDING_WARNING)
}

/// Build a C-MOVE-RQ command set. The identifier follows the command on the association.
///
/// `destination` is the Move Destination AE title the provider sends the instances to.
pub(crate) fn move_request(sop_class: &str, destination: &str, message_id: u16) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_MOVE_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(MOVE_DESTINATION, Vr::Ae, Value::from_str(destination));
    let _ = set.set(PRIORITY, Vr::Us, Value::from_u16s(&[PRIORITY_MEDIUM]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[DATA_SET_PRESENT]),
    );
    encode(&set)
}

/// Build a C-GET-RQ command set. The identifier follows the command on the association.
pub(crate) fn get_request(sop_class: &str, message_id: u16) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_GET_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(PRIORITY, Vr::Us, Value::from_u16s(&[PRIORITY_MEDIUM]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[DATA_SET_PRESENT]),
    );
    encode(&set)
}

/// Build a C-GET-RSP command set with the sub-operation counts.
pub(crate) fn get_response(
    sop_class: &str,
    message_id: u16,
    status: u16,
    completed: u16,
    failed: u16,
    warning: u16,
) -> Result<Vec<u8>> {
    sub_operation_response(
        C_GET_RESPONSE,
        sop_class,
        message_id,
        status,
        completed,
        failed,
        warning,
    )
}

/// Build a C-MOVE-RSP command set with the sub-operation counts.
pub(crate) fn move_response(
    sop_class: &str,
    message_id: u16,
    status: u16,
    completed: u16,
    failed: u16,
    warning: u16,
) -> Result<Vec<u8>> {
    sub_operation_response(
        C_MOVE_RESPONSE,
        sop_class,
        message_id,
        status,
        completed,
        failed,
        warning,
    )
}

/// Build a C-GET-RSP or C-MOVE-RSP command set with the sub-operation counts.
fn sub_operation_response(
    field: u16,
    sop_class: &str,
    message_id: u16,
    status: u16,
    completed: u16,
    failed: u16,
    warning: u16,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[field]));
    let _ = set.set(
        MESSAGE_ID_BEING_RESPONDED_TO,
        Vr::Us,
        Value::from_u16s(&[message_id]),
    );
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[NO_DATA_SET]),
    );
    let _ = set.set(STATUS, Vr::Us, Value::from_u16s(&[status]));
    let _ = set.set(
        NUMBER_OF_REMAINING_SUBOPERATIONS,
        Vr::Us,
        Value::from_u16s(&[0]),
    );
    let _ = set.set(
        NUMBER_OF_COMPLETED_SUBOPERATIONS,
        Vr::Us,
        Value::from_u16s(&[completed]),
    );
    let _ = set.set(
        NUMBER_OF_FAILED_SUBOPERATIONS,
        Vr::Us,
        Value::from_u16s(&[failed]),
    );
    let _ = set.set(
        NUMBER_OF_WARNING_SUBOPERATIONS,
        Vr::Us,
        Value::from_u16s(&[warning]),
    );
    encode(&set)
}

/// Validate a C-GET-RSP and return its status and sub-operation counts.
pub(crate) fn check_get_response(command: &[u8], message_id: u16) -> Result<SubOperationResponse> {
    check_sub_operation_response(C_GET_RESPONSE, "C-GET-RSP", command, message_id)
}

/// Validate a C-MOVE-RSP and return its status and sub-operation counts.
pub(crate) fn check_move_response(command: &[u8], message_id: u16) -> Result<SubOperationResponse> {
    check_sub_operation_response(C_MOVE_RESPONSE, "C-MOVE-RSP", command, message_id)
}

/// Validate a C-GET-RSP or C-MOVE-RSP and return its status and sub-operation counts.
fn check_sub_operation_response(
    expected_field: u16,
    expected_name: &str,
    command: &[u8],
    message_id: u16,
) -> Result<SubOperationResponse> {
    let set = decode(command)?;
    let field = set.u16(COMMAND_FIELD)?;
    if field != expected_field {
        return Err(Error::Dimse(format!(
            "expected {expected_name}, got command field 0x{field:04X}"
        )));
    }
    let responded = set.u16(MESSAGE_ID_BEING_RESPONDED_TO)?;
    if responded != message_id {
        return Err(Error::Dimse(format!(
            "the response answers message {responded}, expected {message_id}"
        )));
    }
    Ok(SubOperationResponse {
        status: set.u16(STATUS)?,
        completed: set.u16(NUMBER_OF_COMPLETED_SUBOPERATIONS)?,
        failed: set.u16(NUMBER_OF_FAILED_SUBOPERATIONS)?,
        warning: set.u16(NUMBER_OF_WARNING_SUBOPERATIONS)?,
    })
}

/// The command field of a command set, without parsing the rest.
pub(crate) fn command_field(command: &[u8]) -> Result<u16> {
    Ok(decode(command)?.u16(COMMAND_FIELD)?)
}

/// Classify the status of a C-STORE sub-operation in a C-GET.
pub(crate) fn store_outcome(status: u16) -> StoreOutcome {
    match status {
        STATUS_SUCCESS => StoreOutcome::Success,
        0x0001 | 0x0002 | 0xB000..=0xBFFF => StoreOutcome::Warning,
        _ => StoreOutcome::Failure,
    }
}

/// Parse a command set into the service it requests.
pub(crate) fn parse_command(command: &[u8]) -> Result<Command> {
    let set = decode(command)?;
    let field = set.u16(COMMAND_FIELD)?;
    match field {
        C_ECHO_REQUEST => Ok(Command::Echo {
            message_id: set.u16(MESSAGE_ID)?,
        }),
        C_STORE_REQUEST => Ok(Command::Store {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(AFFECTED_SOP_CLASS_UID)?.into_owned(),
            sop_instance: set.string(AFFECTED_SOP_INSTANCE_UID)?.into_owned(),
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
        }),
        C_GET_REQUEST => Ok(Command::Get {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(AFFECTED_SOP_CLASS_UID)?.into_owned(),
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
        }),
        C_FIND_REQUEST => Ok(Command::Find {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(AFFECTED_SOP_CLASS_UID)?.into_owned(),
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
        }),
        C_MOVE_REQUEST => Ok(Command::Move {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(AFFECTED_SOP_CLASS_UID)?.into_owned(),
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
            destination: set.string(MOVE_DESTINATION)?.into_owned(),
        }),
        other => Ok(Command::Unsupported { field: other }),
    }
}

/// Decode a command set; command sets are always explicit VR little endian.
pub(crate) fn decode(bytes: &[u8]) -> Result<DataSet> {
    Ok(DataSet::read(
        bytes,
        TransferSyntax::ExplicitVrLittleEndian,
    )?)
}

/// Encode a command set, prepending the Command Group Length the data set writer drops.
pub(crate) fn encode(set: &DataSet) -> Result<Vec<u8>> {
    let body = set.write(TransferSyntax::ExplicitVrLittleEndian)?;
    let group_length = u32::try_from(body.len())
        .map_err(|_| Error::Dimse("command set does not fit a 32-bit group length".to_owned()))?;
    let mut out = Vec::with_capacity(body.len() + 12);
    out.extend_from_slice(&Tag::new(0x0000, 0x0000).group().to_le_bytes());
    out.extend_from_slice(&Tag::new(0x0000, 0x0000).element().to_le_bytes());
    out.extend_from_slice(b"UL");
    out.extend_from_slice(&[4, 0]);
    out.extend_from_slice(&group_length.to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

#[cfg(test)]
mod tests {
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
    fn a_move_command_round_trips() {
        let command = move_request("1.2.3", "DESTINATION", 7).expect("request");
        match parse_command(&command).expect("parse") {
            Command::Move {
                message_id,
                sop_class,
                has_data,
                destination,
            } => {
                assert_eq!(message_id, 7);
                assert_eq!(sop_class, "1.2.3");
                assert!(has_data);
                assert_eq!(destination, "DESTINATION");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let response = move_response("1.2.3", 7, STATUS_SUCCESS, 2, 1, 0).expect("response");
        let response = check_move_response(&response, 7).expect("check");
        assert_eq!(response.status, STATUS_SUCCESS);
        assert_eq!(response.completed, 2);
        assert_eq!(response.failed, 1);
        assert_eq!(response.warning, 0);
        assert_eq!(command_field(&command).expect("field"), C_MOVE_REQUEST);
    }

    #[test]
    fn a_wrong_move_response_is_rejected() {
        let response = echo_response(7).expect("echo response");
        assert!(matches!(
            check_move_response(&response, 7),
            Err(Error::Dimse(_))
        ));

        let response = get_response("1.2.3", 7, STATUS_SUCCESS, 0, 0, 0).expect("get response");
        assert!(matches!(
            check_move_response(&response, 7),
            Err(Error::Dimse(_))
        ));

        let response = move_response("1.2.3", 7, STATUS_SUCCESS, 0, 0, 0).expect("move response");
        assert!(matches!(
            check_move_response(&response, 8),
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
}
