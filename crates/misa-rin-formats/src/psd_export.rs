//! `.psd`（8BPS v1）导出器与导入封装。
//!
//! - 导出器对照原 Dart `lib/app/psd/psd_exporter.dart`：
//!   写出标准 8BPS v1 / 8-bit RGB / Raw 通道、`luni` UTF-16BE Unicode 图层名、
//!   全 27 种混合模式 PSD 键、剪贴蒙版、不透明度、可见性及底部合成预览图。
//! - 导入器统一封装 `crate::psd_import::import_psd`，并将图层顺序反转为自下而上构建 `ProjectDocument`。

use std::fs;
use std::path::Path;

use crate::blend::{argb_to_rgba, build_layer_rgba, composite_layers_argb};
use crate::rin::{
    CanvasCreationLogic, CanvasLayerBlendMode, CanvasLayerData, CanvasSettings, ProjectDocument,
    generate_layer_id, now_micros,
};
use crate::{FormatError, Result};

/// 将 `ProjectDocument` 编码为标准 8BPS v1 PSD 二进制字节流。
pub fn export_psd_bytes(document: &ProjectDocument) -> Result<Vec<u8>> {
    let width = document.settings.width.round();
    let height = document.settings.height.round();
    if width <= 0.0 || height <= 0.0 {
        return Err(FormatError::InvalidData(
            "PSD 导出画布尺寸必须大于 0".into(),
        ));
    }
    let width = width as u32;
    let height = height as u32;
    let layers = &document.layers;

    let mut writer = BeWriter::new();

    // 1. File Header Section (26 bytes)
    writer.write_ascii("8BPS");
    writer.write_u16(1); // PSD version 1
    writer.write_bytes(&[0u8; 6]); // reserved
    writer.write_u16(3); // image channels (RGB)
    writer.write_u32(height);
    writer.write_u32(width);
    writer.write_u16(8); // bit depth: 8
    writer.write_u16(3); // color mode: RGB

    // 2. Color Mode Data Section
    writer.write_u32(0);

    // 3. Image Resources Section
    writer.write_u32(0);

    // 4. Layer and Mask Information Section
    write_layer_mask_section(&mut writer, width, height, layers)?;

    // 5. Image Data Section (Composite preview, RGB raw)
    write_composite_image_section(&mut writer, width, height, layers);

    Ok(writer.into_bytes())
}

/// 将 `ProjectDocument` 导出为 `.psd` 文件并写入磁盘。
pub fn export_psd_file(document: &ProjectDocument, path: impl AsRef<Path>) -> Result<()> {
    let bytes = export_psd_bytes(document)?;
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, bytes)?;
    Ok(())
}

