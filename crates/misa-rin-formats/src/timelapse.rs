//! MisaRin2 双轨作画过程录制（Timelapse）容器格式、元数据流与撤回过滤算法。
//!
//! - 轨道 1（`frames.mrtl`）：追加写（append-only）增量瓦片/关键帧视频流，支持跨端无缝续录与秒级随机 seek；
//! - 轨道 2（`meta.mrmeta`）：追加写 JSONL 元数据流（图层结构变化、32×32 压缩缩略图、操作 HUD 事件）；
//! - `.rin` 可选内嵌 TLV 块（`b"TLAP"`）：打包上述两轨，实现单文件跨设备携带过程录像。

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use serde::{Deserialize, Serialize};

use crate::{FormatError, Result};

/// `frames.mrtl` 魔数。
pub const TIMELAPSE_FRAMES_MAGIC: &[u8; 4] = b"MRTL";
/// `frames.mrtl` 格式版本号。
pub const TIMELAPSE_FORMAT_VERSION: u16 = 1;
/// `.rin` 可选内嵌过程录像 TLV 块标签。
pub const RIN_TIMELAPSE_TLV_TAG: &[u8; 4] = b"TLAP";
/// 增量瓦片边长（像素）。
pub const TIMELAPSE_TILE_SIZE: u32 = 64;

/// 帧标记位。
pub const TL_FLAG_KEYFRAME: u8 = 1 << 0;
pub const TL_FLAG_UNDO: u8 = 1 << 1;
pub const TL_FLAG_REDO: u8 = 1 << 2;
pub const TL_FLAG_MID_STROKE: u8 = 1 << 3;

/// 帧编码方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TimelapseFrameEncoding {
    /// 整帧 RGBA8 经 zlib 压缩（用于关键帧）。
    FullZlibRgba = 0,
    /// 仅存储发生变化的 64×64 瓦片（瓦片坐标 + zlib 压缩 RGBA8）。
    DeltaTilesZlib = 1,
}

impl TimelapseFrameEncoding {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::FullZlibRgba),
            1 => Some(Self::DeltaTilesZlib),
            _ => None,
        }
    }
}

/// 录制分辨率预设（长边像素上限）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelapseResolutionPreset {
    P720,
    #[default]
    P1080,
    K2,
}

impl TimelapseResolutionPreset {
    pub const fn max_long_edge(self) -> u32 {
        match self {
            Self::P720 => 1280,
            Self::P1080 => 1920,
            Self::K2 => 2560,
        }
    }

    pub const fn to_u8(self) -> u8 {
        match self {
            Self::P720 => 0,
            Self::P1080 => 1,
            Self::K2 => 2,
        }
    }

    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::P720,
            2 => Self::K2,
            _ => Self::P1080,
        }
    }

    /// 根据原始画布尺寸计算等比缩放后的偶数字节对齐录制尺寸（确保 H.264 偶数宽高要求）。
    pub fn fit_dimensions(self, canvas_w: u32, canvas_h: u32) -> (u32, u32) {
        let cw = canvas_w.max(2);
        let ch = canvas_h.max(2);
        let max_edge = self.max_long_edge().max(64);
        let long_edge = cw.max(ch);
        let (mut w, mut h) = if long_edge <= max_edge {
            (cw, ch)
        } else {
            let scale = max_edge as f64 / long_edge as f64;
            (
                ((cw as f64 * scale).round() as u32).max(2),
                ((ch as f64 * scale).round() as u32).max(2),
            )
        };
        if w % 2 != 0 {
            w = (w + 1).min(max_edge);
        }
        if h % 2 != 0 {
            h = (h + 1).min(max_edge);
        }
        (w.max(2), h.max(2))
    }
}

/// `frames.mrtl` 文件头（24 字节固定）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelapseStreamHeader {
    pub version: u16,
    pub frame_width: u32,
    pub frame_height: u32,
    pub canvas_width: u32,
    pub canvas_height: u32,
}

pub const TIMELAPSE_HEADER_SIZE: usize = 24;
pub const TIMELAPSE_FRAME_HEADER_SIZE: usize = 26;

