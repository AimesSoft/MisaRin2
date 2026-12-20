//! Photoshop adjustment layer tagged blocks and artboard metadata parsers.

use crate::sections::image_resources_section::{DescriptorField, DescriptorStructure};
use crate::sections::layer_and_mask_information_section::layer::{
    GradientColorStop, GradientOpacityStop, GradientStopColor,
};
use crate::sections::layer_and_mask_information_section::{
    descriptor_field_f64, extract_color_rgb, lab_d50_to_srgb_u8,
};
use crate::sections::PsdCursor;

/// Parsed Artboard (`artb` / `artd` / `abdd`) bounding rectangle and background fill metadata.
#[derive(Debug, Clone)]
pub struct ArtboardData {
    /// Top coordinate in document pixels (inclusive).
    pub top: f64,
    /// Left coordinate in document pixels (inclusive).
    pub left: f64,
    /// Bottom coordinate in document pixels (exclusive).
    pub bottom: f64,
    /// Right coordinate in document pixels (exclusive).
    pub right: f64,
    /// Artboard background type: `1` = White, `2` = Black, `3` = Transparent, `4` = Custom (`Clr `).
    pub background_type: u32,
    /// Optional custom background color (`Clr `), converted to 8-bit sRGB `[r, g, b]`.
    pub background_color: Option<[u8; 3]>,
}

/// Single channel record inside a Photoshop Levels (`levl`) adjustment block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelsChannelRecord {
    /// Input black point (`0..=255`).
    pub in_floor: u16,
    /// Input white point (`0..=255`).
    pub in_ceil: u16,
    /// Output black point (`0..=255`).
    pub out_floor: u16,
    /// Output white point (`0..=255`).
    pub out_ceil: u16,
    /// Midtone gamma scaled by 100 (`10..=999`, `100` = 1.0).
    pub gamma: u16,
}

/// Curve definition for one channel inside a Photoshop Curves (`curv`) adjustment block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurveChannelData {
    /// Control points as `(input_x, output_y)` in `0..=255` (swapped from Photoshop's `(y, x)` order).
    Points(Vec<(u16, u16)>),
    /// Direct 256-entry 8-bit lookup table (`count_type == 1`).
    Lut([u8; 256]),
}

/// Single channel curve entry inside a Photoshop Curves (`curv`) adjustment block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurveChannel {
    /// Channel index: `0` = composite, `1` = R/C/Gray, `2` = G/M, `3` = B/Y, `4` = K.
    pub channel_index: u16,
    /// Curve points or 256-byte LUT.
    pub data: CurveChannelData,
}

/// One color range adjustment inside a Photoshop Hue/Saturation (`hue2`) block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HueSatRange {
    /// Four hue boundary angles `[start_falloff, start_core, end_core, end_falloff]` in degrees.
    pub range: [i16; 4],
    /// Hue shift (`-180..=180`).
    pub hue: i16,
    /// Saturation shift (`-100..=100`).
    pub saturation: i16,
    /// Lightness shift (`-100..=100`).
    pub lightness: i16,
}

