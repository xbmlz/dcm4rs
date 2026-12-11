//! DIMSE command sets (PS3.7 Section 6), Verification, C-STORE, C-FIND, C-GET, C-MOVE and the
//! N-ACTION, N-EVENT-REPORT, N-CREATE, N-SET, N-GET and N-DELETE command sets.

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};

use crate::error::{Error, Result};

/// Verification SOP Class (`1.2.840.10008.5.1.4.1.1.1`).
pub(crate) const VERIFICATION_SOP_CLASS: &str = "1.2.840.10008.5.1.4.1.1.1";

pub(crate) const AFFECTED_SOP_CLASS_UID: Tag = Tag::new(0x0000, 0x0002);
pub(crate) const REQUESTED_SOP_CLASS_UID: Tag = Tag::new(0x0000, 0x0003);
pub(crate) const COMMAND_FIELD: Tag = Tag::new(0x0000, 0x0100);
pub(crate) const MESSAGE_ID: Tag = Tag::new(0x0000, 0x0110);
pub(crate) const MESSAGE_ID_BEING_RESPONDED_TO: Tag = Tag::new(0x0000, 0x0120);
pub(crate) const MOVE_DESTINATION: Tag = Tag::new(0x0000, 0x0600);
pub(crate) const PRIORITY: Tag = Tag::new(0x0000, 0x0700);
pub(crate) const COMMAND_DATA_SET_TYPE: Tag = Tag::new(0x0000, 0x0800);
pub(crate) const STATUS: Tag = Tag::new(0x0000, 0x0900);
pub(crate) const ATTRIBUTE_IDENTIFIER_LIST: Tag = Tag::new(0x0000, 0x1005);
pub(crate) const EVENT_TYPE_ID: Tag = Tag::new(0x0000, 0x1002);
pub(crate) const ACTION_TYPE_ID: Tag = Tag::new(0x0000, 0x1008);
pub(crate) const AFFECTED_SOP_INSTANCE_UID: Tag = Tag::new(0x0000, 0x1000);
pub(crate) const REQUESTED_SOP_INSTANCE_UID: Tag = Tag::new(0x0000, 0x1001);
pub(crate) const NUMBER_OF_REMAINING_SUBOPERATIONS: Tag = Tag::new(0x0000, 0x1020);
pub(crate) const NUMBER_OF_COMPLETED_SUBOPERATIONS: Tag = Tag::new(0x0000, 0x1021);
pub(crate) const NUMBER_OF_FAILED_SUBOPERATIONS: Tag = Tag::new(0x0000, 0x1022);
pub(crate) const NUMBER_OF_WARNING_SUBOPERATIONS: Tag = Tag::new(0x0000, 0x1023);

