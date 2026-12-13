//! Association bodies and the user information sub-items (PS3.8 D.3.3).

use crate::error::{Error, Result};

pub(crate) const ITEM_APPLICATION_CONTEXT: u8 = 0x10;
pub(crate) const ITEM_PRESENTATION_CONTEXT: u8 = 0x20;
pub(crate) const ITEM_ABSTRACT_SYNTAX: u8 = 0x30;
pub(crate) const ITEM_TRANSFER_SYNTAX: u8 = 0x40;
pub(crate) const ITEM_USER_INFORMATION: u8 = 0x50;
pub(crate) const USER_MAX_LENGTH: u8 = 0x51;
pub(crate) const USER_IMPLEMENTATION_CLASS_UID: u8 = 0x52;
pub(crate) const USER_ASYNC_OPERATIONS_WINDOW: u8 = 0x53;
pub(crate) const USER_ROLE_SELECTION: u8 = 0x54;
pub(crate) const USER_IMPLEMENTATION_VERSION: u8 = 0x55;
pub(crate) const USER_SOP_CLASS_EXTENDED: u8 = 0x56;
pub(crate) const USER_USER_IDENTITY: u8 = 0x58;
pub(crate) const USER_USER_IDENTITY_RESPONSE: u8 = 0x59;
pub(crate) const USER_USER_IDENTITY_NEGATIVE: u8 = 0x5A;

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

pub(crate) fn encode_associate(associate: &Associate, accept: bool) -> Result<Vec<u8>> {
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

pub(crate) fn parse_associate(body: &[u8]) -> Result<Associate> {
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

pub(crate) fn parse_presentation_context(item: &[u8]) -> Result<PresentationContext> {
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

pub(crate) fn parse_user_information(item: &[u8], associate: &mut Associate) -> Result<()> {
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

pub(crate) fn sop_class_extended(extended: &SopClassExtended) -> Vec<u8> {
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
pub(crate) fn parse_sop_class_extended(sub: &[u8]) -> SopClassExtended {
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

pub(crate) fn role_selection(role: &RoleSelection) -> Vec<u8> {
    let mut body = role.abstract_syntax.as_bytes().to_vec();
    if body.len() % 2 == 1 {
        body.push(0);
    }
    body.push(u8::from(role.scu));
    body.push(u8::from(role.scp));
    body
}

pub(crate) fn user_identity(identity: &UserIdentity) -> Result<Vec<u8>> {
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

pub(crate) fn user_identity_response(response: &UserIdentityResponse) -> Result<Vec<u8>> {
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

pub(crate) fn parse_user_identity(sub: &[u8]) -> Result<UserIdentity> {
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

pub(crate) fn parse_user_identity_response(sub: &[u8], negative: bool) -> Result<Vec<u8>> {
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

pub(crate) fn parse_role_selection(sub: &[u8]) -> Result<RoleSelection> {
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

pub(crate) fn parse_item(body: &[u8], offset: usize) -> Result<(u8, &[u8])> {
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

pub(crate) fn item(kind: u8, body: &[u8]) -> Result<Vec<u8>> {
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

pub(crate) fn ae_title(title: &str) -> [u8; 16] {
    let mut out = [b' '; 16];
    let bytes = title.trim().as_bytes();
    let length = bytes.len().min(16);
    out[..length].copy_from_slice(&bytes[..length]);
    out
}

pub(crate) fn text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.trim_end_matches(['\0', ' ']).to_owned()
}
