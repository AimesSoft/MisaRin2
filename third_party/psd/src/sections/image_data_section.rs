use thiserror::Error;

use crate::psd_channel::{
    rle_decompress_scanlines, undo_zip_prediction, zip_decompress, PsdChannelCompression,
    MAX_ZIP_DECOMPRESS_BYTES,
};
use crate::sections::PsdCursor;
use crate::PsdDepth;

/// Represents malformed image data
#[derive(Debug, PartialEq, Error)]
pub enum ImageDataSectionError {
    /// Invalid or unknown compression method ID
    #[error("{compression} is an invalid image data compression. Must be 0, 1, 2 or 3")]
    InvalidCompression {
        /// Raw compression value
        compression: u16,
    },

    /// Unexpected EOF while parsing image data section
    #[error("Unexpected end of file while reading image data section")]
    UnexpectedEof {},

    /// Failed to decompress ZIP stream
    #[error("Failed to decompress ZIP image data: {0}")]
    ZipDecompressError(String),
}

/// The ImageDataSection comes from the final section in the PSD/PSB that contains the
/// merged/composite planar pixel data (used as the sole Background layer when a PSD has 0 layers).
#[derive(Debug)]
pub struct ImageDataSection {
    /// The compression method for the image.
    pub(crate) compression: PsdChannelCompression,
    /// Planar channels in file order (e.g. R, G, B, [A...]; C, M, Y, K, [A...]; Gray, [A...]).
    pub(crate) channels: Vec<ChannelBytes>,
}

impl ImageDataSection {
    /// Create an ImageDataSection from the bytes in the final section of a PSD/PSB file.
    pub fn from_bytes(
        bytes: &[u8],
        depth: PsdDepth,
        psd_width: u32,
        psd_height: u32,
        channel_count: u8,
        is_psb: bool,
    ) -> Result<ImageDataSection, ImageDataSectionError> {
        let channel_count = channel_count as usize;
        if bytes.is_empty() || channel_count == 0 {
            return Ok(ImageDataSection {
                compression: PsdChannelCompression::RawData,
                channels: Vec::new(),
            });
        }

        let mut cursor = PsdCursor::new(bytes);
        let compression_raw = cursor
            .try_read_u16()
            .map_err(|_| ImageDataSectionError::UnexpectedEof {})?;
        let compression = PsdChannelCompression::new(compression_raw).ok_or(
            ImageDataSectionError::InvalidCompression {
                compression: compression_raw,
            },
        )?;

        let row_bytes = depth.row_bytes(psd_width);
        let plane_len = row_bytes.saturating_mul(psd_height as usize);

        let channels = match compression {
            PsdChannelCompression::RawData => {
                let payload = &bytes[2..];
                let mut planes = Vec::with_capacity(channel_count);
                for ch in 0..channel_count {
                    let start = ch.saturating_mul(plane_len).min(payload.len());
                    let end = start.saturating_add(plane_len).min(payload.len());
                    planes.push(ChannelBytes::RawData(payload[start..end].to_vec()));
                }
                planes
            }
            PsdChannelCompression::RleCompressed => {
                let h = psd_height as usize;
                let count_size = if is_psb { 4usize } else { 2usize };
                let mut per_channel_counts: Vec<Vec<usize>> = Vec::with_capacity(channel_count);
                let mut per_channel_totals: Vec<usize> = Vec::with_capacity(channel_count);

                for _ in 0..channel_count {
                    let max_rows = cursor.remaining() / count_size;
                    let mut counts = Vec::with_capacity(h.min(max_rows));
                    let mut total: usize = 0;
                    for _ in 0..h {
                        let count = if is_psb {
                            cursor
                                .try_read_u32()
                                .map_err(|_| ImageDataSectionError::UnexpectedEof {})?
                                as usize
                        } else {
                            cursor
                                .try_read_u16()
                                .map_err(|_| ImageDataSectionError::UnexpectedEof {})?
                                as usize
                        };
                        total = total.saturating_add(count);
                        counts.push(count);
                    }
                    per_channel_counts.push(counts);
                    per_channel_totals.push(total);
                }

                let mut offset = cursor.position() as usize;
                let mut planes = Vec::with_capacity(channel_count);
                for (counts, total) in per_channel_counts
                    .into_iter()
                    .zip(per_channel_totals.into_iter())
                {
                    let start = offset.min(bytes.len());
                    let end = start.saturating_add(total).min(bytes.len());
                    planes.push(ChannelBytes::RleCompressed {
                        data: bytes[start..end].to_vec(),
                        scanline_lengths: counts,
                    });
                    offset = end;
                }
                planes
            }
            PsdChannelCompression::ZipWithoutPrediction
            | PsdChannelCompression::ZipWithPrediction => {
                let payload = &bytes[2..];
                let expected_total_len = plane_len.saturating_mul(channel_count);
                let max_output_bytes = expected_total_len
                    .saturating_add(4096)
                    .min(MAX_ZIP_DECOMPRESS_BYTES);
                let mut decompressed = zip_decompress(payload, max_output_bytes)
                    .map_err(ImageDataSectionError::ZipDecompressError)?;
                let mut planes = Vec::with_capacity(channel_count);
                let is_pred = compression == PsdChannelCompression::ZipWithPrediction;
                for ch in 0..channel_count {
                    let start = ch.saturating_mul(plane_len).min(decompressed.len());
                    let end = start.saturating_add(plane_len).min(decompressed.len());
                    let mut plane = decompressed[start..end].to_vec();
                    if is_pred {
                        undo_zip_prediction(&mut plane, psd_width, psd_height, depth);
                    }
                    planes.push(ChannelBytes::RawData(plane));
                }
                decompressed.clear();
                planes
            }
        };

        Ok(ImageDataSection {
            compression,
            channels,
        })
    }