pub(crate) const C_STORE_REQUEST: u16 = 0x0001;
pub(crate) const C_STORE_RESPONSE: u16 = 0x8001;
pub(crate) const C_GET_REQUEST: u16 = 0x0010;
pub(crate) const C_GET_RESPONSE: u16 = 0x8010;
pub(crate) const C_MOVE_REQUEST: u16 = 0x0021;
pub(crate) const C_MOVE_RESPONSE: u16 = 0x8021;
pub(crate) const N_EVENT_REPORT_REQUEST: u16 = 0x0100;
pub(crate) const N_EVENT_REPORT_RESPONSE: u16 = 0x8100;
pub(crate) const N_GET_REQUEST: u16 = 0x0110;
pub(crate) const N_GET_RESPONSE: u16 = 0x8110;
pub(crate) const N_DELETE_REQUEST: u16 = 0x0150;
pub(crate) const N_DELETE_RESPONSE: u16 = 0x8150;
pub(crate) const C_CANCEL_REQUEST: u16 = 0x0FFF;
pub(crate) const N_SET_REQUEST: u16 = 0x0120;
pub(crate) const N_SET_RESPONSE: u16 = 0x8120;
pub(crate) const N_ACTION_REQUEST: u16 = 0x0130;
pub(crate) const N_ACTION_RESPONSE: u16 = 0x8130;
pub(crate) const N_CREATE_REQUEST: u16 = 0x0140;
pub(crate) const N_CREATE_RESPONSE: u16 = 0x8140;
pub(crate) const C_FIND_REQUEST: u16 = 0x0020;
pub(crate) const C_FIND_RESPONSE: u16 = 0x8020;
pub(crate) const C_ECHO_REQUEST: u16 = 0x0030;
pub(crate) const C_ECHO_RESPONSE: u16 = 0x8030;
pub(crate) const STATUS_SUCCESS: u16 = 0x0000;
pub(crate) const STATUS_PENDING: u16 = 0xFF00;
pub(crate) const STATUS_PENDING_WARNING: u16 = 0xFF01;
pub(crate) const STATUS_SOP_CLASS_NOT_SUPPORTED: u16 = 0x0122;
pub(crate) const STATUS_CANNOT_UNDERSTAND: u16 = 0xC000;
pub(crate) const STATUS_WARNING: u16 = 0xB000;
pub(crate) const STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS: u16 = 0xA702;
/// Status of a final C-FIND-RSP whose operation the provider cancelled (PS3.7 Table E.1-1).
pub(crate) const STATUS_CANCEL: u16 = 0xFE00;
// (0000,0800) Command Data Set Type, PS3.7 Table E.1-1: 0x0101 means no data set follows,
// 0x0102 means a data set follows.
pub(crate) const NO_DATA_SET: u16 = 0x0101;
pub(crate) const DATA_SET_PRESENT: u16 = 0x0102;
pub(crate) const PRIORITY_MEDIUM: u16 = 0x0000;

/// Storage Commitment Push Model Action Type ID: request storage commitment (PS3.4 K.2.2.1).
pub(crate) const ACTION_TYPE_STORAGE_COMMITMENT_REQUEST: u16 = 1;
/// Storage Commitment Event Type ID: request complete, success (PS3.4 K.2.2.3).
pub(crate) const EVENT_TYPE_STORAGE_COMMITMENT_SUCCESS: u16 = 1;
/// Storage Commitment Event Type ID: request complete, failures exist (PS3.4 K.2.2.3).
pub(crate) const EVENT_TYPE_STORAGE_COMMITMENT_FAILURES: u16 = 2;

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
        destination: String,
        has_data: bool,
    },
    NAction {
        message_id: u16,
        sop_class: String,
        sop_instance: String,
        action_type: u16,
        has_data: bool,
    },
    NEventReport {
        message_id: u16,
        sop_class: String,
        sop_instance: String,
        event_type: u16,
        has_data: bool,
    },
    NCreate {
        message_id: u16,
        sop_class: String,
        sop_instance: String,
        has_data: bool,
    },
    NSet {
        message_id: u16,
        sop_class: String,
        sop_instance: String,
        has_data: bool,
    },
    NGet {
        message_id: u16,
        sop_class: String,
        sop_instance: String,
        /// The Attribute Identifier List (0000,1005); `None` asks for every attribute.
        attribute_identifiers: Option<Vec<Tag>>,
    },
    NDelete {
        message_id: u16,
        sop_class: String,
        sop_instance: String,
    },
    Cancel {
        /// The Message ID Being Responded To (0000,0120) of the operation being cancelled.
        message_id: u16,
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

/// The fields of a C-GET response this crate needs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GetResponse {
    pub(crate) status: u16,
    pub(crate) completed: u16,
    pub(crate) failed: u16,
    pub(crate) warning: u16,
}

/// The fields of a C-FIND or C-GET request a provider needs to answer it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RequestInvocation<'a> {
    pub(crate) context_id: u8,
    pub(crate) message_id: u16,
    pub(crate) sop_class: &'a str,
    pub(crate) has_data: bool,
}

/// The fields of a C-MOVE-RQ a provider needs to answer it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MoveInvocation<'a> {
    pub(crate) context_id: u8,
    pub(crate) message_id: u16,
    pub(crate) sop_class: &'a str,
    pub(crate) destination: &'a str,
    pub(crate) has_data: bool,
}