/// 通过 `crate::psd_import::import_psd` 解析 `.psd` 字节流并构建 `ProjectDocument`。
pub fn import_psd_bytes(bytes: &[u8], display_name: Option<&str>) -> Result<ProjectDocument> {
    let resolved_name = display_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("PSD 项目")
        .to_string();

    let psd_doc =
        crate::psd_import::import_psd(bytes.to_vec()).map_err(FormatError::InvalidData)?;

    let width = psd_doc.width.max(1) as u32;
    let height = psd_doc.height.max(1) as u32;

    let settings = CanvasSettings {
        width: width as f32,
        height: height as f32,
        background_color: 0xFFFF_FFFF,
        creation_logic: CanvasCreationLogic::MultiThread,
    };

    let mut doc = ProjectDocument::new_project(settings, resolved_name);

    let mut canvas_layers = Vec::with_capacity(psd_doc.layers.len());
    let mut group_id_map: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    for layer in &psd_doc.layers {
        if layer.is_group {
            if let Some(ref gid) = layer.group_id {
                group_id_map
                    .entry(gid.clone())
                    .or_insert_with(generate_layer_id);
            }
        }
    }
    // PSD 解析器返回的图层顺序是自上而下（顶层在前），项目内部 layers 为自下而上。
    for layer in psd_doc.layers.into_iter().rev() {
        let mapped_parent = layer
            .parent_group_id
            .as_deref()
            .and_then(|pid| group_id_map.get(pid).cloned());
        if layer.is_group {
            let new_id = layer
                .group_id
                .as_deref()
                .and_then(|gid| group_id_map.get(gid).cloned())
                .unwrap_or_else(generate_layer_id);
            let mut g = CanvasLayerData::new_group(
                new_id,
                if layer.name.is_empty() {
                    "组".to_string()
                } else {
                    layer.name
                },
            );
            g.visible = layer.visible;
            g.opacity = layer.opacity as f32 / 255.0;
            g.clipping_mask = layer.clipping_mask;
            g.blend_mode = CanvasLayerBlendMode::from_psd_key(&layer.blend_mode_key);
            g.parent_id = mapped_parent;
            g.expanded = layer.expanded;
            canvas_layers.push(g);
            continue;
        }
        if layer.bitmap_width <= 0 || layer.bitmap_height <= 0 {
            continue;
        }
        let bw = layer.bitmap_width as u32;
        let bh = layer.bitmap_height as u32;
        if layer.bitmap.len() != (bw as usize) * (bh as usize) * 4 {
            continue;
        }
        let mut l = CanvasLayerData::new(
            generate_layer_id(),
            if layer.name.is_empty() {
                "PSD 图层".to_string()
            } else {
                layer.name
            },
        );
        l.visible = layer.visible;
        l.opacity = layer.opacity as f32 / 255.0;
        l.clipping_mask = layer.clipping_mask;
        l.blend_mode = CanvasLayerBlendMode::from_psd_key(&layer.blend_mode_key);
        l.bitmap = Some(layer.bitmap);
        l.bitmap_width = Some(bw);
        l.bitmap_height = Some(bh);
        l.bitmap_left = Some(layer.bitmap_left);
        l.bitmap_top = Some(layer.bitmap_top);
        l.parent_id = mapped_parent;
        canvas_layers.push(l);
    }

    if canvas_layers.is_empty() {
        let mut fallback = CanvasLayerData::new(generate_layer_id(), "PSD 图层");
        fallback.bitmap = Some(vec![0u8; (width as usize) * (height as usize) * 4]);
        fallback.bitmap_width = Some(width);
        fallback.bitmap_height = Some(height);
        fallback.bitmap_left = Some(0);
        fallback.bitmap_top = Some(0);
        canvas_layers.push(fallback);
    }

    let now = now_micros();
    doc.layers = canvas_layers;
    doc.created_at_micros = now;
    doc.updated_at_micros = now;
    doc.preview_bytes = None;
    doc.path = None;
    Ok(doc)
}

/// 从磁盘路径导入 `.psd` 为 `ProjectDocument`。
pub fn import_psd_file(
    path: impl AsRef<Path>,
    display_name: Option<&str>,
) -> Result<ProjectDocument> {
    let path = path.as_ref();
    let bytes = fs::read(path)?;
    let stem = path.file_stem().and_then(|s| s.to_str());
    import_psd_bytes(&bytes, display_name.or(stem))
}

enum PsdExportRecord<'a> {
    Layer(&'a CanvasLayerData),
    GroupDivider,
    GroupHeader(&'a CanvasLayerData),
}

fn flatten_psd_export_records<'a>(
    layers: &'a [CanvasLayerData],
    parent_id: Option<&str>,
    out: &mut Vec<PsdExportRecord<'a>>,
) {
    for layer in layers {
        if layer.parent_id.as_deref() != parent_id {
            continue;
        }
        if layer.is_group {
            out.push(PsdExportRecord::GroupDivider);
            flatten_psd_export_records(layers, Some(layer.id.as_str()), out);
            out.push(PsdExportRecord::GroupHeader(layer));
        } else {
            out.push(PsdExportRecord::Layer(layer));
        }
    }
}

