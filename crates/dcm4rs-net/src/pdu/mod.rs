//! PDU encoding and decoding (PS3.8 Sections 7 and 9).

mod association;
mod data;

use std::io::{Read, Write};

use crate::error::{Error, Result};

pub(crate) use association::*;
pub(crate) use data::*;

const A_ASSOCIATE_RQ: u8 = 0x01;
const A_ASSOCIATE_AC: u8 = 0x02;
const A_ASSOCIATE_RJ: u8 = 0x03;
const P_DATA_TF: u8 = 0x04;
const A_RELEASE_RQ: u8 = 0x05;
const A_RELEASE_RP: u8 = 0x06;
const A_ABORT: u8 = 0x07;

/// Largest PDU body accepted, so a malformed peer cannot ask for an unbounded allocation.
const MAX_PDU_BODY: usize = 16 * 1024 * 1024;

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

#[cfg(test)]
mod tests;