/// How a C-STORE sub-operation finished during a C-GET.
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
        Value::from_u16s(&[data_set_type(has_data)]),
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

/// Whether a C-FIND response status means more responses will follow.
pub(crate) fn is_pending(status: u16) -> bool {
    matches!(status, STATUS_PENDING | STATUS_PENDING_WARNING)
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

/// The (0000,0800) value for a command set that is or is not followed by a data set.
fn data_set_type(has_data: bool) -> u16 {
    if has_data {
        DATA_SET_PRESENT
    } else {
        NO_DATA_SET
    }
}

fn parse_attribute_identifiers(set: &DataSet) -> Result<Option<Vec<Tag>>> {
    // Command sets are always explicit VR little endian (PS3.7 6.3), and the Attribute
    // Identifier List uses VR UL, so each tag is four little-endian bytes.
    let Some(element) = set.get(ATTRIBUTE_IDENTIFIER_LIST) else {
        return Ok(None);
    };
    Ok(Some(
        element
            .raw_value()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| {
                Tag::new(
                    u16::from_le_bytes([bytes[0], bytes[1]]),
                    u16::from_le_bytes([bytes[2], bytes[3]]),
                )
            })
            .collect(),
    ))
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
        C_MOVE_REQUEST => Ok(Command::Move {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(AFFECTED_SOP_CLASS_UID)?.into_owned(),
            destination: set.string(MOVE_DESTINATION)?.into_owned(),
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
        }),
        N_ACTION_REQUEST => Ok(Command::NAction {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(REQUESTED_SOP_CLASS_UID)?.into_owned(),
            sop_instance: set.string(REQUESTED_SOP_INSTANCE_UID)?.into_owned(),
            action_type: set.u16(ACTION_TYPE_ID)?,
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
        }),
        N_EVENT_REPORT_REQUEST => Ok(Command::NEventReport {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(AFFECTED_SOP_CLASS_UID)?.into_owned(),
            sop_instance: set.string(AFFECTED_SOP_INSTANCE_UID)?.into_owned(),
            event_type: set.u16(EVENT_TYPE_ID)?,
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
        }),
        N_CREATE_REQUEST => Ok(Command::NCreate {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(AFFECTED_SOP_CLASS_UID)?.into_owned(),
            sop_instance: set.string(AFFECTED_SOP_INSTANCE_UID)?.into_owned(),
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
        }),
        N_SET_REQUEST => Ok(Command::NSet {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(REQUESTED_SOP_CLASS_UID)?.into_owned(),
            sop_instance: set.string(REQUESTED_SOP_INSTANCE_UID)?.into_owned(),
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
        }),
        N_GET_REQUEST => Ok(Command::NGet {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(REQUESTED_SOP_CLASS_UID)?.into_owned(),
            sop_instance: set.string(REQUESTED_SOP_INSTANCE_UID)?.into_owned(),
            attribute_identifiers: parse_attribute_identifiers(&set)?,
        }),
        N_DELETE_REQUEST => Ok(Command::NDelete {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(REQUESTED_SOP_CLASS_UID)?.into_owned(),
            sop_instance: set.string(REQUESTED_SOP_INSTANCE_UID)?.into_owned(),
        }),
        C_CANCEL_REQUEST => Ok(Command::Cancel {
            message_id: set.u16(MESSAGE_ID_BEING_RESPONDED_TO)?,
        }),
        C_FIND_REQUEST => Ok(Command::Find {
            message_id: set.u16(MESSAGE_ID)?,
            sop_class: set.string(AFFECTED_SOP_CLASS_UID)?.into_owned(),
            has_data: set.u16(COMMAND_DATA_SET_TYPE)? == DATA_SET_PRESENT,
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
        let with_data =
            n_get_response("1.2.3", "2.25.1", 7, STATUS_SUCCESS, true).expect("response");
        assert!(check_n_get_response(&with_data, 7).expect("check").has_data);

        let without =
            n_get_response("1.2.3", "2.25.1", 7, STATUS_WARNING, false).expect("response");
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
}
