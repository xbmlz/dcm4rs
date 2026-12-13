//! PDU and command helpers used on the provider side of an association.

use super::*;

pub(crate) fn read_command_pdvs(stream: &mut Stream, mut pdvs: Vec<Pdv>) -> Result<(Vec<u8>, u8)> {
    let mut command = Vec::new();
    let mut context_id = 0u8;
    loop {
        let mut last = false;
        for pdv in pdvs {
            if !pdv.command {
                return Err(Error::Dimse(
                    "a data set arrived before its command".to_owned(),
                ));
            }
            context_id = pdv.context_id;
            command.extend_from_slice(&pdv.data);
            last |= pdv.last;
        }
        if last {
            return Ok((command, context_id));
        }
        match read_pdu(stream)? {
            Pdu::PData(next) => pdvs = next,
            other => {
                return Err(Error::Pdu(format!(
                    "unexpected PDU while reading a command: {other:?}"
                )))
            }
        }
    }
}

pub(crate) fn request_data(stream: &mut Stream, has_data: bool) -> Result<Vec<u8>> {
    if has_data {
        read_data(stream)
    } else {
        Ok(Vec::new())
    }
}

pub(crate) fn check_store_context(response_context: u8, context_id: u8) -> Result<()> {
    if response_context != context_id {
        return Err(Error::Dimse(format!(
            "C-STORE-RSP on context {response_context}, expected {context_id}"
        )));
    }
    Ok(())
}

pub(crate) fn take_message_id(next: &mut u16) -> u16 {
    let message_id = *next;
    *next = next.wrapping_add(1);
    message_id
}

pub(crate) fn send_data(
    stream: &mut Stream,
    context_id: u8,
    data: &[u8],
    max_pdu_length: u32,
) -> Result<()> {
    for pdv in protocol::data_pdvs(data, max_pdu_length as usize, context_id) {
        write_pdu(stream, &Pdu::PData(vec![pdv]))?;
    }
    Ok(())
}

pub(crate) fn send_command(
    stream: &mut Stream,
    context_id: u8,
    command: &[u8],
    max_pdu_length: u32,
) -> Result<()> {
    for pdv in protocol::command_pdvs(command, max_pdu_length as usize, context_id)? {
        write_pdu(stream, &Pdu::PData(vec![pdv]))?;
    }
    Ok(())
}

pub(crate) fn read_data(stream: &mut Stream) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    loop {
        match read_pdu(stream)? {
            Pdu::PData(pdvs) => {
                let mut last = false;
                for pdv in pdvs {
                    if pdv.command {
                        return Err(Error::Dimse(
                            "a command arrived inside a data set".to_owned(),
                        ));
                    }
                    data.extend_from_slice(&pdv.data);
                    last |= pdv.last;
                }
                if last {
                    return Ok(data);
                }
            }
            other => {
                return Err(Error::Pdu(format!(
                    "unexpected PDU while reading a data set: {other:?}"
                )))
            }
        }
    }
}
