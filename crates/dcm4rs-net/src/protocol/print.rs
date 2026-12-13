//! Print Management data set construction and parsing.

use super::*;

const NUMBER_OF_COPIES: Tag = Tag::new(0x2000, 0x0010);
const PRINT_PRIORITY: Tag = Tag::new(0x2000, 0x0020);
const MEDIUM_TYPE: Tag = Tag::new(0x2000, 0x0030);
const FILM_DESTINATION: Tag = Tag::new(0x2000, 0x0040);
const FILM_SESSION_LABEL: Tag = Tag::new(0x2000, 0x0050);
const MEMORY_ALLOCATION: Tag = Tag::new(0x2000, 0x0060);

const IMAGE_DISPLAY_FORMAT: Tag = Tag::new(0x2010, 0x0010);
const REFERENCED_FILM_SESSION_SEQUENCE: Tag = Tag::new(0x2010, 0x0500);
const FILM_ORIENTATION: Tag = Tag::new(0x2010, 0x0040);
const FILM_SIZE_ID: Tag = Tag::new(0x2010, 0x0050);
const MAGNIFICATION_TYPE: Tag = Tag::new(0x2010, 0x0060);
const SMOOTHING_TYPE: Tag = Tag::new(0x2010, 0x0080);
const BORDER_DENSITY: Tag = Tag::new(0x2010, 0x0100);
const EMPTY_IMAGE_DENSITY: Tag = Tag::new(0x2010, 0x0110);
const MIN_DENSITY: Tag = Tag::new(0x2010, 0x0120);
const MAX_DENSITY: Tag = Tag::new(0x2010, 0x0130);
const TRIM: Tag = Tag::new(0x2010, 0x0140);
const CONFIGURATION_INFORMATION: Tag = Tag::new(0x2010, 0x0150);
const REFERENCED_IMAGE_BOX_SEQUENCE: Tag = Tag::new(0x2010, 0x0510);

const IMAGE_POSITION: Tag = Tag::new(0x2020, 0x0010);
const POLARITY: Tag = Tag::new(0x2020, 0x0020);
const BASIC_GRAYSCALE_IMAGE_SEQUENCE: Tag = Tag::new(0x2020, 0x0110);

const REFERENCED_SOP_CLASS_UID: Tag = Tag::new(0x0008, 0x1150);
const REFERENCED_SOP_INSTANCE_UID: Tag = Tag::new(0x0008, 0x1155);

const SAMPLES_PER_PIXEL: Tag = Tag::new(0x0028, 0x0002);
const PHOTOMETRIC_INTERPRETATION: Tag = Tag::new(0x0028, 0x0004);
const ROWS: Tag = Tag::new(0x0028, 0x0010);
const COLUMNS: Tag = Tag::new(0x0028, 0x0011);
const BITS_ALLOCATED: Tag = Tag::new(0x0028, 0x0100);
const BITS_STORED: Tag = Tag::new(0x0028, 0x0101);
const HIGH_BIT: Tag = Tag::new(0x0028, 0x0102);
const PIXEL_REPRESENTATION: Tag = Tag::new(0x0028, 0x0103);
const PIXEL_DATA: Tag = Tag::new(0x7fe0, 0x0010);

/// The Basic Film Session SOP Class (`1.2.840.10008.5.1.1.1`).
pub const BASIC_FILM_SESSION_SOP_CLASS: &str = "1.2.840.10008.5.1.1.1";
/// The Basic Film Box SOP Class (`1.2.840.10008.5.1.1.2`).
pub const BASIC_FILM_BOX_SOP_CLASS: &str = "1.2.840.10008.5.1.1.2";
/// The Basic Grayscale Image Box SOP Class (`1.2.840.10008.5.1.1.4`).
pub const BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS: &str = "1.2.840.10008.5.1.1.4";

fn parse_u16(value: &str, what: &str) -> Result<u16> {
    value
        .trim()
        .parse()
        .map_err(|_| Error::Dimse(format!("invalid {what} {value}")))
}

/// Print priority (2000,0020).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintPriority {
    /// High priority.
    High,
    /// Medium priority.
    Medium,
    /// Low priority.
    Low,
}

