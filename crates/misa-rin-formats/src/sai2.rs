//! `.sai2`（PaintTool SAI 2）文件格式完整导入与导出。
//!
//! 对照原 Dart `lib/app/sai2/{sai2_codec.dart, sai2_importer.dart, sai2_exporter.dart}` 1:1 还原：
//! - `SAI-CANVAS-TYPE0` 64 字节小端文件头与 16 字节块目录表
//! - `intg`：256×256 瓦片 DPCM + Delta-RLE16 合成图编解码（3/4 通道 BGRA）
//! - `layr`：图层元数据（UTF-16LE 图层名、混合模式 `norm`/`scrn`/`over`/`ddge`/`mul `、不透明度 0..100、可见性 `0x00010000`、剪贴蒙版 `0x01000000`）
//! - `lpix`：256×128 瓦片 / 32×32 实色块 14-bit BGRA 图层像素编解码

use std::fs;
use std::path::Path;

use crate::blend::{argb_to_rgba, build_layer_rgba, composite_layers_argb};
use crate::rin::{
    generate_layer_id, now_micros, CanvasCreationLogic, CanvasLayerBlendMode, CanvasLayerData,
    CanvasSettings, ProjectDocument,
};
use crate::{FormatError, Result};

/// SAI2 文件魔数（16 字节 ASCII）。
pub const SAI2_MAGIC: &[u8; 16] = b"SAI-CANVAS-TYPE0";
const SAI2_HEADER_BYTE_SIZE: usize = 64;
const SAI2_ENTRY_BYTE_SIZE: usize = 16;

/// 解码得到的单个 SAI2 图层。
#[derive(Debug, Clone, PartialEq)]
pub struct Sai2DecodedLayer {
    pub layer_id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// RGBA8888 紧密排列像素
    pub rgba_bytes: Vec<u8>,
    /// 不透明度 0.0..=1.0
    pub opacity: f32,
    /// SAI2 4 字符混合模式键（如 `"norm"`, `"mul "`）
    pub blend_mode: String,
    pub visible: bool,
    pub clipping_mask: bool,
}

/// 解码得到的完整 SAI2 图像。
#[derive(Debug, Clone, PartialEq)]
pub struct Sai2DecodedImage {
    pub width: u32,
    pub height: u32,
    /// 合成预览图 RGBA8888
    pub rgba_bytes: Vec<u8>,
    /// 图层列表（按 SAI2 原始顺序：自上而下，顶层在前）
    pub layers: Vec<Sai2DecodedLayer>,
}

/// 编码 SAI2 时的单层输入数据。
#[derive(Debug, Clone, PartialEq)]
pub struct Sai2LayerData {
    pub name: String,
    /// RGBA8888，尺寸需等于 `width * height * 4`
    pub rgba_bytes: Vec<u8>,
    /// 不透明度 0.0..=1.0
    pub opacity: f32,
    /// SAI2 4 字符混合模式键
    pub blend_mode: String,
    pub visible: bool,
    pub clipping_mask: bool,
}

#[derive(Debug, Clone)]
struct Sai2Header {
    flags: u32,
    width: u32,
    height: u32,
    _printing_resolution: u32,
    table_count: u32,
    _selected_layer: u32,
    _background_color: u32,
    _layer_effect_color: u32,
}

impl Sai2Header {
    fn channel_count(&self) -> usize {
        if self.flags == 0 {
            4
        } else if (self.flags & 0x0100_0000) != 0 {
            4
        } else {
            3
        }
    }

    fn read(reader: &mut LeReader<'_>) -> Result<Self> {
        let ident = reader.read_bytes(16)?;
        if ident != SAI2_MAGIC {
            return Err(FormatError::Unsupported("不是有效的 SAI2 文件。".into()));
        }
        let flags = reader.read_u32()?;
        let width = reader.read_u32()?;
        let height = reader.read_u32()?;
        let printing_resolution = reader.read_u32()?;
        let table_count = reader.read_u32()?;
        let selected_layer = reader.read_u32()?;
        let _reserved0 = reader.read_u64()?;
        let _reserved1 = reader.read_u64()?;
        let background_color = reader.read_u32()?;
        let layer_effect_color = reader.read_u32()?;
        Ok(Self {
            flags,
            width,
            height,
            _printing_resolution: printing_resolution,
            table_count,
            _selected_layer: selected_layer,
            _background_color: background_color,
            _layer_effect_color: layer_effect_color,
        })
    }
}

#[derive(Debug, Clone)]
struct Sai2Entry {
    kind: [u8; 4],
    layer_id: u32,
    offset: u64,
}

impl Sai2Entry {
    fn read(reader: &mut LeReader<'_>) -> Result<Self> {
        let kind_slice = reader.read_bytes(4)?;
        let kind = [kind_slice[0], kind_slice[1], kind_slice[2], kind_slice[3]];
        let layer_id = reader.read_u32()?;
        let offset = reader.read_u64()?;
        Ok(Self {
            kind,
            layer_id,
            offset,
        })
    }
}

struct Chunk {
    kind: [u8; 4],
    layer_id: u32,
    data: Vec<u8>,
    offset: u64,
}

struct Sai2LayerInfo {
    layer_id: u32,
    name: String,
    tile_count: usize,
    blend_mode: String,
    opacity: f32,
    visible: bool,
    clipping_mask: bool,
}

/// 底层 SAI2 编解码器。
pub struct Sai2Codec;

