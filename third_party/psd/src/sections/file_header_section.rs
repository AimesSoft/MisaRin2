use crate::sections::PsdCursor;
use thiserror::Error;

/// Bytes representing the string "8BPS".
pub const EXPECTED_PSD_SIGNATURE: [u8; 4] = [56, 66, 80, 83];
/// Bytes representing PSD version 1
const EXPECTED_PSD_VERSION: [u8; 2] = [0, 1];
/// Bytes representing PSB version 2
const EXPECTED_PSB_VERSION: [u8; 2] = [0, 2];
/// Bytes representing the Reserved section of the header
const EXPECTED_RESERVED: [u8; 6] = [0; 6];

/// The FileHeaderSection comes from the first 26 bytes in the PSD/PSB file.
#[derive(Debug)]
pub struct FileHeaderSection {
    pub(crate) version: PsdVersion,
    pub(crate) channel_count: ChannelCount,
    pub(crate) width: PsdWidth,
    pub(crate) height: PsdHeight,
    pub(crate) depth: PsdDepth,
    pub(crate) color_mode: ColorMode,
}

/// Represents a malformed file section header
#[derive(Debug, PartialEq, Error)]
pub enum FileHeaderSectionError {
    #[error("A file section header is comprised of 26 bytes, you provided {length} bytes.")]
    IncorrectLength { length: usize },
    #[error(
        r#"The first four bytes (indices 0-3) of a PSD must always equal [56, 66, 80, 83],
         which in string form is '8BPS'."#
    )]
    InvalidSignature {},
    #[error(
        r#"Bytes 5 and 6 (indices 4-5) must be [0, 1] (PSD) or [0, 2] (PSB)."#
    )]
    InvalidVersion {},
    #[error(r#"Bytes 7-12 (indices 6-11) must be zeroes"#)]
    InvalidReserved {},
    #[error("Invalid channel count: {channel_count}. Must be 1 <= channel count <= 56")]
    ChannelCountOutOfRange { channel_count: u8 },
    #[error("Invalid width: {width}. Must be within valid PSD/PSB range")]
    WidthOutOfRange { width: u32 },
    #[error("Invalid height: {height}. Must be within valid PSD/PSB range")]
    HeightOutOfRange { height: u32 },
    #[error("Depth {depth} is invalid. Must be 1, 8, 16 or 32")]
    InvalidDepth { depth: u8 },
    #[error("Invalid color mode {color_mode}. Must be 0, 1, 2, 3, 4, 7, 8 or 9")]
    InvalidColorMode { color_mode: u8 },
    #[error("Unexpected end of file while reading PSD/PSB major sections")]
    UnexpectedEof {},
}

impl FileHeaderSection {
    /// Create a FileHeaderSection from the first 26 bytes of a PSD/PSB
    pub fn from_bytes(bytes: &[u8]) -> Result<FileHeaderSection, FileHeaderSectionError> {
        let mut cursor = PsdCursor::new(bytes);

        // File header section must be 26 bytes long
        if bytes.len() != 26 {
            return Err(FileHeaderSectionError::IncorrectLength {
                length: bytes.len(),
            });
        }

        // First four bytes must be '8BPS'
        let signature = cursor
            .try_read_4()
            .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
        if signature != EXPECTED_PSD_SIGNATURE {
            return Err(FileHeaderSectionError::InvalidSignature {});
        }

        // The next 2 bytes represent the version (1 = PSD, 2 = PSB)
        let version_bytes = cursor
            .try_read_2()
            .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
        let version = if version_bytes == EXPECTED_PSD_VERSION {
            PsdVersion::One
        } else if version_bytes == EXPECTED_PSB_VERSION {
            PsdVersion::Two
        } else {
            return Err(FileHeaderSectionError::InvalidVersion {});
        };
        let is_psb = version == PsdVersion::Two;

        // The next 6 bytes are reserved and should always be 0
        let reserved = cursor
            .try_read_6()
            .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
        if reserved != EXPECTED_RESERVED {
            return Err(FileHeaderSectionError::InvalidReserved {});
        }

        // The next 2 bytes represent the channel count
        let channel_count_u16 = cursor
            .try_read_u16()
            .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
        let channel_count_u8 = channel_count_u16.min(u8::MAX as u16) as u8;
        let channel_count = ChannelCount::new(channel_count_u8).ok_or(
            FileHeaderSectionError::ChannelCountOutOfRange {
                channel_count: channel_count_u8,
            },
        )?;

        // 4 bytes for the height
        let height = cursor
            .try_read_u32()
            .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
        let height = PsdHeight::new_for_version(height, is_psb)
            .ok_or(FileHeaderSectionError::HeightOutOfRange { height })?;

        // 4 bytes for the width
        let width = cursor
            .try_read_u32()
            .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
        let width = PsdWidth::new_for_version(width, is_psb)
            .ok_or(FileHeaderSectionError::WidthOutOfRange { width })?;

        // 2 bytes for depth
        let depth_u16 = cursor
            .try_read_u16()
            .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
        let depth_u8 = depth_u16.min(u8::MAX as u16) as u8;
        let depth =
            PsdDepth::new(depth_u8).ok_or(FileHeaderSectionError::InvalidDepth { depth: depth_u8 })?;

        // 2 bytes for color mode
        let color_mode_u16 = cursor
            .try_read_u16()
            .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
        let color_mode_u8 = color_mode_u16.min(u8::MAX as u16) as u8;
        let color_mode = ColorMode::new(color_mode_u8).ok_or(
            FileHeaderSectionError::InvalidColorMode {
                color_mode: color_mode_u8,
            },
        )?;

        Ok(FileHeaderSection {
            version,
            channel_count,
            width,
            height,
            depth,
            color_mode,
        })
    }