impl PrintPriority {
    /// The DICOM enumerated value.
    pub fn code(self) -> &'static str {
        match self {
            Self::High => "HIGH",
            Self::Medium => "MED",
            Self::Low => "LOW",
        }
    }

    /// Parse a DICOM enumerated value.
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim() {
            "HIGH" => Ok(Self::High),
            "MED" => Ok(Self::Medium),
            "LOW" => Ok(Self::Low),
            other => Err(Error::Dimse(format!("unknown print priority {other}"))),
        }
    }
}

/// Film orientation (2010,0040).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilmOrientation {
    /// Portrait.
    Portrait,
    /// Landscape.
    Landscape,
}

impl FilmOrientation {
    /// The DICOM enumerated value.
    pub fn code(self) -> &'static str {
        match self {
            Self::Portrait => "PORTRAIT",
            Self::Landscape => "LANDSCAPE",
        }
    }

    /// Parse a DICOM enumerated value.
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim() {
            "PORTRAIT" => Ok(Self::Portrait),
            "LANDSCAPE" => Ok(Self::Landscape),
            other => Err(Error::Dimse(format!("unknown film orientation {other}"))),
        }
    }
}

/// Magnification type (2010,0060).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MagnificationType {
    /// Replicate pixels.
    Replicate,
    /// Bilinear interpolation.
    Bilinear,
    /// Cubic interpolation.
    Cubic,
}

impl MagnificationType {
    /// The DICOM enumerated value.
    pub fn code(self) -> &'static str {
        match self {
            Self::Replicate => "REPLICATE",
            Self::Bilinear => "BILINEAR",
            Self::Cubic => "CUBIC",
        }
    }

    /// Parse a DICOM enumerated value.
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim() {
            "REPLICATE" => Ok(Self::Replicate),
            "BILINEAR" => Ok(Self::Bilinear),
            "CUBIC" => Ok(Self::Cubic),
            other => Err(Error::Dimse(format!("unknown magnification type {other}"))),
        }
    }
}

/// Image polarity (2020,0020).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Polarity {
    /// Normal polarity.
    Normal,
    /// Reversed polarity.
    Reverse,
}

impl Polarity {
    /// The DICOM enumerated value.
    pub fn code(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Reverse => "REVERSE",
        }
    }

    /// Parse a DICOM enumerated value.
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim() {
            "NORMAL" => Ok(Self::Normal),
            "REVERSE" => Ok(Self::Reverse),
            other => Err(Error::Dimse(format!("unknown polarity {other}"))),
        }
    }
}

/// The attributes of a Basic Film Session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilmSession {
    /// Number of Copies (2000,0010).
    pub copies: Option<u16>,
    /// Print Priority (2000,0020).
    pub priority: Option<PrintPriority>,
    /// Medium Type (2000,0030).
    pub medium_type: Option<String>,
    /// Film Destination (2000,0040).
    pub destination: Option<String>,
    /// Film Session Label (2000,0050).
    pub label: Option<String>,
    /// Memory Allocation (2000,0060).
    pub memory_allocation: Option<u16>,
}

impl FilmSession {
    /// Build the attribute list of the N-CREATE request.
    pub fn to_dataset(&self) -> DataSet {
        let mut set = DataSet::new();
        if let Some(value) = self.copies {
            set.set_string(NUMBER_OF_COPIES, Vr::Is, &value.to_string());
        }
        if let Some(value) = self.priority {
            set.set_string(PRINT_PRIORITY, Vr::Cs, value.code());
        }
        if let Some(value) = &self.medium_type {
            set.set_string(MEDIUM_TYPE, Vr::Cs, value);
        }
        if let Some(value) = &self.destination {
            set.set_string(FILM_DESTINATION, Vr::Cs, value);
        }
        if let Some(value) = &self.label {
            set.set_string(FILM_SESSION_LABEL, Vr::Lo, value);
        }
        if let Some(value) = self.memory_allocation {
            set.set_string(MEMORY_ALLOCATION, Vr::Is, &value.to_string());
        }
        set
    }

