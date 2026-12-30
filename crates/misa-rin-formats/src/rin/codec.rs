use crate::{FormatError, Result};

use super::io::{
    BigEndianReader, BigEndianWriter, ensure_supported_version, read_limited_block,
    read_maybe_zlib, read_opt_maybe_zlib, read_opt_string, write_maybe_zlib, write_opt_maybe_zlib,
    write_opt_string,
};
use super::model::{
    CanvasCreationLogic, CanvasLayerBlendMode, CanvasLayerData, CanvasScene3dData,
    CanvasScene3dPaintLayer, CanvasSettings, CanvasTextAlign, CanvasTextData,
    CanvasTextOrientation, PerspectiveGuideMode, PerspectiveGuideState, PointF, ProjectDocument,
    ProjectSummary,
};
use super::{RIN_CURRENT_VERSION, RIN_MAGIC};

pub(super) const SCENE_3D_CHUNK_TAG: &[u8; 4] = b"SC3D";
const SCENE_3D_CHUNK_VERSION: u16 = 3;

/// 将 `ProjectDocument` 编码为 `.rin` v10 二进制字节流。
pub fn encode(document: &ProjectDocument) -> Result<Vec<u8>> {
    let mut writer = BigEndianWriter::new();
    writer.write_bytes(RIN_MAGIC);
    writer.write_u16(RIN_CURRENT_VERSION);

    writer.write_string(&document.id)?;
    writer.write_string(&document.name)?;
    writer.write_i64(document.created_at_micros);
    writer.write_i64(document.updated_at_micros);

    writer.write_f32(document.settings.width);
    writer.write_f32(document.settings.height);
    writer.write_u32(document.settings.background_color);
    writer.write_u8(document.settings.creation_logic as u8);

    let layer_count = u32::try_from(document.layers.len())
        .map_err(|_| FormatError::InvalidData("图层数量超出 u32 范围".into()))?;
    writer.write_u32(layer_count);

    for layer in &document.layers {
        writer.write_string(&layer.id)?;
        writer.write_string(&layer.name)?;
        writer.write_bool(layer.visible);
        writer.write_f32(layer.opacity);
        writer.write_bool(layer.locked);
        writer.write_bool(layer.clipping_mask);
        writer.write_u8(layer.blend_mode.to_u8());

        writer.write_bool(layer.fill_color.is_some());
        if let Some(fill) = layer.fill_color {
            writer.write_u32(fill);
        }

        let has_bitmap = layer.has_bitmap();
        writer.write_bool(has_bitmap);
        if has_bitmap {
            writer.write_i32(layer.bitmap_left.unwrap_or(0));
            writer.write_i32(layer.bitmap_top.unwrap_or(0));
            writer.write_u32(layer.bitmap_width.unwrap_or(0));
            writer.write_u32(layer.bitmap_height.unwrap_or(0));
            let raw = layer.bitmap.as_deref().unwrap_or(&[]);
            write_maybe_zlib(&mut writer, raw)?;
        }

        writer.write_bool(layer.text.is_some());
        if let Some(ref text) = layer.text {
            write_text_block(&mut writer, text)?;
        }
    }

    write_perspective_guide(&mut writer, document.perspective_guide.as_ref());

    match document.preview_bytes.as_deref() {
        Some(preview) if !preview.is_empty() => {
            writer.write_bool(true);
            write_maybe_zlib(&mut writer, preview)?;
        }
        _ => {
            writer.write_bool(false);
        }
    }

    // 向后兼容的可选尾部扩展块：仅当任意图层启用了 alpha_lock 时写出
    if document.layers.iter().any(|l| l.alpha_lock) {
        writer.write_bytes(b"ALCK");
        writer.write_u32(layer_count);
        for layer in &document.layers {
            writer.write_bool(layer.alpha_lock);
        }
    }

    // 通用尾部 TLV 扩展块：仅当至少有一个 3D 图层时写出 `SC3D`
    if document.layers.iter().any(|l| l.scene_3d.is_some()) {
        write_scene_3d_chunk(&mut writer, &document.layers)?;
    }

    // 通用尾部 TLV 扩展块：仅当存在图层分组或层级元数据时写出 `LGRP`
    if document
        .layers
        .iter()
        .any(|l| l.is_group || l.parent_id.is_some() || !l.expanded)
    {
        write_layer_groups_chunk(&mut writer, &document.layers)?;
    }

    // Each layer has its own optional compressed record. Existing v10
    // decoders skip unknown tags and continue to read the rendered pixels.
    for (index, layer) in document.layers.iter().enumerate() {
        if let Some(data) = &layer.transform_source {
            let size = u32::try_from(data.len())
                .map_err(|_| FormatError::InvalidData("变换图层数据超出大小限制".into()))?;
            writer.write_bytes(b"XFRM");
            let offset = writer.buf.len();
            writer.write_u32(0);
            writer.write_u16(1);
            writer.write_u32(index as u32);
            writer.write_u32(size);
            write_maybe_zlib(&mut writer, data)?;
            let len = u32::try_from(writer.buf.len() - offset - 4)
                .map_err(|_| FormatError::InvalidData("变换扩展块过大".into()))?;
            writer.buf[offset..offset + 4].copy_from_slice(&len.to_be_bytes());
        }
    }

    // 通用尾部 TLV 扩展块：仅当显式内嵌了作画过程录像时写出 `TLAP`
    if let Some(bundle) = &document.timelapse_bundle {
        let payload = bundle.encode_tlv_payload();
        writer.write_bytes(crate::timelapse::RIN_TIMELAPSE_TLV_TAG);
        writer.write_u32(payload.len() as u32);
        writer.write_bytes(&payload);
    }

    Ok(writer.into_bytes())
}