    /// Returns true if this file is a PSB (version 2)
    pub fn is_psb(&self) -> bool {
        self.version == PsdVersion::Two
    }
}

/// PSD/PSB file format version.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum PsdVersion {
    /// Regular PSD (version 1)
    One,
    /// Large Document Format PSB (version 2)
    Two,
}

/// The number of channels in the image, including any alpha channels. Supported range is 1 to 56.
#[derive(Debug, Clone, Copy)]
pub struct ChannelCount(u8);

impl ChannelCount {
    /// Create a new ChannelCount
    pub fn new(channel_count: u8) -> Option<ChannelCount> {
        if channel_count < 1 || channel_count > 56 {
            return None;
        }

        Some(ChannelCount(channel_count))
    }

    /// Return the channel count
    pub fn count(&self) -> u8 {
        self.0
    }
}

/// The height of the image in pixels. Supported range is 1 to 30,000 (PSB max of 300,000).
#[derive(Debug, Clone, Copy)]
pub struct PsdHeight(pub(crate) u32);

impl PsdHeight {
    /// Create a new PsdHeight for PSD or PSB
    pub fn new_for_version(height: u32, is_psb: bool) -> Option<PsdHeight> {
        let max_dim = if is_psb { 300_000 } else { 30_000 };
        if height < 1 || height > max_dim {
            return None;
        }

        Some(PsdHeight(height))
    }
}

/// The width of the image in pixels. Supported range is 1 to 30,000 (PSB max of 300,000).
#[derive(Debug, Clone, Copy)]
pub struct PsdWidth(pub(crate) u32);

impl PsdWidth {
    /// Create a new PsdWidth for PSD or PSB
    pub fn new_for_version(width: u32, is_psb: bool) -> Option<PsdWidth> {
        let max_dim = if is_psb { 300_000 } else { 30_000 };
        if width < 1 || width > max_dim {
            return None;
        }

        Some(PsdWidth(width))
    }
}

/// Depth: the number of bits per channel. Supported values are 1, 8, 16 and 32.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum PsdDepth {
    One = 1,
    Eight = 8,
    Sixteen = 16,
    ThirtyTwo = 32,
}

impl PsdDepth {
    /// Create a new PsdDepth
    pub fn new(depth: u8) -> Option<PsdDepth> {
        match depth {
            1 => Some(PsdDepth::One),
            8 => Some(PsdDepth::Eight),
            16 => Some(PsdDepth::Sixteen),
            32 => Some(PsdDepth::ThirtyTwo),
            _ => None,
        }
    }

    /// Number of bytes per scanline of `width` pixels for a single channel at this depth.
    pub fn row_bytes(self, width: u32) -> usize {
        let w = width as usize;
        match self {
            PsdDepth::One => (w + 7) / 8,
            PsdDepth::Eight => w,
            PsdDepth::Sixteen => w.saturating_mul(2),
            PsdDepth::ThirtyTwo => w.saturating_mul(4),
        }
    }
}

