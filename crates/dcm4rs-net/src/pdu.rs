//! PDU encoding and decoding (PS3.8 Sections 7 and 9).

use std::io::{Read, Write};

use crate::error::{Error, Result};

const A_ASSOCIATE_RQ: u8 = 0x01;
const A_ASSOCIATE_AC: u8 = 0x02;
const A_ASSOCIATE_RJ: u8 = 0x03;
const P_DATA_TF: u8 = 0x04;
const A_RELEASE_RQ: u8 = 0x05;
const A_RELEASE_RP: u8 = 0x06;
const A_ABORT: u8 = 0x07;

const ITEM_APPLICATION_CONTEXT: u8 = 0x10;
const ITEM_PRESENTATION_CONTEXT: u8 = 0x20;
const ITEM_ABSTRACT_SYNTAX: u8 = 0x30;
const ITEM_TRANSFER_SYNTAX: u8 = 0x40;
const ITEM_USER_INFORMATION: u8 = 0x50;
const USER_MAX_LENGTH: u8 = 0x51;
const USER_IMPLEMENTATION_CLASS_UID: u8 = 0x52;
const USER_ASYNC_OPERATIONS_WINDOW: u8 = 0x53;
const USER_ROLE_SELECTION: u8 = 0x54;
const USER_IMPLEMENTATION_VERSION: u8 = 0x55;
const USER_SOP_CLASS_EXTENDED: u8 = 0x56;
const USER_USER_IDENTITY: u8 = 0x58;
const USER_USER_IDENTITY_RESPONSE: u8 = 0x59;
const USER_USER_IDENTITY_NEGATIVE: u8 = 0x5A;

/// Largest PDU body accepted, so a malformed peer cannot ask for an unbounded allocation.
const MAX_PDU_BODY: usize = 16 * 1024 * 1024;

/// One presentation context, as proposed in a request or answered in an accept.
#[derive(Clone, Debug, Default)]
pub(crate) struct PresentationContext {
    pub(crate) id: u8,
    pub(crate) abstract_syntax: String,
    pub(crate) transfer_syntaxes: Vec<String>,
    /// Acceptance result; only meaningful in an A-ASSOCIATE-AC.
    pub(crate) result: u8,
}

/// The SCP/SCU roles negotiated for one SOP Class (PS3.8 D.3.3.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RoleSelection {
    /// The SOP Class the roles apply to.
    pub(crate) abstract_syntax: String,
    /// Whether the association requestor may act as an SCU.
    pub(crate) scu: bool,
    /// Whether the association requestor may act as an SCP.
    pub(crate) scp: bool,
}

/// A user identity carried in the A-ASSOCIATE-RQ user information (PS3.8 9.3.3.7.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UserIdentity {
    /// User Identity Type: 1 username, 2 username and password, 3 Kerberos, 4 SAML,
    /// 5 JSON Web Token.
    pub(crate) identity_type: u8,
    /// Whether the requestor asks the provider to answer with a positive response.
    pub(crate) positive_response_requested: bool,
    /// Primary identity field: the username, or the Kerberos ticket and so on.
    pub(crate) primary: Vec<u8>,
    /// Secondary identity field: the password for type 2.
    pub(crate) secondary: Vec<u8>,
}

/// The answer to a user identity, carried in the A-ASSOCIATE-AC (PS3.8 9.3.3.7.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UserIdentityResponse {
    /// Whether the identity was accepted.
    pub(crate) positive: bool,
    /// Reason for a negative response (PS3.8 Table 9-21).
    pub(crate) reason: u8,
    /// Server response data.
    pub(crate) response: Vec<u8>,
}

/// The Asynchronous Operations Window sub-item (PS3.8 D.3.3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AsyncOperationsWindow {
    /// Maximum number of operations the sender may invoke asynchronously.
    pub(crate) invoked: u16,
    /// Maximum number of operations the sender may perform asynchronously.
    pub(crate) performed: u16,
}

/// One SOP Class Extended Negotiation sub-item (PS3.8 D.3.3.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SopClassExtended {
    pub(crate) sop_class: String,
    /// Service Class Application Information.
    pub(crate) information: Vec<u8>,
}

