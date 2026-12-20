use std::collections::HashMap;
use std::convert::TryFrom;
use std::ops::Range;

use crate::psd_channel::PsdChannelCompression;
use crate::psd_channel::PsdChannelKind;
use crate::sections::file_header_section::PsdDepth;
use crate::sections::image_data_section::ChannelBytes;
use crate::sections::image_resources_section::{
    DescriptorField, DescriptorStructure, UnitFloatStructure,
};
use crate::sections::layer_and_mask_information_section::groups::Groups;
use crate::sections::layer_and_mask_information_section::layer::{
    BlendMode, GradientFillData, GroupDivider, LayerChannels, LayerMaskData, LayerRecord, PsdGroup,
    PsdLayer, PsdLayerError, PsdNode, VectorBezierKnot, VectorMaskData, VectorSubpath,
};
use crate::sections::layer_and_mask_information_section::layers::Layers;
use crate::sections::PsdCursor;

/// One of the possible additional layer block signatures ("8BIM")
const SIGNATURE_EIGHT_BIM: [u8; 4] = [56, 66, 73, 77];
/// One of the possible additional layer block signatures ("8B64")
const SIGNATURE_EIGHT_B64: [u8; 4] = [56, 66, 54, 52];

/// Key of `Unicode layer name (Photoshop 5.0)`, "luni"
const KEY_UNICODE_LAYER_NAME: &[u8; 4] = b"luni";
/// Key of `Section divider setting (Photoshop 6.0)`, "lsct"
const KEY_SECTION_DIVIDER_SETTING: &[u8; 4] = b"lsct";
/// Key of `Nested section divider setting`, "lsdk"
const KEY_NESTED_SECTION_DIVIDER_SETTING: &[u8; 4] = b"lsdk";
/// Key of `Fill opacity`, "iOpa"
const KEY_FILL_OPACITY: &[u8; 4] = b"iOpa";
/// Key of `Knockout setting`, "knko"
const KEY_KNOCKOUT: &[u8; 4] = b"knko";
/// Key of `Blend clipping elements`, "clbl"
const KEY_BLEND_CLIPPING_ELEMENTS: &[u8; 4] = b"clbl";
/// Key of `Blend interior elements`, "infx"
const KEY_BLEND_INTERIOR_ELEMENTS: &[u8; 4] = b"infx";
/// Key of `Layer mask hides effects`, "lmgm"
const KEY_LAYER_MASK_HIDES_EFFECTS: &[u8; 4] = b"lmgm";
/// Key of `Vector mask hides effects`, "vmgm"
const KEY_VECTOR_MASK_HIDES_EFFECTS: &[u8; 4] = b"vmgm";
/// Key of `Solid color sheet setting`, "SoCo"
const KEY_SOLID_COLOR: &[u8; 4] = b"SoCo";
/// Key of `Reference point`, "fxrp" (two big-endian f64: x, y)
const KEY_REFERENCE_POINT: &[u8; 4] = b"fxrp";

/// Key of `Gradient fill setting`, "GdFl"
const KEY_GRADIENT_FILL: &[u8; 4] = b"GdFl";
/// Key of `Pattern fill setting`, "PtFl"
const KEY_PATTERN_FILL: &[u8; 4] = b"PtFl";
/// Keys of Object-based Effects ("lfx2", "lmfx", "lfxs") and legacy "lrFX"
const KEY_EFFECTS_OBJ: &[u8; 4] = b"lfx2";
const KEY_EFFECTS_MULTI: &[u8; 4] = b"lmfx";
const KEY_EFFECTS_GROUP: &[u8; 4] = b"lfxs";
const KEY_EFFECTS_LEGACY: &[u8; 4] = b"lrFX";
/// Key of `Vector mask setting`, "vmsk"
const KEY_VECTOR_MASK: &[u8; 4] = b"vmsk";
/// Key of `Vector mask setting (CS6+)`, "vsms"
const KEY_VECTOR_MASK_CS6: &[u8; 4] = b"vsms";
/// Keys of Artboard data ("artb", "artd", "abdd")
const KEY_ARTBOARD_B: &[u8; 4] = b"artb";
const KEY_ARTBOARD_D: &[u8; 4] = b"artd";
const KEY_ARTBOARD_ABDD: &[u8; 4] = b"abdd";
/// Adjustment layer tagged block keys
const KEY_ADJ_INVERT: &[u8; 4] = b"nvrt";
const KEY_ADJ_THRESHOLD: &[u8; 4] = b"thrs";
const KEY_ADJ_POSTERIZE: &[u8; 4] = b"post";
const KEY_ADJ_BRIGHTNESS_CONTRAST: &[u8; 4] = b"brit";
const KEY_ADJ_BRIGHTNESS_CONTRAST_MODERN: &[u8; 4] = b"CgEd";
const KEY_ADJ_EXPOSURE: &[u8; 4] = b"expA";
const KEY_ADJ_LEVELS: &[u8; 4] = b"levl";
const KEY_ADJ_CURVES: &[u8; 4] = b"curv";
const KEY_ADJ_HUE_SATURATION: &[u8; 4] = b"hue2";
const KEY_ADJ_COLOR_BALANCE: &[u8; 4] = b"blnc";
const KEY_ADJ_BLACK_WHITE: &[u8; 4] = b"blwh";
const KEY_ADJ_CHANNEL_MIXER: &[u8; 4] = b"mixr";
const KEY_ADJ_PHOTO_FILTER: &[u8; 4] = b"phfl";
const KEY_ADJ_VIBRANCE: &[u8; 4] = b"vibA";
const KEY_ADJ_GRADIENT_MAP: &[u8; 4] = b"grdm";
const KEY_ADJ_SELECTIVE_COLOR: &[u8; 4] = b"selc";

pub mod adjustment;
pub mod effects;
pub mod groups;
pub mod layer;
pub mod layers;

/// Returns true if a tagged block key uses an 8-byte length field in PSB (v2) files.
fn is_psb_64bit_tagged_block_key(key: &[u8; 4]) -> bool {
    matches!(
        key,
        b"LMsk"
            | b"Lr16"
            | b"Lr32"
            | b"Layr"
            | b"Mt16"
            | b"Mt32"
            | b"Mtrn"
            | b"Alph"
            | b"FMsk"
            | b"lnk2"
            | b"lnk3"
            | b"lnkE"
            | b"FEid"
            | b"FXid"
            | b"PxSD"
            | b"pths"
            | b"cinf"
    )
}

/// The LayerAndMaskInformationSection comes from the fourth section of the PSD/PSB.
#[derive(Debug)]
pub struct LayerAndMaskInformationSection {
    pub(crate) layers: Layers,
    pub(crate) groups: Groups,
    pub(crate) layer_tree: Vec<PsdNode>,
    pub(crate) has_merged_alpha: bool,
    pub(crate) patterns: Vec<effects::PatternData>,
}