impl Sai2Codec {
    /// 从 `.sai2` 原始字节流解码合成图与所有可识别图层。
    pub fn decode_from_bytes(bytes: &[u8]) -> Result<Sai2DecodedImage> {
        let mut reader = LeReader::new(bytes);
        let header = Sai2Header::read(&mut reader)?;

        let table_count = header.table_count as usize;
        if table_count == 0 {
            return Err(FormatError::InvalidData("SAI2 文件缺少数据块。".into()));
        }

        let mut entries = Vec::with_capacity(table_count.min(4096));
        for _ in 0..table_count {
            entries.push(Sai2Entry::read(&mut reader)?);
        }

        // 按 offset 排序计算每个块的字节长度
        let mut sorted_indices: Vec<usize> = (0..entries.len()).collect();
        sorted_indices.sort_by_key(|&idx| entries[idx].offset);
        let mut entry_sizes = vec![0usize; entries.len()];
        for i in 0..sorted_indices.len() {
            let idx = sorted_indices[i];
            let start = entries[idx].offset as usize;
            let next_offset = if i + 1 < sorted_indices.len() {
                entries[sorted_indices[i + 1]].offset as usize
            } else {
                bytes.len()
            };
            entry_sizes[idx] = next_offset.saturating_sub(start);
        }

        let mut intg_index: Option<usize> = None;
        let mut layer_infos = std::collections::HashMap::<u32, Sai2LayerInfo>::new();
        let mut layer_order = Vec::<u32>::new();
        let mut layer_pixels = std::collections::HashMap::<u32, &[u8]>::new();

        for (idx, entry) in entries.iter().enumerate() {
            let data_size = entry_sizes[idx];
            let start = entry.offset as usize;
            if data_size == 0 || start.saturating_add(data_size) > bytes.len() {
                continue;
            }
            let blob = &bytes[start..start + data_size];
            if &entry.kind == b"intg" {
                intg_index = Some(idx);
            } else if &entry.kind == b"layr" {
                let info = parse_layer_info(blob)?;
                layer_order.push(info.layer_id);
                layer_infos.insert(info.layer_id, info);
            } else if &entry.kind == b"lpix" {
                layer_pixels.insert(entry.layer_id, blob);
            }
        }

        let mut intg_rgba: Option<Vec<u8>> = None;
        if let Some(idx) = intg_index {
            let start = entries[idx].offset as usize;
            let size = entry_sizes[idx];
            if size > 0 && start + size <= bytes.len() {
                let blob = &bytes[start..start + size];
                intg_rgba = Some(decode_dpcm(blob, &header)?);
            }
        }

        let mut decoded_layers = Vec::new();
        for layer_id in layer_order {
            let Some(info) = layer_infos.get(&layer_id) else {
                continue;
            };
            let Some(&lpix) = layer_pixels.get(&layer_id) else {
                continue;
            };
            let Some(layer_rgba) = decode_lpix_solid_blocks(lpix, &header, info.tile_count) else {
                continue;
            };
            decoded_layers.push(Sai2DecodedLayer {
                layer_id,
                name: info.name.clone(),
                width: header.width,
                height: header.height,
                rgba_bytes: layer_rgba,
                opacity: info.opacity,
                blend_mode: info.blend_mode.clone(),
                visible: info.visible,
                clipping_mask: info.clipping_mask,
            });
        }

        if intg_rgba.is_none() && decoded_layers.is_empty() {
            return Err(FormatError::Unsupported("无法读取 SAI2 图像内容。".into()));
        }

        let resolved = intg_rgba.unwrap_or_else(|| {
            decoded_layers
                .last()
                .map(|l| l.rgba_bytes.clone())
                .unwrap_or_default()
        });

        Ok(Sai2DecodedImage {
            width: header.width,
            height: header.height,
            rgba_bytes: resolved,
            layers: decoded_layers,
        })
    }

    /// 仅编码单张合成图（`intg` 块）为 `.sai2` 字节流。
    pub fn encode_from_rgba(
        rgba_bytes: &[u8],
        width: u32,
        height: u32,
        has_alpha: bool,
        background_color_argb: u32,
        layer_effect: &str,
    ) -> Result<Vec<u8>> {
        validate_rgba_dimensions(rgba_bytes, width, height)?;
        let dpcm = encode_dpcm(rgba_bytes, width as usize, height as usize, has_alpha);
        let chunks = vec![Chunk {
            kind: *b"intg",
            layer_id: 0,
            data: dpcm,
            offset: 0,
        }];
        Ok(write_sai2_container(
            width,
            height,
            has_alpha,
            0,
            background_color_argb,
            layer_effect,
            chunks,
        ))
    }

    /// 编码完整多图层 `.sai2`（包含 `intg`、`layr` 与 `lpix` 块）。
    pub fn encode_from_layers(
        width: u32,
        height: u32,
        composite_rgba: &[u8],
        layers: &[Sai2LayerData],
        background_color_argb: u32,
        layer_effect: &str,
    ) -> Result<Vec<u8>> {
        validate_rgba_dimensions(composite_rgba, width, height)?;
        for layer in layers {
            validate_rgba_dimensions(&layer.rgba_bytes, width, height)?;
        }

        let background_alpha = (background_color_argb >> 24) & 0xff;
        let has_alpha = background_alpha < 0xff;
        let w = width as usize;
        let h = height as usize;
        let dpcm = encode_dpcm(composite_rgba, w, h, has_alpha);

        let tile_width = 256usize;
        let tile_height = 128usize;
        let tiles_x = w.div_ceil(tile_width);
        let tiles_y = h.div_ceil(tile_height);
        let tile_count = tiles_x * tiles_y;

        let mut layr_chunks = Vec::with_capacity(layers.len());
        let mut lpix_chunks = Vec::with_capacity(layers.len());

        for (i, layer) in layers.iter().enumerate() {
            let layer_id = (i + 2) as u32;
            let layr = encode_layer_info(
                layer_id,
                &layer.name,
                tile_count as u32,
                &layer.blend_mode,
                layer.opacity,
                layer.visible,
                layer.clipping_mask,
            );
            let lpix = encode_lpix_solid_blocks(
                &layer.rgba_bytes,
                w,
                h,
                tile_count,
                tile_width,
                tile_height,
                has_alpha,
            )?;
            layr_chunks.push(Chunk {
                kind: *b"layr",
                layer_id,
                data: layr,
                offset: 0,
            });
            lpix_chunks.push(Chunk {
                kind: *b"lpix",
                layer_id,
                data: lpix,
                offset: 0,
            });
        }

        let mut chunks = Vec::with_capacity(1 + layr_chunks.len() + lpix_chunks.len());
        chunks.push(Chunk {
            kind: *b"intg",
            layer_id: 0,
            data: dpcm,
            offset: 0,
        });
        chunks.extend(layr_chunks);
        chunks.extend(lpix_chunks);

        let selected_layer = if layers.is_empty() {
            0
        } else {
            (layers.len() + 1) as u32
        };

        Ok(write_sai2_container(
            width,
            height,
            has_alpha,
            selected_layer,
            background_color_argb,
            layer_effect,
            chunks,
        ))
    }
}