/// 解码 `.rin`（v4–v10）二进制字节流为完整 `ProjectDocument`。
pub fn decode(bytes: &[u8], path: Option<String>) -> Result<ProjectDocument> {
    let mut reader = BigEndianReader::new(bytes);
    reader.expect_magic(RIN_MAGIC)?;
    let version = reader.read_u16()?;
    ensure_supported_version(version)?;

    let id = reader.read_string()?;
    let name = reader.read_string()?;
    let created_at_micros = reader.read_i64()?;
    let updated_at_micros = reader.read_i64()?;

    let width = reader.read_f32()?;
    let height = reader.read_f32()?;
    let background_color = reader.read_u32()?;
    let creation_logic = if version >= 6 {
        CanvasCreationLogic::from_u8(reader.read_u8()?)
    } else {
        CanvasCreationLogic::MultiThread
    };
    let settings = CanvasSettings {
        width,
        height,
        background_color,
        creation_logic,
    };

    let layer_count = reader.read_u32()? as usize;
    let mut layers = Vec::with_capacity(layer_count.min(4096));
    for _ in 0..layer_count {
        let layer_id = reader.read_string()?;
        let layer_name = reader.read_string()?;
        let visible = reader.read_bool()?;
        let opacity = reader.read_f32()?;
        let locked = reader.read_bool()?;
        let clipping_mask = reader.read_bool()?;
        let blend_mode = CanvasLayerBlendMode::from_u8(reader.read_u8()?);

        let fill_color = if reader.read_bool()? {
            Some(reader.read_u32()?)
        } else {
            None
        };

        let mut bitmap = None;
        let mut bitmap_width = None;
        let mut bitmap_height = None;
        let mut bitmap_left = 0i32;
        let mut bitmap_top = 0i32;
        if reader.read_bool()? {
            if version >= 5 {
                bitmap_left = reader.read_i32()?;
                bitmap_top = reader.read_i32()?;
            }
            bitmap_width = Some(reader.read_u32()?);
            bitmap_height = Some(reader.read_u32()?);
            let decoded = read_maybe_zlib(&mut reader)?;
            bitmap = Some(decoded);
        }

        let text = if version >= 7 {
            if reader.read_bool()? {
                Some(read_text_block(&mut reader, version)?)
            } else {
                None
            }
        } else {
            None
        };

        let has_bmp = bitmap.is_some();
        layers.push(CanvasLayerData {
            id: layer_id,
            name: layer_name,
            visible,
            opacity,
            locked,
            alpha_lock: false,
            clipping_mask,
            blend_mode,
            fill_color,
            bitmap,
            bitmap_width,
            bitmap_height,
            bitmap_left: if has_bmp { Some(bitmap_left) } else { None },
            bitmap_top: if has_bmp { Some(bitmap_top) } else { None },
            text,
            scene_3d: None,
            transform_source: None,
            is_group: false,
            parent_id: None,
            expanded: true,
        });
    }

    let perspective_guide = if version >= 9 {
        read_perspective_guide(&mut reader, width, height)?
    } else {
        PerspectiveGuideState::defaults(width, height)
    };

    let preview_bytes = if reader.read_bool()? {
        Some(read_maybe_zlib(&mut reader)?)
    } else {
        None
    };

    // 可选尾部扩展块：读取每图层 alpha_lock（旧版 .rin 无此尾部块，保持默认 false）
    if reader.remaining() >= 8 && reader.peek_bytes(4) == Some(b"ALCK") {
        let _ = reader.read_bytes(4)?;
        let count = reader.read_u32()? as usize;
        for i in 0..count {
            let locked_alpha = reader.read_bool()?;
            if let Some(layer) = layers.get_mut(i) {
                layer.alpha_lock = locked_alpha;
            }
        }
    }

    // 通用尾部 TLV 扩展块循环：tag (4B) + payload_len (u32 BE) + payload
    let mut timelapse_bundle = None;
    while reader.remaining() >= 8 {
        let tag = reader.read_bytes(4)?;
        let payload_len = reader.read_u32()? as usize;
        let payload = reader.read_bytes(payload_len)?;
        match tag {
            b"SC3D" => {
                read_scene_3d_chunk(payload, &mut layers)?;
            }
            b"LGRP" => {
                read_layer_groups_chunk(payload, &mut layers)?;
            }
            b"XFRM" => {
                let mut record = BigEndianReader::new(payload);
                if record.read_u16()? != 1 {
                    continue;
                }
                let index = record.read_u32()? as usize;
                if let Some(layer) = layers.get_mut(index).filter(|l| !l.is_group) {
                    let expected = record.read_u32()? as usize;
                    let data = read_limited_block(&mut record, expected as u64 + 1)?;
                    if data.len() != expected || record.remaining() != 0 {
                        return Err(FormatError::InvalidData("变换扩展块长度不匹配".into()));
                    }
                    layer.transform_source = Some(data);
                }
            }
            b"TLAP" => {
                if let Ok(bundle) =
                    crate::timelapse::TimelapseEmbeddedBundle::decode_tlv_payload(payload)
                {
                    timelapse_bundle = Some(bundle);
                }
            }
            _ => {
                // 遇到未来未知 4B 扩展块，按 payload_len 已安全跳过
            }
        }
    }

    Ok(ProjectDocument {
        id,
        name,
        settings,
        created_at_micros,
        updated_at_micros,
        layers,
        preview_bytes,
        path,
        perspective_guide: Some(perspective_guide),
        timelapse_bundle,
    })
}

