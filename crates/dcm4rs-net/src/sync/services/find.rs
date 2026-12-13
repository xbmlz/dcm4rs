//! C-FIND on the provider side.

use super::*;

pub(crate) fn handle_find(
    stream: &mut Stream,
    config: &ScpConfig,
    handler: &dyn ScpHandler,
    accepted: &[AcceptedContext],
    invocation: dimse::RequestInvocation<'_>,
) -> Result<u16> {
    let dimse::RequestInvocation {
        context_id,
        message_id,
        sop_class,
        has_data,
    } = invocation;
    let context = match accepted.iter().find(|context| context.id == context_id) {
        Some(context) if context.abstract_syntax == sop_class => context,
        Some(_) => return Ok(dimse::STATUS_SOP_CLASS_NOT_SUPPORTED),
        None => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
    };
    let transfer_syntax = match protocol::parse_transfer_syntax(&context.transfer_syntax) {
        Ok(syntax) => syntax,
        Err(_) => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
    };
    let query = if has_data {
        let data = read_data(stream)?;
        match DataSet::read(&data, transfer_syntax) {
            Ok(query) => query,
            Err(_) => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
        }
    } else {
        DataSet::new()
    };

    let responses = match handler.find(FindRequest {
        sop_class,
        query: &query,
    }) {
        Ok(responses) => responses,
        Err(_) => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
    };
    for (sent, response) in responses.into_iter().enumerate() {
        if sent.is_multiple_of(CANCEL_CHECK_INTERVAL) && poll_cancel(stream, message_id)? {
            return Ok(dimse::STATUS_CANCEL);
        }
        let encoded = match protocol::encode_dataset(&response, transfer_syntax) {
            Ok(encoded) => encoded,
            Err(_) => return Ok(dimse::STATUS_CANNOT_UNDERSTAND),
        };
        let command = dimse::find_response(sop_class, message_id, dimse::STATUS_PENDING, true)?;
        send_command(stream, context_id, &command, config.max_pdu_length)?;
        send_data(stream, context_id, &encoded, config.max_pdu_length)?;
    }
    if poll_cancel(stream, message_id)? {
        return Ok(dimse::STATUS_CANCEL);
    }
    Ok(dimse::STATUS_SUCCESS)
}