/// 将 `.sai2` 导入为 `ProjectDocument`。
pub fn import_sai2_bytes(bytes: &[u8], display_name: Option<&str>) -> Result<ProjectDocument> {
    let resolved_name = display_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("SAI2 项目")
        .to_string();
    let decoded = Sai2Codec::decode_from_bytes(bytes)?;

    let settings = CanvasSettings {
        width: decoded.width as f32,
        height: decoded.height as f32,
        background_color: 0xFFFF_FFFF,
        creation_logic: CanvasCreationLogic::MultiThread,
    };

    let mut doc = ProjectDocument::new_project(settings, resolved_name.clone());
    let mut layers = Vec::new();
    if !decoded.layers.is_empty() {
        // SAI2 图层顺序自上而下，内部 ProjectDocument 为自下而上
        for layer in decoded.layers.into_iter().rev() {
            let mut l = CanvasLayerData::new(
                generate_layer_id(),
                if layer.name.is_empty() {
                    resolved_name.clone()
                } else {
                    layer.name
                },
            );
            l.visible = layer.visible;
            l.opacity = layer.opacity;
            l.clipping_mask = layer.clipping_mask;
            l.blend_mode = CanvasLayerBlendMode::from_sai2_key(&layer.blend_mode);
            l.bitmap = Some(layer.rgba_bytes);
            l.bitmap_width = Some(layer.width);
            l.bitmap_height = Some(layer.height);
            l.bitmap_left = Some(0);
            l.bitmap_top = Some(0);
            layers.push(l);
        }
    } else {
        let mut l = CanvasLayerData::new(generate_layer_id(), resolved_name);
        l.bitmap = Some(decoded.rgba_bytes);
        l.bitmap_width = Some(decoded.width);
        l.bitmap_height = Some(decoded.height);
        l.bitmap_left = Some(0);
        l.bitmap_top = Some(0);
        layers.push(l);
    }

    let now = now_micros();
    doc.layers = layers;
    doc.created_at_micros = now;
    doc.updated_at_micros = now;
    doc.preview_bytes = None;
    doc.path = None;
    Ok(doc)
}

/// 从磁盘路径导入 `.sai2` 为 `ProjectDocument`。
pub fn import_sai2_file(
    path: impl AsRef<Path>,
    display_name: Option<&str>,
) -> Result<ProjectDocument> {
    let path = path.as_ref();
    let bytes = fs::read(path)?;
    let stem = path.file_stem().and_then(|s| s.to_str());
    import_sai2_bytes(&bytes, display_name.or(stem))
}

/// 将 `ProjectDocument` 导出为 `.sai2` 二进制字节流。
pub fn export_sai2_bytes(document: &ProjectDocument) -> Result<Vec<u8>> {
    let width = document.settings.width.round().max(1.0) as u32;
    let height = document.settings.height.round().max(1.0) as u32;
    let w = width as usize;
    let h = height as usize;

    let composite_argb = composite_layers_argb(w, h, &document.layers);
    let composite_rgba = argb_to_rgba(&composite_argb);

    // SAI2 写入顺序自上而下（顶层在前）
    let mut layer_data = Vec::with_capacity(document.layers.len());
    for layer in document.layers.iter().rev() {
        layer_data.push(Sai2LayerData {
            name: layer.name.clone(),
            rgba_bytes: build_layer_rgba(layer, w, h),
            opacity: layer.opacity,
            blend_mode: layer.blend_mode.sai2_key().to_string(),
            visible: layer.visible,
            clipping_mask: layer.clipping_mask,
        });
    }

    Sai2Codec::encode_from_layers(
        width,
        height,
        &composite_rgba,
        &layer_data,
        document.settings.background_color,
        "norm",
    )
}

/// 将 `ProjectDocument` 导出并写入指定 `.sai2` 文件路径。
pub fn export_sai2_file(document: &ProjectDocument, path: impl AsRef<Path>) -> Result<()> {
    let bytes = export_sai2_bytes(document)?;
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, bytes)?;
    Ok(())
}

fn validate_rgba_dimensions(rgba: &[u8], width: u32, height: u32) -> Result<()> {
    if width == 0 || height == 0 {
        return Err(FormatError::InvalidData("SAI2 图像尺寸必须大于 0".into()));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|v| v.checked_mul(4))
        .ok_or_else(|| FormatError::InvalidData("SAI2 图像尺寸溢出".into()))?;
    if rgba.len() != expected {
        return Err(FormatError::InvalidData(format!(
            "RGBA 像素长度不匹配：期望 {expected}，实际 {}",
            rgba.len()
        )));
    }
    Ok(())
}

fn write_sai2_container(
    width: u32,
    height: u32,
    has_alpha: bool,
    selected_layer: u32,
    background_color_argb: u32,
    layer_effect: &str,
    mut chunks: Vec<Chunk>,
) -> Vec<u8> {
    let mut writer = LeWriter::new();
    writer.write_bytes(SAI2_MAGIC);
    writer.write_u32(if has_alpha { 0x0100_0100 } else { 0x0000_0100 });
    writer.write_u32(width);
    writer.write_u32(height);
    writer.write_u32(0x001C_58B1);
    writer.write_u32(chunks.len() as u32);
    writer.write_u32(selected_layer);
    writer.write_u64(0);
    writer.write_u64(0);
    writer.write_u32(background_color_argb);
    writer.write_ascii_fixed(layer_effect, 4);

    let mut offset = (SAI2_HEADER_BYTE_SIZE + chunks.len() * SAI2_ENTRY_BYTE_SIZE) as u64;
    for chunk in &mut chunks {
        chunk.offset = offset;
        offset += chunk.data.len() as u64;
    }

    for chunk in &chunks {
        writer.write_bytes(&chunk.kind);
        writer.write_u32(chunk.layer_id);
        writer.write_u64(chunk.offset);
    }

    for chunk in &chunks {
        writer.write_bytes(&chunk.data);
    }

    writer.into_bytes()
}