/// 快速解码 `.rin` 摘要：跳过所有图层像素数据，不执行图层 zlib 解压。
pub fn decode_summary(
    bytes: &[u8],
    path: impl Into<String>,
    last_opened_micros: Option<i64>,
) -> Result<ProjectSummary> {
    let mut reader = BigEndianReader::new(bytes);
    reader.expect_magic(RIN_MAGIC)?;
    let version = reader.read_u16()?;
    ensure_supported_version(version)?;

    let id = reader.read_string()?;
    let name = reader.read_string()?;
    let _created_at = reader.read_i64()?;
    let updated_at_micros = reader.read_i64()?;

    let width = reader.read_f32()?;
    let height = reader.read_f32()?;
    let background_color = reader.read_u32()?;
    let creation_logic = if version >= 6 {
        CanvasCreationLogic::from_u8(reader.read_u8()?)
    } else {
        CanvasCreationLogic::MultiThread
    };

    let layer_count = reader.read_u32()? as usize;
    for _ in 0..layer_count {
        reader.skip_string()?; // layer id
        reader.skip_string()?; // layer name
        let _visible = reader.read_bool()?;
        let _opacity = reader.read_f32()?;
        let _locked = reader.read_bool()?;
        let _clipping = reader.read_bool()?;
        let _blend = reader.read_u8()?;

        if reader.read_bool()? {
            let _fill = reader.read_u32()?;
        }

        if reader.read_bool()? {
            if version >= 5 {
                let _left = reader.read_i32()?;
                let _top = reader.read_i32()?;
            }
            let _w = reader.read_u32()?;
            let _h = reader.read_u32()?;
            let _compression = reader.read_u8()?;
            let data_len = reader.read_u32()? as usize;
            reader.skip(data_len)?;
        }

        if version >= 7 && reader.read_bool()? {
            let _ = read_text_block(&mut reader, version)?;
        }
    }

    if version >= 9 {
        let _ = read_perspective_guide(&mut reader, width, height)?;
    }

    let preview_bytes = if reader.read_bool()? {
        Some(read_maybe_zlib(&mut reader)?)
    } else {
        None
    };

    Ok(ProjectSummary {
        id,
        name,
        path: path.into(),
        updated_at_micros,
        last_opened_micros: last_opened_micros.unwrap_or(updated_at_micros),
        settings: CanvasSettings {
            width,
            height,
            background_color,
            creation_logic,
        },
        preview_bytes,
    })
}