impl TimelapseStreamHeader {
    pub fn encode(&self) -> [u8; TIMELAPSE_HEADER_SIZE] {
        let mut buf = [0u8; TIMELAPSE_HEADER_SIZE];
        buf[0..4].copy_from_slice(TIMELAPSE_FRAMES_MAGIC);
        buf[4..6].copy_from_slice(&self.version.to_be_bytes());
        buf[6..8].copy_from_slice(&0u16.to_be_bytes());
        buf[8..12].copy_from_slice(&self.frame_width.to_be_bytes());
        buf[12..16].copy_from_slice(&self.frame_height.to_be_bytes());
        buf[16..20].copy_from_slice(&self.canvas_width.to_be_bytes());
        buf[20..24].copy_from_slice(&self.canvas_height.to_be_bytes());
        buf
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < TIMELAPSE_HEADER_SIZE {
            return Err(FormatError::InvalidData(
                "过程录像文件头长度不足".to_string(),
            ));
        }
        if &bytes[0..4] != TIMELAPSE_FRAMES_MAGIC {
            return Err(FormatError::InvalidData(
                "无效的过程录像文件魔数".to_string(),
            ));
        }
        let version = u16::from_be_bytes([bytes[4], bytes[5]]);
        if version == 0 || version > TIMELAPSE_FORMAT_VERSION {
            return Err(FormatError::InvalidData(format!(
                "不支持的过程录像版本: {version}"
            )));
        }
        let frame_width = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let frame_height = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let canvas_width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let canvas_height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        if frame_width == 0 || frame_height == 0 {
            return Err(FormatError::InvalidData("过程录像帧尺寸无效".to_string()));
        }
        Ok(Self {
            version,
            frame_width,
            frame_height,
            canvas_width,
            canvas_height,
        })
    }
}

/// 内存中用于快速 seek 与撤回过滤的帧索引条目（每帧仅 36 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelapseFrameIndexEntry {
    pub frame_index: u32,
    pub timestamp_ms: u64,
    pub history_rev: u64,
    pub flags: u8,
    pub encoding: TimelapseFrameEncoding,
    pub payload_offset: u64,
    pub payload_len: u32,
}

impl TimelapseFrameIndexEntry {
    /// 从帧头计算索引，可用于内存扫描或顺序读取大录像。
    pub fn from_header(bytes: &[u8], payload_offset: u64) -> Option<Self> {
        let hdr = bytes.get(..TIMELAPSE_FRAME_HEADER_SIZE)?;
        Some(Self {
            frame_index: u32::from_be_bytes(hdr[..4].try_into().ok()?),
            timestamp_ms: u64::from_be_bytes(hdr[4..12].try_into().ok()?),
            history_rev: u64::from_be_bytes(hdr[12..20].try_into().ok()?),
            flags: hdr[20],
            encoding: TimelapseFrameEncoding::from_u8(hdr[21])?,
            payload_offset,
            payload_len: u32::from_be_bytes(hdr[22..26].try_into().ok()?),
        })
    }
}

/// 将一帧编码并追加到输出流。
pub fn append_encoded_frame<W: Write>(
    writer: &mut W,
    frame_index: u32,
    timestamp_ms: u64,
    history_rev: u64,
    flags: u8,
    encoding: TimelapseFrameEncoding,
    payload: &[u8],
) -> Result<()> {
    let mut hdr = [0u8; TIMELAPSE_FRAME_HEADER_SIZE];
    hdr[0..4].copy_from_slice(&frame_index.to_be_bytes());
    hdr[4..12].copy_from_slice(&timestamp_ms.to_be_bytes());
    hdr[12..20].copy_from_slice(&history_rev.to_be_bytes());
    hdr[20] = flags;
    hdr[21] = encoding as u8;
    hdr[22..26].copy_from_slice(&(payload.len() as u32).to_be_bytes());
    writer.write_all(&hdr)?;
    writer.write_all(payload)?;
    Ok(())
}

/// 压缩整帧关键帧（直通 RGBA8 -> zlib）。
pub fn encode_full_frame_zlib(rgba: &[u8]) -> Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::with_capacity(rgba.len() / 8), Compression::fast());
    enc.write_all(rgba)?;
    Ok(enc.finish()?)
}

/// 已经确定发生变化的瓦片。采集时复制当前像素，压缩时不再借用画布。
#[derive(Default)]
pub struct TimelapseTileDelta {
    tile_count: u32,
    raw_tiles: Vec<u8>,
}

