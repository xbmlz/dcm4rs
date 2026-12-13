//! C-ECHO, C-STORE, C-FIND, C-GET, C-MOVE and C-CANCEL command sets.

use super::*;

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
        Value::from_u16s(&[data_set_type(has_data)]),
    );
    let _ = set.set(STATUS, Vr::Us, Value::from_u16s(&[status]));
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
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_GET_RESPONSE]));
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
pub(crate) fn check_get_response(command: &[u8], message_id: u16) -> Result<GetResponse> {
    check_counted_response(command, message_id, C_GET_RESPONSE, "C-GET-RSP")
}

/// Build a C-MOVE-RQ command set. The identifier follows the command on the association.
pub(crate) fn move_request(sop_class: &str, destination: &str, message_id: u16) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(MOVE_DESTINATION, Vr::Ae, Value::from_str(destination));
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_MOVE_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(PRIORITY, Vr::Us, Value::from_u16s(&[PRIORITY_MEDIUM]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[DATA_SET_PRESENT]),
    );
    encode(&set)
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
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_MOVE_RESPONSE]));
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

/// Validate a C-MOVE-RSP and return its status and sub-operation counts.
pub(crate) fn check_move_response(command: &[u8], message_id: u16) -> Result<GetResponse> {
    check_counted_response(command, message_id, C_MOVE_RESPONSE, "C-MOVE-RSP")
}

fn check_counted_response(
    command: &[u8],
    message_id: u16,
    expected: u16,
    expected_name: &str,
) -> Result<GetResponse> {
    let set = decode(command)?;
    let field = set.u16(COMMAND_FIELD)?;
    if field != expected {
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
    Ok(GetResponse {
        status: set.u16(STATUS)?,
        completed: set.u16(NUMBER_OF_COMPLETED_SUBOPERATIONS)?,
        failed: set.u16(NUMBER_OF_FAILED_SUBOPERATIONS)?,
        warning: set.u16(NUMBER_OF_WARNING_SUBOPERATIONS)?,
    })
}

/// Build a C-CANCEL-RQ command set. It names the message it cancels and carries no data set
/// (PS3.7 9.3.2.3).
pub(crate) fn cancel_request(cancelled_message_id: u16) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[C_CANCEL_REQUEST]));
    let _ = set.set(
        MESSAGE_ID_BEING_RESPONDED_TO,
        Vr::Us,
        Value::from_u16s(&[cancelled_message_id]),
    );
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[NO_DATA_SET]),
    );
    encode(&set)
}
