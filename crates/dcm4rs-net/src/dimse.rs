//! DIMSE command sets (PS3.7 Section 6) and the Verification service.

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};

use crate::error::{Error, Result};

/// Verification SOP Class (`1.2.840.10008.5.1.4.1.1.1`).
pub(crate) const VERIFICATION_SOP_CLASS: &str = "1.2.840.10008.5.1.4.1.1.1";

pub(crate) const AFFECTED_SOP_CLASS_UID: Tag = Tag::new(0x0000, 0x0002);
pub(crate) const COMMAND_FIELD: Tag = Tag::new(0x0000, 0x0100);
pub(crate) const MESSAGE_ID: Tag = Tag::new(0x0000, 0x0110);
pub(crate) const MESSAGE_ID_BEING_RESPONDED_TO: Tag = Tag::new(0x0000, 0x0120);
pub(crate) const COMMAND_DATA_SET_TYPE: Tag = Tag::new(0x0000, 0x0800);
pub(crate) const STATUS: Tag = Tag::new(0x0000, 0x0900);

pub(crate) const C_ECHO_REQUEST: u16 = 0x0030;
pub(crate) const C_ECHO_RESPONSE: u16 = 0x8030;
pub(crate) const STATUS_SUCCESS: u16 = 0x0000;
pub(crate) const NO_DATA_SET: u16 = 0x0101;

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