/// Frame represents a group stack frame
#[derive(Debug)]
struct Frame {
    start_idx: usize,
    header_record: Option<LayerRecord>,
    header_channels: Option<LayerChannels>,
    group_id: u32,
    parent_group_id: u32,
    children: Vec<PsdNode>,
}

impl LayerAndMaskInformationSection {
    /// Create a LayerAndMaskInformationSection from the bytes in the fourth section of a
    /// PSD/PSB file (including the 4-byte PSD or 8-byte PSB length marker).
    pub fn from_bytes(
        bytes: &[u8],
        psd_width: u32,
        psd_height: u32,
        is_psb: bool,
        depth: PsdDepth,
    ) -> Result<LayerAndMaskInformationSection, PsdLayerError> {
        let len_field_size = if is_psb { 8usize } else { 4usize };
        if bytes.len() < len_field_size {
            return Ok(LayerAndMaskInformationSection {
                layers: Layers::new(),
                groups: Groups::with_capacity(0),
                layer_tree: Vec::new(),
                has_merged_alpha: false,
                patterns: Vec::new(),
            });
        }

        let mut cursor = PsdCursor::new(bytes);
        let section_len = cursor
            .try_read_length(is_psb)
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;

        if section_len == 0 {
            return Ok(LayerAndMaskInformationSection {
                layers: Layers::new(),
                groups: Groups::with_capacity(0),
                layer_tree: Vec::new(),
                has_merged_alpha: false,
                patterns: Vec::new(),
            });
        }

        let section_end = (len_field_size as u64)
            .saturating_add(section_len)
            .min(bytes.len() as u64);

        let mut has_merged_alpha = false;
        let mut group_count: usize = 0;
        let mut layer_records: Vec<(LayerRecord, LayerChannels)> = Vec::new();
        let mut patterns: Vec<effects::PatternData> = Vec::new();

        // 1. Primary Layer Info block (4-byte length in PSD, 8-byte length in PSB)
        if cursor.position().saturating_add(len_field_size as u64) <= section_end {
            let layer_info_len = cursor
                .try_read_length(is_psb)
                .map_err(|_| PsdLayerError::UnexpectedEof {})?;
            let layer_info_start = cursor.position();
            let layer_info_end = layer_info_start
                .saturating_add(layer_info_len)
                .min(section_end);

            if layer_info_len > 0 && layer_info_end > layer_info_start {
                let slice = &bytes[layer_info_start as usize..layer_info_end as usize];
                let mut sub_cursor = PsdCursor::new(slice);
                let (merged_alpha, gc, records) = parse_layer_info(&mut sub_cursor, is_psb, depth)?;
                if merged_alpha {
                    has_merged_alpha = true;
                }
                group_count = gc;
                layer_records = records;
            }

            cursor
                .try_seek(layer_info_end)
                .map_err(|_| PsdLayerError::UnexpectedEof {})?;
        }

        // 2. Global Layer Mask Info (always 4-byte length in both PSD and PSB)
        if cursor.position().saturating_add(4) <= section_end {
            let global_mask_len = cursor
                .try_read_u32()
                .map_err(|_| PsdLayerError::UnexpectedEof {})?
                as u64;
            let next_pos = cursor
                .position()
                .saturating_add(global_mask_len)
                .min(section_end);
            cursor
                .try_seek(next_pos)
                .map_err(|_| PsdLayerError::UnexpectedEof {})?;
        }

        // 3. Section-level Tagged Blocks (Additional Layer Information: Lr16, Lr32, Layr, Mtrn, ...)
        while cursor.position().saturating_add(12) <= section_end {
            let pos = cursor.position() as usize;
            let sig = &bytes[pos..pos + 4];
            if sig != SIGNATURE_EIGHT_BIM && sig != SIGNATURE_EIGHT_B64 {
                // Skip up to 3 alignment bytes if the next tagged block is 4-byte aligned
                let mut aligned = false;
                for skip in 1..=3usize {
                    if (pos + skip + 12) as u64 <= section_end {
                        let cand = &bytes[pos + skip..pos + skip + 4];
                        if cand == SIGNATURE_EIGHT_BIM || cand == SIGNATURE_EIGHT_B64 {
                            cursor
                                .try_seek((pos + skip) as u64)
                                .map_err(|_| PsdLayerError::UnexpectedEof {})?;
                            aligned = true;
                            break;
                        }
                    }
                }
                if !aligned {
                    break;
                }
            }

            let sig_slice = cursor
                .try_read_4()
                .map_err(|_| PsdLayerError::UnexpectedEof {})?;
            let mut key = [0u8; 4];
            key.copy_from_slice(
                cursor
                    .try_read_4()
                    .map_err(|_| PsdLayerError::UnexpectedEof {})?,
            );

            let len_64 =
                is_psb && (sig_slice == SIGNATURE_EIGHT_B64 || is_psb_64bit_tagged_block_key(&key));
            let len_size = if len_64 { 8u64 } else { 4u64 };
            if cursor.position().saturating_add(len_size) > section_end {
                break;
            }
            let block_len = cursor
                .try_read_length(len_64)
                .map_err(|_| PsdLayerError::UnexpectedEof {})?;

            let data_start = cursor.position();
            let data_end = data_start.saturating_add(block_len).min(section_end);

            match &key {
                b"Mtrn" | b"Mt16" | b"Mt32" => {
                    has_merged_alpha = true;
                }
                b"Lr16" | b"Lr32" | b"Layr" => {
                    if layer_records.is_empty() && data_end > data_start {
                        let lr_depth = match &key {
                            b"Lr16" => PsdDepth::Sixteen,
                            b"Lr32" => PsdDepth::ThirtyTwo,
                            _ => depth,
                        };
                        let slice = &bytes[data_start as usize..data_end as usize];
                        let mut sub_cursor = PsdCursor::new(slice);
                        let (merged_alpha, gc, records) =
                            parse_layer_info(&mut sub_cursor, is_psb, lr_depth)?;
                        if merged_alpha {
                            has_merged_alpha = true;
                        }
                        group_count = gc;
                        layer_records = records;
                    }
                }
                b"Patt" | b"Pat2" | b"Pat3" => {
                    if data_end > data_start {
                        let slice = &bytes[data_start as usize..data_end as usize];
                        patterns.extend(effects::parse_patt_block(slice));
                    }
                }
                _ => {}
            }

            // Advance past block payload; section-level tagged blocks are typically padded to 4 bytes
            let mut next_pos = data_end;
            if next_pos < section_end {
                let np = next_pos as usize;
                let starts_sig = np + 4 <= section_end as usize
                    && (&bytes[np..np + 4] == SIGNATURE_EIGHT_BIM
                        || &bytes[np..np + 4] == SIGNATURE_EIGHT_B64);
                if !starts_sig {
                    let rem = (block_len % 4) as u64;
                    if rem != 0 {
                        let pad4 = 4 - rem;
                        let cand = next_pos.saturating_add(pad4).min(section_end);
                        let cp = cand as usize;
                        if cand == section_end
                            || (cp + 4 <= section_end as usize
                                && (&bytes[cp..cp + 4] == SIGNATURE_EIGHT_BIM
                                    || &bytes[cp..cp + 4] == SIGNATURE_EIGHT_B64))
                        {
                            next_pos = cand;
                        }
                    }
                }
            }
            cursor
                .try_seek(next_pos)
                .map_err(|_| PsdLayerError::UnexpectedEof {})?;
        }

        let mut section = LayerAndMaskInformationSection::decode_layers(
            layer_records,
            group_count,
            (psd_width, psd_height),
        )?;
        section.has_merged_alpha = has_merged_alpha;
        section.patterns = patterns;
        Ok(section)
    }