/// Parsed Photoshop Adjustment Layer payload.
#[derive(Debug, Clone)]
pub enum AdjustmentLayerData {
    /// Invert (`nvrt`).
    Invert,
    /// Threshold (`thrs`): level in `1..=255`.
    Threshold {
        /// Threshold cutoff level (`1..=255`).
        level: u16,
    },
    /// Posterize (`post`): number of tonal levels per channel (`2..=255`).
    Posterize {
        /// Number of discrete levels (`2..=255`).
        levels: u16,
    },
    /// Brightness/Contrast (`brit` and modern `CgEd` descriptor).
    BrightnessContrast {
        /// Brightness adjustment (`-150..=150` modern, `-100..=100` legacy).
        brightness: i16,
        /// Contrast adjustment (`-50..=100` modern, `-100..=100` legacy).
        contrast: i16,
        /// Mean value for brightness/contrast (typically `127`).
        mean: i16,
        /// Whether Lab-only mode is set.
        lab_only: bool,
        /// Whether legacy linear algorithm is enabled (`true` for plain `brit`, or `useLegacy` in `CgEd`).
        use_legacy: bool,
    },
    /// Exposure (`expA`).
    Exposure {
        /// Exposure in EV stops.
        exposure: f32,
        /// Additive offset.
        offset: f32,
        /// Gamma correction (`> 0.0`, default `1.0`).
        gamma: f32,
    },
    /// Levels (`levl`): index `0` is composite, `1..=4` are individual channels.
    Levels {
        /// Channel level records (typically 29 records).
        records: Vec<LevelsChannelRecord>,
    },
    /// Curves (`curv` + optional trailing `Crv ` block).
    Curves {
        /// Whether the curves are stored as 256-byte LUT maps (`true`) or control points (`false`).
        is_map: bool,
        /// Per-channel curve definitions.
        channels: Vec<CurveChannel>,
    },
    /// Hue/Saturation (`hue2`).
    HueSaturation {
        /// Whether Colorize mode is active.
        colorize: bool,
        /// Colorization `(hue, saturation, lightness)` used when `colorize == true`.
        colorization: [i16; 3],
        /// Master `(hue, saturation, lightness)` used when `colorize == false`.
        master: [i16; 3],
        /// Up to 6 targeted color range adjustments (Reds, Yellows, Greens, Cyans, Blues, Magentas).
        ranges: Vec<HueSatRange>,
    },
    /// Color Balance (`blnc`).
    ColorBalance {
        /// Shadows `(cyan_red, magenta_green, yellow_blue)` in `-100..=100`.
        shadows: [i16; 3],
        /// Midtones `(cyan_red, magenta_green, yellow_blue)` in `-100..=100`.
        midtones: [i16; 3],
        /// Highlights `(cyan_red, magenta_green, yellow_blue)` in `-100..=100`.
        highlights: [i16; 3],
        /// Whether to preserve luminosity.
        preserve_luminosity: bool,
    },
    /// Black & White (`blwh` descriptor).
    BlackAndWhite {
        /// Red channel weight percentage (default `40`).
        reds: i32,
        /// Yellow channel weight percentage (default `60`).
        yellows: i32,
        /// Green channel weight percentage (default `40`).
        greens: i32,
        /// Cyan channel weight percentage (default `60`).
        cyans: i32,
        /// Blue channel weight percentage (default `20`).
        blues: i32,
        /// Magenta channel weight percentage (default `80`).
        magentas: i32,
        /// Whether tinting is enabled.
        use_tint: bool,
        /// Tint color in 8-bit sRGB `[r, g, b]`.
        tint_color: [u8; 3],
    },
    /// Channel Mixer (`mixr`).
    ChannelMixer {
        /// Whether monochrome output mode is enabled.
        monochrome: bool,
        /// Per-output-channel weights `[c0, c1, c2, c3, constant]` in percent (`-200..=200`).
        channels: Vec<[i16; 5]>,
    },
    /// Photo Filter (`phfl`).
    PhotoFilter {
        /// Filter color converted to 8-bit sRGB `[r, g, b]`.
        color: [u8; 3],
        /// Filter density percentage (`0..=100`).
        density: u32,
        /// Whether luminosity is preserved.
        preserve_luminosity: bool,
    },
    /// Vibrance (`vibA` descriptor).
    Vibrance {
        /// Vibrance amount (`-100..=100`).
        vibrance: i32,
        /// Saturation amount (`-100..=100`).
        saturation: i32,
    },
    /// Gradient Map (`grdm` v1 and v3).
    GradientMap {
        /// Whether the gradient is reversed.
        reverse: bool,
        /// Whether dithering is enabled.
        dither: bool,
        /// Color stops sorted by location.
        color_stops: Vec<GradientColorStop>,
        /// Opacity stops sorted by location.
        opacity_stops: Vec<GradientOpacityStop>,
    },
    /// Selective Color (`selc`).
    SelectiveColor {
        /// `false` = Relative method, `true` = Absolute method.
        absolute: bool,
        /// 10 correction records `[cyan, magenta, yellow, black]` in `-100..=100`
        /// (0=unused, 1=Reds, 2=Yellows, 3=Greens, 4=Cyans, 5=Blues, 6=Magentas, 7=Whites, 8=Neutrals, 9=Blacks).
        corrections: Vec<[i16; 4]>,
    },
}