    /// Parse the attribute list of the N-CREATE request.
    pub fn from_dataset(dataset: &DataSet) -> Result<Self> {
        Ok(Self {
            copies: if dataset.contains(NUMBER_OF_COPIES) {
                Some(parse_u16(
                    dataset.string(NUMBER_OF_COPIES)?.as_ref(),
                    "number of copies",
                )?)
            } else {
                None
            },
            priority: if dataset.contains(PRINT_PRIORITY) {
                Some(PrintPriority::parse(
                    dataset.string(PRINT_PRIORITY)?.as_ref(),
                )?)
            } else {
                None
            },
            medium_type: if dataset.contains(MEDIUM_TYPE) {
                Some(dataset.string(MEDIUM_TYPE)?.into_owned())
            } else {
                None
            },
            destination: if dataset.contains(FILM_DESTINATION) {
                Some(dataset.string(FILM_DESTINATION)?.into_owned())
            } else {
                None
            },
            label: if dataset.contains(FILM_SESSION_LABEL) {
                Some(dataset.string(FILM_SESSION_LABEL)?.into_owned())
            } else {
                None
            },
            memory_allocation: if dataset.contains(MEMORY_ALLOCATION) {
                Some(parse_u16(
                    dataset.string(MEMORY_ALLOCATION)?.as_ref(),
                    "memory allocation",
                )?)
            } else {
                None
            },
        })
    }
}

/// The attributes of a Basic Film Box, excluding the references the print flow fills in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilmBox {
    /// Image Display Format (2010,0010), such as `STANDARD\1,1`.
    pub image_display_format: String,
    /// Film Orientation (2010,0040).
    pub orientation: Option<FilmOrientation>,
    /// Film Size ID (2010,0050).
    pub size_id: Option<String>,
    /// Magnification Type (2010,0060).
    pub magnification: Option<MagnificationType>,
    /// Smoothing Type (2010,0080).
    pub smoothing: Option<String>,
    /// Border Density (2010,0100).
    pub border_density: Option<String>,
    /// Empty Image Density (2010,0110).
    pub empty_image_density: Option<String>,
    /// Min Density (2010,0120).
    pub min_density: Option<u16>,
    /// Max Density (2010,0130).
    pub max_density: Option<u16>,
    /// Trim (2010,0140).
    pub trim: Option<bool>,
    /// Configuration Information (2010,0150).
    pub configuration_information: Option<String>,
}

impl FilmBox {
    /// Build the attribute list of the N-CREATE request under a film session.
    pub fn to_dataset(&self, session_uid: &str) -> Result<DataSet> {
        if self.image_display_format.is_empty() {
            return Err(Error::Dimse(
                "a Basic Film Box needs an image display format".to_owned(),
            ));
        }
        if session_uid.is_empty() {
            return Err(Error::Dimse(
                "a Basic Film Box needs a film session UID".to_owned(),
            ));
        }
        let mut set = DataSet::new();
        set.set_string(IMAGE_DISPLAY_FORMAT, Vr::St, &self.image_display_format);
        let mut session = DataSet::new();
        session.set_string(
            REFERENCED_SOP_CLASS_UID,
            Vr::Ui,
            BASIC_FILM_SESSION_SOP_CLASS,
        );
        session.set_string(REFERENCED_SOP_INSTANCE_UID, Vr::Ui, session_uid);
        set.set_sequence(REFERENCED_FILM_SESSION_SEQUENCE, vec![session]);
        if let Some(value) = self.orientation {
            set.set_string(FILM_ORIENTATION, Vr::Cs, value.code());
        }
        if let Some(value) = &self.size_id {
            set.set_string(FILM_SIZE_ID, Vr::Cs, value);
        }
        if let Some(value) = self.magnification {
            set.set_string(MAGNIFICATION_TYPE, Vr::Cs, value.code());
        }
        if let Some(value) = &self.smoothing {
            set.set_string(SMOOTHING_TYPE, Vr::Cs, value);
        }
        if let Some(value) = &self.border_density {
            set.set_string(BORDER_DENSITY, Vr::Cs, value);
        }
        if let Some(value) = &self.empty_image_density {
            set.set_string(EMPTY_IMAGE_DENSITY, Vr::Cs, value);
        }
        if let Some(value) = self.min_density {
            set.set_u16(MIN_DENSITY, value);
        }
        if let Some(value) = self.max_density {
            set.set_u16(MAX_DENSITY, value);
        }
        if let Some(value) = self.trim {
            set.set_string(TRIM, Vr::Cs, if value { "YES" } else { "NO" });
        }
        if let Some(value) = &self.configuration_information {
            set.set_string(CONFIGURATION_INFORMATION, Vr::St, value);
        }
        Ok(set)
    }