    fn decode_layers(
        layer_records: Vec<(LayerRecord, LayerChannels)>,
        group_count: usize,
        psd_size: (u32, u32),
    ) -> Result<LayerAndMaskInformationSection, PsdLayerError> {
        let mut layers = Layers::with_capacity(layer_records.len());
        let mut groups = Groups::with_capacity(group_count);

        // Create stack with root-level frame (records are already reversed to top-to-bottom order).
        let mut stack: Vec<Frame> = vec![Frame {
            start_idx: 0,
            header_record: None,
            header_channels: None,
            group_id: 0,
            parent_group_id: 0,
            children: Vec::new(),
        }];

        // Viewed group counter
        let mut already_viewed = 0u32;

        for (layer_record, channels) in layer_records.into_iter() {
            let current_group_id = stack.last().map(|f| f.group_id).unwrap_or(0);

            match layer_record.divider_type {
                // Top-to-bottom order: OpenFolder / CloseFolder appears FIRST and carries the
                // real group metadata (name, visibility, opacity, iOpa, knko, lsct blend mode,
                // clipping_mask, and group mask channels).
                Some(GroupDivider::CloseFolder) | Some(GroupDivider::OpenFolder) => {
                    already_viewed += 1;

                    let frame = Frame {
                        start_idx: layers.len(),
                        header_record: Some(layer_record),
                        header_channels: Some(channels),
                        group_id: already_viewed,
                        parent_group_id: current_group_id,
                        children: Vec::new(),
                    };

                    stack.push(frame);
                }

                // BoundingSection appears LAST (at the bottom of the group) and closes the frame.
                Some(GroupDivider::BoundingSection) => {
                    if stack.len() > 1 {
                        let frame = stack.pop().unwrap();
                        let range = Range {
                            start: frame.start_idx,
                            end: layers.len(),
                        };
                        let header = frame.header_record.as_ref().unwrap_or(&layer_record);
                        let header_channels = frame.header_channels.unwrap_or_default();

                        groups.push(PsdGroup::new(
                            header.name.clone(),
                            frame.group_id,
                            range,
                            header,
                            psd_size.0,
                            psd_size.1,
                            if frame.parent_group_id > 0 {
                                Some(frame.parent_group_id)
                            } else {
                                None
                            },
                            header_channels,
                        ));

                        if let Some(parent) = stack.last_mut() {
                            parent.children.push(PsdNode::Group {
                                group_id: frame.group_id,
                                children: frame.children,
                            });
                        }
                    }
                }

                _ => {
                    let psd_layer = LayerAndMaskInformationSection::read_layer(
                        &layer_record,
                        current_group_id,
                        psd_size,
                        channels,
                    )?;

                    let layer_idx = layers.len();
                    layers.push(psd_layer.name.clone(), psd_layer);
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(PsdNode::Layer(layer_idx));
                    }
                }
            };
        }

        // Defensive closure for malformed PSDs missing a trailing BoundingSection
        while stack.len() > 1 {
            let frame = stack.pop().unwrap();
            let range = Range {
                start: frame.start_idx,
                end: layers.len(),
            };
            if let Some(header) = frame.header_record.as_ref() {
                let header_channels = frame.header_channels.unwrap_or_default();
                groups.push(PsdGroup::new(
                    header.name.clone(),
                    frame.group_id,
                    range,
                    header,
                    psd_size.0,
                    psd_size.1,
                    if frame.parent_group_id > 0 {
                        Some(frame.parent_group_id)
                    } else {
                        None
                    },
                    header_channels,
                ));
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(PsdNode::Group {
                        group_id: frame.group_id,
                        children: frame.children,
                    });
                }
            } else if let Some(parent) = stack.last_mut() {
                parent.children.extend(frame.children);
            }
        }

        let layer_tree = stack.pop().map(|root| root.children).unwrap_or_default();

        Ok(LayerAndMaskInformationSection {
            layers,
            groups,
            layer_tree,
            has_merged_alpha: false,
            patterns: Vec::new(),
        })
    }

    fn read_layer(
        layer_record: &LayerRecord,
        parent_id: u32,
        psd_size: (u32, u32),
        channels: LayerChannels,
    ) -> Result<PsdLayer, PsdLayerError> {
        Ok(PsdLayer::new(
            layer_record,
            psd_size.0,
            psd_size.1,
            if parent_id > 0 { Some(parent_id) } else { None },
            channels,
        ))
    }
}

/// Parse a LayerInfo / Lr16 / Lr32 payload starting at `layer_count: i16`.
fn parse_layer_info(
    cursor: &mut PsdCursor,
    is_psb: bool,
    depth: PsdDepth,
) -> Result<(bool, usize, Vec<(LayerRecord, LayerChannels)>), PsdLayerError> {
    if cursor.remaining() < 2 {
        return Ok((false, 0, Vec::new()));
    }

    let raw_layer_count = cursor
        .try_read_i16()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;
    let has_merged_alpha = raw_layer_count < 0;
    let layer_count = raw_layer_count.unsigned_abs();

    let mut groups_count = 0;
    let mut layer_records = Vec::with_capacity((layer_count as usize).min(cursor.remaining() / 18));

    for _ in 0..layer_count {
        let layer_record = read_layer_record(cursor, is_psb)?;

        if matches!(
            layer_record.divider_type,
            Some(GroupDivider::BoundingSection)
        ) {
            groups_count += 1;
        }

        layer_records.push(layer_record);
    }

    let mut result = Vec::with_capacity(layer_records.len());
    for layer_record in layer_records {
        let channels = read_layer_channels(cursor, &layer_record, is_psb, depth)?;
        result.push((layer_record, channels));
    }

    // Photoshop stores layers bottom-to-top; reverse to top-to-bottom.
    result.reverse();
    Ok((has_merged_alpha, groups_count, result))
}