fn write_text_block(writer: &mut BigEndianWriter, text: &CanvasTextData) -> Result<()> {
    writer.write_f32(text.origin_x);
    writer.write_f32(text.origin_y);
    writer.write_f32(text.font_size);
    writer.write_f32(text.line_height);
    writer.write_f32(text.letter_spacing);
    writer.write_bool(text.max_width.is_some());
    if let Some(max_width) = text.max_width {
        writer.write_f32(max_width);
    }
    writer.write_u8(text.align as u8);
    writer.write_u8(text.orientation as u8);
    writer.write_bool(text.antialias);
    writer.write_bool(text.stroke_enabled);
    writer.write_f32(text.stroke_width);
    writer.write_u32(text.color);
    writer.write_u32(text.stroke_color);
    writer.write_string(&text.font_family)?;
    writer.write_string(&text.text)?;
    let mut flags = 0u8;
    if text.bold {
        flags |= 1 << 0;
    }
    if text.italic {
        flags |= 1 << 1;
    }
    if text.underline {
        flags |= 1 << 2;
    }
    if text.strikethrough {
        flags |= 1 << 3;
    }
    if text.box_height.is_some() {
        flags |= 1 << 4;
    }
    writer.write_u8(flags);
    if let Some(box_height) = text.box_height {
        writer.write_f32(box_height);
    }
    writer.write_f32(text.rotation_deg);
    Ok(())
}