    /// Parse the attribute list of the N-CREATE request.
    pub fn from_dataset(dataset: &DataSet) -> Result<Self> {
        Ok(Self {
            image_display_format: dataset.string(IMAGE_DISPLAY_FORMAT)?.into_owned(),
            orientation: if dataset.contains(FILM_ORIENTATION) {
                Some(FilmOrientation::parse(
                    dataset.string(FILM_ORIENTATION)?.as_ref(),
                )?)
            } else {
                None
            },
            size_id: if dataset.contains(FILM_SIZE_ID) {
                Some(dataset.string(FILM_SIZE_ID)?.into_owned())
            } else {
                None
            },
            magnification: if dataset.contains(MAGNIFICATION_TYPE) {
                Some(MagnificationType::parse(
                    dataset.string(MAGNIFICATION_TYPE)?.as_ref(),
                )?)
            } else {
                None
            },
            smoothing: if dataset.contains(SMOOTHING_TYPE) {
                Some(dataset.string(SMOOTHING_TYPE)?.into_owned())
            } else {
                None
            },
            border_density: if dataset.contains(BORDER_DENSITY) {
                Some(dataset.string(BORDER_DENSITY)?.into_owned())
            } else {
                None
            },
            empty_image_density: if dataset.contains(EMPTY_IMAGE_DENSITY) {
                Some(dataset.string(EMPTY_IMAGE_DENSITY)?.into_owned())
            } else {
                None
            },
            min_density: if dataset.contains(MIN_DENSITY) {
                Some(dataset.u16(MIN_DENSITY)?)
            } else {
                None
            },
            max_density: if dataset.contains(MAX_DENSITY) {
                Some(dataset.u16(MAX_DENSITY)?)
            } else {
                None
            },
            trim: if dataset.contains(TRIM) {
                Some(dataset.string(TRIM)?.trim().eq_ignore_ascii_case("YES"))
            } else {
                None
            },
            configuration_information: if dataset.contains(CONFIGURATION_INFORMATION) {
                Some(dataset.string(CONFIGURATION_INFORMATION)?.into_owned())
            } else {
                None
            },
        })
    }
}

/// One grayscale image to place in a Basic Grayscale Image Box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrayscaleImage {
    /// Rows (0028,0010).
    pub rows: u16,
    /// Columns (0028,0011).
    pub columns: u16,
    /// Bits Allocated (0028,0100).
    pub bits_allocated: u16,
    /// Bits Stored (0028,0101).
    pub bits_stored: u16,
    /// High Bit (0028,0102).
    pub high_bit: u16,
    /// Pixel Representation (0028,0103).
    pub pixel_representation: u16,
    /// Samples per Pixel (0028,0002).
    pub samples_per_pixel: u16,
    /// Photometric Interpretation (0028,0004).
    pub photometric_interpretation: String,
    /// Pixel Data (7FE0,0010).
    pub pixel_data: Vec<u8>,
}

/// The attributes of a Basic Grayscale Image Box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrayscaleImageBox {
    /// Image Position (2020,0010).
    pub position: u16,
    /// Polarity (2020,0020).
    pub polarity: Polarity,
    /// Magnification Type (2010,0060).
    pub magnification: Option<MagnificationType>,
    /// Smoothing Type (2010,0080).
    pub smoothing: Option<String>,
    /// The image to place in the box.
    pub image: GrayscaleImage,
}