fn decode_dpcm(blob: &[u8], header: &Sai2Header) -> Result<Vec<u8>> {
    let mut reader = LeReader::new(blob);
    let format = reader.read_bytes(4)?;
    if format != b"dpcm" {
        return Err(FormatError::Unsupported(
            "仅支持 dpcm 格式的 intg 数据。".into(),
        ));
    }

    let width = header.width as usize;
    let height = header.height as usize;
    let tile_size = 256usize;
    let tiles_x = width.div_ceil(tile_size);
    let tiles_y = height.div_ceil(tile_size);
    let tiles_count = tiles_x * tiles_y;

    let mut tile_sizes = Vec::with_capacity(tiles_count);
    for _ in 0..tiles_count {
        tile_sizes.push(reader.read_u32()? as usize);
    }

    let mut output = vec![0u32; width * height];
    let mut cursor = reader.offset();
    let mut tile_index = 0usize;

    for tile_y in 0..tiles_y {
        let tile_beg_y = tile_y * tile_size;
        let tile_end_y = (tile_beg_y + tile_size).min(height);
        let tile_size_y = tile_end_y - tile_beg_y;

        for tile_x in 0..tiles_x {
            let tile_data_size = tile_sizes[tile_index];
            tile_index += 1;
            if tile_data_size <= 2 || cursor + tile_data_size > blob.len() {
                return Err(FormatError::InvalidData("dpcm tile 数据异常。".into()));
            }

            let tile_bytes = &blob[cursor..cursor + tile_data_size];
            cursor += tile_data_size;

            let tile_beg_x = tile_x * tile_size;
            let tile_end_x = (tile_beg_x + tile_size).min(width);
            let tile_size_x = tile_end_x - tile_beg_x;

            let mut tile_offset = 2usize; // 跳过 2 字节校验和
            let mut previous_row = vec![0u32; tile_size_x];
            let mut current_row = vec![0u32; tile_size_x];

            for row in 0..tile_size_y {
                let mut delta_row = vec![-1i16; tile_size_x * 4];
                let consumed = unpack_delta_rle16(
                    tile_bytes,
                    tile_offset,
                    &mut delta_row,
                    tile_size_x,
                    4,
                    header.channel_count(),
                );
                if consumed > 0 {
                    tile_offset += consumed;
                }
                delta_unpack_row_16bpc(&mut current_row, &previous_row, &delta_row, tile_size_x);
                let dest_offset = (tile_beg_y + row) * width + tile_beg_x;
                output[dest_offset..dest_offset + tile_size_x].copy_from_slice(&current_row);
                std::mem::swap(&mut previous_row, &mut current_row);
            }
        }
        // 每个瓦片行末尾有 2 字节校验和分隔符
        if cursor + 2 <= blob.len() {
            cursor += 2;
        }
    }

    if header.channel_count() == 3 {
        for px in &mut output {
            *px |= 0xFF00_0000;
        }
    }

    // BGRA(u32) -> RGBA(u8)
    let mut rgba_bytes = vec![0u8; output.len() * 4];
    for (i, &bgra) in output.iter().enumerate() {
        let offset = i * 4;
        rgba_bytes[offset] = ((bgra >> 16) & 0xff) as u8; // R
        rgba_bytes[offset + 1] = ((bgra >> 8) & 0xff) as u8; // G
        rgba_bytes[offset + 2] = (bgra & 0xff) as u8; // B
        rgba_bytes[offset + 3] = ((bgra >> 24) & 0xff) as u8; // A
    }

    Ok(rgba_bytes)
}

fn encode_dpcm(rgba_bytes: &[u8], width: usize, height: usize, has_alpha: bool) -> Vec<u8> {
    let tile_size = 256usize;
    let tiles_x = width.div_ceil(tile_size);
    let tiles_y = height.div_ceil(tile_size);
    let tiles_count = tiles_x * tiles_y;

    let mut bgra = vec![0u32; width * height];
    for i in 0..bgra.len() {
        let offset = i * 4;
        let r = rgba_bytes[offset] as u32;
        let g = rgba_bytes[offset + 1] as u32;
        let b = rgba_bytes[offset + 2] as u32;
        let a = rgba_bytes[offset + 3] as u32;
        bgra[i] = (a << 24) | (r << 16) | (g << 8) | b;
    }

    let mut tile_sizes = vec![0u32; tiles_count];
    let mut tile_data = Vec::with_capacity(tiles_count);
    let input_channels = if has_alpha { 4 } else { 3 };

    let mut tile_index = 0usize;
    for tile_y in 0..tiles_y {
        let tile_beg_y = tile_y * tile_size;
        let tile_end_y = (tile_beg_y + tile_size).min(height);
        let tile_size_y = tile_end_y - tile_beg_y;

        for tile_x in 0..tiles_x {
            let tile_beg_x = tile_x * tile_size;
            let tile_end_x = (tile_beg_x + tile_size).min(width);
            let tile_size_x = tile_end_x - tile_beg_x;

            let mut tile_writer = LeWriter::new();
            let checksum = (0xFF | ((tile_x & 0xFF) << 8)) as u16;
            tile_writer.write_u16(checksum);

            let mut previous_row = vec![0u32; tile_size_x];
            let mut current_row = vec![0u32; tile_size_x];

            for row in 0..tile_size_y {
                let src_offset = (tile_beg_y + row) * width + tile_beg_x;
                current_row.copy_from_slice(&bgra[src_offset..src_offset + tile_size_x]);

                let delta_row = delta_pack_row_16bpc(&current_row, &previous_row, tile_size_x);
                let packed = pack_delta_rle16(&delta_row, tile_size_x, 4, input_channels);
                tile_writer.write_bytes(&packed);
                std::mem::swap(&mut previous_row, &mut current_row);
            }

            let tile_bytes = tile_writer.into_bytes();
            tile_sizes[tile_index] = tile_bytes.len() as u32;
            tile_index += 1;
            tile_data.push(tile_bytes);
        }
    }

    let mut writer = LeWriter::new();
    writer.write_bytes(b"dpcm");
    for size in tile_sizes {
        writer.write_u32(size);
    }
    let mut tile_cursor = 0usize;
    for _tile_y in 0..tiles_y {
        for _tile_x in 0..tiles_x {
            writer.write_bytes(&tile_data[tile_cursor]);
            tile_cursor += 1;
        }
        let row_checksum = (0xFF | ((tiles_x & 0xFF) << 8)) as u16;
        writer.write_u16(row_checksum);
    }
    writer.into_bytes()
}

