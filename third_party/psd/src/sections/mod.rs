use std::convert::TryFrom;
use std::io::Cursor;

use thiserror::Error;

use self::file_header_section::{FileHeaderSectionError, EXPECTED_PSD_SIGNATURE};

/// The length of the entire file header section
const FILE_HEADER_SECTION_LEN: usize = 26;

pub mod file_header_section;
pub mod image_data_section;
pub mod image_resources_section;
pub mod layer_and_mask_information_section;

/// Error returned when a cursor read exceeds the available byte slice.
#[derive(Debug, PartialEq, Eq, Clone, Error)]
pub enum CursorError {
    /// Attempted to read or seek past the end of the buffer.
    #[error("Unexpected end of PSD data: needed {needed} bytes, only {remaining} remaining")]
    UnexpectedEof {
        /// Number of bytes requested.
        needed: usize,
        /// Number of bytes remaining in the slice.
        remaining: usize,
    },
}

/// References to the different major sections of a PSD/PSB file
#[derive(Debug)]
pub struct MajorSections<'a> {
    pub(crate) is_psb: bool,
    pub(crate) file_header: &'a [u8],
    /// Raw Color Mode Data payload (excluding the 4-byte length header).
    pub(crate) color_mode_data: &'a [u8],
    pub(crate) image_resources: &'a [u8],
    pub(crate) layer_and_mask: &'a [u8],
    pub(crate) image_data: &'a [u8],
}

impl<'a> MajorSections<'a> {
    /// Given the bytes of a PSD/PSB file, return the slices that correspond to each
    /// of the five major sections.
    pub fn from_bytes(bytes: &'a [u8]) -> Result<MajorSections<'a>, FileHeaderSectionError> {
        // File header section must be 26 bytes long.
        if bytes.len() < FILE_HEADER_SECTION_LEN {
            return Err(FileHeaderSectionError::IncorrectLength {
                length: bytes.len(),
            });
        }

        let mut cursor = PsdCursor::new(bytes);

        // First four bytes must be '8BPS'
        let signature =
            cursor
                .try_peek_4()
                .map_err(|_| FileHeaderSectionError::IncorrectLength {
                    length: bytes.len(),
                })?;
        if signature != EXPECTED_PSD_SIGNATURE {
            return Err(FileHeaderSectionError::InvalidSignature {});
        }

        // Version (bytes 4..6): 1 = PSD, 2 = PSB
        let version = u16::from_be_bytes([bytes[4], bytes[5]]);
        let is_psb = match version {
            1 => false,
            2 => true,
            _ => return Err(FileHeaderSectionError::InvalidVersion {}),
        };

        // File Header Section
        let file_header = &bytes[0..FILE_HEADER_SECTION_LEN];
        cursor.try_read(FILE_HEADER_SECTION_LEN).map_err(|_| {
            FileHeaderSectionError::IncorrectLength {
                length: bytes.len(),
            }
        })?;

        // Color Mode Data section: always 4-byte length (PSD and PSB)
        let (color_start, color_end) = read_major_section_start_end(&mut cursor, false)?;
        let color_mode_data = if color_end >= color_start + 4 {
            &bytes[color_start + 4..color_end]
        } else {
            &[]
        };

        // Image Resources section: always 4-byte length (PSD and PSB)
        let (img_res_start, img_res_end) = read_major_section_start_end(&mut cursor, false)?;

        // Layer and Mask Information section: 4-byte length in PSD, 8-byte length in PSB
        let (layer_mask_start, layer_mask_end) = read_major_section_start_end(&mut cursor, is_psb)?;

        // The remaining bytes are the image data section.
        let pos = (cursor.position() as usize).min(bytes.len());
        let image_data = &bytes[pos..];

        Ok(MajorSections {
            is_psb,
            file_header,
            color_mode_data,
            image_resources: &bytes[img_res_start..img_res_end],
            layer_and_mask: &bytes[layer_mask_start..layer_mask_end],
            image_data,
        })
    }
}

/// Get the start and end indices of a major section (including its length field).
fn read_major_section_start_end(
    cursor: &mut PsdCursor,
    len_64: bool,
) -> Result<(usize, usize), FileHeaderSectionError> {
    let start = cursor.position() as usize;
    let data_len = cursor
        .try_read_length(len_64)
        .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
    let data_len =
        usize::try_from(data_len).map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
    cursor
        .try_read(data_len)
        .map_err(|_| FileHeaderSectionError::UnexpectedEof {})?;
    let end = cursor.position() as usize;

    Ok((start, end))
}

/// A Cursor wrapping bytes from a PSD/PSB file.
///
/// Provides bounds-checked methods for parsing PSD bytes without panicking.
pub(crate) struct PsdCursor<'a> {
    cursor: Cursor<&'a [u8]>,
}

