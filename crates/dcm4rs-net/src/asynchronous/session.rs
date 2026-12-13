//! PDU and command helpers used on the provider side of an association.

use super::*;

pub(crate) fn timed_out(what: &str) -> Error {
    Error::Io(std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        format!("timed out {what}"),
    ))
}

pub(crate) async fn read_pdu(
    stream: &mut (impl AsyncRead + Unpin),
    timeout: Option<Duration>,
) -> Result<Pdu> {
    let read = async {
        let mut header = [0u8; 6];
        stream.read_exact(&mut header).await?;
        let (_, length) = parse_header(&header)?;
        let mut bytes = vec![0u8; length + 6];
        bytes[..6].copy_from_slice(&header);
        stream.read_exact(&mut bytes[6..]).await?;
        decode_pdu(&bytes)
    };
    match timeout {
        Some(duration) => tokio::time::timeout(duration, read)
            .await
            .map_err(|_| timed_out("waiting for a PDU"))?,
        None => read.await,
    }
}

pub(crate) async fn write_pdu(
    stream: &mut (impl AsyncWrite + Unpin),
    pdu: &Pdu,
    timeout: Option<Duration>,
) -> Result<()> {
    let bytes = encode_pdu(pdu)?;
    let write = async {
        stream.write_all(&bytes).await?;
        Ok::<(), std::io::Error>(())
    };
    match timeout {
        Some(duration) => tokio::time::timeout(duration, write)
            .await
            .map_err(|_| timed_out("writing a PDU"))??,
        None => write.await?,
    }
    Ok(())
}

pub(crate) async fn read_command_pdvs(
    stream: &mut AsyncStream,
    mut pdvs: Vec<Pdv>,
    timeout: Option<Duration>,
) -> Result<(Vec<u8>, u8)> {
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
        match read_pdu(stream, timeout).await? {
            Pdu::PData(next) => pdvs = next,
            other => {
                return Err(Error::Pdu(format!(
                    "unexpected PDU while reading a command: {other:?}"
                )))
            }
        }
    }
}

pub(crate) async fn read_data(
    stream: &mut AsyncStream,
    timeout: Option<Duration>,
) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    loop {
        match read_pdu(stream, timeout).await? {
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

pub(crate) async fn request_data(
    stream: &mut AsyncStream,
    has_data: bool,
    timeout: Option<Duration>,
) -> Result<Vec<u8>> {
    if has_data {
        read_data(stream, timeout).await
    } else {
        Ok(Vec::new())
    }
}

pub(crate) fn take_message_id(next: &mut u16) -> u16 {
    let message_id = *next;
    *next = next.wrapping_add(1);
    message_id
}

pub(crate) async fn send_data(
    stream: &mut AsyncStream,
    context_id: u8,
    data: &[u8],
    max_pdu_length: u32,
    timeout: Option<Duration>,
) -> Result<()> {
    for pdv in protocol::data_pdvs(data, max_pdu_length as usize, context_id) {
        write_pdu(stream, &Pdu::PData(vec![pdv]), timeout).await?;
    }
    Ok(())
}

pub(crate) async fn send_command(
    stream: &mut AsyncStream,
    context_id: u8,
    command: &[u8],
    max_pdu_length: u32,
    timeout: Option<Duration>,
) -> Result<()> {
    for pdv in protocol::command_pdvs(command, max_pdu_length as usize, context_id)? {
        write_pdu(stream, &Pdu::PData(vec![pdv]), timeout).await?;
    }
    Ok(())
}