/// Parse Photoshop Artboard tagged block (`artb` / `artd` / `abdd`).
pub(super) fn parse_artboard_block(bytes: &[u8]) -> Option<ArtboardData> {
    if bytes.len() < 4 {
        return None;
    }
    let mut sub = PsdCursor::new(bytes);
    let version = sub.try_read_u32().ok()?;
    if version != 16 {
        return None;
    }
    let desc = DescriptorStructure::read_descriptor_structure(&mut sub).ok()?;
    let rect_desc = match desc.fields.get("artboardRect") {
        Some(DescriptorField::Descriptor(d)) => d,
        _ => return None,
    };
    let top = rect_desc
        .fields
        .get("Top ")
        .and_then(descriptor_field_f64)?;
    let left = rect_desc
        .fields
        .get("Left")
        .and_then(descriptor_field_f64)?;
    let bottom = rect_desc
        .fields
        .get("Btom")
        .and_then(descriptor_field_f64)?;
    let right = rect_desc
        .fields
        .get("Rght")
        .and_then(descriptor_field_f64)?;

    let background_type = match desc.fields.get("artboardBackgroundType") {
        Some(DescriptorField::Integer(v)) if *v > 0 => *v as u32,
        Some(DescriptorField::LargeInteger(v)) if *v > 0 => *v as u32,
        _ => 1, // Photoshop defaults omitted artboard background type to White (1)
    };
    let background_color = match desc.fields.get("Clr ") {
        Some(DescriptorField::Descriptor(clr)) => extract_color_rgb(clr),
        _ => None,
    };

    Some(ArtboardData {
        top,
        left,
        bottom,
        right,
        background_type,
        background_color,
    })
}

pub(super) fn parse_thrs_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 2 {
        return None;
    }
    let level = u16::from_be_bytes([bytes[0], bytes[1]]).clamp(1, 255);
    Some(AdjustmentLayerData::Threshold { level })
}

pub(super) fn parse_post_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 2 {
        return None;
    }
    let levels = u16::from_be_bytes([bytes[0], bytes[1]]).clamp(2, 255);
    Some(AdjustmentLayerData::Posterize { levels })
}

pub(super) fn parse_brit_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 7 {
        return None;
    }
    let brightness = i16::from_be_bytes([bytes[0], bytes[1]]);
    let contrast = i16::from_be_bytes([bytes[2], bytes[3]]);
    let mean = i16::from_be_bytes([bytes[4], bytes[5]]);
    let lab_only = bytes[6] != 0;
    Some(AdjustmentLayerData::BrightnessContrast {
        brightness,
        contrast,
        mean,
        lab_only,
        use_legacy: true,
    })
}

pub(super) fn parse_cged_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 4 {
        return None;
    }
    let mut sub = PsdCursor::new(bytes);
    let version = sub.try_read_u32().ok()?;
    if version != 16 {
        return None;
    }
    let desc = DescriptorStructure::read_descriptor_structure(&mut sub).ok()?;
    let brightness = desc
        .fields
        .get("Brgh")
        .and_then(descriptor_field_f64)
        .unwrap_or(0.0)
        .round()
        .clamp(-150.0, 150.0) as i16;
    let contrast = desc
        .fields
        .get("Cntr")
        .and_then(descriptor_field_f64)
        .unwrap_or(0.0)
        .round()
        .clamp(-100.0, 100.0) as i16;
    let mean = desc
        .fields
        .get("means")
        .and_then(descriptor_field_f64)
        .unwrap_or(127.0)
        .round()
        .clamp(0.0, 255.0) as i16;
    let lab_only = matches!(
        desc.fields.get("Lab "),
        Some(DescriptorField::Boolean(true))
    );
    let use_legacy = matches!(
        desc.fields.get("useLegacy"),
        Some(DescriptorField::Boolean(true))
    );
    Some(AdjustmentLayerData::BrightnessContrast {
        brightness,
        contrast,
        mean,
        lab_only,
        use_legacy,
    })
}

pub(super) fn parse_expa_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 14 {
        return None;
    }
    let _version = u16::from_be_bytes([bytes[0], bytes[1]]);
    let exposure = f32::from_be_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]);
    let offset = f32::from_be_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]);
    let gamma = f32::from_be_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]);
    if !exposure.is_finite() || !offset.is_finite() || !gamma.is_finite() {
        return None;
    }
    Some(AdjustmentLayerData::Exposure {
        exposure,
        offset,
        gamma: gamma.max(0.01),
    })
}

