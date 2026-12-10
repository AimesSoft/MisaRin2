//! GIMP Brush (`.gbr`) 与 GIMP Image Hose (`.gih`) 纯 Rust 解码器。
//!
//! 完整支持：
//! - `.gbr` v1（20 字节头）与 v2（28 字节头，magic `"GIMP"`）；
//! - 1-bpp 灰度遮罩（GIMP `.gbr` 约定 `255` = 完全不透明绘制，`0` = 透明）、
//!   2-bpp 灰度+Alpha、4-bpp 彩色 RGBA 笔尖（直通 ARGB8888 `0xAARRGGBB` + 遮罩 alpha）；
//! - `.gih` 多帧笔管（解析名称、`<ncells>` 与 `sel0:`/`selection0:` 选择模式，顺序读取多帧 `.gbr`）。

/// 单个 `.gbr` 笔尖帧的解码结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GbrFrame {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub spacing: u32,
    /// 长度 `width * height`，灰度/遮罩 alpha（`0..=255`，`255` 表示完全不透明绘制）。
    pub alpha: Vec<u8>,
    /// 4-bpp 彩色笔尖保留直通 ARGB8888 (`0xAARRGGBB`)，1-bpp/2-bpp 为 `None`。
    pub rgba: Option<Vec<u32>>,
}

/// `.gih` 多帧笔管选帧模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum GihSelectionMode {
    Constant = 0,
    Incremental = 1,
    Random = 2,
    Angular = 3,
    Pressure = 4,
    Tilt = 5,
}

impl GihSelectionMode {
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    pub fn from_u32(raw: u32) -> Self {
        match raw {
            0 => Self::Constant,
            1 => Self::Incremental,
            2 => Self::Random,
            3 => Self::Angular,
            4 => Self::Pressure,
            5 => Self::Tilt,
            _ => Self::Incremental,
        }
    }

    pub fn from_name(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "constant" => Some(Self::Constant),
            "incremental" => Some(Self::Incremental),
            "random" => Some(Self::Random),
            "angular" => Some(Self::Angular),
            "pressure" => Some(Self::Pressure),
            "tilt" | "tilt_x" | "tilt_y" | "xtilt" | "ytilt" => Some(Self::Tilt),
            _ => None,
        }
    }
}

/// 解码后的 `.gih` GIMP Image Hose 多帧笔刷。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GihBrush {
    pub name: String,
    pub frames: Vec<GbrFrame>,
    pub selection_mode: GihSelectionMode,
}

const MAX_BRUSH_DIM: u32 = 16_384;
const MAX_BRUSH_PIXELS: u64 = 64_000_000;
const MAX_GIH_CELLS: usize = 4_096;

#[inline]
fn read_be_u32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| "GBR 数据截断：无法读取 32 位整数字段".to_string())?;
    Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn decode_cstr_name(slice: &[u8]) -> String {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..end]).trim().to_string()
}