/// The association fields shared by A-ASSOCIATE-RQ and A-ASSOCIATE-AC.
#[derive(Clone, Debug, Default)]
pub(crate) struct Associate {
    pub(crate) called_ae: String,
    pub(crate) calling_ae: String,
    pub(crate) application_context: String,
    pub(crate) presentation_contexts: Vec<PresentationContext>,
    pub(crate) role_selections: Vec<RoleSelection>,
    pub(crate) async_operations_window: Option<AsyncOperationsWindow>,
    pub(crate) sop_class_extended: Vec<SopClassExtended>,
    pub(crate) user_identity: Option<UserIdentity>,
    pub(crate) user_identity_response: Option<UserIdentityResponse>,
    pub(crate) max_pdu_length: u32,
    pub(crate) implementation_class_uid: String,
    pub(crate) implementation_version: String,
}

/// One fragment carried by a P-DATA-TF PDU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pdv {
    pub(crate) context_id: u8,
    pub(crate) command: bool,
    pub(crate) last: bool,
    pub(crate) data: Vec<u8>,
}

/// A PDU this implementation sends or accepts.
#[derive(Clone, Debug)]
pub(crate) enum Pdu {
    AssociateRequest(Associate),
    AssociateAccept(Associate),
    AssociateReject { result: u8, source: u8, reason: u8 },
    PData(Vec<Pdv>),
    ReleaseRequest,
    ReleaseResponse,
    Abort { source: u8, reason: u8 },
}

/// PDU type and body length from the six-byte PDU header.
pub(crate) fn parse_header(header: &[u8]) -> Result<(u8, usize)> {
    if header.len() < 6 {
        return Err(Error::Pdu(
            "PDU header is shorter than six bytes".to_owned(),
        ));
    }
    let length = usize::try_from(u32::from_be_bytes([
        header[2], header[3], header[4], header[5],
    ]))
    .unwrap_or(usize::MAX);
    if length > MAX_PDU_BODY {
        return Err(Error::Pdu(format!(
            "PDU body of {length} bytes exceeds the {MAX_PDU_BODY}-byte limit"
        )));
    }
    Ok((header[0], length))
}

/// Decode one PDU from the bytes that came off the wire.
pub(crate) fn decode_pdu(bytes: &[u8]) -> Result<Pdu> {
    let (kind, length) = parse_header(bytes)?;
    let end = 6usize
        .checked_add(length)
        .ok_or_else(|| Error::Pdu("PDU length overflows".to_owned()))?;
    let body = bytes
        .get(6..end)
        .ok_or_else(|| Error::Pdu("PDU is shorter than its declared length".to_owned()))?;
    parse_body(kind, body)
}