impl GrayscaleImageBox {
    /// Build the attribute list of the N-SET request.
    pub fn to_dataset(&self) -> DataSet {
        let mut set = DataSet::new();
        set.set_string(IMAGE_POSITION, Vr::Is, &self.position.to_string());
        set.set_string(POLARITY, Vr::Cs, self.polarity.code());
        if let Some(value) = self.magnification {
            set.set_string(MAGNIFICATION_TYPE, Vr::Cs, value.code());
        }
        if let Some(value) = &self.smoothing {
            set.set_string(SMOOTHING_TYPE, Vr::Cs, value);
        }
        let mut image = DataSet::new();
        image.set_u16(SAMPLES_PER_PIXEL, self.image.samples_per_pixel);
        image.set_string(
            PHOTOMETRIC_INTERPRETATION,
            Vr::Cs,
            &self.image.photometric_interpretation,
        );
        image.set_u16(ROWS, self.image.rows);
        image.set_u16(COLUMNS, self.image.columns);
        image.set_u16(BITS_ALLOCATED, self.image.bits_allocated);
        image.set_u16(BITS_STORED, self.image.bits_stored);
        image.set_u16(HIGH_BIT, self.image.high_bit);
        image.set_u16(PIXEL_REPRESENTATION, self.image.pixel_representation);
        let _ = image.set(
            PIXEL_DATA,
            Vr::Ob,
            dcm4rs::Value::from_bytes(self.image.pixel_data.clone()),
        );
        set.set_sequence(BASIC_GRAYSCALE_IMAGE_SEQUENCE, vec![image]);
        set
    }

    /// Parse the attribute list of the N-SET request.
    pub fn from_dataset(dataset: &DataSet) -> Result<Self> {
        let position = parse_u16(dataset.string(IMAGE_POSITION)?.as_ref(), "image position")?;
        let polarity = Polarity::parse(dataset.string(POLARITY)?.as_ref())?;
        let image = dataset
            .sequence(BASIC_GRAYSCALE_IMAGE_SEQUENCE)?
            .first()
            .ok_or_else(|| Error::Dimse("a Basic Grayscale Image Box needs an image".to_owned()))?;
        Ok(Self {
            position,
            polarity,
            magnification: if dataset.contains(MAGNIFICATION_TYPE) {
                Some(MagnificationType::parse(
                    dataset.string(MAGNIFICATION_TYPE)?.as_ref(),
                )?)
            } else {
                None
            },
            smoothing: if dataset.contains(SMOOTHING_TYPE) {
                Some(dataset.string(SMOOTHING_TYPE)?.into_owned())
            } else {
                None
            },
            image: GrayscaleImage {
                rows: image.u16(ROWS)?,
                columns: image.u16(COLUMNS)?,
                bits_allocated: image.u16(BITS_ALLOCATED)?,
                bits_stored: image.u16(BITS_STORED)?,
                high_bit: image.u16(HIGH_BIT)?,
                pixel_representation: image.u16(PIXEL_REPRESENTATION)?,
                samples_per_pixel: image.u16(SAMPLES_PER_PIXEL)?,
                photometric_interpretation: image.string(PHOTOMETRIC_INTERPRETATION)?.into_owned(),
                pixel_data: image.element(PIXEL_DATA)?.raw_value().to_vec(),
            },
        })
    }
}

/// Parse the image box UIDs a Basic Film Box N-CREATE-RSP returns.
pub fn image_box_uids(dataset: &DataSet) -> Result<Vec<String>> {
    if !dataset.contains(REFERENCED_IMAGE_BOX_SEQUENCE) {
        return Ok(Vec::new());
    }
    let mut uids = Vec::new();
    for item in dataset.sequence(REFERENCED_IMAGE_BOX_SEQUENCE)? {
        uids.push(item.string(REFERENCED_SOP_INSTANCE_UID)?.into_owned());
    }
    Ok(uids)
}

/// Reject a print response that is not success.
pub(crate) fn check_print_response(what: &str, response: &NResponse) -> Result<()> {
    if response.is_success() {
        Ok(())
    } else {
        Err(Error::Dimse(format!(
            "{what} failed with status 0x{:04X}",
            response.status
        )))
    }
}