impl<'a> PsdCursor<'a> {
    /// Create a new PsdCursor
    pub fn new(bytes: &'a [u8]) -> PsdCursor<'a> {
        PsdCursor {
            cursor: Cursor::new(bytes),
        }
    }

    /// Total length of the underlying byte slice
    pub fn len(&self) -> usize {
        self.cursor.get_ref().len()
    }

    /// Remaining unread bytes in the cursor
    pub fn remaining(&self) -> usize {
        self.len().saturating_sub(self.cursor.position() as usize)
    }

    /// Get the cursor's position
    pub fn position(&self) -> u64 {
        self.cursor.position()
    }

    /// Seek to an absolute position within the underlying slice
    pub fn try_seek(&mut self, pos: u64) -> Result<(), CursorError> {
        let pos_usize = usize::try_from(pos).map_err(|_| CursorError::UnexpectedEof {
            needed: usize::MAX,
            remaining: self.remaining(),
        })?;
        if pos_usize > self.len() {
            return Err(CursorError::UnexpectedEof {
                needed: pos_usize.saturating_sub(self.cursor.position() as usize),
                remaining: self.remaining(),
            });
        }
        self.cursor.set_position(pos);
        Ok(())
    }

    /// Get the underlying bytes in the cursor
    pub fn get_ref(&self) -> &'a [u8] {
        self.cursor.get_ref()
    }