pub(super) fn parse_levl_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 12 {
        return None;
    }
    let _version = u16::from_be_bytes([bytes[0], bytes[1]]);
    let mut records = Vec::new();
    let mut pos = 2usize;
    // Standard Photoshop Levels stores 29 records (10 bytes each = 290 bytes),
    // optionally followed by "Lvls" extra records.
    for _ in 0..29 {
        if pos + 10 > bytes.len() {
            break;
        }
        let in_floor = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]);
        let in_ceil = u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]);
        let out_floor = u16::from_be_bytes([bytes[pos + 4], bytes[pos + 5]]);
        let out_ceil = u16::from_be_bytes([bytes[pos + 6], bytes[pos + 7]]);
        let gamma = u16::from_be_bytes([bytes[pos + 8], bytes[pos + 9]]);
        records.push(LevelsChannelRecord {
            in_floor,
            in_ceil,
            out_floor,
            out_ceil,
            gamma,
        });
        pos += 10;
    }
    if records.is_empty() {
        return None;
    }
    Some(AdjustmentLayerData::Levels { records })
}

fn read_single_curve_data(cursor: &mut PsdCursor, is_map: bool) -> Option<CurveChannelData> {
    if is_map {
        let lut_slice = cursor.try_read(256).ok()?;
        let mut lut = [0u8; 256];
        lut.copy_from_slice(lut_slice);
        Some(CurveChannelData::Lut(lut))
    } else {
        let point_count = cursor.try_read_u16().ok()? as usize;
        let mut pts = Vec::with_capacity(point_count.min(64));
        for _ in 0..point_count {
            // Photoshop stores curve points in (output_y, input_x) order!
            let out_y = cursor.try_read_u16().ok()?;
            let in_x = cursor.try_read_u16().ok()?;
            pts.push((in_x, out_y));
        }
        Some(CurveChannelData::Points(pts))
    }
}

pub(super) fn parse_curv_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 7 {
        return None;
    }
    let mut cursor = PsdCursor::new(bytes);
    let is_map = cursor.try_read_u8().ok()? != 0;
    let version = cursor.try_read_u16().ok()?;
    let count_or_mask = cursor.try_read_u32().ok()?;

    let mut primary_channels = Vec::new();
    if version == 4 {
        for _ in 0..count_or_mask {
            let channel_index = cursor.try_read_u16().ok()?;
            let data = read_single_curve_data(&mut cursor, is_map)?;
            primary_channels.push(CurveChannel {
                channel_index,
                data,
            });
        }
    } else {
        // Version 1: count_or_mask is a 32-bit bitmask of enabled channels.
        for bit in 0..32u16 {
            if (count_or_mask & (1u32 << bit)) != 0 {
                let data = read_single_curve_data(&mut cursor, is_map)?;
                primary_channels.push(CurveChannel {
                    channel_index: bit,
                    data,
                });
            }
        }

        // Optional trailing "Crv " extra block (version 4) containing explicit channel IDs.
        if cursor.remaining() >= 10 {
            if let Ok(tag) = cursor.try_read_4() {
                if tag == b"Crv " {
                    if let (Ok(_crv_ver), Ok(crv_count)) =
                        (cursor.try_read_u16(), cursor.try_read_u32())
                    {
                        let mut extra_channels = Vec::with_capacity((crv_count as usize).min(32));
                        let mut ok = true;
                        for _ in 0..crv_count {
                            let Some(ch_idx) = cursor.try_read_u16().ok() else {
                                ok = false;
                                break;
                            };
                            let Some(data) = read_single_curve_data(&mut cursor, is_map) else {
                                ok = false;
                                break;
                            };
                            extra_channels.push(CurveChannel {
                                channel_index: ch_idx,
                                data,
                            });
                        }
                        if ok && !extra_channels.is_empty() {
                            return Some(AdjustmentLayerData::Curves {
                                is_map,
                                channels: extra_channels,
                            });
                        }
                    }
                }
            }
        }
    }

    Some(AdjustmentLayerData::Curves {
        is_map,
        channels: primary_channels,
    })
}