impl TimelapseTileDelta {
    pub fn buffer_bytes(&self) -> usize {
        self.raw_tiles.capacity()
    }

    pub fn is_empty(&self) -> bool {
        self.tile_count == 0
    }

    pub fn encode_zlib(&self) -> Result<Vec<u8>> {
        let mut payload = self.tile_count.to_be_bytes().to_vec();
        if !self.is_empty() {
            payload.reserve(self.raw_tiles.len() / 4);
            let mut enc = ZlibEncoder::new(payload, Compression::fast());
            enc.write_all(&self.raw_tiles)?;
            payload = enc.finish()?;
        }
        Ok(payload)
    }
}

/// 比较前后两帧，仅保留脏区内有实际变化的 64×64 瓦片。
pub fn collect_delta_tiles(
    prev_rgba: &[u8],
    curr_rgba: &[u8],
    width: u32,
    height: u32,
    dirty_hint: Option<(u32, u32, u32, u32)>,
) -> Result<TimelapseTileDelta> {
    let w = width as usize;
    let h = height as usize;
    let expected = w * h * 4;
    if prev_rgba.len() != expected || curr_rgba.len() != expected {
        return Err(FormatError::InvalidData("增量编码帧尺寸不匹配".to_string()));
    }
    let ts = TIMELAPSE_TILE_SIZE as usize;
    let (tx_min, ty_min, tx_max, ty_max) = match dirty_hint {
        Some((x0, y0, x1, y1)) if x0 < x1 && y0 < y1 => (
            (x0 as usize) / ts,
            (y0 as usize) / ts,
            ((x1 as usize).min(w).saturating_sub(1)) / ts + 1,
            ((y1 as usize).min(h).saturating_sub(1)) / ts + 1,
        ),
        _ => (0, 0, w.div_ceil(ts), h.div_ceil(ts)),
    };

    let mut raw_tiles = Vec::new();
    let mut tile_count = 0u32;
    for ty in ty_min..ty_max {
        let y0 = ty * ts;
        let y1 = (y0 + ts).min(h);
        for tx in tx_min..tx_max {
            let x0 = tx * ts;
            let x1 = (x0 + ts).min(w);
            let row_bytes = (x1 - x0) * 4;
            let mut changed = false;
            for y in y0..y1 {
                let off = (y * w + x0) * 4;
                if prev_rgba[off..off + row_bytes] != curr_rgba[off..off + row_bytes] {
                    changed = true;
                    break;
                }
            }
            if changed {
                tile_count += 1;
                raw_tiles.extend_from_slice(&(x0 as u16).to_be_bytes());
                raw_tiles.extend_from_slice(&(y0 as u16).to_be_bytes());
                raw_tiles.extend_from_slice(&((x1 - x0) as u16).to_be_bytes());
                raw_tiles.extend_from_slice(&((y1 - y0) as u16).to_be_bytes());
                for y in y0..y1 {
                    let off = (y * w + x0) * 4;
                    raw_tiles.extend_from_slice(&curr_rgba[off..off + row_bytes]);
                }
            }
        }
    }

    Ok(TimelapseTileDelta {
        tile_count,
        raw_tiles,
    })
}

/// 比较前后两帧并仅对发生变化的 64×64 瓦片进行增量 zlib 编码。
///
/// 返回 `(changed_tile_count, payload_bytes)`。若整帧有变化瓦片占比极高，调用方可改写关键帧。
pub fn encode_delta_tiles_zlib(
    prev_rgba: &[u8],
    curr_rgba: &[u8],
    width: u32,
    height: u32,
    dirty_hint: Option<(u32, u32, u32, u32)>,
) -> Result<(u32, Vec<u8>)> {
    let delta = collect_delta_tiles(prev_rgba, curr_rgba, width, height, dirty_hint)?;
    Ok((delta.tile_count, delta.encode_zlib()?))
}

/// 解码一帧并应用到 `dst_rgba`（关键帧覆盖全图，增量帧覆盖对应瓦片）。
pub fn decode_frame_into(
    encoding: TimelapseFrameEncoding,
    payload: &[u8],
    width: u32,
    height: u32,
    dst_rgba: &mut [u8],
) -> Result<()> {
    decode_frame_region(encoding, payload, width, height, dst_rgba).map(|_| ())
}

