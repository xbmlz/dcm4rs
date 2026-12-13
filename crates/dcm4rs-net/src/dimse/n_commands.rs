//! N-ACTION, N-EVENT-REPORT, N-CREATE, N-SET, N-GET and N-DELETE command sets.

use super::*;

/// Build an N-ACTION-RQ command set. The attribute list follows the command on the association.
pub(crate) fn n_action_request(
    sop_class: &str,
    sop_instance: &str,
    action_type: u16,
    message_id: u16,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(REQUESTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        REQUESTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[N_ACTION_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(ACTION_TYPE_ID, Vr::Us, Value::from_u16s(&[action_type]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[DATA_SET_PRESENT]),
    );
    encode(&set)
}

/// Build an N-ACTION-RSP command set.
pub(crate) fn n_action_response(
    sop_class: &str,
    sop_instance: &str,
    message_id: u16,
    status: u16,
    has_data: bool,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        AFFECTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(
        COMMAND_FIELD,
        Vr::Us,
        Value::from_u16s(&[N_ACTION_RESPONSE]),
    );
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

/// Validate an N-ACTION-RSP and return its status and whether a data set follows.
pub(crate) fn check_n_action_response(command: &[u8], message_id: u16) -> Result<Response> {
    check_n_response(command, message_id, N_ACTION_RESPONSE, "N-ACTION-RSP")
}

/// Build an N-EVENT-REPORT-RQ command set. The event information follows the command.
pub(crate) fn n_event_report_request(
    sop_class: &str,
    sop_instance: &str,
    event_type: u16,
    message_id: u16,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        AFFECTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(
        COMMAND_FIELD,
        Vr::Us,
        Value::from_u16s(&[N_EVENT_REPORT_REQUEST]),
    );
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(EVENT_TYPE_ID, Vr::Us, Value::from_u16s(&[event_type]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[DATA_SET_PRESENT]),
    );
    encode(&set)
}

/// Build an N-EVENT-REPORT-RSP command set. The event reply follows the command if `has_data`.
pub(crate) fn n_event_report_response(
    sop_class: &str,
    sop_instance: &str,
    message_id: u16,
    status: u16,
    has_data: bool,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        AFFECTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(
        COMMAND_FIELD,
        Vr::Us,
        Value::from_u16s(&[N_EVENT_REPORT_RESPONSE]),
    );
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

/// Validate an N-EVENT-REPORT-RSP and return its status and whether an event reply follows.
pub(crate) fn check_n_event_report_response(command: &[u8], message_id: u16) -> Result<Response> {
    check_n_response(
        command,
        message_id,
        N_EVENT_REPORT_RESPONSE,
        "N-EVENT-REPORT-RSP",
    )
}

fn check_n_response(
    command: &[u8],
    message_id: u16,
    expected: u16,
    expected_name: &str,
) -> Result<Response> {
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
    Ok(Response {
        status: set.u16(STATUS)?,
        has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
    })
}

/// Build an N-CREATE-RQ command set. The attribute list follows the command.
pub(crate) fn n_create_request(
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
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[N_CREATE_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[DATA_SET_PRESENT]),
    );
    encode(&set)
}

/// Build an N-CREATE-RSP command set.
pub(crate) fn n_create_response(
    sop_class: &str,
    sop_instance: &str,
    message_id: u16,
    status: u16,
    has_data: bool,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        AFFECTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(
        COMMAND_FIELD,
        Vr::Us,
        Value::from_u16s(&[N_CREATE_RESPONSE]),
    );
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

/// Validate an N-CREATE-RSP and return its status and whether a data set follows.
pub(crate) fn check_n_create_response(command: &[u8], message_id: u16) -> Result<Response> {
    check_n_response(command, message_id, N_CREATE_RESPONSE, "N-CREATE-RSP")
}

/// Build an N-SET-RQ command set. The modification list follows the command.
pub(crate) fn n_set_request(
    sop_class: &str,
    sop_instance: &str,
    message_id: u16,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(REQUESTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        REQUESTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[N_SET_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[DATA_SET_PRESENT]),
    );
    encode(&set)
}

/// Build an N-SET-RSP command set.
pub(crate) fn n_set_response(
    sop_class: &str,
    sop_instance: &str,
    message_id: u16,
    status: u16,
    has_data: bool,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        AFFECTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[N_SET_RESPONSE]));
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

/// Validate an N-SET-RSP and return its status and whether a data set follows.
pub(crate) fn check_n_set_response(command: &[u8], message_id: u16) -> Result<Response> {
    check_n_response(command, message_id, N_SET_RESPONSE, "N-SET-RSP")
}

/// Build an N-GET-RQ command set; no data set follows the command.
pub(crate) fn n_get_request(
    sop_class: &str,
    sop_instance: &str,
    attribute_identifiers: Option<&[Tag]>,
    message_id: u16,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(REQUESTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        REQUESTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    if let Some(identifiers) = attribute_identifiers {
        let mut values = Vec::with_capacity(identifiers.len() * 2);
        for identifier in identifiers {
            values.extend([identifier.group(), identifier.element()]);
        }
        let _ = set.set(ATTRIBUTE_IDENTIFIER_LIST, Vr::Ul, Value::from_u16s(&values));
    }
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[N_GET_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[NO_DATA_SET]),
    );
    encode(&set)
}

/// Build an N-GET-RSP command set. The attribute list follows the command if `has_data`.
pub(crate) fn n_get_response(
    sop_class: &str,
    sop_instance: &str,
    message_id: u16,
    status: u16,
    has_data: bool,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        AFFECTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[N_GET_RESPONSE]));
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

/// Validate an N-GET-RSP and return its status and whether a data set follows.
pub(crate) fn check_n_get_response(command: &[u8], message_id: u16) -> Result<Response> {
    check_n_response(command, message_id, N_GET_RESPONSE, "N-GET-RSP")
}

/// Build an N-DELETE-RQ command set; no data set follows the command.
pub(crate) fn n_delete_request(
    sop_class: &str,
    sop_instance: &str,
    message_id: u16,
) -> Result<Vec<u8>> {
    let mut set = DataSet::new();
    let _ = set.set(REQUESTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(sop_class));
    let _ = set.set(
        REQUESTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str(sop_instance),
    );
    let _ = set.set(COMMAND_FIELD, Vr::Us, Value::from_u16s(&[N_DELETE_REQUEST]));
    let _ = set.set(MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(
        COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[NO_DATA_SET]),
    );
    encode(&set)
}

/// Build an N-DELETE-RSP command set.
pub(crate) fn n_delete_response(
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
    let _ = set.set(
        COMMAND_FIELD,
        Vr::Us,
        Value::from_u16s(&[N_DELETE_RESPONSE]),
    );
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

/// Validate an N-DELETE-RSP and return its status; a data set never follows the command.
pub(crate) fn check_n_delete_response(command: &[u8], message_id: u16) -> Result<Response> {
    check_n_response(command, message_id, N_DELETE_RESPONSE, "N-DELETE-RSP")
}