fn parse_layer_info(blob: &[u8]) -> Result<Sai2LayerInfo> {
    let mut reader = LeReader::new(blob);
    let tag = reader.read_bytes(4)?;
    if tag != b"layr" {
        return Err(FormatError::InvalidData("layr 块格式不正确。".into()));
    }
    let layer_id = reader.read_u32()?;
    let _reserved = reader.read_u64()?;
    let _layer_type = reader.read_bytes(4)?;
    for _ in 0..4 {
        let _ = reader.read_i32()?;
    }
    let unknown_a = reader.read_u32()? as usize;
    let tile_count = reader.read_u32()? as usize;
    let blend_bytes = reader.read_bytes(4)?;
    let blend_mode = String::from_utf8_lossy(blend_bytes).into_owned();
    let opacity_raw = reader.read_u32()?;
    let flags = reader.read_u32()?;

    let mut name = "图层".to_string();
    while reader.remaining() >= 8 {
        let param_name = reader.read_bytes(4)?;
        if param_name.iter().all(|&b| b == 0) {
            break;
        }
        let param_length = reader.read_u32()? as usize;
        if param_length > reader.remaining() {
            break;
        }
        let value = reader.read_bytes(param_length)?;
        if param_name == b"name" {
            name = decode_layer_name(value);
        }
    }

    Ok(Sai2LayerInfo {
        layer_id,
        name,
        tile_count: if tile_count > 0 {
            tile_count
        } else {
            unknown_a
        },
        blend_mode,
        opacity: (opacity_raw.min(100)) as f32 / 100.0,
        visible: (flags & 0x0001_0000) != 0,
        clipping_mask: (flags & 0x0100_0000) != 0,
    })
}

fn encode_layer_info(
    layer_id: u32,
    name: &str,
    tile_count: u32,
    blend_mode: &str,
    opacity: f32,
    visible: bool,
    clipping_mask: bool,
) -> Vec<u8> {
    let mut writer = LeWriter::new();
    writer.write_bytes(b"layr");
    writer.write_u32(layer_id);
    writer.write_u64(0);
    writer.write_bytes(b"norm");
    for _ in 0..4 {
        writer.write_i32(0);
    }
    writer.write_u32(tile_count);
    writer.write_u32(tile_count);
    writer.write_ascii_fixed(blend_mode, 4);
    let opacity_val = (opacity.clamp(0.0, 1.0) * 100.0).round() as u32;
    writer.write_u32(opacity_val.min(100));
    let mut flags = if visible { 0x0001_0000u32 } else { 0 };
    if clipping_mask {
        flags |= 0x0100_0000;
    }
    writer.write_u32(flags);

    let name_bytes = encode_layer_name(name);
    writer.write_bytes(b"name");
    writer.write_u32(name_bytes.len() as u32);
    writer.write_bytes(&name_bytes);
    writer.write_u32(0);
    writer.into_bytes()
}

fn decode_lpix_solid_blocks(
    blob: &[u8],
    header: &Sai2Header,
    tile_count: usize,
) -> Option<Vec<u8>> {
    if blob.len() < 4 || tile_count == 0 {
        return None;
    }
    let mut reader = LeReader::new(blob);
    let format = reader.read_bytes(4).ok()?;
    if format != b"dpcm" {
        return None;
    }

    let mut tile_sizes = Vec::with_capacity(tile_count);
    for _ in 0..tile_count {
        tile_sizes.push(reader.read_u32().ok()? as usize);
    }

    let width = header.width as usize;
    let height = header.height as usize;

    let mut tile_width = 256usize;
    let mut tile_height = 128usize;
    let mut tiles_x = width.div_ceil(tile_width);
    let mut tiles_y = height.div_ceil(tile_height);
    if tiles_x * tiles_y != tile_count {
        tiles_x = 1;
        tiles_y = tile_count;
        tile_width = width;
        tile_height = height.div_ceil(tile_count);
    }

    let mut rgba = vec![0u8; width * height * 4];
    let mut cursor = reader.offset();
    let mut tile_index = 0usize;
    const BLOCK_SIZE: usize = 32;

    for tile_y in 0..tiles_y {
        for tile_x in 0..tiles_x {
            if tile_index >= tile_count || tile_index >= tile_sizes.len() {
                break;
            }
            let tile_size_bytes = tile_sizes[tile_index];
            tile_index += 1;
            if tile_size_bytes <= 2 || cursor + tile_size_bytes > blob.len() {
                return None;
            }
            let tile_bytes = &blob[cursor..cursor + tile_size_bytes];
            cursor += tile_size_bytes;

            let tile_beg_x = tile_x * tile_width;
            let tile_beg_y = tile_y * tile_height;
            let tile_end_x = (tile_beg_x + tile_width).min(width);
            let tile_end_y = (tile_beg_y + tile_height).min(height);
            let tile_size_x = tile_end_x - tile_beg_x;
            let tile_size_y = tile_end_y - tile_beg_y;

            let full_blocks_x = tile_width.div_ceil(BLOCK_SIZE);
            let full_blocks_y = tile_height.div_ceil(BLOCK_SIZE);
            let (blocks_x, blocks_y) = if full_blocks_x > 0
                && 16 % full_blocks_x == 0
                && tile_bytes.len() == full_blocks_x * full_blocks_y * 10 + 2
            {
                (full_blocks_x, full_blocks_y)
            } else {
                let bx = tile_size_x.div_ceil(BLOCK_SIZE);
                let by = tile_size_y.div_ceil(BLOCK_SIZE);
                if bx == 0 || by == 0 || 16 % bx != 0 {
                    return None;
                }
                (bx, by)
            };
            let group_rows = 16 / blocks_x;

            let mut pos = 0usize;
            let mut record_index = 0usize;
            while pos + 2 <= tile_bytes.len() && record_index < blocks_x * blocks_y {
                let marker = u16::from_le_bytes([tile_bytes[pos], tile_bytes[pos + 1]]);
                pos += 2;
                if marker == 0xF0FF {
                    break;
                }
                if pos + 8 > tile_bytes.len() {
                    break;
                }
                let b16 = u16::from_le_bytes([tile_bytes[pos], tile_bytes[pos + 1]]);
                let g16 = u16::from_le_bytes([tile_bytes[pos + 2], tile_bytes[pos + 3]]);
                let r16 = u16::from_le_bytes([tile_bytes[pos + 4], tile_bytes[pos + 5]]);
                let a16 = u16::from_le_bytes([tile_bytes[pos + 6], tile_bytes[pos + 7]]);
                pos += 8;

                let header_index = ((marker >> 8) & 0xff) as i32 - 0x50;
                let block_index_in_group = if (0..16).contains(&header_index) {
                    header_index as usize
                } else {
                    record_index % 16
                };
                let group_index = record_index / 16;
                let block_x = block_index_in_group % blocks_x;
                let block_y = group_index * group_rows + (block_index_in_group / blocks_x);
                record_index += 1;

                if block_y >= blocks_y {
                    continue;
                }

                let pixel_beg_x = tile_beg_x + block_x * BLOCK_SIZE;
                let pixel_beg_y = tile_beg_y + block_y * BLOCK_SIZE;
                if pixel_beg_x >= width || pixel_beg_y >= height {
                    continue;
                }
                let pixel_end_x = (pixel_beg_x + BLOCK_SIZE).min(width);
                let pixel_end_y = (pixel_beg_y + BLOCK_SIZE).min(height);

                // lpix 存储顺序为 BGRA（上面直接读为 b16, g16, r16, a16）
                let r8 = scale_14_to_8(r16);
                let g8 = scale_14_to_8(g16);
                let b8 = scale_14_to_8(b16);
                let a8 = if header.channel_count() == 3 {
                    0xFF
                } else {
                    scale_14_to_8(a16)
                };

                for py in pixel_beg_y..pixel_end_y {
                    let mut row_offset = (py * width + pixel_beg_x) * 4;
                    for _px in pixel_beg_x..pixel_end_x {
                        rgba[row_offset] = r8;
                        rgba[row_offset + 1] = g8;
                        rgba[row_offset + 2] = b8;
                        rgba[row_offset + 3] = a8;
                        row_offset += 4;
                    }
                }
            }
        }
    }

    Some(rgba)
}