/// 应用一帧并返回实际覆盖的半开矩形。空增量没有覆盖区域。
pub fn decode_frame_region(
    encoding: TimelapseFrameEncoding,
    payload: &[u8],
    width: u32,
    height: u32,
    dst_rgba: &mut [u8],
) -> Result<Option<(u32, u32, u32, u32)>> {
    let w = width as usize;
    let h = height as usize;
    let expected = w * h * 4;
    if dst_rgba.len() != expected {
        return Err(FormatError::InvalidData(
            "目标解码缓冲区尺寸不匹配".to_string(),
        ));
    }
    match encoding {
        TimelapseFrameEncoding::FullZlibRgba => {
            let mut dec = ZlibDecoder::new(payload);
            dec.read_exact(dst_rgba)?;
            if dec.read(&mut [0])? != 0 {
                return Err(FormatError::InvalidData("关键帧解压字节过多".into()));
            }
            Ok(Some((0, 0, width, height)))
        }
        TimelapseFrameEncoding::DeltaTilesZlib => {
            if payload.len() < 4 {
                return Err(FormatError::InvalidData("增量瓦片帧载荷损坏".to_string()));
            }
            let tile_count =
                u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
            if tile_count == 0 {
                return Ok(None);
            }
            let mut bounds = (w, h, 0, 0);
            let mut dec = ZlibDecoder::new(&payload[4..]);
            let mut raw = Vec::new();
            dec.read_to_end(&mut raw)?;
            let mut cursor = 0usize;
            for _ in 0..tile_count {
                if cursor + 8 > raw.len() {
                    return Err(FormatError::InvalidData("增量瓦片头截断".to_string()));
                }
                let x0 = u16::from_be_bytes([raw[cursor], raw[cursor + 1]]) as usize;
                let y0 = u16::from_be_bytes([raw[cursor + 2], raw[cursor + 3]]) as usize;
                let tw = u16::from_be_bytes([raw[cursor + 4], raw[cursor + 5]]) as usize;
                let th = u16::from_be_bytes([raw[cursor + 6], raw[cursor + 7]]) as usize;
                cursor += 8;
                let row_bytes = tw * 4;
                let tile_bytes = row_bytes * th;
                if cursor + tile_bytes > raw.len() || x0 + tw > w || y0 + th > h {
                    return Err(FormatError::InvalidData("增量瓦片数据越界".to_string()));
                }
                bounds = (
                    bounds.0.min(x0),
                    bounds.1.min(y0),
                    bounds.2.max(x0 + tw),
                    bounds.3.max(y0 + th),
                );
                for row in 0..th {
                    let dst_off = ((y0 + row) * w + x0) * 4;
                    let src_off = cursor + row * row_bytes;
                    dst_rgba[dst_off..dst_off + row_bytes]
                        .copy_from_slice(&raw[src_off..src_off + row_bytes]);
                }
                cursor += tile_bytes;
            }
            Ok(Some((
                bounds.0 as u32,
                bounds.1 as u32,
                bounds.2 as u32,
                bounds.3 as u32,
            )))
        }
    }
}

/// 扫描完整 `frames.mrtl` 字节流，返回头与所有帧索引（遇尾部截断容错忽略最后残帧）。
pub fn scan_frame_stream(
    bytes: &[u8],
) -> Result<(TimelapseStreamHeader, Vec<TimelapseFrameIndexEntry>)> {
    let header = TimelapseStreamHeader::decode(bytes)?;
    let mut entries = Vec::new();
    let mut off = TIMELAPSE_HEADER_SIZE;
    while off + TIMELAPSE_FRAME_HEADER_SIZE <= bytes.len() {
        let payload_offset = off + TIMELAPSE_FRAME_HEADER_SIZE;
        let Some(entry) =
            TimelapseFrameIndexEntry::from_header(&bytes[off..], payload_offset as u64)
        else {
            break;
        };
        let next_off = payload_offset.saturating_add(entry.payload_len as usize);
        if next_off > bytes.len() {
            // 容错忽略崩溃造成的尾部半写入帧
            break;
        }
        entries.push(entry);
        off = next_off;
    }
    Ok((header, entries))
}

