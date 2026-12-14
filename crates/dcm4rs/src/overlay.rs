//! Overlay plane decoding: the `(60xx,3000)` Overlay Data (PS3.3 C.9.2 and C.9.3).
//!
//! An Overlay Plane module stores a one-bit-per-pixel bitmap in Overlay Data, with its size in
//! Overlay Rows, Overlay Columns and Number of Frames in Overlay. PS3.5 8.1.2 packs the bits
//! eight to a byte, least significant bit first: "the first bit of an Overlay Plane is encoded in
//! the least significant bit, immediately followed by the next bit of the Overlay Plane in the
//! next most significant bit". The bits are a bit stream rather than numbers, so they are not
//! swapped for a big-endian data set. Decoding follows pydicom's `get_overlay_array`: the bits
//! are unpacked in stored order and the pixels of all frames are kept one byte each.
//!
//! ```
//! use dcm4rs::{DataSet, Tag, Value, Vr};
//! use dcm4rs::overlay::Overlay;
//!
//! let mut ds = DataSet::new();
//! ds.set(Tag::new(0x6000, 0x0010), Vr::Us, Value::from_u16s(&[2]));
//! ds.set(Tag::new(0x6000, 0x0011), Vr::Us, Value::from_u16s(&[3]));
//! ds.set(Tag::new(0x6000, 0x0100), Vr::Us, Value::from_u16s(&[1]));
//! // 00000101: bits 0 and 2 are set, so the first and third pixels of the row are set.
//! ds.set(Tag::new(0x6000, 0x3000), Vr::Ow, Value::from_bytes(&[0b0000_0101]));
//!
//! let overlay = Overlay::decode(&ds, 0x6000).unwrap();
//! assert_eq!(overlay.frame(0).unwrap(), &[1, 0, 1, 0, 0, 0]);
//! ```

use crate::dataset::DataSet;
use crate::error::{Error, Result};
use crate::tag::Tag;

/// The first and last group of the sixteen Overlay Plane modules.
const FIRST_GROUP: u16 = 0x6000;
const LAST_GROUP: u16 = 0x601E;

/// A decoded Overlay Plane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlay {
    /// The group of the overlay, e.g. `0x6000`.
    pub group: u16,
    /// Rows per frame (`(60xx,0010)`).
    pub rows: u16,
    /// Columns per frame (`(60xx,0011)`).
    pub columns: u16,
    /// Number of frames (`(60xx,0015)`); 1 when the element is absent.
    pub frames: u32,
    /// The pixels, one byte each, frame after frame in row-major order.
    pub pixels: Vec<u8>,
}

impl Overlay {
    /// Decode the Overlay Plane stored in `group` of `dataset`.
    ///
    /// `group` must be one of `0x6000` through `0x601E`, spaced by two. The Overlay Data may be
    /// shorter by the padding byte of an odd length and may carry excess trailing padding, as
    /// pydicom allows; a value too short for the declared size is an error.
    pub fn decode(dataset: &DataSet, group: u16) -> Result<Self> {
        if !is_overlay_group(group) {
            return Err(Error::InvalidValue(format!(
                "overlay group {group:#06X} is not one of 0x6000 through 0x601E in steps of two"
            )));
        }
        let rows = dataset.u16(Tag::new(group, 0x0010))?;
        let columns = dataset.u16(Tag::new(group, 0x0011))?;
        let frames = match dataset.get(Tag::new(group, 0x0015)) {
            Some(element) => {
                let text = element.string()?.trim();
                if text.is_empty() {
                    1
                } else {
                    text.parse::<u32>().map_err(|_| {
                        Error::InvalidValue(format!(
                            "invalid Number of Frames in Overlay: {text:?}"
                        ))
                    })?
                }
            }
            None => 1,
        };
        if rows == 0 || columns == 0 || frames == 0 {
            return Err(Error::InvalidValue(format!(
                "an overlay needs rows, columns and frames, got {rows} x {columns} x {frames}"
            )));
        }
        let bits_allocated = dataset.u16(Tag::new(group, 0x0100))?;
        if bits_allocated != 1 {
            return Err(Error::InvalidValue(format!(
                "Overlay Bits Allocated must be 1 (PS3.3 C.9.2), got {bits_allocated}"
            )));
        }

        let count = usize::from(rows)
            .checked_mul(usize::from(columns))
            .and_then(|frame| u32::try_from(frame).ok())
            .and_then(|frame| frame.checked_mul(frames))
            .and_then(|pixels| usize::try_from(pixels).ok())
            .ok_or_else(|| {
                Error::InvalidValue(format!(
                    "an overlay of {rows} x {columns} x {frames} is too large"
                ))
            })?;
        let expected = count.div_ceil(8);

        let raw = dataset.element(Tag::new(group, 0x3000))?.raw_value();
        if raw.len() < expected {
            return Err(Error::InvalidValue(format!(
                "the overlay data is {} bytes, but {} x {} x {} pixels need at least {expected}",
                raw.len(),
                rows,
                columns,
                frames
            )));
        }

        let mut pixels = crate::pixels::color::unpack_bits(raw);
        // Excess trailing padding is dropped, as pydicom does.
        pixels.truncate(count);
        Ok(Self {
            group,
            rows,
            columns,
            frames,
            pixels,
        })
    }

