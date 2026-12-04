use std::io::Read;

use flate2::read::ZlibDecoder;
use thiserror::Error;

use crate::sections::file_header_section::PsdDepth;
use crate::sections::image_data_section::ChannelBytes;

pub trait IntoRgba {
    /// Given an index of a pixel in the current rectangle
    /// (top left is 0.. to the right of that is 1.. etc) return the index of that pixel in the
    /// RGBA image that will be generated.
    fn rgba_idx(&self, idx: usize) -> Option<usize>;

    /// The first channel
    fn red(&self) -> Option<&ChannelBytes>;

    /// The second channel
    fn green(&self) -> Option<&ChannelBytes>;

    /// The third channel
    fn blue(&self) -> Option<&ChannelBytes>;

    /// The fourth channel
    fn alpha(&self) -> Option<&ChannelBytes>;

    /// The width of the PSD
    fn psd_width(&self) -> u32;

    /// The height of the PSD
    fn psd_height(&self) -> u32;

    fn generate_rgba(&self) -> Vec<u8> {
        let rgba_len = (self.psd_width() as usize)
            .saturating_mul(self.psd_height() as usize)
            .saturating_mul(4);
        let mut rgba = vec![0u8; rgba_len];

        let Some(red) = self.red() else {
            return rgba;
        };
        let green = self.green();
        let blue = self.blue();
        let alpha = self.alpha();

        use crate::psd_channel::PsdChannelKind::*;

        self.insert_channel_bytes(&mut rgba, Red, red);

        if let Some(green) = green {
            self.insert_channel_bytes(&mut rgba, Green, green);
        } else {
            self.insert_channel_bytes(&mut rgba, Green, red);
        }

        if let Some(blue) = blue {
            self.insert_channel_bytes(&mut rgba, Blue, blue);
        } else {
            self.insert_channel_bytes(&mut rgba, Blue, red);
        }

        if let Some(alpha_channel) = alpha {
            self.insert_channel_bytes(&mut rgba, TransparencyMask, alpha_channel);
        } else {
            for idx in 0..rgba_len / 4 {
                rgba[idx * 4 + 3] = 255;
            }
        }

        rgba
    }

    fn insert_channel_bytes(
        &self,
        rgba: &mut Vec<u8>,
        channel_kind: PsdChannelKind,
        channel_bytes: &ChannelBytes,
    ) {
        let Ok(offset) = channel_kind.rgba_offset() else {
            return;
        };
        let decompressed = channel_bytes.decompress();
        for (idx, byte) in decompressed.iter().enumerate() {
            if let Some(rgba_idx) = self.rgba_idx(idx) {
                if let Some(dst) = rgba.get_mut(rgba_idx * 4 + offset) {
                    *dst = *byte;
                }
            }
        }
    }
}

/// PackBits RLE decompress a single contiguous stream (bounds-checked, never panics).
pub(crate) fn rle_decompress_stream(bytes: &[u8]) -> Vec<u8> {
    let mut decompressed: Vec<u8> = Vec::with_capacity(bytes.len());
    rle_decompress_into(bytes, &mut decompressed);
    decompressed
}

/// PackBits RLE decompress scanline-by-scanline using per-row compressed byte counts.
///
/// If `scanline_lengths` is empty, falls back to decoding `bytes` as a single stream.
pub(crate) fn rle_decompress_scanlines(bytes: &[u8], scanline_lengths: &[usize]) -> Vec<u8> {
    if scanline_lengths.is_empty() {
        return rle_decompress_stream(bytes);
    }

    let mut decompressed: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut offset: usize = 0;

    for &row_len in scanline_lengths {
        if offset >= bytes.len() {
            break;
        }
        let end = offset.saturating_add(row_len).min(bytes.len());
        rle_decompress_into(&bytes[offset..end], &mut decompressed);
        offset = end;
    }

    decompressed
}

fn rle_decompress_into(bytes: &[u8], out: &mut Vec<u8>) {
    let mut i: usize = 0;
    while i < bytes.len() {
        let header = bytes[i] as i8;
        i += 1;

        if header == -128 {
            continue;
        } else if header >= 0 {
            let count = (header as usize) + 1;
            let end = i.saturating_add(count).min(bytes.len());
            out.extend_from_slice(&bytes[i..end]);
            i = end;
        } else {
            if i >= bytes.len() {
                break;
            }
            let repeat = (1i16 - (header as i16)) as usize;
            let byte = bytes[i];
            i += 1;
            out.extend(std::iter::repeat(byte).take(repeat));
        }
    }
}

/// Hard upper bound on a single zlib channel / image-data decompression (512 MiB).
pub(crate) const MAX_ZIP_DECOMPRESS_BYTES: usize = 512 * 1024 * 1024;