/// 从 `frames.mrtl` 字节流随机重建指定位置 `target_pos` 的 RGBA8 像素帧。
pub fn reconstruct_frame_rgba(
    bytes: &[u8],
    header: &TimelapseStreamHeader,
    entries: &[TimelapseFrameIndexEntry],
    target_pos: usize,
) -> Result<Vec<u8>> {
    if target_pos >= entries.len() {
        return Err(FormatError::InvalidData("目标帧索引越界".to_string()));
    }
    // 向前找到最近的关键帧
    let mut kf_pos = target_pos;
    while kf_pos > 0 {
        if entries[kf_pos].encoding == TimelapseFrameEncoding::FullZlibRgba
            || (entries[kf_pos].flags & TL_FLAG_KEYFRAME) != 0
        {
            break;
        }
        kf_pos -= 1;
    }
    let mut buf = vec![0u8; (header.frame_width as usize) * (header.frame_height as usize) * 4];
    for entry in &entries[kf_pos..=target_pos] {
        let start = entry.payload_offset as usize;
        let end = start + entry.payload_len as usize;
        decode_frame_into(
            entry.encoding,
            &bytes[start..end],
            header.frame_width,
            header.frame_height,
            &mut buf,
        )?;
    }
    Ok(buf)
}

/// 增量维护回撤过滤栈。录制时只需要帧号和修订号，不必在每次撤回时读取整段录像。
#[derive(Clone, Default)]
pub struct TimelapseHistory {
    active: Vec<(usize, u64)>,
    total: usize,
}

impl TimelapseHistory {
    pub fn push(&mut self, history_rev: u64, flags: u8) {
        if flags & TL_FLAG_UNDO == 0 {
            self.active.push((self.total, history_rev));
        } else if let Some(pos) = self.active.iter().rposition(|&(_, rev)| rev == history_rev) {
            self.active.truncate(pos + 1);
        } else if self.active.len() > 1 {
            self.active.pop();
        }
        self.total += 1;
    }

    pub fn from_entries(entries: &[TimelapseFrameIndexEntry]) -> Self {
        let mut history = Self::default();
        for entry in entries {
            history.push(entry.history_rev, entry.flags);
        }
        history
    }

    pub fn frame_count(&self, filter_undo: bool) -> usize {
        if filter_undo && self.total != 0 {
            self.active.len().max(1)
        } else {
            self.total
        }
    }
}

/// 撤回过滤算法：
/// - `filter_undo == false`：忠实返回全部帧下标 `0..entries.len()`；
/// - `filter_undo == true`：沿历史栈回溯，遇到 `TL_FLAG_UNDO` 时裁掉被撤销的废帧分支，
///   保留干净流畅的最终成画路径（支持多次连续撤回与随后重画/重做）。
pub fn filter_active_frame_indices(
    entries: &[TimelapseFrameIndexEntry],
    filter_undo: bool,
) -> Vec<usize> {
    if !filter_undo || entries.is_empty() {
        return (0..entries.len()).collect();
    }
    let history = TimelapseHistory::from_entries(entries);
    if history.active.is_empty() {
        return vec![0];
    }
    history.active.into_iter().map(|(pos, _)| pos).collect()
}

// =============================================================================
// 轨道 2：图层列表、变化关系、迷你缩略图与操作 HUD 元数据
// =============================================================================

/// 图层变化类型（用于在导出视频的极简图层 HUD 中驱动高亮与动效）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelapseLayerChangeKind {
    #[default]
    None,
    Painted,
    Created,
    Deleted,
    Merged,
    Reordered,
    Visibility,
    BlendMode,
    Opacity,
    Clipping,
    Selected,
    Renamed,
}

/// 单层轻量状态摘要（用于 HUD 渲染）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimelapseLayerSummary {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub blend_mode: String,
    pub clipping_mask: bool,
    pub is_active: bool,
    pub is_3d: bool,
    pub is_text: bool,
    pub change_kind: TimelapseLayerChangeKind,
}

impl Default for TimelapseLayerSummary {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            visible: true,
            opacity: 1.0,
            blend_mode: "Normal".to_string(),
            clipping_mask: false,
            is_active: false,
            is_3d: false,
            is_text: false,
            change_kind: TimelapseLayerChangeKind::None,
        }
    }
}