/// Reads layer channels safely according to each channel's own rectangle (including -2 / -3 masks)
/// and compression type (0=Raw, 1=RLE, 2=ZIP, 3=ZIP+Prediction).
fn read_layer_channels(
    cursor: &mut PsdCursor,
    layer_record: &LayerRecord,
    is_psb: bool,
    depth: PsdDepth,
) -> Result<LayerChannels, PsdLayerError> {
    let mut channels = HashMap::with_capacity(layer_record.channel_data_lengths.len());

    for &(channel_kind, total_channel_len) in layer_record.channel_data_lengths.iter() {
        let (ch_w, ch_h) = layer_record.channel_dimensions(channel_kind);

        if total_channel_len < 2 {
            let skip = usize::try_from(total_channel_len).unwrap_or(0);
            if skip > 0 {
                cursor
                    .try_read(skip)
                    .map_err(|_| PsdLayerError::UnexpectedEof {})?;
            }
            channels.insert(channel_kind, ChannelBytes::RawData(Vec::new()));
            continue;
        }

        let compression_raw = cursor
            .try_read_u16()
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;
        let compression = PsdChannelCompression::new(compression_raw).ok_or(
            PsdLayerError::InvalidCompression {
                compression: compression_raw,
            },
        )?;

        let data_len =
            usize::try_from(total_channel_len - 2).map_err(|_| PsdLayerError::UnexpectedEof {})?;
        let channel_data = cursor
            .try_read(data_len)
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;

        if data_len == 0 {
            channels.insert(channel_kind, ChannelBytes::RawData(Vec::new()));
            continue;
        }

        let channel_bytes = match compression {
            PsdChannelCompression::RawData => ChannelBytes::RawData(channel_data.to_vec()),
            PsdChannelCompression::RleCompressed => {
                if ch_h == 0 || ch_w == 0 {
                    ChannelBytes::RawData(Vec::new())
                } else {
                    let count_size = if is_psb { 4usize } else { 2usize };
                    let scanlines = ch_h as usize;
                    match scanlines.checked_mul(count_size) {
                        Some(table_bytes) if table_bytes <= channel_data.len() => {
                            let mut scanline_lengths = Vec::with_capacity(scanlines);
                            let table = &channel_data[..table_bytes];
                            if is_psb {
                                for chunk in table.chunks_exact(4) {
                                    let len = u32::from_be_bytes([
                                        chunk[0], chunk[1], chunk[2], chunk[3],
                                    ]) as usize;
                                    scanline_lengths.push(len);
                                }
                            } else {
                                for chunk in table.chunks_exact(2) {
                                    let len = u16::from_be_bytes([chunk[0], chunk[1]]) as usize;
                                    scanline_lengths.push(len);
                                }
                            }
                            ChannelBytes::RleCompressed {
                                data: channel_data[table_bytes..].to_vec(),
                                scanline_lengths,
                            }
                        }
                        _ => {
                            // Defensive fallback: avoid out-of-bounds panic if mask height or
                            // corrupted header disagrees with channel byte length.
                            ChannelBytes::RawData(Vec::new())
                        }
                    }
                }
            }
            PsdChannelCompression::ZipWithoutPrediction => ChannelBytes::ZipWithoutPrediction {
                data: channel_data.to_vec(),
                expected_len: depth.row_bytes(ch_w).saturating_mul(ch_h as usize),
            },
            PsdChannelCompression::ZipWithPrediction => ChannelBytes::ZipWithPrediction {
                data: channel_data.to_vec(),
                width: ch_w,
                height: ch_h,
                depth,
            },
        };

        channels.insert(channel_kind, channel_bytes);
    }

    Ok(channels)
}