pub(super) fn parse_hue2_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 16 {
        return None;
    }
    let mut cursor = PsdCursor::new(bytes);
    let _version = cursor.try_read_u16().ok()?;
    let colorize = cursor.try_read_u8().ok()? != 0;
    let _padding = cursor.try_read_u8().ok()?;

    let colorization = [
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
    ];
    let master = [
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
    ];

    let mut ranges = Vec::with_capacity(6);
    for _ in 0..6 {
        if cursor.remaining() < 14 {
            break;
        }
        let r0 = cursor.try_read_i16().ok()?;
        let r1 = cursor.try_read_i16().ok()?;
        let r2 = cursor.try_read_i16().ok()?;
        let r3 = cursor.try_read_i16().ok()?;
        let h = cursor.try_read_i16().ok()?;
        let s = cursor.try_read_i16().ok()?;
        let l = cursor.try_read_i16().ok()?;
        ranges.push(HueSatRange {
            range: [r0, r1, r2, r3],
            hue: h,
            saturation: s,
            lightness: l,
        });
    }

    Some(AdjustmentLayerData::HueSaturation {
        colorize,
        colorization,
        master,
        ranges,
    })
}

pub(super) fn parse_blnc_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 19 {
        return None;
    }
    let mut cursor = PsdCursor::new(bytes);
    let shadows = [
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
    ];
    let midtones = [
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
    ];
    let highlights = [
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
        cursor.try_read_i16().ok()?,
    ];
    let preserve_luminosity = cursor.try_read_u8().ok()? != 0;
    Some(AdjustmentLayerData::ColorBalance {
        shadows,
        midtones,
        highlights,
        preserve_luminosity,
    })
}

pub(super) fn parse_blwh_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 4 {
        return None;
    }
    let mut sub = PsdCursor::new(bytes);
    let version = sub.try_read_u32().ok()?;
    if version != 16 {
        return None;
    }
    let desc = DescriptorStructure::read_descriptor_structure(&mut sub).ok()?;
    let get_i32 = |k: &str, default: i32| -> i32 {
        desc.fields
            .get(k)
            .and_then(descriptor_field_f64)
            .map(|v| v.round() as i32)
            .unwrap_or(default)
    };
    let use_tint = matches!(
        desc.fields.get("useTint"),
        Some(DescriptorField::Boolean(true))
    );
    let tint_color = match desc.fields.get("tintColor") {
        Some(DescriptorField::Descriptor(c)) => extract_color_rgb(c).unwrap_or([225, 211, 179]),
        _ => [225, 211, 179],
    };
    Some(AdjustmentLayerData::BlackAndWhite {
        reds: get_i32("Rd  ", 40),
        yellows: get_i32("Yllw", 60),
        greens: get_i32("Grn ", 40),
        cyans: get_i32("Cyn ", 60),
        blues: get_i32("Bl  ", 20),
        magentas: get_i32("Mgnt", 80),
        use_tint,
        tint_color,
    })
}

pub(super) fn parse_mixr_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 14 {
        return None;
    }
    let mut cursor = PsdCursor::new(bytes);
    let _version = cursor.try_read_u16().ok()?;
    let monochrome = cursor.try_read_u16().ok()? != 0;
    let mut channels = Vec::new();
    while cursor.remaining() >= 10 && channels.len() < 4 {
        let row = [
            cursor.try_read_i16().ok()?,
            cursor.try_read_i16().ok()?,
            cursor.try_read_i16().ok()?,
            cursor.try_read_i16().ok()?,
            cursor.try_read_i16().ok()?,
        ];
        channels.push(row);
    }
    if channels.is_empty() {
        return None;
    }
    Some(AdjustmentLayerData::ChannelMixer {
        monochrome,
        channels,
    })
}