fn read_text_block(reader: &mut BigEndianReader<'_>, version: u16) -> Result<CanvasTextData> {
    let origin_x = reader.read_f32()?;
    let origin_y = reader.read_f32()?;
    let font_size = reader.read_f32()?;
    let line_height = reader.read_f32()?;
    let spacing_field = reader.read_f32()?;
    let has_width = reader.read_bool()?;
    let max_width = if has_width {
        Some(reader.read_f32()?)
    } else {
        None
    };
    let align = CanvasTextAlign::from_u8(reader.read_u8()?);
    let orientation = CanvasTextOrientation::from_u8(reader.read_u8()?);
    let antialias = reader.read_bool()?;
    let stroke_enabled = reader.read_bool()?;
    let stroke_width = reader.read_f32()?;
    let color = reader.read_u32()?;
    let stroke_color = reader.read_u32()?;
    let font_family = reader.read_string()?;
    let text = reader.read_string()?;

    let (bold, italic, underline, strikethrough, box_height, rotation_deg) = if version >= 10 {
        let flags = reader.read_u8()?;
        let bold = (flags & (1 << 0)) != 0;
        let italic = (flags & (1 << 1)) != 0;
        let underline = (flags & (1 << 2)) != 0;
        let strikethrough = (flags & (1 << 3)) != 0;
        let box_height = if (flags & (1 << 4)) != 0 {
            Some(reader.read_f32()?)
        } else {
            None
        };
        let rotation_deg = reader.read_f32()?;
        (
            bold,
            italic,
            underline,
            strikethrough,
            box_height,
            rotation_deg,
        )
    } else {
        (false, false, false, false, None, 0.0)
    };

    let resolved_origin_x = if version < 8 {
        origin_x + spacing_field
    } else {
        origin_x
    };
    let letter_spacing = if version >= 8 { spacing_field } else { 0.0 };

    Ok(CanvasTextData {
        text,
        origin_x: resolved_origin_x,
        origin_y,
        font_size,
        font_family,
        color,
        line_height,
        letter_spacing,
        max_width,
        align,
        orientation,
        antialias,
        stroke_enabled,
        stroke_width,
        stroke_color,
        bold,
        italic,
        underline,
        strikethrough,
        rotation_deg,
        box_height,
    })
}

fn write_perspective_guide(writer: &mut BigEndianWriter, guide: Option<&PerspectiveGuideState>) {
    let Some(guide) = guide else {
        writer.write_bool(false);
        return;
    };
    writer.write_bool(true);
    writer.write_u8(guide.mode as u8);
    writer.write_bool(guide.enabled);
    writer.write_bool(guide.visible);
    writer.write_f32(guide.horizon_y);
    writer.write_f32(guide.vp1.x);
    writer.write_f32(guide.vp1.y);

    writer.write_bool(guide.vp2.is_some());
    if let Some(vp2) = guide.vp2 {
        writer.write_f32(vp2.x);
        writer.write_f32(vp2.y);
    }

    writer.write_bool(guide.vp3.is_some());
    if let Some(vp3) = guide.vp3 {
        writer.write_f32(vp3.x);
        writer.write_f32(vp3.y);
    }
    writer.write_f32(guide.snap_angle_tolerance_degrees);
}

fn read_perspective_guide(
    reader: &mut BigEndianReader<'_>,
    canvas_width: f32,
    canvas_height: f32,
) -> Result<PerspectiveGuideState> {
    if !reader.read_bool()? {
        return Ok(PerspectiveGuideState::defaults(canvas_width, canvas_height));
    }
    let mode = PerspectiveGuideMode::from_u8(reader.read_u8()?);
    let enabled = reader.read_bool()?;
    let visible = reader.read_bool()?;
    let horizon_y = reader.read_f32()?;
    let vp1 = PointF::new(reader.read_f32()?, reader.read_f32()?);
    let vp2 = if reader.read_bool()? {
        Some(PointF::new(reader.read_f32()?, reader.read_f32()?))
    } else {
        None
    };
    let vp3 = if reader.read_bool()? {
        Some(PointF::new(reader.read_f32()?, reader.read_f32()?))
    } else {
        None
    };
    let snap_angle_tolerance_degrees = reader.read_f32()?;
    Ok(PerspectiveGuideState {
        mode,
        enabled,
        visible,
        horizon_y,
        vp1,
        vp2,
        vp3,
        snap_angle_tolerance_degrees,
    })
}