/// Encode one PDU into the bytes that go on the wire.
pub(crate) fn encode_pdu(pdu: &Pdu) -> Result<Vec<u8>> {
    let (kind, body) = encode_body(pdu)?;
    let length = u32::try_from(body.len())
        .map_err(|_| Error::Pdu("PDU body does not fit 32 bits".to_owned()))?;
    let mut out = Vec::with_capacity(body.len() + 6);
    out.push(kind);
    out.push(0);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Read one PDU from a blocking stream.
pub(crate) fn read_pdu(stream: &mut impl Read) -> Result<Pdu> {
    let mut header = [0u8; 6];
    stream.read_exact(&mut header)?;
    let (_, length) = parse_header(&header)?;
    let mut bytes = vec![0u8; length + 6];
    bytes[..6].copy_from_slice(&header);
    stream.read_exact(&mut bytes[6..])?;
    decode_pdu(&bytes)
}

/// Write one PDU to a blocking stream.
pub(crate) fn write_pdu(stream: &mut impl Write, pdu: &Pdu) -> Result<()> {
    let bytes = encode_pdu(pdu)?;
    stream.write_all(&bytes)?;
    Ok(())
}

fn parse_body(kind: u8, body: &[u8]) -> Result<Pdu> {
    match kind {
        A_ASSOCIATE_RQ => Ok(Pdu::AssociateRequest(parse_associate(body)?)),
        A_ASSOCIATE_AC => Ok(Pdu::AssociateAccept(parse_associate(body)?)),
        A_ASSOCIATE_RJ => parse_reject(body),
        P_DATA_TF => Ok(Pdu::PData(parse_pdata(body)?)),
        A_RELEASE_RQ => Ok(Pdu::ReleaseRequest),
        A_RELEASE_RP => Ok(Pdu::ReleaseResponse),
        A_ABORT => parse_abort(body),
        other => Err(Error::Pdu(format!("unknown PDU type 0x{other:02X}"))),
    }
}

fn encode_body(pdu: &Pdu) -> Result<(u8, Vec<u8>)> {
    match pdu {
        Pdu::AssociateRequest(associate) => {
            Ok((A_ASSOCIATE_RQ, encode_associate(associate, false)?))
        }
        Pdu::AssociateAccept(associate) => Ok((A_ASSOCIATE_AC, encode_associate(associate, true)?)),
        Pdu::AssociateReject {
            result,
            source,
            reason,
        } => Ok((A_ASSOCIATE_RJ, vec![0, *result, *source, *reason])),
        Pdu::PData(pdvs) => {
            let mut body = Vec::new();
            for pdv in pdvs {
                let length = u32::try_from(pdv.data.len() + 2)
                    .map_err(|_| Error::Pdu("PDV data does not fit a 32-bit length".to_owned()))?;
                body.extend_from_slice(&length.to_be_bytes());
                body.push(pdv.context_id);
                body.push(u8::from(pdv.command) | (u8::from(pdv.last) << 1));
                body.extend_from_slice(&pdv.data);
            }
            Ok((P_DATA_TF, body))
        }
        Pdu::ReleaseRequest => Ok((A_RELEASE_RQ, vec![0; 4])),
        Pdu::ReleaseResponse => Ok((A_RELEASE_RP, vec![0; 4])),
        Pdu::Abort { source, reason } => Ok((A_ABORT, vec![0, 0, *source, *reason])),
    }
}

fn encode_associate(associate: &Associate, accept: bool) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&ae_title(&associate.called_ae));
    out.extend_from_slice(&ae_title(&associate.calling_ae));
    out.extend_from_slice(&[0u8; 32]);
    out.extend_from_slice(&item(
        ITEM_APPLICATION_CONTEXT,
        associate.application_context.as_bytes(),
    )?);

    for context in &associate.presentation_contexts {
        let mut body = Vec::new();
        body.push(context.id);
        body.push(0);
        body.push(if accept { context.result } else { 0 });
        body.push(0);
        if accept {
            if let Some(transfer_syntax) = context.transfer_syntaxes.first() {
                body.extend_from_slice(&item(ITEM_TRANSFER_SYNTAX, transfer_syntax.as_bytes())?);
            }
        } else {
            body.extend_from_slice(&item(
                ITEM_ABSTRACT_SYNTAX,
                context.abstract_syntax.as_bytes(),
            )?);
            for transfer_syntax in &context.transfer_syntaxes {
                body.extend_from_slice(&item(ITEM_TRANSFER_SYNTAX, transfer_syntax.as_bytes())?);
            }
        }
        out.extend_from_slice(&item(ITEM_PRESENTATION_CONTEXT, &body)?);
    }

    let mut user = Vec::new();
    user.extend_from_slice(&item(
        USER_MAX_LENGTH,
        &associate.max_pdu_length.to_be_bytes(),
    )?);
    if let Some(window) = &associate.async_operations_window {
        let mut body = Vec::with_capacity(4);
        body.extend_from_slice(&window.invoked.to_be_bytes());
        body.extend_from_slice(&window.performed.to_be_bytes());
        user.extend_from_slice(&item(USER_ASYNC_OPERATIONS_WINDOW, &body)?);
    }
    for role in &associate.role_selections {
        user.extend_from_slice(&item(USER_ROLE_SELECTION, &role_selection(role))?);
    }
    for extended in &associate.sop_class_extended {
        user.extend_from_slice(&item(
            USER_SOP_CLASS_EXTENDED,
            &sop_class_extended(extended),
        )?);
    }
    if let Some(identity) = &associate.user_identity {
        user.extend_from_slice(&item(USER_USER_IDENTITY, &user_identity(identity)?)?);
    }
    if let Some(response) = &associate.user_identity_response {
        let kind = if response.positive {
            USER_USER_IDENTITY_RESPONSE
        } else {
            USER_USER_IDENTITY_NEGATIVE
        };
        user.extend_from_slice(&item(kind, &user_identity_response(response)?)?);
    }
    if !associate.implementation_class_uid.is_empty() {
        user.extend_from_slice(&item(
            USER_IMPLEMENTATION_CLASS_UID,
            associate.implementation_class_uid.as_bytes(),
        )?);
    }
    if !associate.implementation_version.is_empty() {
        user.extend_from_slice(&item(
            USER_IMPLEMENTATION_VERSION,
            associate.implementation_version.as_bytes(),
        )?);
    }
    out.extend_from_slice(&item(ITEM_USER_INFORMATION, &user)?);
    Ok(out)
}

