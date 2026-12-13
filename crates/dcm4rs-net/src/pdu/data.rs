//! P-DATA-TF PDV encoding and decoding (PS3.8 9.3.5).

use crate::error::{Error, Result};

/// One fragment carried by a P-DATA-TF PDU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pdv {
    pub(crate) context_id: u8,
    pub(crate) command: bool,
    pub(crate) last: bool,
    pub(crate) data: Vec<u8>,
}

pub(crate) fn parse_pdata(body: &[u8]) -> Result<Vec<Pdv>> {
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