/// Decompress a zlib-encoded PSD channel payload (Compression 2 or 3) with a strict output cap.
///
/// Reads at most `max_output_bytes + 1` bytes via `Read::take` so malformed or malicious zlib
/// streams cannot exhaust memory. Returns `Err` if the decompressed output exceeds the limit.
pub(crate) fn zip_decompress(bytes: &[u8], max_output_bytes: usize) -> Result<Vec<u8>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let limit = max_output_bytes.min(MAX_ZIP_DECOMPRESS_BYTES);
    let decoder = ZlibDecoder::new(bytes);
    let mut limited = decoder.take((limit as u64).saturating_add(1));
    let mut out = Vec::new();
    limited
        .read_to_end(&mut out)
        .map_err(|e| format!("zlib decompress failed: {e}"))?;
    if out.len() > limit {
        return Err(format!(
            "zlib decompressed output exceeded limit ({limit} bytes)"
        ));
    }
    Ok(out)
}

/// Reverse Adobe Photoshop / TIFF horizontal differencing prediction (Compression 3) in-place.
///
/// - 1-bit / 8-bit: byte-wise horizontal prefix sum per scanline.
/// - 16-bit: big-endian `u16` horizontal prefix sum per scanline.
/// - 32-bit: full-row (`4 * width`) byte-wise horizontal prefix sum followed by 4-plane
///   big-endian byte de-interleaving (`[b0_x, b1_x, b2_x, b3_x]`).
pub(crate) fn undo_zip_prediction(buf: &mut [u8], width: u32, height: u32, depth: PsdDepth) {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || buf.is_empty() {
        return;
    }

    match depth {
        PsdDepth::One => {
            let row_bytes = (w + 7) / 8;
            if row_bytes == 0 {
                return;
            }
            for row in buf.chunks_mut(row_bytes).take(h) {
                for x in 1..row.len() {
                    row[x] = row[x].wrapping_add(row[x - 1]);
                }
            }
        }
        PsdDepth::Eight => {
            for row in buf.chunks_mut(w).take(h) {
                for x in 1..row.len() {
                    row[x] = row[x].wrapping_add(row[x - 1]);
                }
            }
        }
        PsdDepth::Sixteen => {
            let row_bytes = match w.checked_mul(2) {
                Some(n) if n > 0 => n,
                _ => return,
            };
            for row in buf.chunks_mut(row_bytes).take(h) {
                if row.len() < 2 {
                    continue;
                }
                let mut prev = u16::from_be_bytes([row[0], row[1]]);
                let mut x = 2;
                while x + 1 < row.len() {
                    let delta = u16::from_be_bytes([row[x], row[x + 1]]);
                    prev = prev.wrapping_add(delta);
                    let be = prev.to_be_bytes();
                    row[x] = be[0];
                    row[x + 1] = be[1];
                    x += 2;
                }
            }
        }
        PsdDepth::ThirtyTwo => {
            let row_bytes = match w.checked_mul(4) {
                Some(n) if n > 0 => n,
                _ => return,
            };
            let mut tmp = vec![0u8; row_bytes];
            for row in buf.chunks_mut(row_bytes).take(h) {
                if row.len() != row_bytes {
                    continue;
                }
                for i in 1..row_bytes {
                    row[i] = row[i].wrapping_add(row[i - 1]);
                }
                for x in 0..w {
                    let dst = x * 4;
                    tmp[dst] = row[x];
                    tmp[dst + 1] = row[w + x];
                    tmp[dst + 2] = row[2 * w + x];
                    tmp[dst + 3] = row[3 * w + x];
                }
                row.copy_from_slice(&tmp);
            }
        }
    }
}

/// Indicates how a channel's data is compressed
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
#[allow(missing_docs)]
pub enum PsdChannelCompression {
    /// Not compressed
    RawData = 0,
    /// Compressed using [PackBits RLE compression](https://en.wikipedia.org/wiki/PackBits)
    RleCompressed = 1,
    /// Zlib compressed without prediction
    ZipWithoutPrediction = 2,
    /// Zlib compressed with horizontal prediction
    ZipWithPrediction = 3,
}

impl PsdChannelCompression {
    /// Create a new PsdChannelCompression
    pub fn new(compression: u16) -> Option<PsdChannelCompression> {
        match compression {
            0 => Some(PsdChannelCompression::RawData),
            1 => Some(PsdChannelCompression::RleCompressed),
            2 => Some(PsdChannelCompression::ZipWithoutPrediction),
            3 => Some(PsdChannelCompression::ZipWithPrediction),
            _ => None,
        }
    }
}

/// The different kinds of channels in a layer (red, green, blue, extra/K, alpha, masks).
#[derive(Debug, Hash, Eq, PartialEq, Ord, PartialOrd, Copy, Clone)]
#[allow(missing_docs)]
pub enum PsdChannelKind {
    Red,
    Green,
    Blue,
    /// Additional color or spot channel (`channel_id >= 3`, e.g. `3` = K in CMYK)
    Extra(i16),
    TransparencyMask,
    UserSuppliedLayerMask,
    RealUserSuppliedLayerMask,
}

/// Represents an invalid channel
#[derive(Debug, Error)]
pub enum PsdChannelError {
    /// Channel not present on layer
    #[error("Channel {channel:#?} not present")]
    ChannelNotFound {
        /// The missing channel kind
        channel: PsdChannelKind,
    },
}