fn parse_associate(body: &[u8]) -> Result<Associate> {
    if body.len() < 68 {
        return Err(Error::Pdu(format!(
            "association body has {} bytes, expected at least 68",
            body.len()
        )));
    }
    let mut associate = Associate {
        called_ae: text(&body[4..20]),
        calling_ae: text(&body[20..36]),
        application_context: String::new(),
        presentation_contexts: Vec::new(),
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: 16384,
        implementation_class_uid: String::new(),
        implementation_version: String::new(),
    };
    let mut offset = 68;
    while offset < body.len() {
        let (kind, item) = parse_item(body, offset)?;
        match kind {
            ITEM_APPLICATION_CONTEXT => associate.application_context = text(item),
            ITEM_PRESENTATION_CONTEXT => associate
                .presentation_contexts
                .push(parse_presentation_context(item)?),
            ITEM_USER_INFORMATION => parse_user_information(item, &mut associate)?,
            _ => {}
        }
        offset += 4 + item.len();
    }
    Ok(associate)
}

fn parse_presentation_context(item: &[u8]) -> Result<PresentationContext> {
    if item.len() < 4 {
        return Err(Error::Pdu(
            "presentation context item is shorter than four bytes".to_owned(),
        ));
    }
    let mut context = PresentationContext {
        id: item[0],
        abstract_syntax: String::new(),
        transfer_syntaxes: Vec::new(),
        result: item[2],
    };
    let mut offset = 4;
    while offset < item.len() {
        let (kind, sub) = parse_item(item, offset)?;
        match kind {
            ITEM_ABSTRACT_SYNTAX => context.abstract_syntax = text(sub),
            ITEM_TRANSFER_SYNTAX => context.transfer_syntaxes.push(text(sub)),
            _ => {}
        }
        offset += 4 + sub.len();
    }
    Ok(context)
}

fn parse_user_information(item: &[u8], associate: &mut Associate) -> Result<()> {
    let mut offset = 0;
    while offset < item.len() {
        let (kind, sub) = parse_item(item, offset)?;
        match kind {
            USER_MAX_LENGTH => {
                if let Ok(bytes) = <[u8; 4]>::try_from(sub) {
                    associate.max_pdu_length = u32::from_be_bytes(bytes);
                }
            }
            USER_IMPLEMENTATION_CLASS_UID => associate.implementation_class_uid = text(sub),
            USER_ASYNC_OPERATIONS_WINDOW => {
                if let Ok(bytes) = <[u8; 4]>::try_from(sub) {
                    associate.async_operations_window = Some(AsyncOperationsWindow {
                        invoked: u16::from_be_bytes([bytes[0], bytes[1]]),
                        performed: u16::from_be_bytes([bytes[2], bytes[3]]),
                    });
                }
            }
            USER_SOP_CLASS_EXTENDED => {
                associate
                    .sop_class_extended
                    .push(parse_sop_class_extended(sub));
            }
            USER_ROLE_SELECTION => associate.role_selections.push(parse_role_selection(sub)?),
            USER_IMPLEMENTATION_VERSION => associate.implementation_version = text(sub),
            USER_USER_IDENTITY => associate.user_identity = Some(parse_user_identity(sub)?),
            USER_USER_IDENTITY_RESPONSE => {
                associate.user_identity_response = Some(UserIdentityResponse {
                    positive: true,
                    reason: 0,
                    response: parse_user_identity_response(sub, false)?,
                });
            }
            USER_USER_IDENTITY_NEGATIVE => {
                associate.user_identity_response = Some(UserIdentityResponse {
                    positive: false,
                    reason: sub.first().copied().unwrap_or(1),
                    response: parse_user_identity_response(sub, true)?,
                });
            }
            _ => {}
        }
        offset += 4 + sub.len();
    }
    Ok(())
}