fn write_layer_mask_section(
    writer: &mut BeWriter,
    width: u32,
    height: u32,
    layers: &[CanvasLayerData],
) -> Result<()> {
    let mut section_writer = BeWriter::new();
    let mut layer_info = BeWriter::new();

    let mut records = Vec::with_capacity(layers.len() + 8);
    if layers.iter().any(|l| l.is_group) {
        flatten_psd_export_records(layers, None, &mut records);
    } else {
        for layer in layers {
            records.push(PsdExportRecord::Layer(layer));
        }
    }

    let count = i16::try_from(records.len())
        .map_err(|_| FormatError::InvalidData("PSD 图层数量超出 i16 范围".into()))?;
    // Photoshop 负值层数表示存在透明通道
    layer_info.write_i16(-count);

    // 内部图层顺序为自下而上，与 PSD 文件内存储顺序一致
    for record in &records {
        match record {
            PsdExportRecord::Layer(layer) => {
                write_layer_record(&mut layer_info, width, height, layer);
            }
            PsdExportRecord::GroupDivider => {
                write_group_divider_record(&mut layer_info);
            }
            PsdExportRecord::GroupHeader(group) => {
                write_group_header_record(&mut layer_info, group);
            }
        }
    }

    for record in &records {
        match record {
            PsdExportRecord::Layer(layer) => {
                write_layer_pixel_data(&mut layer_info, width as usize, height as usize, layer);
            }
            PsdExportRecord::GroupDivider | PsdExportRecord::GroupHeader(_) => {
                // 0×0 文件夹起止记录：4 个空通道（各 2 字节压缩标志 = 0）
                for _ in 0..4 {
                    layer_info.write_u16(0);
                }
            }
        }
    }

    // Layer info section 需偶数长度对齐
    let mut layer_info_bytes = layer_info.into_bytes();
    if (layer_info_bytes.len() & 1) == 1 {
        layer_info_bytes.push(0);
    }

    section_writer.write_u32(layer_info_bytes.len() as u32);
    section_writer.write_bytes(&layer_info_bytes);
    section_writer.write_u32(0); // Global layer mask info length

    let section_bytes = section_writer.into_bytes();
    writer.write_u32(section_bytes.len() as u32);
    writer.write_bytes(&section_bytes);
    Ok(())
}

fn write_lsct_block(writer: &mut BeWriter, section_type: u32, blend_key: Option<&str>) {
    let mut lsct = BeWriter::new();
    lsct.write_u32(section_type);
    if let Some(key) = blend_key {
        lsct.write_ascii("8BIM");
        lsct.write_ascii(key);
    }
    let bytes = lsct.into_bytes();
    writer.write_ascii("8BIM");
    writer.write_ascii("lsct");
    writer.write_u32(bytes.len() as u32);
    writer.write_bytes(&bytes);
}

fn write_group_divider_record(writer: &mut BeWriter) {
    writer.write_i32(0);
    writer.write_i32(0);
    writer.write_i32(0);
    writer.write_i32(0);
    writer.write_u16(4);
    for channel_id in [-1i16, 0, 1, 2] {
        writer.write_i16(channel_id);
        writer.write_u32(2);
    }
    writer.write_ascii("8BIM");
    writer.write_ascii("norm");
    writer.write_u8(255);
    writer.write_u8(0);
    writer.write_u8(0x18); // obsolete/pixel-irrelevant marker
    writer.write_u8(0);

    let mut extra = BeWriter::new();
    extra.write_u32(0);
    extra.write_u32(0);
    extra.write_pascal("</Layer group>", 4);
    write_luni_block(&mut extra, "</Layer group>");
    write_lsct_block(&mut extra, 3, None);

    let extra_bytes = extra.into_bytes();
    writer.write_u32(extra_bytes.len() as u32);
    writer.write_bytes(&extra_bytes);
}