    /// The groups of this data set that carry Overlay Data, in ascending order.
    pub fn groups(dataset: &DataSet) -> Vec<u16> {
        (FIRST_GROUP..=LAST_GROUP)
            .step_by(2)
            .filter(|group| dataset.contains(Tag::new(*group, 0x3000)))
            .collect()
    }

    /// The pixels of one frame, `rows * columns` bytes.
    pub fn frame(&self, index: u32) -> Result<&[u8]> {
        if index >= self.frames {
            return Err(Error::InvalidValue(format!(
                "the overlay has {} frame(s), asked for frame {index}",
                self.frames
            )));
        }
        let per_frame = usize::from(self.rows) * usize::from(self.columns);
        let start = usize::try_from(index)
            .ok()
            .and_then(|index| index.checked_mul(per_frame))
            .ok_or_else(|| Error::InvalidValue(format!("frame {index} is out of range")))?;
        Ok(&self.pixels[start..start + per_frame])
    }
}

impl DataSet {
    /// Decode the Overlay Plane stored in `group`.
    ///
    /// This is pydicom's `Dataset.overlay_array(group)`.
    pub fn overlay(&self, group: u16) -> Result<Overlay> {
        Overlay::decode(self, group)
    }
}

fn is_overlay_group(group: u16) -> bool {
    (FIRST_GROUP..=LAST_GROUP).contains(&group) && group.is_multiple_of(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Value;
    use crate::vr::Vr;

    /// A single-frame overlay of `rows` x `columns` from the packed `bits`.
    fn single(rows: u16, columns: u16, bits: &[u8]) -> DataSet {
        let mut ds = DataSet::new();
        ds.set(Tag::new(0x6000, 0x0010), Vr::Us, Value::from_u16s(&[rows]));
        ds.set(
            Tag::new(0x6000, 0x0011),
            Vr::Us,
            Value::from_u16s(&[columns]),
        );
        ds.set(Tag::new(0x6000, 0x0100), Vr::Us, Value::from_u16s(&[1]));
        ds.set(Tag::new(0x6000, 0x3000), Vr::Ow, Value::from_bytes(bits));
        ds
    }

    #[test]
    fn bits_are_unpacked_least_significant_first() {
        // pydicom answers [0, 0, 0, 0, 0, 1] for this overlay.
        let overlay = Overlay::decode(&single(2, 3, &[0b1010_0000]), 0x6000).expect("overlay");
        assert_eq!(overlay.rows, 2);
        assert_eq!(overlay.columns, 3);
        assert_eq!(overlay.frames, 1);
        assert_eq!(overlay.pixels, vec![0, 0, 0, 0, 0, 1]);
        assert_eq!(overlay.frame(0).expect("frame"), &[0, 0, 0, 0, 0, 1]);
    }

    #[test]
    fn frames_are_stored_one_after_another() {
        // pydicom answers [0, 1, 1, 0, 1, 0, 0, 1] for this overlay: two 2 x 2 frames.
        let mut ds = single(2, 2, &[0b1001_0110]);
        ds.set_string(Tag::new(0x6000, 0x0015), Vr::Is, "2");
        let overlay = Overlay::decode(&ds, 0x6000).expect("overlay");
        assert_eq!(overlay.frames, 2);
        assert_eq!(overlay.frame(0).expect("first"), &[0, 1, 1, 0]);
        assert_eq!(overlay.frame(1).expect("second"), &[1, 0, 0, 1]);
    }

    #[test]
    fn a_value_may_end_with_the_last_partial_byte() {
        // 1 x 10 pixels: two bytes hold 16 bits, so six padding bits follow the tenth pixel.
        // pydicom answers [0, 1, 0, 1, 0, 1, 0, 1, 0, 0] for this overlay.
        let overlay =
            Overlay::decode(&single(1, 10, &[0b1010_1010, 0b1100_0000]), 0x6000).expect("overlay");
        assert_eq!(overlay.pixels, vec![0, 1, 0, 1, 0, 1, 0, 1, 0, 0]);
    }

    #[test]
    fn excess_padding_is_dropped() {
        // One byte's worth of pixels with a full spare byte of padding after it.
        let overlay =
            Overlay::decode(&single(1, 6, &[0b1100_0000, 0xFF]), 0x6000).expect("overlay");
        assert_eq!(overlay.pixels, vec![0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_cross_byte_plane_matches_pydicom() {
        // pydicom's overlay_array answers [1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0,
        // 1, 0, 1, 0, 1, 0, 1, 0] for this 5 x 5 overlay.
        let overlay =
            Overlay::decode(&single(5, 5, &[0x0F, 0xF0, 0xAA, 0x00]), 0x6000).expect("overlay");
        assert_eq!(
            overlay.pixels,
            vec![1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0]
        );
    }

    #[test]
    fn too_short_data_is_an_error() {
        let err = Overlay::decode(&single(4, 4, &[0xFF]), 0x6000).expect_err("short data");
        assert!(matches!(err, Error::InvalidValue(message) if message.contains("at least 2")));
    }

    #[test]
    fn a_missing_required_attribute_is_reported() {
        let mut ds = single(2, 2, &[0xFF]);
        ds.remove(Tag::new(0x6000, 0x0010));
        let err = Overlay::decode(&ds, 0x6000).expect_err("missing rows");
        assert_eq!(err, Error::MissingTag(Tag::new(0x6000, 0x0010)));
    }

    #[test]
    fn a_zero_frame_count_is_an_error() {
        let mut ds = single(2, 2, &[0xFF]);
        ds.set_string(Tag::new(0x6000, 0x0015), Vr::Is, "0");
        let err = Overlay::decode(&ds, 0x6000).expect_err("zero frames");
        assert!(matches!(err, Error::InvalidValue(message) if message.contains("x 0")));
    }

    #[test]
    fn a_non_one_bit_depth_is_an_error() {
        let mut ds = single(2, 2, &[0xFF]);
        ds.set(Tag::new(0x6000, 0x0100), Vr::Us, Value::from_u16s(&[16]));
        let err = Overlay::decode(&ds, 0x6000).expect_err("bits allocated");
        assert!(matches!(err, Error::InvalidValue(message) if message.contains("must be 1")));
    }

    #[test]
    fn an_odd_or_out_of_range_group_is_rejected() {
        let ds = single(2, 2, &[0xFF]);
        assert!(Overlay::decode(&ds, 0x6001).is_err());
        assert!(Overlay::decode(&ds, 0x5000).is_err());
        assert!(Overlay::decode(&ds, 0x6020).is_err());
    }

    #[test]
    fn frames_are_checked_against_the_count() {
        let overlay = Overlay::decode(&single(2, 2, &[0xFF]), 0x6000).expect("overlay");
        assert!(overlay.frame(1).is_err());
    }

    #[test]
    fn the_dataset_delegates_to_the_decoder() {
        let ds = single(1, 2, &[0b0000_0001]);
        let overlay = ds.overlay(0x6000).expect("overlay");
        assert_eq!(overlay.pixels, vec![1, 0]);
    }

    #[test]
    fn the_present_groups_are_listed() {
        let mut ds = single(2, 2, &[0xFF]);
        let group = 0x6010;
        ds.set(Tag::new(group, 0x0010), Vr::Us, Value::from_u16s(&[2]));
        ds.set(Tag::new(group, 0x0011), Vr::Us, Value::from_u16s(&[2]));
        ds.set(Tag::new(group, 0x0100), Vr::Us, Value::from_u16s(&[1]));
        ds.set(Tag::new(group, 0x3000), Vr::Ow, Value::from_bytes([0xFF]));
        assert_eq!(Overlay::groups(&ds), vec![0x6000, 0x6010]);

        let second = Overlay::decode(&ds, group).expect("second overlay");
        assert_eq!(second.group, group);
        assert_eq!(second.pixels, vec![1, 1, 1, 1]);
    }
}