fn sop_class_extended(extended: &SopClassExtended) -> Vec<u8> {
    let mut body = extended.sop_class.as_bytes().to_vec();
    if body.len() % 2 == 1 {
        body.push(0);
    }
    body.extend_from_slice(&extended.information);
    body
}

/// Split a SOP Class Extended Negotiation item into its UID and the application information.
///
/// The UID is the leading run of UID characters; the standard pads it to an even length with one
/// NUL, and everything after that is the information.
fn parse_sop_class_extended(sub: &[u8]) -> SopClassExtended {
    let uid_length = sub
        .iter()
        .position(|byte| !(byte.is_ascii_digit() || *byte == b'.'))
        .unwrap_or(sub.len());
    // Only an odd-length UID is followed by a pad byte, so information that itself starts with a
    // NUL after an even-length UID is kept.
    let start = uid_length + usize::from(uid_length % 2 == 1);
    SopClassExtended {
        sop_class: text(&sub[..uid_length]),
        information: sub.get(start..).unwrap_or(&[]).to_vec(),
    }
}

fn role_selection(role: &RoleSelection) -> Vec<u8> {
    let mut body = role.abstract_syntax.as_bytes().to_vec();
    if body.len() % 2 == 1 {
        body.push(0);
    }
    body.push(u8::from(role.scu));
    body.push(u8::from(role.scp));
    body
}

fn user_identity(identity: &UserIdentity) -> Result<Vec<u8>> {
    let primary = u16::try_from(identity.primary.len())
        .map_err(|_| Error::Pdu("user identity primary field does not fit 16 bits".to_owned()))?;
    let secondary = u16::try_from(identity.secondary.len())
        .map_err(|_| Error::Pdu("user identity secondary field does not fit 16 bits".to_owned()))?;
    let mut body = Vec::new();
    body.push(identity.identity_type);
    body.push(u8::from(identity.positive_response_requested));
    body.extend_from_slice(&primary.to_be_bytes());
    body.extend_from_slice(&identity.primary);
    body.extend_from_slice(&secondary.to_be_bytes());
    body.extend_from_slice(&identity.secondary);
    Ok(body)
}

fn user_identity_response(response: &UserIdentityResponse) -> Result<Vec<u8>> {
    let length = u16::try_from(response.response.len())
        .map_err(|_| Error::Pdu("user identity response does not fit 16 bits".to_owned()))?;
    let mut body = Vec::new();
    if !response.positive {
        body.push(response.reason);
    }
    body.extend_from_slice(&length.to_be_bytes());
    body.extend_from_slice(&response.response);
    Ok(body)
}

fn parse_user_identity(sub: &[u8]) -> Result<UserIdentity> {
    if sub.len() < 4 {
        return Err(Error::Pdu(
            "user identity item is shorter than four bytes".to_owned(),
        ));
    }
    let primary_length = usize::from(u16::from_be_bytes([sub[2], sub[3]]));
    let primary_end = 4 + primary_length;
    let primary = sub
        .get(4..primary_end)
        .ok_or_else(|| Error::Pdu("user identity primary field runs past the item".to_owned()))?;
    let secondary_length = sub
        .get(primary_end..primary_end + 2)
        .ok_or_else(|| Error::Pdu("user identity secondary length is missing".to_owned()))?;
    let secondary_length = usize::from(u16::from_be_bytes([
        secondary_length[0],
        secondary_length[1],
    ]));
    let secondary = sub
        .get(primary_end + 2..primary_end + 2 + secondary_length)
        .ok_or_else(|| Error::Pdu("user identity secondary field runs past the item".to_owned()))?;
    Ok(UserIdentity {
        identity_type: sub[0],
        positive_response_requested: sub[1] != 0,
        primary: primary.to_vec(),
        secondary: secondary.to_vec(),
    })
}