fn write_group_header_record(writer: &mut BeWriter, group: &CanvasLayerData) {
    writer.write_i32(0);
    writer.write_i32(0);
    writer.write_i32(0);
    writer.write_i32(0);
    writer.write_u16(4);
    for channel_id in [-1i16, 0, 1, 2] {
        writer.write_i16(channel_id);
        writer.write_u32(2);
    }
    writer.write_ascii("8BIM");
    // PSD 规范：PassThrough 组在记录头写 "pass"，并在 lsct 内同步写 "pass"
    writer.write_ascii(group.blend_mode.psd_key());
    writer.write_u8((group.opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
    writer.write_u8(if group.clipping_mask { 1 } else { 0 });
    let mut flags: u8 = 0x18;
    if !group.visible {
        flags |= 0x02;
    }
    writer.write_u8(flags);
    writer.write_u8(0);

    let mut extra = BeWriter::new();
    extra.write_u32(0);
    extra.write_u32(0);
    let ascii_name = ascii_fallback(&group.name);
    extra.write_pascal(&ascii_name, 4);
    write_luni_block(&mut extra, &group.name);
    let section_type = if group.expanded { 1 } else { 2 };
    write_lsct_block(&mut extra, section_type, Some(group.blend_mode.psd_key()));

    let extra_bytes = extra.into_bytes();
    writer.write_u32(extra_bytes.len() as u32);
    writer.write_bytes(&extra_bytes);
}

fn write_layer_record(writer: &mut BeWriter, width: u32, height: u32, layer: &CanvasLayerData) {
    writer.write_i32(0); // top
    writer.write_i32(0); // left
    writer.write_i32(height as i32); // bottom
    writer.write_i32(width as i32); // right

    writer.write_u16(4); // A, R, G, B channels
    let channel_len = 2 + width * height;
    for channel_id in [-1i16, 0, 1, 2] {
        writer.write_i16(channel_id);
        writer.write_u32(channel_len);
    }

    writer.write_ascii("8BIM");
    writer.write_ascii(layer.blend_mode.psd_key());
    writer.write_u8((layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
    writer.write_u8(if layer.clipping_mask { 1 } else { 0 });

    let mut flags: u8 = 0;
    if !layer.visible {
        flags |= 0x02;
    }
    writer.write_u8(flags);
    writer.write_u8(0); // filler

    let mut extra = BeWriter::new();
    extra.write_u32(0); // layer mask data length
    extra.write_u32(0); // blending ranges length

    let ascii_name = ascii_fallback(&layer.name);
    extra.write_pascal(&ascii_name, 4);
    write_luni_block(&mut extra, &layer.name);

    let extra_bytes = extra.into_bytes();
    writer.write_u32(extra_bytes.len() as u32);
    writer.write_bytes(&extra_bytes);
}

fn write_layer_pixel_data(
    writer: &mut BeWriter,
    width: usize,
    height: usize,
    layer: &CanvasLayerData,
) {
    let bitmap = build_layer_rgba(layer, width, height);
    let pixel_count = width * height;
    let mut alpha = vec![0u8; pixel_count];
    let mut red = vec![0u8; pixel_count];
    let mut green = vec![0u8; pixel_count];
    let mut blue = vec![0u8; pixel_count];

    for (p, px) in bitmap.chunks_exact(4).enumerate() {
        red[p] = px[0];
        green[p] = px[1];
        blue[p] = px[2];
        alpha[p] = px[3];
    }

    for channel in [&alpha, &red, &green, &blue] {
        writer.write_u16(0); // compression: Raw
        writer.write_bytes(channel);
    }
}

fn write_composite_image_section(
    writer: &mut BeWriter,
    width: u32,
    height: u32,
    layers: &[CanvasLayerData],
) {
    let w = width as usize;
    let h = height as usize;
    let composite_argb = composite_layers_argb(w, h, layers);
    let composite_rgba = argb_to_rgba(&composite_argb);

    let pixel_count = w * h;
    let mut red = vec![0u8; pixel_count];
    let mut green = vec![0u8; pixel_count];
    let mut blue = vec![0u8; pixel_count];

    for (p, px) in composite_rgba.chunks_exact(4).enumerate() {
        let a = px[3] as u32;
        if a == 255 {
            red[p] = px[0];
            green[p] = px[1];
            blue[p] = px[2];
        } else if a == 0 {
            red[p] = 255;
            green[p] = 255;
            blue[p] = 255;
        } else {
            let inv_a = 255 - a;
            red[p] = ((px[0] as u32 * a + 255 * inv_a + 127) / 255) as u8;
            green[p] = ((px[1] as u32 * a + 255 * inv_a + 127) / 255) as u8;
            blue[p] = ((px[2] as u32 * a + 255 * inv_a + 127) / 255) as u8;
        }
    }

    // 标准 8BPS Image Data Section：单个 2 字节压缩标志 (0 = Raw) + R/G/B 平面通道
    writer.write_u16(0);
    writer.write_bytes(&red);
    writer.write_bytes(&green);
    writer.write_bytes(&blue);
}

fn ascii_fallback(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        let code = ch as u32;
        if (32..=126).contains(&code) {
            out.push(ch);
        } else {
            out.push('_');
        }
        if out.len() >= 255 {
            break;
        }
    }
    if out.is_empty() {
        "Layer".to_string()
    } else {
        out
    }
}

fn write_luni_block(writer: &mut BeWriter, name: &str) {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut luni = BeWriter::new();
    luni.write_u32(units.len() as u32);
    for unit in units {
        luni.write_u16(unit);
    }
    let luni_bytes = luni.into_bytes();

    writer.write_ascii("8BIM");
    writer.write_ascii("luni");
    writer.write_u32(luni_bytes.len() as u32);
    writer.write_bytes(&luni_bytes);
    if (luni_bytes.len() & 1) == 1 {
        writer.write_u8(0);
    }
}

struct BeWriter {
    buf: Vec<u8>,
}

impl BeWriter {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    fn write_ascii(&mut self, s: &str) {
        self.buf.extend_from_slice(s.as_bytes());
    }

    fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn write_i16(&mut self, v: i16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn write_pascal(&mut self, text: &str, padding: usize) {
        let bytes = text.as_bytes();
        let len = bytes.len().min(255);
        self.write_u8(len as u8);
        self.write_bytes(&bytes[..len]);
        let consumed = 1 + len;
        let rem = consumed % padding;
        if rem != 0 {
            for _ in 0..(padding - rem) {
                self.buf.push(0);
            }
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_composite_preview_mattes_transparency_over_white() {
        let settings = CanvasSettings {
            width: 2.0,
            height: 1.0,
            background_color: 0xFFFF_FFFF,
            creation_logic: CanvasCreationLogic::MultiThread,
        };
        let mut doc = ProjectDocument::new_project(settings, "matte_test".to_string());
        let mut layer = CanvasLayerData::new(generate_layer_id(), "L1");
        // pixel 0: 全透明 (0,0,0,0) -> 白底预览应为 (255,255,255)
        // pixel 1: 半透明纯红 (255,0,0,128) -> 白底预乘约 (255,127,127)
        layer.bitmap = Some(vec![0, 0, 0, 0, 255, 0, 0, 128]);
        layer.bitmap_width = Some(2);
        layer.bitmap_height = Some(1);
        layer.bitmap_left = Some(0);
        layer.bitmap_top = Some(0);
        doc.layers = vec![layer];

        let bytes = export_psd_bytes(&doc).expect("export PSD");
        let parsed = psd::Psd::from_bytes(&bytes).expect("parse exported PSD");
        let r = parsed.image_data_channel_bytes(0).expect("R channel");
        let g = parsed.image_data_channel_bytes(1).expect("G channel");
        let b = parsed.image_data_channel_bytes(2).expect("B channel");
        assert_eq!((r[0], g[0], b[0]), (255, 255, 255));
        assert_eq!(r[1], 255);
        assert!((g[1] as i32 - 127).abs() <= 1);
        assert!((b[1] as i32 - 127).abs() <= 1);
    }
}