    /// Number of decoded planar channels in this image data section.
    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }

    /// Get the decompressed native-depth bytes for planar channel `index`.
    pub fn channel_bytes(&self, index: usize) -> Option<Vec<u8>> {
        self.channels.get(index).map(ChannelBytes::decompress)
    }
}

#[derive(Debug, Clone)]
pub enum ChannelBytes {
    RawData(Vec<u8>),
    RleCompressed {
        data: Vec<u8>,
        scanline_lengths: Vec<usize>,
    },
    ZipWithoutPrediction {
        data: Vec<u8>,
        expected_len: usize,
    },
    ZipWithPrediction {
        data: Vec<u8>,
        width: u32,
        height: u32,
        depth: PsdDepth,
    },
}

impl ChannelBytes {
    /// Compression type of this channel payload.
    pub fn compression(&self) -> PsdChannelCompression {
        match self {
            ChannelBytes::RawData(_) => PsdChannelCompression::RawData,
            ChannelBytes::RleCompressed { .. } => PsdChannelCompression::RleCompressed,
            ChannelBytes::ZipWithoutPrediction { .. } => {
                PsdChannelCompression::ZipWithoutPrediction
            }
            ChannelBytes::ZipWithPrediction { .. } => PsdChannelCompression::ZipWithPrediction,
        }
    }

    /// Decompress this channel into native-depth raw planar bytes.
    pub fn decompress(&self) -> Vec<u8> {
        match self {
            ChannelBytes::RawData(data) => data.clone(),
            ChannelBytes::RleCompressed {
                data,
                scanline_lengths,
            } => rle_decompress_scanlines(data, scanline_lengths),
            ChannelBytes::ZipWithoutPrediction { data, expected_len } => {
                let max_output_bytes = expected_len
                    .saturating_add(64)
                    .min(MAX_ZIP_DECOMPRESS_BYTES);
                zip_decompress(data, max_output_bytes).unwrap_or_default()
            }
            ChannelBytes::ZipWithPrediction {
                data,
                width,
                height,
                depth,
            } => {
                let expected_len = depth.row_bytes(*width).saturating_mul(*height as usize);
                let max_output_bytes = expected_len
                    .saturating_add(64)
                    .min(MAX_ZIP_DECOMPRESS_BYTES);
                let mut out = zip_decompress(data, max_output_bytes).unwrap_or_default();
                undo_zip_prediction(&mut out, *width, *height, *depth);
                out
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rle_image_data_malformed_huge_height_returns_eof_without_oom() {
        // Compression = 1 (RLE), only 4 trailing bytes, yet header claims height = u32::MAX.
        let bytes = [0x00, 0x01, 0x00, 0x00, 0x00, 0x00];
        let err = ImageDataSection::from_bytes(&bytes, PsdDepth::Eight, 1, u32::MAX, 3, true)
            .expect_err("truncated RLE scanline table must fail with UnexpectedEof");
        assert_eq!(err, ImageDataSectionError::UnexpectedEof {});
    }
}