/// Read a single Layer Record using bounds-checked reads and strict `extra_data_end` clamping.
fn read_layer_record(cursor: &mut PsdCursor, is_psb: bool) -> Result<LayerRecord, PsdLayerError> {
    let mut channel_data_lengths = Vec::new();

    // Photoshop half-open rectangle [top, bottom) x [left, right)
    let top = cursor
        .try_read_i32()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;
    let left = cursor
        .try_read_i32()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;
    let bottom = cursor
        .try_read_i32()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;
    let right = cursor
        .try_read_i32()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;

    let channel_count = cursor
        .try_read_u16()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;

    let mut has_real_mask_channel = false;
    for _ in 0..channel_count {
        let channel_id = cursor
            .try_read_i16()
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;
        let channel_kind =
            PsdChannelKind::new(channel_id).ok_or(PsdLayerError::InvalidChannel { channel_id })?;
        if channel_kind == PsdChannelKind::RealUserSuppliedLayerMask {
            has_real_mask_channel = true;
        }

        let channel_length = cursor
            .try_read_length(is_psb)
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;

        channel_data_lengths.push((channel_kind, channel_length));
    }

    // Blend mode signature ('8BIM')
    let _blend_sig = cursor
        .try_read_4()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;

    let mut key = [0u8; 4];
    key.copy_from_slice(
        cursor
            .try_read_4()
            .map_err(|_| PsdLayerError::UnexpectedEof {})?,
    );
    let blend_mode =
        BlendMode::match_mode(key).ok_or(PsdLayerError::UnknownBlendingMode { mode: key })?;

    let opacity = cursor
        .try_read_u8()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;

    let clipping_base = cursor
        .try_read_u8()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?
        != 0;

    // Flags: bit 0 = transparency protected, bit 1 = 0 for visible / 1 for hidden
    let flags = cursor
        .try_read_u8()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;
    let transparency_protected = (flags & 0x01) != 0;
    let visible = (flags & (1 << 1)) == 0;

    // Filler
    let _filler = cursor
        .try_read_u8()
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;

    // Extra data field length and strict end boundary
    let extra_data_len = cursor
        .try_read_u32()
        .map_err(|_| PsdLayerError::UnexpectedEof {})? as u64;
    let extra_data_start = cursor.position();
    let extra_data_end = extra_data_start
        .checked_add(extra_data_len)
        .ok_or(PsdLayerError::UnexpectedEof {})?;
    if extra_data_end as usize > cursor.len() {
        return Err(PsdLayerError::UnexpectedEof {});
    }

    // 1. Layer mask / adjustment layer data
    let mut mask_rect = None;
    let mut real_mask_rect = None;
    let mut mask_data = None;
    if cursor.position().saturating_add(4) <= extra_data_end {
        let mask_data_len = cursor
            .try_read_u32()
            .map_err(|_| PsdLayerError::UnexpectedEof {})? as usize;
        let mask_end = cursor
            .position()
            .saturating_add(mask_data_len as u64)
            .min(extra_data_end);
        let actual_mask_len = (mask_end - cursor.position()) as usize;
        let mask_slice = cursor
            .try_read(actual_mask_len)
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;

        if mask_slice.len() >= 18 {
            let mt =
                i32::from_be_bytes([mask_slice[0], mask_slice[1], mask_slice[2], mask_slice[3]]);
            let ml =
                i32::from_be_bytes([mask_slice[4], mask_slice[5], mask_slice[6], mask_slice[7]]);
            let mb =
                i32::from_be_bytes([mask_slice[8], mask_slice[9], mask_slice[10], mask_slice[11]]);
            let mr = i32::from_be_bytes([
                mask_slice[12],
                mask_slice[13],
                mask_slice[14],
                mask_slice[15],
            ]);
            let default_color = mask_slice[16];
            let mask_flags = mask_slice[17];
            mask_rect = Some((mt, ml, mb, mr));

            // Real user mask (channel -3) occupies bytes 18..36 BEFORE mask parameters when
            // channel -3 exists (or when len >= 36 without the parameters-applied bit 0x10).
            let mut real_flags = None;
            let mut real_default_color = None;
            let mut real_rect = None;
            let has_real_block =
                mask_slice.len() >= 36 && (has_real_mask_channel || (mask_flags & 0x10) == 0);
            let param_start = if has_real_block {
                real_flags = Some(mask_slice[18]);
                real_default_color = Some(mask_slice[19]);
                let rt = i32::from_be_bytes([
                    mask_slice[20],
                    mask_slice[21],
                    mask_slice[22],
                    mask_slice[23],
                ]);
                let rl = i32::from_be_bytes([
                    mask_slice[24],
                    mask_slice[25],
                    mask_slice[26],
                    mask_slice[27],
                ]);
                let rb = i32::from_be_bytes([
                    mask_slice[28],
                    mask_slice[29],
                    mask_slice[30],
                    mask_slice[31],
                ]);
                let rr = i32::from_be_bytes([
                    mask_slice[32],
                    mask_slice[33],
                    mask_slice[34],
                    mask_slice[35],
                ]);
                real_rect = Some((rt, rl, rb, rr));
                real_mask_rect = real_rect;
                36usize
            } else {
                18usize
            };

            let mut user_mask_density = None;
            let mut user_mask_feather = None;
            let mut vector_mask_density = None;
            let mut vector_mask_feather = None;

            if (mask_flags & 0x10) != 0 && param_start < mask_slice.len() {
                let param_flags = mask_slice[param_start];
                let mut p = param_start + 1;
                if (param_flags & 0x01) != 0 && p < mask_slice.len() {
                    user_mask_density = Some(mask_slice[p]);
                    p += 1;
                }
                if (param_flags & 0x02) != 0 && p + 8 <= mask_slice.len() {
                    let f = f64::from_be_bytes([
                        mask_slice[p],
                        mask_slice[p + 1],
                        mask_slice[p + 2],
                        mask_slice[p + 3],
                        mask_slice[p + 4],
                        mask_slice[p + 5],
                        mask_slice[p + 6],
                        mask_slice[p + 7],
                    ]);
                    if f.is_finite() {
                        user_mask_feather = Some(f);
                    }
                    p += 8;
                }
                if (param_flags & 0x04) != 0 && p < mask_slice.len() {
                    vector_mask_density = Some(mask_slice[p]);
                    p += 1;
                }
                if (param_flags & 0x08) != 0 && p + 8 <= mask_slice.len() {
                    let f = f64::from_be_bytes([
                        mask_slice[p],
                        mask_slice[p + 1],
                        mask_slice[p + 2],
                        mask_slice[p + 3],
                        mask_slice[p + 4],
                        mask_slice[p + 5],
                        mask_slice[p + 6],
                        mask_slice[p + 7],
                    ]);
                    if f.is_finite() {
                        vector_mask_feather = Some(f);
                    }
                }
            }

            mask_data = Some(LayerMaskData {
                top: mt,
                left: ml,
                bottom: mb,
                right: mr,
                default_color,
                flags: mask_flags,
                real_flags,
                real_default_color,
                real_rect,
                user_mask_density,
                user_mask_feather,
                vector_mask_density,
                vector_mask_feather,
            });
        }
    }

    // 2. Layer blending ranges data
    if cursor.position().saturating_add(4) <= extra_data_end {
        let blending_len = cursor
            .try_read_u32()
            .map_err(|_| PsdLayerError::UnexpectedEof {})? as u64;
        let next_pos = cursor
            .position()
            .saturating_add(blending_len)
            .min(extra_data_end);
        cursor
            .try_seek(next_pos)
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;
    }

    // 3. Layer name (Pascal string padded to multiple of 4 bytes)
    let mut name = if cursor.position() < extra_data_end {
        let name_len = cursor
            .try_read_u8()
            .map_err(|_| PsdLayerError::UnexpectedEof {})? as usize;
        let max_name = (extra_data_end - cursor.position()) as usize;
        let actual_len = name_len.min(max_name);
        let name_bytes = cursor
            .try_read(actual_len)
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;
        let parsed = String::from_utf8_lossy(name_bytes).to_string();

        let total = actual_len + 1;
        let pad = (4 - (total % 4)) % 4;
        let pad_pos = cursor
            .position()
            .saturating_add(pad as u64)
            .min(extra_data_end);
        cursor
            .try_seek(pad_pos)
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;
        parsed
    } else {
        String::new()
    };

    // 4. Additional Layer Information tagged blocks, strictly bounded by `extra_data_end`
    let mut divider_type = None;
    let mut divider_blend_mode = None;
    let mut fill_opacity = 255u8;
    let mut knockout = 0u8;
    let mut blend_clipped_elements = true;
    let mut blend_interior_effects_as_group = false;
    let mut layer_mask_hides_effects = false;
    let mut vector_mask_hides_effects = false;
    let mut solid_color = None;
    let mut gradient_fill = None;
    let mut pattern_fill = None;
    let mut has_vector_mask = false;
    let mut vector_mask_disabled = false;
    let mut vector_mask_invert = false;
    let mut vector_mask = None;
    let mut adjustment: Option<adjustment::AdjustmentLayerData> = None;
    let mut has_cged_override = false;
    let mut artboard: Option<adjustment::ArtboardData> = None;
    let mut effects: Option<effects::LayerEffects> = None;
    let mut effects_priority: u8 = 0; // 1=lrFX, 2=lfx2/lfxs, 3=lmfx
    let mut has_vector_shape_content = false;
    let mut reference_point: Option<(f64, f64)> = None;

    while cursor.position().saturating_add(12) <= extra_data_end {
        let sig_peek = match cursor.try_peek_4() {
            Ok(s) => s,
            Err(_) => break,
        };
        if sig_peek != SIGNATURE_EIGHT_BIM && sig_peek != SIGNATURE_EIGHT_B64 {
            break;
        }

        let sig_slice = cursor
            .try_read_4()
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;
        let mut block_key = [0u8; 4];
        block_key.copy_from_slice(
            cursor
                .try_read_4()
                .map_err(|_| PsdLayerError::UnexpectedEof {})?,
        );

        let len_64 = is_psb
            && (sig_slice == SIGNATURE_EIGHT_B64 || is_psb_64bit_tagged_block_key(&block_key));
        let len_size = if len_64 { 8u64 } else { 4u64 };
        if cursor.position().saturating_add(len_size) > extra_data_end {
            break;
        }
        let block_len = cursor
            .try_read_length(len_64)
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;

        let data_start = cursor.position();
        let data_end = data_start.saturating_add(block_len).min(extra_data_end);
        let sub_bytes = &cursor.get_ref()[data_start as usize..data_end as usize];

        match &block_key {
            KEY_UNICODE_LAYER_NAME => {
                if !sub_bytes.is_empty() {
                    let mut sub = PsdCursor::new(sub_bytes);
                    if let Ok(unicode_name) = sub.try_read_unicode_string_padding(1) {
                        name = unicode_name;
                    }
                }
            }
            KEY_SECTION_DIVIDER_SETTING | KEY_NESTED_SECTION_DIVIDER_SETTING => {
                if sub_bytes.len() >= 4 {
                    let raw_div = i32::from_be_bytes([
                        sub_bytes[0],
                        sub_bytes[1],
                        sub_bytes[2],
                        sub_bytes[3],
                    ]);
                    divider_type = GroupDivider::match_divider(raw_div);
                    if sub_bytes.len() >= 12 && &sub_bytes[4..8] == &SIGNATURE_EIGHT_BIM {
                        let mode_key = [sub_bytes[8], sub_bytes[9], sub_bytes[10], sub_bytes[11]];
                        if let Some(bm) = BlendMode::match_mode(mode_key) {
                            divider_blend_mode = Some(bm);
                        }
                    }
                }
            }
            KEY_FILL_OPACITY => {
                if !sub_bytes.is_empty() {
                    fill_opacity = sub_bytes[0];
                }
            }
            KEY_KNOCKOUT => {
                if !sub_bytes.is_empty() {
                    knockout = sub_bytes[0];
                }
            }
            KEY_BLEND_CLIPPING_ELEMENTS => {
                if !sub_bytes.is_empty() {
                    blend_clipped_elements = sub_bytes[0] != 0;
                }
            }
            KEY_BLEND_INTERIOR_ELEMENTS => {
                if !sub_bytes.is_empty() {
                    blend_interior_effects_as_group = sub_bytes[0] != 0;
                }
            }
            KEY_LAYER_MASK_HIDES_EFFECTS => {
                if !sub_bytes.is_empty() {
                    layer_mask_hides_effects = sub_bytes[0] != 0;
                }
            }
            KEY_VECTOR_MASK_HIDES_EFFECTS => {
                if !sub_bytes.is_empty() {
                    vector_mask_hides_effects = sub_bytes[0] != 0;
                }
            }
            KEY_SOLID_COLOR => {
                if let Some(rgb) = parse_solid_color_block(sub_bytes) {
                    solid_color = Some(rgb);
                }
            }
            KEY_GRADIENT_FILL => {
                if let Some(grad) = parse_gradient_fill_block(sub_bytes) {
                    gradient_fill = Some(grad);
                }
            }
            KEY_PATTERN_FILL => {
                if let Some(pat) = effects::parse_ptfl_block(sub_bytes) {
                    pattern_fill = Some(pat);
                }
            }
            KEY_EFFECTS_MULTI => {
                if let Some(fx) = effects::parse_lfx2_block(sub_bytes) {
                    effects = Some(fx);
                    effects_priority = 3;
                }
            }
            KEY_EFFECTS_OBJ | KEY_EFFECTS_GROUP => {
                if effects_priority < 2 {
                    if let Some(fx) = effects::parse_lfx2_block(sub_bytes) {
                        effects = Some(fx);
                        effects_priority = 2;
                    }
                }
            }
            KEY_EFFECTS_LEGACY => {
                if effects_priority < 1 {
                    if let Some(fx) = effects::parse_lrfx_block(sub_bytes) {
                        effects = Some(fx);
                        effects_priority = 1;
                    }
                }
            }
            KEY_VECTOR_MASK | KEY_VECTOR_MASK_CS6 => {
                has_vector_mask = true;
                if let Some(parsed_vmsk) = parse_vector_mask_block(sub_bytes) {
                    vector_mask_invert = parsed_vmsk.invert;
                    vector_mask_disabled = parsed_vmsk.disabled;
                    vector_mask = Some(parsed_vmsk);
                } else if sub_bytes.len() >= 8 {
                    let vflags = u32::from_be_bytes([
                        sub_bytes[4],
                        sub_bytes[5],
                        sub_bytes[6],
                        sub_bytes[7],
                    ]);
                    vector_mask_invert = (vflags & 0x01) != 0;
                    vector_mask_disabled = (vflags & 0x04) != 0;
                }
            }
            KEY_ARTBOARD_B | KEY_ARTBOARD_D | KEY_ARTBOARD_ABDD => {
                if let Some(ab) = adjustment::parse_artboard_block(sub_bytes) {
                    artboard = Some(ab);
                }
            }
            KEY_ADJ_INVERT => {
                adjustment = Some(adjustment::AdjustmentLayerData::Invert);
            }
            KEY_ADJ_THRESHOLD => {
                if let Some(adj) = adjustment::parse_thrs_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_POSTERIZE => {
                if let Some(adj) = adjustment::parse_post_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_BRIGHTNESS_CONTRAST => {
                if !has_cged_override {
                    if let Some(adj) = adjustment::parse_brit_block(sub_bytes) {
                        adjustment = Some(adj);
                    }
                }
            }
            KEY_ADJ_BRIGHTNESS_CONTRAST_MODERN => {
                if let Some(adj) = adjustment::parse_cged_block(sub_bytes) {
                    adjustment = Some(adj);
                    has_cged_override = true;
                }
            }
            KEY_ADJ_EXPOSURE => {
                if let Some(adj) = adjustment::parse_expa_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_LEVELS => {
                if let Some(adj) = adjustment::parse_levl_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_CURVES => {
                if let Some(adj) = adjustment::parse_curv_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_HUE_SATURATION => {
                if let Some(adj) = adjustment::parse_hue2_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_COLOR_BALANCE => {
                if let Some(adj) = adjustment::parse_blnc_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_BLACK_WHITE => {
                if let Some(adj) = adjustment::parse_blwh_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_CHANNEL_MIXER => {
                if let Some(adj) = adjustment::parse_mixr_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_PHOTO_FILTER => {
                if let Some(adj) = adjustment::parse_phfl_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_VIBRANCE => {
                if let Some(adj) = adjustment::parse_viba_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_GRADIENT_MAP => {
                if let Some(adj) = adjustment::parse_grdm_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            KEY_ADJ_SELECTIVE_COLOR => {
                if let Some(adj) = adjustment::parse_selc_block(sub_bytes) {
                    adjustment = Some(adj);
                }
            }
            b"vstk" | b"vscg" => {
                has_vector_shape_content = true;
            }
            KEY_REFERENCE_POINT => {
                if sub_bytes.len() >= 16 {
                    let rx = f64::from_be_bytes([
                        sub_bytes[0],
                        sub_bytes[1],
                        sub_bytes[2],
                        sub_bytes[3],
                        sub_bytes[4],
                        sub_bytes[5],
                        sub_bytes[6],
                        sub_bytes[7],
                    ]);
                    let ry = f64::from_be_bytes([
                        sub_bytes[8],
                        sub_bytes[9],
                        sub_bytes[10],
                        sub_bytes[11],
                        sub_bytes[12],
                        sub_bytes[13],
                        sub_bytes[14],
                        sub_bytes[15],
                    ]);
                    if rx.is_finite() && ry.is_finite() {
                        reference_point = Some((rx, ry));
                    }
                }
            }
            _ => {}
        }

        // Advance to end of block payload, handling even/4-byte padding safely within extra_data_end
        let mut next_pos = data_end;
        let full_buf = cursor.get_ref();
        if next_pos < extra_data_end {
            let np = next_pos as usize;
            let has_sig = np + 4 <= extra_data_end as usize
                && (&full_buf[np..np + 4] == SIGNATURE_EIGHT_BIM
                    || &full_buf[np..np + 4] == SIGNATURE_EIGHT_B64);
            if !has_sig {
                // Layer-level tagged blocks are normally padded to even length; some writers pad to 4
                let mut advanced = false;
                for pad in [1u64, 2, 3] {
                    let cand = next_pos.saturating_add(pad);
                    if cand <= extra_data_end {
                        let cp = cand as usize;
                        if cand == extra_data_end
                            || (cp + 4 <= extra_data_end as usize
                                && (&full_buf[cp..cp + 4] == SIGNATURE_EIGHT_BIM
                                    || &full_buf[cp..cp + 4] == SIGNATURE_EIGHT_B64))
                        {
                            next_pos = cand;
                            advanced = true;
                            break;
                        }
                    }
                }
                if !advanced && (block_len % 2 == 1) {
                    next_pos = next_pos.saturating_add(1).min(extra_data_end);
                }
            }
        }
        cursor
            .try_seek(next_pos)
            .map_err(|_| PsdLayerError::UnexpectedEof {})?;
    }

    // Always land cleanly on extra_data_end so the next LayerRecord is aligned
    cursor
        .try_seek(extra_data_end)
        .map_err(|_| PsdLayerError::UnexpectedEof {})?;

    Ok(LayerRecord {
        name,
        channel_data_lengths,
        top,
        left,
        bottom,
        right,
        mask_rect,
        real_mask_rect,
        mask_data,
        visible,
        opacity,
        fill_opacity,
        knockout,
        blend_clipped_elements,
        blend_interior_effects_as_group,
        layer_mask_hides_effects,
        vector_mask_hides_effects,
        transparency_protected,
        clipping_base,
        blend_mode,
        divider_blend_mode,
        divider_type,
        solid_color,
        gradient_fill,
        pattern_fill,
        has_vector_mask,
        vector_mask_disabled,
        vector_mask_invert,
        vector_mask,
        adjustment,
        artboard,
        effects,
        has_vector_shape_content,
        reference_point,
    })
}

fn parse_vector_mask_block(bytes: &[u8]) -> Option<VectorMaskData> {
    if bytes.len() < 8 {
        return None;
    }
    let version = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if version != 3 {
        return None;
    }
    let vflags = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let invert = (vflags & 0x01) != 0;
    let disabled = (vflags & 0x04) != 0;

    let mut initial_fill_rule = 0u16;
    let mut subpaths: Vec<VectorSubpath> = Vec::new();
    let mut current_subpath: Option<(usize, VectorSubpath)> = None;

    const FIXED_SCALE: f64 = 16_777_216.0; // 2^24
    let mut pos = 8usize;
    while pos + 26 <= bytes.len() {
        let rec = &bytes[pos..pos + 26];
        pos += 26;
        let selector = u16::from_be_bytes([rec[0], rec[1]]);
        match selector {
            0 | 3 => {
                if let Some((_, sp)) = current_subpath.take() {
                    if !sp.knots.is_empty() {
                        subpaths.push(sp);
                    }
                }
                let count = u16::from_be_bytes([rec[2], rec[3]]) as usize;
                let op = i16::from_be_bytes([rec[4], rec[5]]);
                current_subpath = Some((
                    count,
                    VectorSubpath {
                        closed: selector == 0,
                        operation: op,
                        knots: Vec::with_capacity(count.min(1024)),
                    },
                ));
            }
            1 | 2 | 4 | 5 => {
                let read_fixed = |off: usize| -> f64 {
                    let raw =
                        i32::from_be_bytes([rec[off], rec[off + 1], rec[off + 2], rec[off + 3]]);
                    (raw as f64) / FIXED_SCALE
                };
                // Photoshop path knot order: (ctrl_in_y, ctrl_in_x, anchor_y, anchor_x, ctrl_out_y, ctrl_out_x)
                let c1y = read_fixed(2);
                let c1x = read_fixed(6);
                let ay = read_fixed(10);
                let ax = read_fixed(14);
                let c2y = read_fixed(18);
                let c2x = read_fixed(22);
                let knot = VectorBezierKnot {
                    ctrl_in: (c1x, c1y),
                    anchor: (ax, ay),
                    ctrl_out: (c2x, c2y),
                };
                if let Some((expected, ref mut sp)) = current_subpath {
                    sp.knots.push(knot);
                    if sp.knots.len() >= expected {
                        if let Some((_, finished)) = current_subpath.take() {
                            subpaths.push(finished);
                        }
                    }
                }
            }
            8 => {
                initial_fill_rule = u16::from_be_bytes([rec[2], rec[3]]);
            }
            _ => {}
        }
    }

    if let Some((_, sp)) = current_subpath.take() {
        if !sp.knots.is_empty() {
            subpaths.push(sp);
        }
    }

    Some(VectorMaskData {
        invert,
        disabled,
        initial_fill_rule,
        subpaths,
    })
}

fn descriptor_field_f64(field: &DescriptorField) -> Option<f64> {
    match field {
        DescriptorField::Double(v) if v.is_finite() => Some(*v),
        DescriptorField::Integer(v) => Some(*v as f64),
        DescriptorField::LargeInteger(v) => Some(*v as f64),
        DescriptorField::UnitFloat(u) => match u {
            UnitFloatStructure::Angle(v)
            | UnitFloatStructure::Density(v)
            | UnitFloatStructure::Distance(v)
            | UnitFloatStructure::None(v)
            | UnitFloatStructure::Percent(v)
            | UnitFloatStructure::Pixels(v)
            | UnitFloatStructure::Points(v)
                if v.is_finite() =>
            {
                Some(*v)
            }
            _ => None,
        },
        _ => None,
    }
}

fn extract_gradient_stop_color(
    clr: &DescriptorStructure,
) -> Option<([u8; 3], layer::GradientStopColor)> {
    let get = |k: &str| clr.fields.get(k).and_then(descriptor_field_f64);
    let rgb_u8 = extract_color_rgb(clr)?;
    let raw = match clr.class_id.as_slice() {
        b"RGBC" => layer::GradientStopColor::Rgb([
            get("Rd  ")?.clamp(0.0, 255.0),
            get("Grn ")?.clamp(0.0, 255.0),
            get("Bl  ")?.clamp(0.0, 255.0),
        ]),
        b"Grsc" => layer::GradientStopColor::Gray(get("Gry ")?.clamp(0.0, 100.0)),
        b"CMYC" => layer::GradientStopColor::Cmyk([
            get("Cyn ")?.clamp(0.0, 100.0),
            get("Mgnt")?.clamp(0.0, 100.0),
            get("Ylw ")?.clamp(0.0, 100.0),
            get("Blck")?.clamp(0.0, 100.0),
        ]),
        b"LbCl" => layer::GradientStopColor::Lab([get("Lmnc")?, get("A   ")?, get("B   ")?]),
        _ => layer::GradientStopColor::Rgb([rgb_u8[0] as f64, rgb_u8[1] as f64, rgb_u8[2] as f64]),
    };
    Some((rgb_u8, raw))
}

fn extract_color_rgb(clr: &DescriptorStructure) -> Option<[u8; 3]> {
    let get = |k: &str| clr.fields.get(k).and_then(descriptor_field_f64);
    match clr.class_id.as_slice() {
        b"RGBC" => {
            let r = get("Rd  ")?.clamp(0.0, 255.0).round() as u8;
            let g = get("Grn ")?.clamp(0.0, 255.0).round() as u8;
            let b = get("Bl  ")?.clamp(0.0, 255.0).round() as u8;
            Some([r, g, b])
        }
        b"Grsc" => {
            // Photoshop Grayscale descriptor stores black ink % (0 = white, 100 = black)
            let k = get("Gry ")?.clamp(0.0, 100.0) / 100.0;
            let v = ((1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
            Some([v, v, v])
        }
        b"CMYC" => {
            let c = get("Cyn ")?.clamp(0.0, 100.0) / 100.0;
            let m = get("Mgnt")?.clamp(0.0, 100.0) / 100.0;
            let y = get("Ylw ")?.clamp(0.0, 100.0) / 100.0;
            let k = get("Blck")?.clamp(0.0, 100.0) / 100.0;
            let r = ((1.0 - c) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
            let g = ((1.0 - m) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
            let b = ((1.0 - y) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
            Some([r, g, b])
        }
        b"LbCl" => {
            let l = get("Lmnc")? as f32;
            let a = get("A   ")? as f32;
            let b = get("B   ")? as f32;
            Some(lab_d50_to_srgb_u8(l, a, b))
        }
        b"HSBC" => {
            let h = (get("H   ")? % 360.0 + 360.0) % 360.0;
            let s = get("Strt")?.clamp(0.0, 100.0) / 100.0;
            let v = get("Brgh")?.clamp(0.0, 100.0) / 100.0;
            let c = v * s;
            let hp = h / 60.0;
            let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
            let (r1, g1, b1) = if hp < 1.0 {
                (c, x, 0.0)
            } else if hp < 2.0 {
                (x, c, 0.0)
            } else if hp < 3.0 {
                (0.0, c, x)
            } else if hp < 4.0 {
                (0.0, x, c)
            } else if hp < 5.0 {
                (x, 0.0, c)
            } else {
                (c, 0.0, x)
            };
            let m = v - c;
            Some([
                ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
                ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
                ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ])
        }
        _ => {
            // Fallback: try RGBC keys if present
            if let (Some(r), Some(g), Some(b)) = (get("Rd  "), get("Grn "), get("Bl  ")) {
                Some([
                    r.clamp(0.0, 255.0).round() as u8,
                    g.clamp(0.0, 255.0).round() as u8,
                    b.clamp(0.0, 255.0).round() as u8,
                ])
            } else {
                None
            }
        }
    }
}

fn lab_d50_to_srgb_u8(l: f32, a: f32, b: f32) -> [u8; 3] {
    const DELTA: f32 = 6.0 / 29.0;
    const DELTA_SQ_3: f32 = 3.0 * DELTA * DELTA;
    const FOUR_29: f32 = 4.0 / 29.0;

    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let f_inv = |t: f32| -> f32 {
        if t > DELTA {
            t * t * t
        } else {
            DELTA_SQ_3 * (t - FOUR_29)
        }
    };

    let x50 = 0.964_22 * f_inv(fx);
    let y50 = 1.000_00 * f_inv(fy);
    let z50 = 0.825_21 * f_inv(fz);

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

fn parse_solid_color_block(bytes: &[u8]) -> Option<[u8; 3]> {
    if bytes.len() < 4 {
        return None;
    }
    let mut sub = PsdCursor::new(bytes);
    let version = sub.try_read_u32().ok()?;
    if version != 16 {
        return None;
    }
    let desc = DescriptorStructure::read_descriptor_structure(&mut sub).ok()?;
    let clr_desc = match desc.fields.get("Clr ") {
        Some(DescriptorField::Descriptor(d)) => d,
        _ => return None,
    };
    extract_color_rgb(clr_desc)
}

fn parse_gradient_fill_block(bytes: &[u8]) -> Option<GradientFillData> {
    if bytes.len() < 4 {
        return None;
    }
    let mut sub = PsdCursor::new(bytes);
    let version = sub.try_read_u32().ok()?;
    if version != 16 {
        return None;
    }
    let desc = DescriptorStructure::read_descriptor_structure(&mut sub).ok()?;
    effects::parse_gradient_from_descriptor(&desc)
}

#[cfg(test)]
mod round5_tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn extract_gradient_stop_color_preserves_native_spaces() {
        let mut cmyk_fields = HashMap::new();
        cmyk_fields.insert("Cyn ".to_string(), DescriptorField::Double(100.0));
        cmyk_fields.insert("Mgnt".to_string(), DescriptorField::Double(50.0));
        cmyk_fields.insert("Ylw ".to_string(), DescriptorField::Double(25.0));
        cmyk_fields.insert("Blck".to_string(), DescriptorField::Double(0.0));
        let desc = DescriptorStructure {
            name: String::new(),
            class_id: b"CMYC".to_vec(),
            fields: cmyk_fields,
        };
        let (_, raw) = extract_gradient_stop_color(&desc).expect("cmyk stop");
        assert_eq!(
            raw,
            layer::GradientStopColor::Cmyk([100.0, 50.0, 25.0, 0.0])
        );

        let mut gray_fields = HashMap::new();
        gray_fields.insert("Gry ".to_string(), DescriptorField::Double(90.65));
        let gdesc = DescriptorStructure {
            name: String::new(),
            class_id: b"Grsc".to_vec(),
            fields: gray_fields,
        };
        let (_, graw) = extract_gradient_stop_color(&gdesc).expect("gray stop");
        assert_eq!(graw, layer::GradientStopColor::Gray(90.65));
    }
}