fn parse_user_identity_response(sub: &[u8], negative: bool) -> Result<Vec<u8>> {
    let length_offset = if negative { 1 } else { 0 };
    let length = sub
        .get(length_offset..length_offset + 2)
        .ok_or_else(|| Error::Pdu("user identity response length is missing".to_owned()))?;
    let length = usize::from(u16::from_be_bytes([length[0], length[1]]));
    let response = sub
        .get(length_offset + 2..length_offset + 2 + length)
        .ok_or_else(|| Error::Pdu("user identity response runs past the item".to_owned()))?;
    Ok(response.to_vec())
}

fn parse_role_selection(sub: &[u8]) -> Result<RoleSelection> {
    if sub.len() < 3 {
        return Err(Error::Pdu(
            "SCP/SCU role selection item is shorter than three bytes".to_owned(),
        ));
    }
    let split = sub.len() - 2;
    Ok(RoleSelection {
        abstract_syntax: text(&sub[..split]),
        scu: sub[split] != 0,
        scp: sub[split + 1] != 0,
    })
}

fn parse_pdata(body: &[u8]) -> Result<Vec<Pdv>> {
    let mut pdvs = Vec::new();
    let mut offset = 0;
    while offset < body.len() {
        let header = body
            .get(offset..offset + 6)
            .ok_or_else(|| Error::Pdu("PDV header runs past the PDU".to_owned()))?;
        let length = usize::try_from(u32::from_be_bytes([
            header[0], header[1], header[2], header[3],
        ]))
        .map_err(|_| Error::Pdu("PDV length does not fit usize".to_owned()))?;
        if length < 2 {
            return Err(Error::Pdu(
                "PDV length is shorter than two bytes".to_owned(),
            ));
        }
        let data_start = offset + 6;
        let data_end = data_start
            .checked_add(length - 2)
            .ok_or_else(|| Error::Pdu("PDV data length overflows".to_owned()))?;
        let data = body
            .get(data_start..data_end)
            .ok_or_else(|| Error::Pdu("PDV data runs past the PDU".to_owned()))?;
        pdvs.push(Pdv {
            context_id: header[4],
            command: header[5] & 1 != 0,
            last: header[5] & 2 != 0,
            data: data.to_vec(),
        });
        offset = data_end;
    }
    Ok(pdvs)
}

fn parse_reject(body: &[u8]) -> Result<Pdu> {
    if body.len() != 4 {
        return Err(Error::Pdu(format!(
            "A-ASSOCIATE-RJ body has {} bytes, expected 4",
            body.len()
        )));
    }
    Ok(Pdu::AssociateReject {
        result: body[1],
        source: body[2],
        reason: body[3],
    })
}

fn parse_abort(body: &[u8]) -> Result<Pdu> {
    if body.len() != 4 {
        return Err(Error::Pdu(format!(
            "A-ABORT body has {} bytes, expected 4",
            body.len()
        )));
    }
    Ok(Pdu::Abort {
        source: body[2],
        reason: body[3],
    })
}

fn parse_item(body: &[u8], offset: usize) -> Result<(u8, &[u8])> {
    let header = body
        .get(offset..offset + 4)
        .ok_or_else(|| Error::Pdu("item header runs past the PDU".to_owned()))?;
    let kind = header[0];
    let length = usize::from(u16::from_be_bytes([header[2], header[3]]));
    let start = offset + 4;
    let end = start
        .checked_add(length)
        .ok_or_else(|| Error::Pdu("item length overflows".to_owned()))?;
    let item = body
        .get(start..end)
        .ok_or_else(|| Error::Pdu("item runs past the PDU".to_owned()))?;
    Ok((kind, item))
}

fn item(kind: u8, body: &[u8]) -> Result<Vec<u8>> {
    let length = u16::try_from(body.len()).map_err(|_| {
        Error::Pdu(format!(
            "item 0x{kind:02X} body of {} bytes does not fit 16 bits",
            body.len()
        ))
    })?;
    let mut out = Vec::with_capacity(body.len() + 4);
    out.push(kind);
    out.push(0);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(body);
    Ok(out)
}

fn ae_title(title: &str) -> [u8; 16] {
    let mut out = [b' '; 16];
    let bytes = title.trim().as_bytes();
    let length = bytes.len().min(16);
    out[..length].copy_from_slice(&bytes[..length]);
    out
}

fn text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.trim_end_matches(['\0', ' ']).to_owned()
}

#[cfg(test)]
mod tests {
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
}