fn encode_lpix_solid_blocks(
    rgba_bytes: &[u8],
    width: usize,
    height: usize,
    tile_count: usize,
    tile_width: usize,
    tile_height: usize,
    has_alpha: bool,
) -> Result<Vec<u8>> {
    let tiles_x = width.div_ceil(tile_width);
    let tiles_y = height.div_ceil(tile_height);
    if tiles_x * tiles_y != tile_count {
        return Err(FormatError::InvalidData(
            "lpix 瓦片数量与画布尺寸不匹配。".into(),
        ));
    }

    const BLOCK_SIZE: usize = 32;
    let blocks_x = tile_width.div_ceil(BLOCK_SIZE);
    let blocks_y = tile_height.div_ceil(BLOCK_SIZE);
    if blocks_x == 0 || blocks_y == 0 || 16 % blocks_x != 0 {
        return Err(FormatError::InvalidData("lpix 瓦片分块参数不兼容。".into()));
    }
    let group_rows = 16 / blocks_x;

    let mut tile_sizes = vec![0u32; tile_count];
    let mut tile_data = Vec::with_capacity(tile_count);
    let mut tile_index = 0usize;

    for tile_y in 0..tiles_y {
        for tile_x in 0..tiles_x {
            let tile_beg_x = tile_x * tile_width;
            let tile_beg_y = tile_y * tile_height;
            let tile_end_x = (tile_beg_x + tile_width).min(width);
            let tile_end_y = (tile_beg_y + tile_height).min(height);
            let tile_size_x = tile_end_x - tile_beg_x;
            let tile_size_y = tile_end_y - tile_beg_y;

            let blocks_x_tile = tile_size_x.div_ceil(BLOCK_SIZE);
            let blocks_y_tile = tile_size_y.div_ceil(BLOCK_SIZE);
            let mut tile_writer = LeWriter::new();

            for record_index in 0..(blocks_x * blocks_y) {
                let group_index = record_index / 16;
                let block_index_in_group = record_index % 16;
                let block_x = block_index_in_group % blocks_x;
                let block_y = group_index * group_rows + (block_index_in_group / blocks_x);

                let header = (0xFF | ((0x50 + block_index_in_group) << 8)) as u16;
                tile_writer.write_u16(header);

                if block_x >= blocks_x_tile || block_y >= blocks_y_tile {
                    tile_writer.write_u16(0);
                    tile_writer.write_u16(0);
                    tile_writer.write_u16(0);
                    tile_writer.write_u16(if has_alpha { 0 } else { 0x4000 });
                    continue;
                }

                let pixel_beg_x = tile_beg_x + block_x * BLOCK_SIZE;
                let pixel_beg_y = tile_beg_y + block_y * BLOCK_SIZE;
                let pixel_end_x = (pixel_beg_x + BLOCK_SIZE).min(width);
                let pixel_end_y = (pixel_beg_y + BLOCK_SIZE).min(height);

                let mut sum_r: u64 = 0;
                let mut sum_g: u64 = 0;
                let mut sum_b: u64 = 0;
                let mut sum_a: u64 = 0;
                let mut count: u64 = 0;
                for py in pixel_beg_y..pixel_end_y {
                    let mut row_offset = (py * width + pixel_beg_x) * 4;
                    for _px in pixel_beg_x..pixel_end_x {
                        sum_r += rgba_bytes[row_offset] as u64;
                        sum_g += rgba_bytes[row_offset + 1] as u64;
                        sum_b += rgba_bytes[row_offset + 2] as u64;
                        sum_a += rgba_bytes[row_offset + 3] as u64;
                        row_offset += 4;
                        count += 1;
                    }
                }

                if count == 0 {
                    tile_writer.write_u16(0);
                    tile_writer.write_u16(0);
                    tile_writer.write_u16(0);
                    tile_writer.write_u16(if has_alpha { 0 } else { 0x4000 });
                    continue;
                }

                let r8 = ((sum_r + count / 2) / count) as u8;
                let g8 = ((sum_g + count / 2) / count) as u8;
                let b8 = ((sum_b + count / 2) / count) as u8;
                let a8 = if has_alpha {
                    ((sum_a + count / 2) / count) as u8
                } else {
                    0xFF
                };

                // 按 BGRA 顺序写入 14-bit 值
                tile_writer.write_u16(scale_8_to_14(b8));
                tile_writer.write_u16(scale_8_to_14(g8));
                tile_writer.write_u16(scale_8_to_14(r8));
                tile_writer.write_u16(scale_8_to_14(a8));
            }

            tile_writer.write_u16(0xF0FF);
            let tile_bytes = tile_writer.into_bytes();
            tile_sizes[tile_index] = tile_bytes.len() as u32;
            tile_index += 1;
            tile_data.push(tile_bytes);
        }
    }

    let mut writer = LeWriter::new();
    writer.write_bytes(b"dpcm");
    for size in tile_sizes {
        writer.write_u32(size);
    }
    for tile_bytes in tile_data {
        writer.write_bytes(&tile_bytes);
    }
    Ok(writer.into_bytes())
}