fn write_scene_3d_data(writer: &mut BigEndianWriter, data: &CanvasScene3dData) -> Result<()> {
    // 资产定位与兜底
    writer.write_string(&data.asset_id)?;
    write_opt_string(writer, data.plugin_id.as_deref())?;
    write_opt_string(writer, data.asset_rel_path.as_deref())?;
    write_opt_string(writer, data.asset_sha256.as_deref())?;
    writer.write_string(&data.asset_display_name)?;
    write_opt_maybe_zlib(writer, data.embedded_glb.as_deref())?;
    write_opt_maybe_zlib(writer, data.embedded_meta_json.as_deref())?;

    // 相机参数
    writer.write_f32(data.yaw_deg);
    writer.write_f32(data.pitch_deg);
    writer.write_f32(data.roll_deg);
    writer.write_f32(data.fov_deg);
    writer.write_f32(data.distance);
    writer.write_f32(data.pan_x);
    writer.write_f32(data.pan_y);
    writer.write_f32(data.model_scale);

    // 渲染与光照
    writer.write_u8(data.shading_mode);
    writer.write_u8(data.light_preset);
    writer.write_f32(data.light_azimuth_deg);
    writer.write_f32(data.light_elevation_deg);
    writer.write_bool(data.show_outline);
    writer.write_f32(data.outline_width);
    writer.write_bool(data.show_base_texture);
    writer.write_bool(data.show_shading);
    writer.write_bool(data.view_morph_enabled);
    writer.write_f32(data.view_morph_strength);

    // 作画参考线与对称
    writer.write_u8(data.guide_mode);
    writer.write_f32(data.guide_opacity);
    writer.write_bool(data.guide_above_paint);
    writer.write_bool(data.symmetry_x);

    // 多自绘子层
    writer.write_string(&data.active_paint_layer_id)?;
    let paint_count = u32::try_from(data.paint_layers.len())
        .map_err(|_| FormatError::InvalidData("3D 自绘子层数量超出 u32 范围".into()))?;
    writer.write_u32(paint_count);
    for paint_layer in &data.paint_layers {
        writer.write_string(&paint_layer.id)?;
        writer.write_string(&paint_layer.name)?;
        writer.write_bool(paint_layer.visible);
        writer.write_f32(paint_layer.opacity);
        writer.write_u32(paint_layer.width);
        writer.write_u32(paint_layer.height);
        write_maybe_zlib(writer, &paint_layer.rgba)?;
        writer.write_bool(paint_layer.locked);
        writer.write_bool(paint_layer.base_locked);
    }

    // V3 扩展：完整渲染参数 JSON、场景图元数据 JSON、本地内嵌附件 GLB
    write_opt_string(writer, data.params_json.as_deref())?;
    write_opt_string(writer, data.attachments_json.as_deref())?;
    let emb_att_count = u32::try_from(data.embedded_attachments.len())
        .map_err(|_| FormatError::InvalidData("3D 内嵌附件数量超出 u32 范围".into()))?;
    writer.write_u32(emb_att_count);
    for (node_id, glb) in &data.embedded_attachments {
        writer.write_string(node_id)?;
        write_maybe_zlib(writer, glb)?;
    }
    Ok(())
}

