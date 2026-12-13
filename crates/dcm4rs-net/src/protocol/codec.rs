//! Transfer syntax, data set encoding and P-DATA PDV helpers.

use super::*;
/// Resolve a negotiated transfer syntax for uncompressed data sets.
pub(crate) fn parse_transfer_syntax(uid: &str) -> Result<TransferSyntax> {
    TransferSyntax::from_uid(uid)
        .ok_or_else(|| Error::Dimse(format!("unknown transfer syntax {uid}")))
}

/// Encode a data set for the negotiated transfer syntax.
///
/// When the syntax is encapsulated and the data set still carries native Pixel Data, the frames
/// are compressed to that syntax first; a data set without Pixel Data (an identifier, an
/// attribute list) and one that already carries encapsulated Pixel Data are written as is.
pub(crate) fn encode_dataset(dataset: &DataSet, syntax: TransferSyntax) -> Result<Vec<u8>> {
    let TransferSyntax::Encapsulated(uid) = syntax else {
        return Ok(dataset.write(syntax)?);
    };
    let pixel_data = Tag::new(0x7fe0, 0x0010);
    if !dataset.contains(pixel_data) || dataset.encapsulated_frames().is_ok() {
        return Ok(dataset.write(syntax)?);
    }
    let mut file = DicomFile::new(dataset.clone(), TransferSyntax::ExplicitVrLittleEndian)?;
    match uid {
        "1.2.840.10008.1.2.5" => file.compress_rle()?,
        "1.2.840.10008.1.2.4.50" => file.compress_jpeg(90)?,
        "1.2.840.10008.1.2.4.80" => file.compress_jpegls()?,
        "1.2.840.10008.1.2.4.90" => file.compress_j2k()?,
        "1.2.840.10008.1.2.4.110" => file.compress_jxl()?,
        _ => {
            return Err(Error::Dimse(format!(
                "cannot produce the transfer syntax {uid}"
            )))
        }
    }
    Ok(file.dataset.write(syntax)?)
}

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