/// 单个活跃图层的 32×32 紧凑迷你缩略图（zlib 压缩 RGBA8）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelapseLayerThumb {
    pub layer_id: String,
    pub width: u16,
    pub height: u16,
    /// Base64 编码的 zlib 压缩直通 RGBA8 像素（32×32 压缩后通常仅 300–900 字节）。
    pub zlib_rgba_b64: String,
}

impl TimelapseLayerThumb {
    pub fn encode_rgba(layer_id: String, width: u16, height: u16, rgba: &[u8]) -> Result<Self> {
        use base64::Engine;
        let mut enc = ZlibEncoder::new(Vec::with_capacity(512), Compression::fast());
        enc.write_all(rgba)?;
        let compressed = enc.finish()?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(compressed);
        Ok(Self {
            layer_id,
            width,
            height,
            zlib_rgba_b64: b64,
        })
    }

    pub fn decode_rgba(&self) -> Result<Vec<u8>> {
        use base64::Engine;
        let compressed = base64::engine::general_purpose::STANDARD
            .decode(&self.zlib_rgba_b64)
            .map_err(|e| FormatError::InvalidData(format!("缩略图 base64 解码失败: {e}")))?;
        let mut dec = ZlibDecoder::new(&compressed[..]);
        let mut out = Vec::with_capacity((self.width as usize) * (self.height as usize) * 4);
        dec.read_to_end(&mut out)?;
        Ok(out)
    }
}

/// 角落操作提示 HUD 的分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelapseActionCategory {
    #[default]
    Tool,
    Filter,
    Layer,
    Transform,
    Selection,
    Canvas,
    Undo,
}

/// 角落操作提示 HUD 单条语义事件。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TimelapseActionEvent {
    pub category: TimelapseActionCategory,
    /// 主标题（如 `画笔 · 铅笔`、`高斯模糊`、`剪贴蒙版`）。
    pub title: String,
    /// 精简参数摘要（如 `12 px`、`r=8.0`、`正片叠底 65%`）。
    pub detail: String,
    /// 可选前景色色块（ARGB）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_argb: Option<u32>,
    /// 高频操作合并键（如 `tool:Pen`），连续重复触发时原地更新而不刷屏。
    pub merge_key: String,
}

/// 轨道 2（`meta.mrmeta`）单行 JSONL 记录。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TimelapseMetaEntry {
    pub frame_index: u32,
    pub timestamp_ms: u64,
    pub history_rev: u64,
    pub flags: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layers: Option<Vec<TimelapseLayerSummary>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumb: Option<TimelapseLayerThumb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<TimelapseActionEvent>,
}

/// 解析 `meta.mrmeta` JSONL 字节流（容错跳过损坏末行）。
pub fn parse_meta_jsonl(bytes: &[u8]) -> Vec<TimelapseMetaEntry> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<TimelapseMetaEntry>(trimmed) {
            out.push(entry);
        }
    }
    out
}

/// 将单条元数据编码为单行 JSONL 字节（含换行符）。
pub fn encode_meta_entry_line(entry: &TimelapseMetaEntry) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(entry)?;
    bytes.push(b'\n');
    Ok(bytes)
}

// =============================================================================
// `.rin` 可选内嵌 TLV 块（`b"TLAP"`）编解码
// =============================================================================

/// 可选内嵌进 `.rin` 尾部的过程录像双轨数据包。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelapseEmbeddedBundle {
    pub frames_bytes: Vec<u8>,
    pub meta_bytes: Vec<u8>,
}