fn read_scene_3d_data(
    reader: &mut BigEndianReader<'_>,
    sub_version: u16,
) -> Result<CanvasScene3dData> {
    // 资产定位与兜底
    let asset_id = reader.read_string()?;
    let plugin_id = read_opt_string(reader)?;
    let asset_rel_path = read_opt_string(reader)?;
    let asset_sha256 = read_opt_string(reader)?;
    let asset_display_name = reader.read_string()?;
    let embedded_glb = read_opt_maybe_zlib(reader)?;
    let embedded_meta_json = read_opt_maybe_zlib(reader)?;

    // 相机参数
    let yaw_deg = reader.read_f32()?;
    let pitch_deg = reader.read_f32()?;
    let roll_deg = reader.read_f32()?;
    let fov_deg = reader.read_f32()?;
    let distance = reader.read_f32()?;
    let pan_x = reader.read_f32()?;
    let pan_y = reader.read_f32()?;
    let model_scale = reader.read_f32()?;

    // 渲染与光照
    let shading_mode = reader.read_u8()?;
    let light_preset = reader.read_u8()?;
    let light_azimuth_deg = reader.read_f32()?;
    let light_elevation_deg = reader.read_f32()?;
    let show_outline = reader.read_bool()?;
    let outline_width = reader.read_f32()?;
    let show_base_texture = reader.read_bool()?;
    let show_shading = if sub_version >= 2 {
        reader.read_bool()?
    } else {
        true
    };
    let view_morph_enabled = reader.read_bool()?;
    let view_morph_strength = reader.read_f32()?;

    // 作画参考线与对称
    let guide_mode = reader.read_u8()?;
    let guide_opacity = reader.read_f32()?;
    let guide_above_paint = reader.read_bool()?;
    let symmetry_x = reader.read_bool()?;

    // 多自绘子层
    let active_paint_layer_id = reader.read_string()?;
    let paint_count = reader.read_u32()? as usize;
    let mut paint_layers = Vec::with_capacity(paint_count.min(256));
    for _ in 0..paint_count {
        let id = reader.read_string()?;
        let name = reader.read_string()?;
        let visible = reader.read_bool()?;
        let opacity = reader.read_f32()?;
        let width = reader.read_u32()?;
        let height = reader.read_u32()?;
        let rgba = read_maybe_zlib(reader)?;
        let (locked, base_locked) = if sub_version >= 3 {
            (reader.read_bool()?, reader.read_bool()?)
        } else {
            (false, false)
        };
        paint_layers.push(CanvasScene3dPaintLayer {
            id,
            name,
            visible,
            opacity,
            locked,
            base_locked,
            width,
            height,
            rgba,
        });
    }

    let (params_json, attachments_json, embedded_attachments) = if sub_version >= 3 {
        let pj = read_opt_string(reader)?;
        let aj = read_opt_string(reader)?;
        let emb_count = reader.read_u32()? as usize;
        let mut embs = Vec::with_capacity(emb_count.min(64));
        for _ in 0..emb_count {
            let node_id = reader.read_string()?;
            let glb = read_maybe_zlib(reader)?;
            embs.push((node_id, glb));
        }
        (pj, aj, embs)
    } else {
        (None, None, Vec::new())
    };

    Ok(CanvasScene3dData {
        asset_id,
        plugin_id,
        asset_rel_path,
        asset_sha256,
        asset_display_name,
        embedded_glb,
        embedded_meta_json,
        yaw_deg,
        pitch_deg,
        roll_deg,
        fov_deg,
        distance,
        pan_x,
        pan_y,
        model_scale,
        shading_mode,
        light_preset,
        light_azimuth_deg,
        light_elevation_deg,
        show_outline,
        outline_width,
        show_base_texture,
        show_shading,
        view_morph_enabled,
        view_morph_strength,
        guide_mode,
        guide_opacity,
        guide_above_paint,
        symmetry_x,
        active_paint_layer_id,
        paint_layers,
        params_json,
        attachments_json,
        embedded_attachments,
    })
}