/// 解码单个 `.gbr` 帧，同时返回该帧占用的总字节数（供 `.gih` 推进偏移）。
pub(crate) fn decode_gbr_with_consumed(bytes: &[u8]) -> Result<(GbrFrame, usize), String> {
    if bytes.len() < 20 {
        return Err(format!(
            "无效的 .gbr 数据：长度 {} 小于最小头长度 20",
            bytes.len()
        ));
    }

    let header_size = read_be_u32(bytes, 0)? as usize;
    let version = read_be_u32(bytes, 4)?;
    let width = read_be_u32(bytes, 8)?;
    let height = read_be_u32(bytes, 12)?;
    let bpp = read_be_u32(bytes, 16)?;

    if width == 0 || height == 0 {
        return Err(format!("无效的 .gbr 尺寸: {width}x{height}"));
    }
    if width > MAX_BRUSH_DIM || height > MAX_BRUSH_DIM {
        return Err(format!(
            ".gbr 尺寸超出安全上限 ({MAX_BRUSH_DIM}): {width}x{height}"
        ));
    }
    let pixel_count_u64 = (width as u64) * (height as u64);
    if pixel_count_u64 > MAX_BRUSH_PIXELS {
        return Err(format!(
            ".gbr 像素数超出安全上限 ({MAX_BRUSH_PIXELS}): {pixel_count_u64}"
        ));
    }
    if !matches!(bpp, 1 | 2 | 4) {
        return Err(format!("不支持的 .gbr 每像素字节数 bpp={bpp}（仅支持 1/2/4）"));
    }

    let (spacing, name_offset) = match version {
        1 => {
            if header_size < 20 {
                return Err(format!("无效的 .gbr v1 header_size={header_size}"));
            }
            (25u32, 20usize)
        }
        2 => {
            if header_size < 28 {
                return Err(format!("无效的 .gbr v2 header_size={header_size}"));
            }
            if bytes.len() < 28 {
                return Err("无效的 .gbr v2 数据：头部截断".to_string());
            }
            if &bytes[20..24] != b"GIMP" {
                return Err(format!(
                    "无效的 .gbr v2 魔数: {:?}",
                    &bytes[20..24]
                ));
            }
            let spacing = read_be_u32(bytes, 24)?;
            (spacing, 28usize)
        }
        other => {
            return Err(format!("不支持的 .gbr 版本: {other}"));
        }
    };

    if header_size > bytes.len() {
        return Err(format!(
            ".gbr header_size ({header_size}) 超出数据长度 ({})",
            bytes.len()
        ));
    }

    let name = decode_cstr_name(&bytes[name_offset..header_size]);

    let pixel_count = pixel_count_u64 as usize;
    let payload_len = pixel_count
        .checked_mul(bpp as usize)
        .ok_or_else(|| ".gbr 像素数据长度溢出".to_string())?;
    let total_len = header_size
        .checked_add(payload_len)
        .ok_or_else(|| ".gbr 总长度溢出".to_string())?;
    if total_len > bytes.len() {
        return Err(format!(
            ".gbr 像素数据截断：需要 {total_len} 字节，实际仅 {} 字节",
            bytes.len()
        ));
    }

    let pixels = &bytes[header_size..total_len];

    let (alpha, rgba) = match bpp {
        1 => {
            // 1-bpp .gbr 约定 255 = 完全不透明绘制，0 = 透明
            (pixels.to_vec(), None)
        }
        2 => {
            // 2-bpp 灰度+Alpha：若全不透明且四角偏白则反相亮度，否则取 Alpha 通道
            let all_opaque = pixels.chunks_exact(2).all(|px| px[1] == 255);
            let mut alpha_out = Vec::with_capacity(pixel_count);
            if all_opaque {
                let w = width as usize;
                let h = height as usize;
                let corner_idxs = [0, w.saturating_sub(1), (h.saturating_sub(1)) * w, pixel_count - 1];
                let corner_avg: u32 = corner_idxs
                    .iter()
                    .map(|&idx| pixels[idx * 2] as u32)
                    .sum::<u32>()
                    / 4;
                let invert = corner_avg > 127;
                for px in pixels.chunks_exact(2) {
                    alpha_out.push(if invert { 255 - px[0] } else { px[0] });
                }
            } else {
                for px in pixels.chunks_exact(2) {
                    alpha_out.push(px[1]);
                }
            }
            (alpha_out, None)
        }
        4 => {
            let all_opaque = pixels.chunks_exact(4).all(|px| px[3] == 255);
            let mut alpha_out = Vec::with_capacity(pixel_count);
            let mut rgba_out = Vec::with_capacity(pixel_count);
            for px in pixels.chunks_exact(4) {
                let r = px[0];
                let g = px[1];
                let b = px[2];
                let a = px[3];
                let argb = ((a as u32) << 24)
                    | ((r as u32) << 16)
                    | ((g as u32) << 8)
                    | (b as u32);
                rgba_out.push(argb);
                if all_opaque {
                    let luma = (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    alpha_out.push(255u8.saturating_sub(luma));
                } else {
                    alpha_out.push(a);
                }
            }
            (alpha_out, Some(rgba_out))
        }
        _ => unreachable!(),
    };

    Ok((
        GbrFrame {
            name,
            width,
            height,
            spacing,
            alpha,
            rgba,
        },
        total_len,
    ))
}

/// 解码 GIMP Brush (`.gbr`) 字节流（支持 v1/v2，1/2/4-bpp）。
pub fn decode_gbr(bytes: &[u8]) -> Result<GbrFrame, String> {
    let (frame, _consumed) = decode_gbr_with_consumed(bytes)?;
    Ok(frame)
}

/// 解码 GIMP Image Hose (`.gih`) 多帧笔刷字节流。
pub fn decode_gih(bytes: &[u8]) -> Result<GihBrush, String> {
    if bytes.is_empty() {
        return Err("无效的 .gih 数据：内容为空".to_string());
    }
    let nl1 = bytes
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| "无效的 .gih 头部：缺少第一行换行符".to_string())?;
    let nl2_rel = bytes[nl1 + 1..]
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| "无效的 .gih 头部：缺少第二行参数换行符".to_string())?;
    let nl2 = nl1 + 1 + nl2_rel;

    let name = String::from_utf8_lossy(&bytes[..nl1])
        .trim_end_matches('\r')
        .trim()
        .to_string();
    let params_line = String::from_utf8_lossy(&bytes[nl1 + 1..nl2])
        .trim_end_matches('\r')
        .trim()
        .to_string();

    let mut tokens = params_line.split_whitespace();
    let first_tok = tokens
        .next()
        .ok_or_else(|| "无效的 .gih 参数行：缺少帧数".to_string())?;

    let mut ncells: Option<usize> = first_tok.parse::<usize>().ok();
    let mut selection_mode: Option<GihSelectionMode> = None;

    for tok in std::iter::once(first_tok).chain(tokens) {
        if let Some((key, val)) = tok.split_once(':') {
            let key_low = key.trim().to_ascii_lowercase();
            if key_low == "ncells" && ncells.is_none() {
                ncells = val.trim().parse::<usize>().ok();
            } else if key_low == "sel0" || key_low == "selection0" {
                if let Some(m) = GihSelectionMode::from_name(val) {
                    selection_mode = Some(m);
                }
            } else if selection_mode.is_none()
                && (key_low == "sel"
                    || key_low == "selection"
                    || key_low.starts_with("sel")
                    || key_low.starts_with("selection"))
            {
                if let Some(m) = GihSelectionMode::from_name(val) {
                    selection_mode = Some(m);
                }
            }
        }
    }

    let ncells = ncells.ok_or_else(|| format!("无法解析 .gih 帧数: '{params_line}'"))?;
    if ncells == 0 || ncells > MAX_GIH_CELLS {
        return Err(format!(
            "无效的 .gih 帧数: {ncells}（允许范围 1..={MAX_GIH_CELLS}）"
        ));
    }

    let mut offset = nl2 + 1;
    let mut frames = Vec::with_capacity(ncells.min(64));
    for cell_idx in 0..ncells {
        if offset >= bytes.len() {
            // 部分外部 .gih（如 fairy-dust.gih）头声明的 ncells 大于实际包含的帧数，
            // 若已成功解析至少 1 帧则在干净到达文件末尾时提前结束。
            if !frames.is_empty() {
                break;
            }
            return Err(format!(
                ".gih 帧数据提前结束：期望 {ncells} 帧，在第 {cell_idx} 帧处到达末尾"
            ));
        }
        let (frame, consumed) = decode_gbr_with_consumed(&bytes[offset..])
            .map_err(|e| format!("解析 .gih 第 {cell_idx} 帧失败: {e}"))?;
        offset += consumed;
        frames.push(frame);
    }

    if frames.is_empty() {
        return Err(".gih 未包含任何有效笔尖帧".to_string());
    }

    Ok(GihBrush {
        name,
        frames,
        selection_mode: selection_mode.unwrap_or(GihSelectionMode::Incremental),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_gbr_v2(name: &str, width: u32, height: u32, bpp: u32, spacing: u32, pixels: &[u8]) -> Vec<u8> {
        let mut name_bytes = name.as_bytes().to_vec();
        name_bytes.push(0);
        let header_size = 28 + name_bytes.len() as u32;
        let mut out = Vec::with_capacity(header_size as usize + pixels.len());
        out.extend_from_slice(&header_size.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&bpp.to_be_bytes());
        out.extend_from_slice(b"GIMP");
        out.extend_from_slice(&spacing.to_be_bytes());
        out.extend_from_slice(&name_bytes);
        out.extend_from_slice(pixels);
        out
    }

    fn build_gbr_v1(name: &str, width: u32, height: u32, bpp: u32, pixels: &[u8]) -> Vec<u8> {
        let mut name_bytes = name.as_bytes().to_vec();
        name_bytes.push(0);
        let header_size = 20 + name_bytes.len() as u32;
        let mut out = Vec::with_capacity(header_size as usize + pixels.len());
        out.extend_from_slice(&header_size.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&bpp.to_be_bytes());
        out.extend_from_slice(&name_bytes);
        out.extend_from_slice(pixels);
        out
    }

    #[test]
    fn decode_gbr_v2_1bpp_preserves_alpha_polarity() {
        let pixels = vec![0, 64, 128, 255];
        let raw = build_gbr_v2("Soft Tip", 2, 2, 1, 15, &pixels);
        let frame = decode_gbr(&raw).expect("decode 1bpp gbr v2");
        assert_eq!(frame.name, "Soft Tip");
        assert_eq!(frame.width, 2);
        assert_eq!(frame.height, 2);
        assert_eq!(frame.spacing, 15);
        assert_eq!(frame.alpha, vec![0, 64, 128, 255]);
        assert!(frame.rgba.is_none());
    }

    #[test]
    fn decode_gbr_v1_works() {
        let pixels = vec![10, 200, 255, 0];
        let raw = build_gbr_v1("Legacy V1", 2, 2, 1, &pixels);
        let frame = decode_gbr(&raw).expect("decode 1bpp gbr v1");
        assert_eq!(frame.name, "Legacy V1");
        assert_eq!(frame.alpha, pixels);
        assert!(frame.rgba.is_none());
    }

    #[test]
    fn decode_gbr_4bpp_transparent_and_opaque_mask() {
        // 含透明像素的 4-bpp 彩色笔尖
        let pixels = vec![
            255, 0, 0, 128, // 半透明红
            0, 255, 0, 255, // 不透明绿
        ];
        let raw = build_gbr_v2("Color Tip", 2, 1, 4, 20, &pixels);
        let frame = decode_gbr(&raw).expect("decode 4bpp transparent");
        assert_eq!(frame.alpha, vec![128, 255]);
        assert_eq!(
            frame.rgba,
            Some(vec![0x80FF_0000, 0xFF00_FF00])
        );

        // 全 alpha=255 时用 255 - luma 生成遮罩
        let opaque_pixels = vec![
            255, 255, 255, 255, // 白 -> alpha 0
            0, 0, 0, 255,       // 黑 -> alpha 255
        ];
        let raw2 = build_gbr_v2("Opaque Mask", 2, 1, 4, 10, &opaque_pixels);
        let frame2 = decode_gbr(&raw2).expect("decode 4bpp opaque");
        assert_eq!(frame2.alpha, vec![0, 255]);
        assert_eq!(
            frame2.rgba,
            Some(vec![0xFFFF_FFFF, 0xFF00_0000])
        );
    }

    #[test]
    fn decode_gbr_2bpp_and_rejects_invalid_dims() {
        let pixels = vec![200, 0, 100, 180];
        let raw = build_gbr_v2("GrayA", 2, 1, 2, 10, &pixels);
        let frame = decode_gbr(&raw).expect("decode 2bpp");
        assert_eq!(frame.alpha, vec![0, 180]);

        let bad_zero = build_gbr_v2("Zero", 0, 10, 1, 10, &[]);
        assert!(decode_gbr(&bad_zero).is_err());

        let bad_huge = build_gbr_v2("Huge", 20_000, 20_000, 1, 10, &[]);
        assert!(decode_gbr(&bad_huge).is_err());
    }

    #[test]
    fn decode_gih_multi_frame_and_selection_modes() {
        let f1 = build_gbr_v2("cell0", 2, 2, 1, 10, &[10, 20, 30, 40]);
        let f2 = build_gbr_v2("cell1", 2, 2, 1, 10, &[50, 60, 70, 80]);
        let f3 = build_gbr_v2("cell2", 2, 2, 1, 10, &[90, 100, 110, 120]);

        let mut gih = Vec::new();
        gih.extend_from_slice(b"Multi Hose\n");
        gih.extend_from_slice(b"3 ncells:3 cellwidth:2 cellheight:2 dim:1 rank0:3 sel0:random\n");
        gih.extend_from_slice(&f1);
        gih.extend_from_slice(&f2);
        gih.extend_from_slice(&f3);

        let parsed = decode_gih(&gih).expect("decode gih");
        assert_eq!(parsed.name, "Multi Hose");
        assert_eq!(parsed.selection_mode, GihSelectionMode::Random);
        assert_eq!(parsed.frames.len(), 3);
        assert_eq!(parsed.frames[0].alpha, vec![10, 20, 30, 40]);
        assert_eq!(parsed.frames[2].alpha, vec![90, 100, 110, 120]);

        // 也测试 selection0:pressure 格式
        let mut gih_p = Vec::new();
        gih_p.extend_from_slice(b"Pressure Hose\n");
        gih_p.extend_from_slice(b"2 ncells:2 selection0:pressure\n");
        gih_p.extend_from_slice(&f1);
        gih_p.extend_from_slice(&f2);
        let parsed_p = decode_gih(&gih_p).expect("decode pressure gih");
        assert_eq!(parsed_p.selection_mode, GihSelectionMode::Pressure);
        assert_eq!(parsed_p.frames.len(), 2);
    }
}