impl TimelapseEmbeddedBundle {
    /// 编码为 `TLAP` TLV 载荷：`sub_version(u16 BE) + frames_len(u32 BE) + frames + meta_len(u32 BE) + meta`。
    pub fn encode_tlv_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(10 + self.frames_bytes.len() + self.meta_bytes.len());
        out.extend_from_slice(&TIMELAPSE_FORMAT_VERSION.to_be_bytes());
        out.extend_from_slice(&(self.frames_bytes.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.frames_bytes);
        out.extend_from_slice(&(self.meta_bytes.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.meta_bytes);
        out
    }

    /// 从 `TLAP` TLV 载荷解码。
    pub fn decode_tlv_payload(payload: &[u8]) -> Result<Self> {
        if payload.len() < 10 {
            return Err(FormatError::InvalidData("TLAP 内嵌块长度不足".to_string()));
        }
        let sub_ver = u16::from_be_bytes([payload[0], payload[1]]);
        if sub_ver == 0 || sub_ver > TIMELAPSE_FORMAT_VERSION {
            return Err(FormatError::InvalidData(format!(
                "不支持的 TLAP 内嵌块版本: {sub_ver}"
            )));
        }
        let frames_len =
            u32::from_be_bytes([payload[2], payload[3], payload[4], payload[5]]) as usize;
        if 6 + frames_len + 4 > payload.len() {
            return Err(FormatError::InvalidData("TLAP 帧流长度越界".to_string()));
        }
        let frames_bytes = payload[6..6 + frames_len].to_vec();
        let m_off = 6 + frames_len;
        let meta_len = u32::from_be_bytes([
            payload[m_off],
            payload[m_off + 1],
            payload[m_off + 2],
            payload[m_off + 3],
        ]) as usize;
        if m_off + 4 + meta_len > payload.len() {
            return Err(FormatError::InvalidData("TLAP 元数据长度越界".to_string()));
        }
        let meta_bytes = payload[m_off + 4..m_off + 4 + meta_len].to_vec();
        Ok(Self {
            frames_bytes,
            meta_bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_delta_owns_edge_pixels_and_preserves_the_wire_format() {
        let (w, h) = (67, 65);
        let before = vec![0; (w * h * 4) as usize];
        let empty = collect_delta_tiles(&before, &before, w, h, None).unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.encode_zlib().unwrap(), 0u32.to_be_bytes());
        let mut after = before.clone();
        let offset = after.len() - 12;
        let pixels = [1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8];
        after[offset..].copy_from_slice(&pixels);
        let hint = Some((64, 64, w, h));
        let delta = collect_delta_tiles(&before, &after, w, h, hint).unwrap();
        let sync = encode_delta_tiles_zlib(&before, &after, w, h, hint).unwrap();
        after.fill(255);
        let payload = delta.encode_zlib().unwrap();
        assert_eq!(sync.0, 1);
        assert_eq!(sync.1, payload);

        // Original format: one count, then the compressed tile header and pixels.
        let mut raw = vec![0, 64, 0, 64, 0, 3, 0, 1];
        raw.extend_from_slice(&pixels);
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(&raw).unwrap();
        assert_eq!(payload[..4], 1u32.to_be_bytes());
        assert_eq!(payload[4..], enc.finish().unwrap());
        let mut decoded = before.clone();
        decode_frame_into(
            TimelapseFrameEncoding::DeltaTilesZlib,
            &payload,
            w,
            h,
            &mut decoded,
        )
        .unwrap();
        assert_eq!(decoded[..offset], before[..offset]);
        assert_eq!(decoded[offset..], pixels);
    }

    #[test]
    fn frame_stream_keyframe_delta_and_seek_roundtrip() {
        let header = TimelapseStreamHeader {
            version: TIMELAPSE_FORMAT_VERSION,
            frame_width: 128,
            frame_height: 128,
            canvas_width: 512,
            canvas_height: 512,
        };
        let mut stream = Vec::new();
        stream.extend_from_slice(&header.encode());

        let f0 = vec![255u8; 128 * 128 * 4];
        let mut f1 = f0.clone();
        // Paint a small red patch in tile (0, 0)
        for y in 4..16 {
            for x in 4..16 {
                let off = (y * 128 + x) * 4;
                f1[off] = 220;
                f1[off + 1] = 20;
                f1[off + 2] = 30;
                f1[off + 3] = 255;
            }
        }
        let mut f2 = f1.clone();
        // Paint a blue patch in tile (1, 1)
        for y in 70..90 {
            for x in 70..90 {
                let off = (y * 128 + x) * 4;
                f2[off] = 10;
                f2[off + 1] = 80;
                f2[off + 2] = 240;
                f2[off + 3] = 255;
            }
        }

        let p0 = encode_full_frame_zlib(&f0).unwrap();
        append_encoded_frame(
            &mut stream,
            0,
            0,
            1,
            TL_FLAG_KEYFRAME,
            TimelapseFrameEncoding::FullZlibRgba,
            &p0,
        )
        .unwrap();

        let (cnt1, p1) = encode_delta_tiles_zlib(&f0, &f1, 128, 128, Some((4, 4, 16, 16))).unwrap();
        assert_eq!(cnt1, 1);
        append_encoded_frame(
            &mut stream,
            1,
            100,
            2,
            0,
            TimelapseFrameEncoding::DeltaTilesZlib,
            &p1,
        )
        .unwrap();

        let (cnt2, p2) =
            encode_delta_tiles_zlib(&f1, &f2, 128, 128, Some((70, 70, 90, 90))).unwrap();
        assert_eq!(cnt2, 1);
        append_encoded_frame(
            &mut stream,
            2,
            220,
            3,
            0,
            TimelapseFrameEncoding::DeltaTilesZlib,
            &p2,
        )
        .unwrap();

        let (parsed_hdr, entries) = scan_frame_stream(&stream).unwrap();
        assert_eq!(parsed_hdr, header);
        assert_eq!(entries.len(), 3);
        assert_eq!(
            reconstruct_frame_rgba(&stream, &parsed_hdr, &entries, 0).unwrap(),
            f0
        );
        assert_eq!(
            reconstruct_frame_rgba(&stream, &parsed_hdr, &entries, 1).unwrap(),
            f1
        );
        assert_eq!(
            reconstruct_frame_rgba(&stream, &parsed_hdr, &entries, 2).unwrap(),
            f2
        );
    }

    #[test]
    fn undo_filtering_prunes_reverted_branches_cleanly() {
        let mk = |frame_index, history_rev, flags| TimelapseFrameIndexEntry {
            frame_index,
            timestamp_ms: frame_index as u64 * 100,
            history_rev,
            flags,
            encoding: TimelapseFrameEncoding::DeltaTilesZlib,
            payload_offset: 0,
            payload_len: 0,
        };
        // A(rev1) -> B(rev2) -> C(rev3) -> Undo to B(rev2) -> D(rev4)
        let entries = vec![
            mk(0, 1, TL_FLAG_KEYFRAME),
            mk(1, 2, 0),
            mk(2, 3, 0),
            mk(3, 2, TL_FLAG_UNDO),
            mk(4, 4, 0),
        ];
        assert_eq!(
            filter_active_frame_indices(&entries, false),
            vec![0, 1, 2, 3, 4]
        );
        assert_eq!(filter_active_frame_indices(&entries, true), vec![0, 1, 4]);
    }

    #[test]
    fn embedded_bundle_and_thumb_roundtrip() {
        let rgba = vec![0x88u8; 32 * 32 * 4];
        let thumb = TimelapseLayerThumb::encode_rgba("layer_1".to_string(), 32, 32, &rgba).unwrap();
        assert_eq!(thumb.decode_rgba().unwrap(), rgba);

        let entry = TimelapseMetaEntry {
            frame_index: 5,
            timestamp_ms: 1234,
            history_rev: 6,
            flags: 0,
            layers: Some(vec![TimelapseLayerSummary {
                id: "layer_1".to_string(),
                name: "线稿".to_string(),
                visible: true,
                opacity: 0.85,
                blend_mode: "Multiply".to_string(),
                clipping_mask: true,
                is_active: true,
                is_3d: false,
                is_text: false,
                change_kind: TimelapseLayerChangeKind::BlendMode,
            }]),
            thumb: Some(thumb),
            action: Some(TimelapseActionEvent {
                category: TimelapseActionCategory::Layer,
                title: "混合模式".to_string(),
                detail: "正片叠底 · 85%".to_string(),
                color_argb: None,
                merge_key: "layer:blend:layer_1".to_string(),
            }),
        };
        let line = encode_meta_entry_line(&entry).unwrap();
        let parsed = parse_meta_jsonl(&line);
        assert_eq!(parsed, vec![entry]);

        let bundle = TimelapseEmbeddedBundle {
            frames_bytes: b"MRTL_DEMO".to_vec(),
            meta_bytes: line,
        };
        let payload = bundle.encode_tlv_payload();
        let decoded = TimelapseEmbeddedBundle::decode_tlv_payload(&payload).unwrap();
        assert_eq!(decoded, bundle);
    }
}
