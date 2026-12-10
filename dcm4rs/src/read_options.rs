//! Options that relax reading for files that do not follow the standard.
//!
//! The defaults keep the strict reading this crate has always done: a malformed encoding is an
//! error, not something to paper over. Every relaxation has to be asked for, so a file that
//! breaks the standard never slips through unnoticed.

use crate::transfer_syntax::TransferSyntax;

/// Reading behaviour for files written by implementations that depart from the standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadOptions {
    /// Read an undefined length on an element whose VR is neither a sequence nor a byte value by
    /// scanning forward to its item delimiter, as pydicom does.
    ///
    /// PS3.5 only allows an undefined length on `SQ`, `UN`, `OB` and `OW`. Some writers put it
    /// on other VRs anyway and end the value with an item delimiter; without this option the
    /// parser reports [`InvalidData`](crate::Error::InvalidData), because the length is the only
    /// bound the encoding gives. The bytes before the delimiter become the value, which is what
    /// pydicom's `read_undefined_length_value` does.
    pub lenient_undefined_length: bool,

    /// Leave the values of elements at least this many bytes long out of the data set.
    ///
    /// Zero, the default, reads every value. A larger value matches pydicom's `defer_size`: the
    /// element is recorded by [`crate::DicomFile::deferred_elements`] and its tag stays out of
    /// the data set until [`crate::DicomFile::load_element`] reads it back from the file. Only a
    /// source that can be read again — the bytes passed to `read`, or the path passed to
    /// `read_file` — can defer.
    ///
    /// Deferring Pixel Data is what makes [`crate::DicomFile::iter_frames`] stream: with it, each
    /// native frame is read from the source when it is asked for instead of holding the samples
    /// all at once.
    pub defer_size: usize,

    /// Stop reading after this many nested sequence items.
    ///
    /// The limit bounds the parser's recursion: a crafted stream of sequences nested thousands
    /// of items deep would otherwise exhaust the stack. 128 is far beyond the nesting the
    /// standard uses in practice. Zero disables the limit.
    pub max_sequence_depth: usize,

    /// Refuse to inflate a deflated data set beyond this many bytes.
    ///
    /// A DEFLATE stream can expand far beyond its compressed size, so a small file can demand
    /// an enormous allocation before it is even parsed. One GiB is well above the data sets the
    /// deflated transfer syntax is used for in practice; [`usize::MAX`] disables the limit for a
    /// source you trust.
    pub max_inflated_size: usize,

    /// Refuse to buffer a byte stream larger than this many bytes.
    ///
    /// [`DicomFile::read_from`](crate::DicomFile::read_from) keeps the whole stream in memory
    /// before parsing it, so a network peer could otherwise make it allocate without bound. One
    /// GiB is well above the files usually held in memory; [`usize::MAX`] disables the limit.
    pub max_stream_size: usize,

    /// Refuse to decode a frame whose samples would occupy more than this many bytes.
    ///
    /// Rows and Columns are 16-bit and a frame may declare four samples per pixel, so a crafted
    /// data set can describe a frame far beyond any reasonable allocation. The limit is checked
    /// against the descriptor before a codec allocates its output. One GiB is well above the
    /// frames used in practice; [`usize::MAX`] disables the limit.
    pub max_decoded_frame_size: usize,

    /// Read a byte stream that carries no Part 10 preamble and `DICM` prefix as a bare data set,
    /// the way pydicom's `dcmread(..., force=True)` does.
    ///
    /// The bytes are parsed whole with [`assumed_syntax`](Self::assumed_syntax), and the file
    /// meta of the result carries only `(0002,0010)`, so encoding the file again produces the
    /// part 10 wrapper it was missing. A stream that does carry the prefix is read normally.
    pub no_preamble: bool,

    /// The transfer syntax [`no_preamble`](Self::no_preamble) assumes, since a bare data set
    /// gives no way to tell. The default is Implicit VR Little Endian, what pydicom assumes.
    pub assumed_syntax: TransferSyntax,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            lenient_undefined_length: false,
            defer_size: 0,
            max_sequence_depth: 128,
            max_inflated_size: 1 << 30,
            max_stream_size: 1 << 30,
            max_decoded_frame_size: 1 << 30,
            no_preamble: false,
            assumed_syntax: TransferSyntax::ImplicitVrLittleEndian,
        }
    }
}