fn photoshop_color_space_to_rgb(color_space: u16, c: [u16; 4]) -> [u8; 3] {
    match color_space {
        0 => {
            // RGB: 0..65535
            let to_u8 = |v: u16| ((v as u32 * 255 + 32767) / 65535) as u8;
            [to_u8(c[0]), to_u8(c[1]), to_u8(c[2])]
        }
        1 => {
            // HSB: H 0..65535 -> 0..360, S 0..65535 -> 0..1, B 0..65535 -> 0..1
            let h = (c[0] as f64 / 65535.0) * 360.0;
            let s = c[1] as f64 / 65535.0;
            let v = c[2] as f64 / 65535.0;
            let ch = v * s;
            let hp = (h % 360.0) / 60.0;
            let x = ch * (1.0 - ((hp % 2.0) - 1.0).abs());
            let (r1, g1, b1) = if hp < 1.0 {
                (ch, x, 0.0)
            } else if hp < 2.0 {
                (x, ch, 0.0)
            } else if hp < 3.0 {
                (0.0, ch, x)
            } else if hp < 4.0 {
                (0.0, x, ch)
            } else if hp < 5.0 {
                (x, 0.0, ch)
            } else {
                (ch, 0.0, x)
            };
            let m = v - ch;
            [
                ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
                ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
                ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ]
        }
        2 => {
            // CMYK: inverted 0..65535 (65535 = 0% ink, 0 = 100% ink)
            let inv = |v: u16| (v as f64) / 65535.0;
            let r = (inv(c[0]) * inv(c[3]) * 255.0).round().clamp(0.0, 255.0) as u8;
            let g = (inv(c[1]) * inv(c[3]) * 255.0).round().clamp(0.0, 255.0) as u8;
            let b = (inv(c[2]) * inv(c[3]) * 255.0).round().clamp(0.0, 255.0) as u8;
            [r, g, b]
        }
        7 => {
            // Lab: L in 0..10000 (0..100), a/b as i16 in -12800..12700 (-128..127)
            let l = (c[0] as f32) / 100.0;
            let a = (c[1] as i16 as f32) / 100.0;
            let b = (c[2] as i16 as f32) / 100.0;
            lab_d50_to_srgb_u8(l, a, b)
        }
        8 => {
            // Grayscale: 0..10000 black ink percentage (0 = white, 10000 = black)
            let k = (c[0] as f64 / 10000.0).clamp(0.0, 1.0);
            let v = ((1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
            [v, v, v]
        }
        _ => {
            let to_u8 = |v: u16| ((v as u32 * 255 + 32767) / 65535) as u8;
            [to_u8(c[0]), to_u8(c[1]), to_u8(c[2])]
        }
    }
}

fn xyz_d50_to_srgb_u8(x50: f32, y50: f32, z50: f32) -> [u8; 3] {
    let x65 = 0.955_576_6 * x50 - 0.023_039_3 * y50 + 0.063_163_6 * z50;
    let y65 = -0.028_289_5 * x50 + 1.009_941_6 * y50 + 0.021_007_7 * z50;
    let z65 = 0.012_298_2 * x50 - 0.020_483_0 * y50 + 1.329_909_8 * z50;
    let rl = 3.240_454_2 * x65 - 1.537_138_5 * y65 - 0.498_531_4 * z65;
    let gl = -0.969_266_0 * x65 + 1.876_010_8 * y65 + 0.041_556_0 * z65;
    let bl = 0.055_643_4 * x65 - 0.204_025_9 * y65 + 1.057_225_2 * z65;
    let to_srgb = |v: f32| -> u8 {
        if !v.is_finite() || v <= 0.0 {
            return 0;
        }
        if v >= 1.0 {
            return 255;
        }
        let s = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (s.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [to_srgb(rl), to_srgb(gl), to_srgb(bl)]
}

pub(super) fn parse_phfl_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 17 {
        return None;
    }
    let mut cursor = PsdCursor::new(bytes);
    let version = cursor.try_read_u16().ok()?;
    let color = if version == 3 {
        // 3 x i32 XYZ coordinates scaled by 10000
        let x = cursor.try_read_i32().ok()? as f32 / 10000.0;
        let y = cursor.try_read_i32().ok()? as f32 / 10000.0;
        let z = cursor.try_read_i32().ok()? as f32 / 10000.0;
        xyz_d50_to_srgb_u8(x, y, z)
    } else if version == 2 {
        let color_space = cursor.try_read_u16().ok()?;
        let c0 = cursor.try_read_u16().ok()?;
        let c1 = cursor.try_read_u16().ok()?;
        let c2 = cursor.try_read_u16().ok()?;
        let c3 = cursor.try_read_u16().ok()?;
        photoshop_color_space_to_rgb(color_space, [c0, c1, c2, c3])
    } else {
        return None;
    };
    let density = cursor.try_read_u32().ok()?.min(100);
    let preserve_luminosity = cursor.try_read_u8().ok()? != 0;
    Some(AdjustmentLayerData::PhotoFilter {
        color,
        density,
        preserve_luminosity,
    })
}

pub(super) fn parse_viba_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 4 {
        return None;
    }
    let mut sub = PsdCursor::new(bytes);
    let version = sub.try_read_u32().ok()?;
    if version != 16 {
        return None;
    }
    let desc = DescriptorStructure::read_descriptor_structure(&mut sub).ok()?;
    let vibrance = desc
        .fields
        .get("vibrance")
        .and_then(descriptor_field_f64)
        .unwrap_or(0.0)
        .round()
        .clamp(-100.0, 100.0) as i32;
    let saturation = desc
        .fields
        .get("Strt")
        .and_then(descriptor_field_f64)
        .unwrap_or(0.0)
        .round()
        .clamp(-100.0, 100.0) as i32;
    Some(AdjustmentLayerData::Vibrance {
        vibrance,
        saturation,
    })
}

pub(super) fn parse_grdm_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 12 {
        return None;
    }
    let mut cursor = PsdCursor::new(bytes);
    let version = cursor.try_read_u16().ok()?;
    if version != 1 && version != 3 {
        return None;
    }
    let reverse = cursor.try_read_u8().ok()? != 0;
    let dither = cursor.try_read_u8().ok()? != 0;
    if version == 3 {
        // 4-byte interpolation method key ("Gcls", "Lnr ", "Perc", etc.)
        let _method = cursor.try_read_4().ok()?;
    }
    let _name = cursor.try_read_unicode_string_padding(1).ok()?;
    let color_stop_count = cursor.try_read_u16().ok()? as usize;
    let mut color_stops = Vec::with_capacity(color_stop_count.min(64));
    for _ in 0..color_stop_count {
        let loc = cursor.try_read_u32().ok()? as f64 / 4096.0;
        let mid = cursor.try_read_u32().ok()? as f64;
        let space = cursor.try_read_u16().ok()?;
        let c0 = cursor.try_read_u16().ok()?;
        let c1 = cursor.try_read_u16().ok()?;
        let c2 = cursor.try_read_u16().ok()?;
        let c3 = cursor.try_read_u16().ok()?;
        let _dummy = cursor.try_read_u16().ok()?;
        let color = photoshop_color_space_to_rgb(space, [c0, c1, c2, c3]);
        color_stops.push(GradientColorStop {
            color,
            raw_color: GradientStopColor::Rgb([color[0] as f64, color[1] as f64, color[2] as f64]),
            location: loc.clamp(0.0, 1.0),
            midpoint: mid.clamp(5.0, 95.0),
        });
    }
    if color_stops.is_empty() {
        return None;
    }
    color_stops.sort_by(|a, b| {
        a.location
            .partial_cmp(&b.location)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut opacity_stops = Vec::new();
    if let Ok(opacity_stop_count) = cursor.try_read_u16() {
        for _ in 0..opacity_stop_count {
            let Ok(loc) = cursor.try_read_u32() else {
                break;
            };
            let Ok(mid) = cursor.try_read_u32() else {
                break;
            };
            let Ok(opa) = cursor.try_read_u16() else {
                break;
            };
            opacity_stops.push(GradientOpacityStop {
                opacity: (opa as f64 / 255.0).clamp(0.0, 1.0),
                location: (loc as f64 / 4096.0).clamp(0.0, 1.0),
                midpoint: (mid as f64).clamp(5.0, 95.0),
            });
        }
    }
    opacity_stops.sort_by(|a, b| {
        a.location
            .partial_cmp(&b.location)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Some(AdjustmentLayerData::GradientMap {
        reverse,
        dither,
        color_stops,
        opacity_stops,
    })
}

pub(super) fn parse_selc_block(bytes: &[u8]) -> Option<AdjustmentLayerData> {
    if bytes.len() < 12 {
        return None;
    }
    let mut cursor = PsdCursor::new(bytes);
    let _version = cursor.try_read_u16().ok()?;
    let method = cursor.try_read_u16().ok()?;
    let mut corrections = Vec::with_capacity(10);
    for _ in 0..10 {
        if cursor.remaining() < 8 {
            break;
        }
        let c = cursor.try_read_i16().ok()?;
        let m = cursor.try_read_i16().ok()?;
        let y = cursor.try_read_i16().ok()?;
        let k = cursor.try_read_i16().ok()?;
        corrections.push([c, m, y, k]);
    }
    if corrections.is_empty() {
        return None;
    }
    Some(AdjustmentLayerData::SelectiveColor {
        absolute: method != 0,
        corrections,
    })
}