fn write_scene_3d_chunk(writer: &mut BigEndianWriter, layers: &[CanvasLayerData]) -> Result<()> {
    let entries: Vec<(u32, &CanvasScene3dData)> = layers
        .iter()
        .enumerate()
        .filter_map(|(idx, layer)| layer.scene_3d.as_ref().map(|scene| (idx as u32, scene)))
        .collect();
    let count = u32::try_from(entries.len())
        .map_err(|_| FormatError::InvalidData("3D 图层数量超出 u32 范围".into()))?;

    let mut payload_writer = BigEndianWriter::new();
    payload_writer.write_u16(SCENE_3D_CHUNK_VERSION);
    payload_writer.write_u32(count);
    for (layer_index, scene) in entries {
        payload_writer.write_u32(layer_index);
        write_scene_3d_data(&mut payload_writer, scene)?;
    }

    let payload = payload_writer.into_bytes();
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| FormatError::InvalidData("3D 扩展块长度超出 u32 范围".into()))?;
    writer.write_bytes(SCENE_3D_CHUNK_TAG);
    writer.write_u32(payload_len);
    writer.write_bytes(&payload);
    Ok(())
}

fn read_scene_3d_chunk(payload: &[u8], layers: &mut [CanvasLayerData]) -> Result<()> {
    let mut reader = BigEndianReader::new(payload);
    let sub_version = reader.read_u16()?;
    if !(1..=SCENE_3D_CHUNK_VERSION).contains(&sub_version) {
        return Err(FormatError::Unsupported(format!(
            "不支持的 3D 图层扩展块版本：{sub_version}"
        )));
    }
    let count = reader.read_u32()? as usize;
    for _ in 0..count {
        let layer_index = reader.read_u32()? as usize;
        let scene = read_scene_3d_data(&mut reader, sub_version)?;
        if let Some(layer) = layers.get_mut(layer_index) {
            layer.scene_3d = Some(scene);
        }
    }
    Ok(())
}

const LAYER_GROUPS_CHUNK_TAG: &[u8; 4] = b"LGRP";
const LAYER_GROUPS_CHUNK_VERSION: u16 = 1;

fn write_layer_groups_chunk(
    writer: &mut BigEndianWriter,
    layers: &[CanvasLayerData],
) -> Result<()> {
    let count = u32::try_from(layers.len())
        .map_err(|_| FormatError::InvalidData("图层数量超出 u32 范围".into()))?;
    let mut payload_writer = BigEndianWriter::new();
    payload_writer.write_u16(LAYER_GROUPS_CHUNK_VERSION);
    payload_writer.write_u32(count);
    for layer in layers {
        let mut flags: u8 = 0;
        if layer.is_group {
            flags |= 0x01;
        }
        if layer.expanded {
            flags |= 0x02;
        }
        if layer.parent_id.is_some() {
            flags |= 0x04;
        }
        payload_writer.write_u8(flags);
        if let Some(ref parent_id) = layer.parent_id {
            payload_writer.write_string(parent_id)?;
        }
    }
    let payload = payload_writer.into_bytes();
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| FormatError::InvalidData("图层分组扩展块长度超出 u32 范围".into()))?;
    writer.write_bytes(LAYER_GROUPS_CHUNK_TAG);
    writer.write_u32(payload_len);
    writer.write_bytes(&payload);
    Ok(())
}

fn read_layer_groups_chunk(payload: &[u8], layers: &mut [CanvasLayerData]) -> Result<()> {
    let mut reader = BigEndianReader::new(payload);
    let sub_version = reader.read_u16()?;
    if !(1..=LAYER_GROUPS_CHUNK_VERSION).contains(&sub_version) {
        return Err(FormatError::Unsupported(format!(
            "不支持的图层分组扩展块版本：{sub_version}"
        )));
    }
    let count = reader.read_u32()? as usize;
    for idx in 0..count {
        let flags = reader.read_u8()?;
        let is_group = (flags & 0x01) != 0;
        let expanded = (flags & 0x02) != 0;
        let has_parent = (flags & 0x04) != 0;
        let parent_id = if has_parent {
            let pid = reader.read_string()?;
            if pid.is_empty() { None } else { Some(pid) }
        } else {
            None
        };
        if let Some(layer) = layers.get_mut(idx) {
            layer.is_group = is_group;
            layer.expanded = expanded;
            layer.parent_id = parent_id;
        }
    }
    Ok(())
}