/// The color mode of the file. Supported values are:
/// Bitmap = 0; Grayscale = 1; Indexed = 2; RGB = 3; CMYK = 4; Multichannel = 7; Duotone = 8; Lab = 9.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum ColorMode {
    Bitmap = 0,
    Grayscale = 1,
    Indexed = 2,
    Rgb = 3,
    Cmyk = 4,
    Multichannel = 7,
    Duotone = 8,
    Lab = 9,
}

impl ColorMode {
    /// Create a new ColorMode
    pub fn new(color_mode: u8) -> Option<ColorMode> {
        match color_mode {
            0 => Some(ColorMode::Bitmap),
            1 => Some(ColorMode::Grayscale),
            2 => Some(ColorMode::Indexed),
            3 => Some(ColorMode::Rgb),
            4 => Some(ColorMode::Cmyk),
            7 => Some(ColorMode::Multichannel),
            8 => Some(ColorMode::Duotone),
            9 => Some(ColorMode::Lab),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_channel_count() {
        for channel_count in 1..=56 {
            assert!(ChannelCount::new(channel_count).is_some());
        }
    }

    #[test]
    fn invalid_channel_count() {
        assert!(ChannelCount::new(0).is_none());
        assert!(ChannelCount::new(57).is_none());
    }

    #[test]
    fn incorrect_file_header_section_length() {
        let too_short = [0; 25];

        match error_from_bytes(&too_short) {
            FileHeaderSectionError::IncorrectLength { length } => assert_eq!(length, 25),
            _ => panic!("Should have returned incorrect length error"),
        };
    }

    #[test]
    fn first_four_bytes_incorrect() {
        let bytes = make_bytes();

        let error = error_from_bytes(&bytes);

        match error {
            FileHeaderSectionError::InvalidSignature {} => {}
            _ => panic!("Should have returned invalid signature error"),
        };
    }

    #[test]
    fn version_incorrect() {
        let mut bytes = make_bytes();
        bytes[0..4].copy_from_slice(&EXPECTED_PSD_SIGNATURE);

        match error_from_bytes(&bytes) {
            FileHeaderSectionError::InvalidVersion {} => {}
            _ => panic!("Should have returned invalid version error"),
        };
    }

    #[test]
    fn invalid_reserved_section() {
        let mut bytes = make_bytes();
        bytes[0..4].copy_from_slice(&EXPECTED_PSD_SIGNATURE);
        bytes[4..6].copy_from_slice(&EXPECTED_PSD_VERSION);

        match error_from_bytes(&bytes) {
            FileHeaderSectionError::InvalidReserved {} => {}
            _ => panic!("Should have returned reserved section error"),
        };
    }

    #[test]
    fn psb_version_accepted() {
        let mut bytes = [0u8; 26];
        bytes[0..4].copy_from_slice(&EXPECTED_PSD_SIGNATURE);
        bytes[4..6].copy_from_slice(&EXPECTED_PSB_VERSION);
        // channel_count = 3
        bytes[12..14].copy_from_slice(&3u16.to_be_bytes());
        // height = 40000 (allowed in PSB)
        bytes[14..18].copy_from_slice(&40_000u32.to_be_bytes());
        // width = 50000 (allowed in PSB)
        bytes[18..22].copy_from_slice(&50_000u32.to_be_bytes());
        // depth = 16
        bytes[22..24].copy_from_slice(&16u16.to_be_bytes());
        // color mode = RGB (3)
        bytes[24..26].copy_from_slice(&3u16.to_be_bytes());

        let header = FileHeaderSection::from_bytes(&bytes).expect("valid PSB header");
        assert!(header.is_psb());
        assert_eq!(header.width.0, 50_000);
        assert_eq!(header.height.0, 40_000);
    }

    fn error_from_bytes(bytes: &[u8]) -> FileHeaderSectionError {
        FileHeaderSection::from_bytes(&bytes).expect_err("error")
    }

    fn make_bytes() -> [u8; 26] {
        let mut bytes = [0; 26];
        for i in 0..26 {
            bytes[i] = i as u8;
        }

        bytes
    }
}
