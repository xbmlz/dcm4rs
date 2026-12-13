//! DIMSE message checks and P-DATA PDV splitting.

use super::*;

/// Check a C-ECHO-RSP command set against the request.
pub(crate) fn check_echo_response(command: &[u8], message_id: u16) -> Result<()> {
    let set = dimse::decode(command)?;
    let field = set.u16(dimse::COMMAND_FIELD)?;
    if field != dimse::C_ECHO_RESPONSE {
        return Err(Error::Dimse(format!(
            "expected C-ECHO-RSP, got command field 0x{field:04X}"
        )));
    }
    let responded = set.u16(dimse::MESSAGE_ID_BEING_RESPONDED_TO)?;
    if responded != message_id {
        return Err(Error::Dimse(format!(
            "the response answers message {responded}, expected {message_id}"
        )));
    }
    let status = set.u16(dimse::STATUS)?;
    if status != dimse::STATUS_SUCCESS {
        return Err(Error::Dimse(format!(
            "C-ECHO failed with status 0x{status:04X}"
        )));
    }
    Ok(())
}

/// Split a command set into PDVs that each fit one PDU.
pub(crate) fn command_pdvs(
    command: &[u8],
    max_pdu_length: usize,
    context_id: u8,
) -> Result<Vec<Pdv>> {
    if command.is_empty() {
        return Err(Error::Dimse(
            "refusing to send an empty command set".to_owned(),
        ));
    }
    let chunk = max_pdu_length.saturating_sub(12).max(1);
    let mut pdvs = Vec::new();
    let mut offset = 0;
    while offset < command.len() {
        let end = (offset + chunk).min(command.len());
        pdvs.push(Pdv {
            context_id,
            command: true,
            last: end == command.len(),
            data: command[offset..end].to_vec(),
        });
        offset = end;
    }
    Ok(pdvs)
}

/// Split a data set into PDVs that each fit one PDU.
pub(crate) fn data_pdvs(data: &[u8], max_pdu_length: usize, context_id: u8) -> Vec<Pdv> {
    let chunk = max_pdu_length.saturating_sub(12).max(1);
    if data.is_empty() {
        return vec![Pdv {
            context_id,
            command: false,
            last: true,
            data: Vec::new(),
        }];
    }
    let mut pdvs = Vec::new();
    let mut offset = 0;
    while offset < data.len() {
        let end = (offset + chunk).min(data.len());
        pdvs.push(Pdv {
            context_id,
            command: false,
            last: end == data.len(),
            data: data[offset..end].to_vec(),
        });
        offset = end;
    }
    pdvs
}