fn decode_layer_name(data: &[u8]) -> String {
    if data.is_empty() {
        return "图层".to_string();
    }
    if data.len() >= 2 {
        let count = u16::from_le_bytes([data[0], data[1]]) as usize;
        if count > 0 && data.len() >= 2 + count * 2 {
            let mut units = Vec::with_capacity(count);
            for i in 0..count {
                let unit = u16::from_le_bytes([data[2 + i * 2], data[2 + i * 2 + 1]]);
                if unit == 0 {
                    break;
                }
                units.push(unit);
            }
            if !units.is_empty() {
                return String::from_utf16_lossy(&units);
            }
        }
    }
    let fallback = String::from_utf8_lossy(data).trim().to_string();
    if fallback.is_empty() {
        "图层".to_string()
    } else {
        fallback
    }
}

fn encode_layer_name(name: &str) -> Vec<u8> {
    let units: Vec<u16> = if name.is_empty() {
        vec![0x56FE, 0x5C42] // "图层"
    } else {
        name.encode_utf16().collect()
    };
    let mut writer = LeWriter::new();
    writer.write_u16(units.len().min(u16::MAX as usize) as u16);
    for &u in units.iter().take(u16::MAX as usize) {
        writer.write_u16(u);
    }
    writer.write_u16(0);
    writer.into_bytes()
}

#[inline]
fn scale_14_to_8(value: u16) -> u8 {
    if value >= 0x4000 {
        return 255;
    }
    (((value as u32) * 255 + 0x2000) / 0x4000) as u8
}

#[inline]
fn scale_8_to_14(value: u8) -> u16 {
    if value == 0 {
        return 0;
    }
    if value == 255 {
        return 0x4000;
    }
    (((value as u32) * 0x4000 + 127) / 255) as u16
}

fn unpack_delta_rle16(
    source: &[u8],
    offset: usize,
    output: &mut [i16],
    pixel_count: usize,
    output_channels: usize,
    input_channels: usize,
) -> usize {
    let mut idx = offset;
    let mut remaining_bits: i32 = 0;
    let mut mask: u64 = 0;

    for channel in 0..input_channels {
        let mut channel_count = 0usize;
        let mut write_index = channel;
        loop {
            while remaining_bits < 32 && idx < source.len() {
                let shift_amount = remaining_bits as u32;
                let new_word: u64;
                if idx + 4 <= source.len() {
                    new_word = u32::from_le_bytes([
                        source[idx],
                        source[idx + 1],
                        source[idx + 2],
                        source[idx + 3],
                    ]) as u64;
                    idx += 4;
                    remaining_bits += 32;
                } else if idx + 2 <= source.len() {
                    new_word = u16::from_le_bytes([source[idx], source[idx + 1]]) as u64;
                    idx += 2;
                    remaining_bits += 16;
                } else {
                    new_word = source[idx] as u64;
                    idx += 1;
                    remaining_bits += 8;
                }
                if shift_amount < 64 {
                    mask |= new_word << shift_amount;
                }
            }

            if mask == 0 {
                return 0;
            }

            let first_set_bit = mask.trailing_zeros();
            let next_mask = if first_set_bit + 1 >= 64 {
                0
            } else {
                mask >> (first_set_bit + 1)
            };
            let op_code = (2 * first_set_bit) | ((next_mask & 1) as u32);
            remaining_bits -= (2 + first_set_bit) as i32;
            mask = next_mask >> 1;

            if op_code == 0 {
                if write_index < output.len() {
                    output[write_index] = 0;
                }
                channel_count += 1;
                write_index += output_channels;
            } else if op_code <= 0xE {
                let bit_active_mask: i32 = if (mask & (1u64 << op_code)) != 0 {
                    -1
                } else {
                    0
                };
                let bit_value_mask = (1u64 << op_code) - 1;
                let bit_value = (mask & bit_value_mask) as i32;
                let mag = ((1i32 << op_code) | bit_value) - 1;
                let channel_value = (bit_active_mask & 1) + (bit_active_mask ^ mag);
                remaining_bits -= (op_code + 1) as i32;
                mask >>= op_code + 1;
                if write_index < output.len() {
                    output[write_index] = channel_value as i16;
                }
                channel_count += 1;
                write_index += output_channels;
            } else if op_code == 0xF {
                let zero_fill = ((mask & 0x7F) as usize) + 8;
                remaining_bits -= 7;
                mask >>= 7;
                for i in 0..zero_fill {
                    let pos = write_index + i * output_channels;
                    if pos < output.len() {
                        output[pos] = 0;
                    }
                }
                channel_count += zero_fill;
                write_index += output_channels * zero_fill;
            } else {
                return 0;
            }

            if channel_count >= pixel_count {
                break;
            }
        }
    }

    if input_channels < output_channels {
        for channel in input_channels..output_channels {
            let mut write_index = channel;
            for _ in 0..pixel_count {
                if write_index < output.len() {
                    output[write_index] = 0;
                }
                write_index += output_channels;
            }
        }
    }

    let total_read = idx.saturating_sub(offset);
    let remaining_bytes = (remaining_bits.max(0) / 8) as usize;
    total_read.saturating_sub(remaining_bytes)
}