impl PsdChannelKind {
    /// Create a new PsdChannelKind from a PSD channel ID
    pub fn new(channel_id: i16) -> Option<PsdChannelKind> {
        match channel_id {
            0 => Some(PsdChannelKind::Red),
            1 => Some(PsdChannelKind::Green),
            2 => Some(PsdChannelKind::Blue),
            id if id >= 3 => Some(PsdChannelKind::Extra(id)),
            -1 => Some(PsdChannelKind::TransparencyMask),
            -2 => Some(PsdChannelKind::UserSuppliedLayerMask),
            -3 => Some(PsdChannelKind::RealUserSuppliedLayerMask),
            _ => None,
        }
    }

    /// Map a 0-based color channel index (`0, 1, 2, 3, ...`) to `PsdChannelKind`
    pub fn from_color_index(idx: usize) -> PsdChannelKind {
        match idx {
            0 => PsdChannelKind::Red,
            1 => PsdChannelKind::Green,
            2 => PsdChannelKind::Blue,
            other => PsdChannelKind::Extra(other as i16),
        }
    }

    /// R -> 0, G -> 1, B -> 2, A -> 3
    pub fn rgba_offset(self) -> Result<usize, String> {
        match self {
            PsdChannelKind::Red => Ok(0),
            PsdChannelKind::Green => Ok(1),
            PsdChannelKind::Blue => Ok(2),
            PsdChannelKind::TransparencyMask => Ok(3),
            _ => Err(format!("{:#?} is not an RGBA channel", &self)),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sections::layer_and_mask_information_section::layer::{
        BlendMode, LayerChannels, LayerProperties,
    };
    use crate::PsdLayer;

    use super::*;

    #[test]
    fn does_not_read_beyond_rle_channels_bytes() {
        let layer_properties = LayerProperties {
            name: "".into(),
            layer_top: 0,
            layer_left: 0,
            layer_bottom: 1,
            layer_right: 1,
            visible: true,
            opacity: 0,
            fill_opacity: 255,
            knockout: 0,
            blend_clipped_elements: true,
            blend_interior_effects_as_group: false,
            layer_mask_hides_effects: false,
            vector_mask_hides_effects: false,
            transparency_protected: false,
            clipping_mask: false,
            psd_width: 1,
            psd_height: 1,
            blend_mode: BlendMode::Normal,
            group_id: None,
            mask_data: None,
            solid_color: None,
            gradient_fill: None,
            pattern_fill: None,
            has_vector_mask: false,
            vector_mask_disabled: false,
            vector_mask_invert: false,
            vector_mask: None,
            has_vector_shape_content: false,
            adjustment: None,
            artboard: None,
            effects: None,
            reference_point: None,
        };

        let layer = PsdLayer {
            channels: LayerChannels::from([(
                PsdChannelKind::Red,
                ChannelBytes::RleCompressed {
                    data: vec![0, 0, 0],
                    scanline_lengths: vec![],
                },
            )]),
            layer_properties,
        };

        let mut rgba = vec![0; (layer.width() * layer.height() * 4) as usize];

        layer.insert_channel_bytes(&mut rgba, PsdChannelKind::Red, layer.red().unwrap());

        assert_eq!(rgba, vec![0; 4]);
    }

    #[test]
    fn zip_prediction_16bit_roundtrip() {
        // 3 pixels: 60539, 60539, 60540
        let mut buf = vec![236, 123, 0, 0, 0, 1];
        undo_zip_prediction(&mut buf, 3, 1, PsdDepth::Sixteen);
        let vals: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(vals, vec![60539, 60539, 60540]);
    }

    #[test]
    fn zip_prediction_32bit_roundtrip() {
        // From real 32bit5x5.psd row 0 (5 identical pixels ~0.8352661)
        let mut buf = vec![
            63, 0, 0, 0, 0, 22, 0, 0, 0, 0, 127, 0, 0, 0, 0, 44, 0, 0, 0, 0,
        ];
        undo_zip_prediction(&mut buf, 5, 1, PsdDepth::ThirtyTwo);
        let vals: Vec<f32> = buf
            .chunks_exact(4)
            .map(|c| f32::from_be_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        for v in vals {
            assert!((v - 0.8352661).abs() < 1e-4, "unexpected float: {v}");
        }
    }

    #[test]
    fn zip_decompress_rejects_oversized_zlib_bomb() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        // Compress 1 MiB of zeros into a tiny payload (< 4 KiB), simulating a zlib bomb.
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&vec![0u8; 1024 * 1024]).unwrap();
        let bomb = encoder.finish().unwrap();
        assert!(bomb.len() < 4096);

        // With a 4 KiB output cap, zip_decompress must reject the stream instead of allocating 1 MiB.
        let err = zip_decompress(&bomb, 4096).expect_err("oversized zlib stream must fail");
        assert!(err.contains("exceeded limit"));

        // Exact limit should still succeed cleanly.
        let mut exact_enc = ZlibEncoder::new(Vec::new(), Compression::default());
        exact_enc.write_all(&[42u8; 128]).unwrap();
        let exact = exact_enc.finish().unwrap();
        let ok = zip_decompress(&exact, 128).expect("within limit should succeed");
        assert_eq!(ok, vec![42u8; 128]);
    }
}
