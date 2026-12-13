//! DIMSE command sets (PS3.7 Section 6), Verification, C-STORE, C-FIND, C-GET, C-MOVE and the
//! N-ACTION, N-EVENT-REPORT, N-CREATE, N-SET, N-GET and N-DELETE command sets.

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};

use crate::error::{Error, Result};

mod c_commands;
mod n_commands;

pub(crate) use c_commands::*;
pub(crate) use n_commands::*;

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
mod tests;
