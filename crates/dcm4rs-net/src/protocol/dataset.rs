//! Transfer syntax resolution and data set encoding.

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