fn delta_unpack_row_16bpc(
    dest: &mut [u32],
    previous_row: &[u32],
    delta_row: &[i16],
    pixel_count: usize,
) {
    let mut sum16 = [0u16; 4];
    let mut prev_row_pixel = [0u16; 4];

    for i in 0..pixel_count {
        let prev_pixel = previous_row[i];
        let cur_prev = [
            (prev_pixel & 0xff) as u16,
            ((prev_pixel >> 8) & 0xff) as u16,
            ((prev_pixel >> 16) & 0xff) as u16,
            ((prev_pixel >> 24) & 0xff) as u16,
        ];

        for c in 0..4 {
            let mut value = sum16[c].wrapping_add(cur_prev[c]);
            value = value.saturating_sub(prev_row_pixel[c]);
            value = value.saturating_add(0xFF00);
            value = value.saturating_sub(0xFF00);
            let delta = delta_row[i * 4 + c] as i32;
            let next = (value as i32 + delta).clamp(0, 0xFFFF) as u16;
            sum16[c] = next;
        }

        let mut pixel = 0u32;
        for (c, &ch) in sum16.iter().enumerate() {
            let clamped = ch.min(0xFF) as u32;
            pixel |= clamped << (8 * c);
        }
        dest[i] = pixel;
        prev_row_pixel = cur_prev;
    }
}

fn delta_pack_row_16bpc(
    current_row: &[u32],
    previous_row: &[u32],
    pixel_count: usize,
) -> Vec<i16> {
    let mut deltas = vec![0i16; pixel_count * 4];
    let mut sum16 = [0u16; 4];
    let mut prev_row_pixel = [0u16; 4];

    for i in 0..pixel_count {
        let prev_pixel = previous_row[i];
        let cur_prev = [
            (prev_pixel & 0xff) as u16,
            ((prev_pixel >> 8) & 0xff) as u16,
            ((prev_pixel >> 16) & 0xff) as u16,
            ((prev_pixel >> 24) & 0xff) as u16,
        ];

        let pixel = current_row[i];
        let target = [
            (pixel & 0xff) as i32,
            ((pixel >> 8) & 0xff) as i32,
            ((pixel >> 16) & 0xff) as i32,
            ((pixel >> 24) & 0xff) as i32,
        ];

        for c in 0..4 {
            let mut base = sum16[c].wrapping_add(cur_prev[c]);
            base = base.saturating_sub(prev_row_pixel[c]);
            base = base.saturating_add(0xFF00);
            base = base.saturating_sub(0xFF00);

            let delta = target[c] - base as i32;
            deltas[i * 4 + c] = delta as i16;
            sum16[c] = (base as i32 + delta) as u16;
        }

        prev_row_pixel = cur_prev;
    }

    deltas
}

fn pack_delta_rle16(
    delta_row: &[i16],
    pixel_count: usize,
    output_channels: usize,
    input_channels: usize,
) -> Vec<u8> {
    let mut writer = BitWriter::new();
    for channel in 0..input_channels {
        let mut index = 0usize;
        while index < pixel_count {
            let value = delta_row[index * output_channels + channel] as i32;
            if value == 0 {
                let mut run = 1usize;
                while index + run < pixel_count
                    && delta_row[(index + run) * output_channels + channel] == 0
                    && run < 135
                {
                    run += 1;
                }
                if run >= 8 {
                    write_opcode(&mut writer, 0xF);
                    writer.write_bits((run - 8) as u64, 7);
                    index += run;
                    continue;
                } else {
                    for _ in 0..run {
                        write_opcode(&mut writer, 0);
                    }
                    index += run;
                    continue;
                }
            }
            write_value(&mut writer, value);
            index += 1;
        }
    }
    writer.into_bytes()
}

fn write_value(writer: &mut BitWriter, value: i32) {
    if value == 0 {
        write_opcode(writer, 0);
        return;
    }
    let abs_value = value.unsigned_abs();
    let bit_length = 32 - (abs_value + 1).leading_zeros();
    let op = bit_length.saturating_sub(1).min(14);
    write_opcode(writer, op);
    let magnitude = abs_value - ((1u32 << op) - 1);
    writer.write_bits(magnitude as u64, op);
    writer.write_bits(if value < 0 { 1 } else { 0 }, 1);
}

fn write_opcode(writer: &mut BitWriter, op: u32) {
    let zeros = op >> 1;
    if zeros > 0 {
        writer.write_zeros(zeros);
    }
    writer.write_bits(1, 1);
    writer.write_bits((op & 1) as u64, 1);
}

struct BitWriter {
    buf: Vec<u8>,
    acc: u64,
    bits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            buf: Vec::new(),
            acc: 0,
            bits: 0,
        }
    }

    fn write_zeros(&mut self, count: u32) {
        self.bits += count;
        while self.bits >= 8 {
            self.buf.push((self.acc & 0xff) as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }

    fn write_bits(&mut self, value: u64, count: u32) {
        if count == 0 {
            return;
        }
        self.acc |= value << self.bits;
        self.bits += count;
        while self.bits >= 8 {
            self.buf.push((self.acc & 0xff) as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }

    fn into_bytes(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.buf.push((self.acc & 0xff) as u8);
        }
        self.buf
    }
}

struct LeReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> LeReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn offset(&self) -> usize {
        self.offset
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.offset)
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| FormatError::InvalidData("SAI2 字节偏移溢出".into()))?;
        if end > self.bytes.len() {
            return Err(FormatError::InvalidData("SAI2 数据块截断".into()));
        }
        let slice = &self.bytes[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    fn read_u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Result<i32> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_u64(&mut self) -> Result<u64> {
        let b = self.read_bytes(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
}

struct LeWriter {
    buf: Vec<u8>,
}

impl LeWriter {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn write_u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn write_ascii_fixed(&mut self, s: &str, length: usize) {
        let bytes = s.as_bytes();
        let copy = bytes.len().min(length);
        self.buf.extend_from_slice(&bytes[..copy]);
        for _ in copy..length {
            self.buf.push(0);
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}