    /// Advance the cursor by `count` bytes and return those bytes (bounds-checked)
    pub fn try_read(&mut self, count: usize) -> Result<&'a [u8], CursorError> {
        let buf = *self.cursor.get_ref();
        let start = self.cursor.position() as usize;
        let end = start.checked_add(count).ok_or(CursorError::UnexpectedEof {
            needed: count,
            remaining: buf.len().saturating_sub(start),
        })?;
        if end > buf.len() {
            return Err(CursorError::UnexpectedEof {
                needed: count,
                remaining: buf.len().saturating_sub(start),
            });
        }
        self.cursor.set_position(end as u64);
        Ok(&buf[start..end])
    }

    /// Peek `count` bytes without moving the cursor (bounds-checked)
    pub fn try_peek(&self, count: usize) -> Result<&'a [u8], CursorError> {
        let buf = *self.cursor.get_ref();
        let start = self.cursor.position() as usize;
        let end = start.checked_add(count).ok_or(CursorError::UnexpectedEof {
            needed: count,
            remaining: buf.len().saturating_sub(start),
        })?;
        if end > buf.len() {
            return Err(CursorError::UnexpectedEof {
                needed: count,
                remaining: buf.len().saturating_sub(start),
            });
        }
        Ok(&buf[start..end])
    }

    /// Peek at the next four bytes (bounds-checked)
    pub fn try_peek_4(&self) -> Result<&'a [u8], CursorError> {
        self.try_peek(4)
    }

    /// Peek at the next 4 bytes as a big-endian u32 (bounds-checked)
    pub fn try_peek_u32(&self) -> Result<u32, CursorError> {
        let bytes = self.try_peek_4()?;
        Ok(u32_from_be_bytes(bytes))
    }

    /// Read 1 byte slice
    pub fn try_read_1(&mut self) -> Result<&'a [u8], CursorError> {
        self.try_read(1)
    }

    /// Read 2 byte slice
    pub fn try_read_2(&mut self) -> Result<&'a [u8], CursorError> {
        self.try_read(2)
    }

    /// Read 4 byte slice
    pub fn try_read_4(&mut self) -> Result<&'a [u8], CursorError> {
        self.try_read(4)
    }

    /// Read 6 byte slice
    pub fn try_read_6(&mut self) -> Result<&'a [u8], CursorError> {
        self.try_read(6)
    }

    /// Read 8 byte slice
    pub fn try_read_8(&mut self) -> Result<&'a [u8], CursorError> {
        self.try_read(8)
    }

    /// Read 1 byte as a u8
    pub fn try_read_u8(&mut self) -> Result<u8, CursorError> {
        Ok(self.try_read_1()?[0])
    }

    /// Read 2 bytes as a u16
    pub fn try_read_u16(&mut self) -> Result<u16, CursorError> {
        let bytes = self.try_read_2()?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    /// Read 2 bytes as an i16
    pub fn try_read_i16(&mut self) -> Result<i16, CursorError> {
        let bytes = self.try_read_2()?;
        Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
    }

    /// Read 4 bytes as a u32
    pub fn try_read_u32(&mut self) -> Result<u32, CursorError> {
        let bytes = self.try_read_4()?;
        Ok(u32_from_be_bytes(bytes))
    }

    /// Read 4 bytes as an i32
    pub fn try_read_i32(&mut self) -> Result<i32, CursorError> {
        let bytes = self.try_read_4()?;
        Ok(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// Read 8 bytes as a u64
    pub fn try_read_u64(&mut self) -> Result<u64, CursorError> {
        let bytes = self.try_read_8()?;
        let mut array = [0u8; 8];
        array.copy_from_slice(bytes);
        Ok(u64::from_be_bytes(array))
    }

    /// Read 8 bytes as an i64
    pub fn try_read_i64(&mut self) -> Result<i64, CursorError> {
        let bytes = self.try_read_8()?;
        let mut array = [0u8; 8];
        array.copy_from_slice(bytes);
        Ok(i64::from_be_bytes(array))
    }

    /// Read 8 bytes as an f64
    pub fn try_read_f64(&mut self) -> Result<f64, CursorError> {
        let bytes = self.try_read_8()?;
        let mut array = [0u8; 8];
        array.copy_from_slice(bytes);
        Ok(f64::from_be_bytes(array))
    }

    /// Read a 4-byte (PSD) or 8-byte (PSB) length field
    pub fn try_read_length(&mut self, len_64: bool) -> Result<u64, CursorError> {
        if len_64 {
            self.try_read_u64()
        } else {
            Ok(self.try_read_u32()? as u64)
        }
    }

    /// Reads 'Unicode string' padded to 4 bytes
    pub fn try_read_unicode_string(&mut self) -> Result<String, CursorError> {
        self.try_read_unicode_string_padding(4)
    }

    /// Reads 'Unicode string' using specified padding (lossy UTF-16, no panic)
    pub fn try_read_unicode_string_padding(
        &mut self,
        padding: usize,
    ) -> Result<String, CursorError> {
        let length = self.try_read_u32()? as usize;
        let length_bytes = length.checked_mul(2).ok_or(CursorError::UnexpectedEof {
            needed: usize::MAX,
            remaining: self.remaining(),
        })?;

        let data = self.try_read(length_bytes)?;
        let utf16 = u8_slice_to_u16(data);
        let result = String::from_utf16_lossy(&utf16)
            .trim_end_matches('\0')
            .to_string();

        if padding > 1 {
            let total = 4usize.saturating_add(length_bytes);
            let remainder = total % padding;
            if remainder > 0 {
                let to_read = padding - remainder;
                let _ = self.try_read(to_read)?;
            }
        }

        Ok(result)
    }

    /// Reads 'Pascal string' padded to make the total size even
    pub fn try_read_pascal_string(&mut self) -> Result<String, CursorError> {
        self.try_read_pascal_string_padded(2)
    }

    /// Reads 'Pascal string' padded to a multiple of `divisor` bytes
    pub fn try_read_pascal_string_padded(&mut self, divisor: usize) -> Result<String, CursorError> {
        let len = self.try_read_u8()? as usize;
        let data = self.try_read(len)?;
        let result = String::from_utf8_lossy(data).into_owned();

        if divisor > 1 {
            let total = len + 1;
            let rem = total % divisor;
            if rem > 0 {
                let _ = self.try_read(divisor - rem)?;
            }
        }

        Ok(result)
    }
}

fn u8_slice_to_u16(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks_exact(2)
        .map(|a| u16::from_be_bytes([a[0], a[1]]))
        .collect()
}

fn u32_from_be_bytes(bytes: &[u8]) -> u32 {
    let mut array = [0; 4];
    array.copy_from_slice(bytes);

    u32::from_be_bytes(array)
}
