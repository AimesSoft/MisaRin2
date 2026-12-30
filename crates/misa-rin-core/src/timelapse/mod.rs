//! MisaRin2 双轨作画过程录制（Timelapse）核心运行时。
//!
//! 职责：
//! 1. **轨道 1（视频帧流 `frames.mrtl`）**：基于常驻低分双缓冲（恒定 $O(1)$ 内存）+ 脏矩形增量下采样
//!    + 64×64 瓦片增量编码 + 笔中按距离采帧（流畅笔画生长），追加写入本地缓存目录 / Web OPFS；
//! 2. **轨道 2（元数据流 `meta.mrmeta`）**：记录图层增删/剪贴/混合模式/不透明度/合并变化、
//!    活跃层 `32×32` 压缩缩略图与角落操作提示事件；
//! 3. **实时预览与全六端 MP4 导出**：支持自动过滤撤回废帧、随机拖动进度条实时预览 HUD 效果，
//!    并经由各平台原生硬件编码器输出标准 H.264 MP4。

mod capture;
mod compact;
pub mod encoder;
mod export;
pub mod hud;
mod preview;
#[cfg(not(target_family = "wasm"))]
mod recorder;
pub mod web_host;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
#[cfg(not(target_family = "wasm"))]
use std::sync::{Arc, Mutex};

use bern::media::MediaSource;
#[allow(unused_imports)]
use misa_rin_formats::timelapse::{
    TIMELAPSE_FORMAT_VERSION, TIMELAPSE_TILE_SIZE, TL_FLAG_KEYFRAME, TL_FLAG_MID_STROKE,
    TL_FLAG_REDO, TL_FLAG_UNDO, TimelapseActionCategory, TimelapseEmbeddedBundle,
    TimelapseFrameEncoding, TimelapseFrameIndexEntry, TimelapseHistory, TimelapseLayerSummary,
    TimelapseMetaEntry, TimelapseResolutionPreset, TimelapseStreamHeader, TimelapseTileDelta,
    append_encoded_frame, collect_delta_tiles, decode_frame_into, encode_full_frame_zlib,
    encode_meta_entry_line, filter_active_frame_indices, parse_meta_jsonl, reconstruct_frame_rgba,
    scan_frame_stream,
};
use misa_rin_protocol::misarin::{
    TimelapseActionHudPosition, TimelapseAspectRatio, TimelapseDurationPreset,
    TimelapseExportStage, TimelapseLayerHudLayout, TimelapseLayerHudPosition,
    TimelapseLayerHudScope, TimelapseResolution, TimelapseState,
};

#[allow(unused_imports)]
use crate::document::LiveDocument;
#[allow(unused_imports)]
use self::capture::{advance_reference, format_byte_size};
#[cfg(not(target_family = "wasm"))]
use self::export::ExportJobShared;
use self::export::estimated_motion_secs;
use self::hud::{HudTextCache, TimelapseRenderConfig};
use self::preview::{PreviewSessionCache, format_mm_ss, format_speed_label};

pub use self::capture::{make_simple_action_event, make_tool_action_event};
pub use self::export::{TimelapseExportPoll, TimelapseExportTarget, select_output_frame_schedule};

const KEYFRAME_INTERVAL: u32 = 60;
const MAX_TIMELAPSE_FRAMES: usize = 4800;
const EXPORT_FPS: u32 = 30;
const EXPORT_MODAL_WIDTH_PX: f64 = 960.0;
const MINI_THUMB_SIZE: u16 = 32;
const PREVIEW_MAX_EDGE: u32 = 720;
const MAX_CACHED_KEYFRAMES: usize = 6;
const MAX_RECENT_DECODED_FRAMES: usize = 8;
const PREVIEW_MIN_TICK_MS: f64 = 24.0;

#[cfg(target_family = "wasm")]
const MID_STROKE_MIN_INTERVAL_MS: f64 = 125.0;
#[cfg(not(target_family = "wasm"))]
const MID_STROKE_MIN_INTERVAL_MS: f64 = 90.0;

pub fn resolution_from_protocol(r: TimelapseResolution) -> TimelapseResolutionPreset {
    match r {
        TimelapseResolution::P720 => TimelapseResolutionPreset::P720,
        TimelapseResolution::P1080 => TimelapseResolutionPreset::P1080,
        TimelapseResolution::K2 => TimelapseResolutionPreset::K2,
    }
}

pub fn resolution_to_protocol(r: TimelapseResolutionPreset) -> TimelapseResolution {
    match r {
        TimelapseResolutionPreset::P720 => TimelapseResolution::P720,
        TimelapseResolutionPreset::P1080 => TimelapseResolution::P1080,
        TimelapseResolutionPreset::K2 => TimelapseResolution::K2,
    }
}

pub fn resolution_from_u8(v: u8) -> TimelapseResolution {
    resolution_to_protocol(TimelapseResolutionPreset::from_u8(v))
}

pub fn resolution_to_u8(r: TimelapseResolution) -> u8 {
    resolution_from_protocol(r).to_u8()
}

/// 单个文档的轻量过程录制元状态（切 Tab 不保留大像素缓冲）。
#[derive(Debug, Clone)]
pub struct DocTimelapseMeta {
    pub recording_enabled: bool,
    pub record_resolution: TimelapseResolution,
    pub embed_in_rin: bool,
    pub total_frames: u32,
    pub filtered_frames: u32,
    pub storage_bytes: u64,
    pub last_layers: Vec<TimelapseLayerSummary>,
    pub initialized: bool,
}

impl DocTimelapseMeta {
    pub fn new(auto_record: bool, res: TimelapseResolution, embed_in_rin: bool) -> Self {
        Self {
            recording_enabled: auto_record,
            record_resolution: res,
            embed_in_rin,
            total_frames: 0,
            filtered_frames: 0,
            storage_bytes: 0,
            last_layers: Vec::new(),
            initialized: false,
        }
    }
}

/// 仅针对「当前激活文档」持有的复用的低分双缓冲，保证多标签页恒定 $O(1)$ 内存。
struct ActiveCaptureBuffer {
    doc_id: String,
    frame_width: u32,
    frame_height: u32,
    canvas_width: u32,
    canvas_height: u32,
    prev_rgba: Vec<u8>,
    curr_rgba: Vec<u8>,
    frames_since_keyframe: u32,
    next_frame_index: u32,
    history: TimelapseHistory,
    #[cfg(target_family = "wasm")]
    pending_compaction: Option<compact::Incremental>,
    last_mid_stroke_ms: f64,
    accum_stroke_dist_px: f64,
    last_stroke_pos: Option<(f64, f64)>,
}

/// 全局作画过程录制与预览/导出运行时，挂在 `CoreState` 内。
pub struct TimelapseRuntime {
    pub cache_root: PathBuf,
    pub docs: HashMap<String, DocTimelapseMeta>,
    active_buf: Option<ActiveCaptureBuffer>,
    #[cfg(not(target_family = "wasm"))]
    recorder: Option<recorder::Recorder>,
    /// WASM / 无磁盘回退用的双轨内存镜像（Native 端直接读写 `cache_root` 文件）。
    #[cfg(target_family = "wasm")]
    mem_streams: HashMap<String, (Vec<u8>, Vec<u8>)>,

    // 导出与预览共享配置
    pub duration_preset: TimelapseDurationPreset,
    pub export_resolution: TimelapseResolution,
    pub aspect_ratio: TimelapseAspectRatio,
    pub filter_undo: bool,
    pub layer_hud_position: TimelapseLayerHudPosition,
    pub layer_hud_layout: TimelapseLayerHudLayout,
    pub layer_hud_scope: TimelapseLayerHudScope,
    pub layer_hud_opacity: f64,
    pub action_hud_position: TimelapseActionHudPosition,
    /// 当前界面语言区域（用于 HUD 字体与本地化文案对齐）。
    pub ui_locale: String,

    // 实时预览状态
    pub preview_playing: bool,
    pub preview_frame_pos: i64,
    pub preview_progress: f64,
    pub preview_speed: f64,
    pub preview_url: MediaSource,
    pub preview_revision: i64,
    pub exporting: bool,
    pub export_stage: TimelapseExportStage,
    pub export_progress: f64,
    pub export_current_frame: i64,
    pub export_total_frames: i64,
    pub export_status: String,
    pub last_error: String,
    /// 记录最后一次预览帧时间戳用于定时步进播放。
    pub last_preview_tick_ms: f64,
    /// 实时预览会话缓存（弹窗关闭时释放）。
    preview_cache: Option<PreviewSessionCache>,
    /// 原生端后台视频导出任务句柄（在独立工作线程编码并节流唤醒 UI）。
    #[cfg(not(target_family = "wasm"))]
    active_export: Option<Arc<Mutex<ExportJobShared>>>,
}

impl TimelapseRuntime {
    pub fn new(user_data_dir: &Path, default_res: TimelapseResolution) -> Self {
        web_host::install_web_timelapse_host();
        Self {
            cache_root: user_data_dir.join("timelapse"),
            docs: HashMap::new(),
            active_buf: None,
            #[cfg(not(target_family = "wasm"))]
            recorder: None,
            #[cfg(target_family = "wasm")]
            mem_streams: HashMap::new(),
            duration_preset: TimelapseDurationPreset::Sec30,
            export_resolution: default_res,
            aspect_ratio: TimelapseAspectRatio::Original,
            filter_undo: true,
            layer_hud_position: TimelapseLayerHudPosition::Right,
            layer_hud_layout: TimelapseLayerHudLayout::Overlay,
            layer_hud_scope: TimelapseLayerHudScope::Focused,
            layer_hud_opacity: 0.78,
            action_hud_position: TimelapseActionHudPosition::BottomLeft,
            ui_locale: "zh-Hans".to_string(),
            preview_playing: false,
            preview_frame_pos: 0,
            preview_progress: 1.0,
            preview_speed: 1.0,
            preview_url: MediaSource::new(""),
            preview_revision: 0,
            exporting: false,
            export_stage: TimelapseExportStage::Idle,
            export_progress: 0.0,
            export_current_frame: 0,
            export_total_frames: 0,
            export_status: String::new(),
            last_error: String::new(),
            last_preview_tick_ms: 0.0,
            preview_cache: None,
            #[cfg(not(target_family = "wasm"))]
            active_export: None,
        }
    }

    /// 使实时预览会话缓存失效（有新帧写入、清空或切换文档时调用）。
    pub fn invalidate_preview_cache(&mut self) {
        self.preview_cache = None;
    }

    /// 关闭预览弹窗时暂停播放并立即释放预览解码与文字缓存。
    pub fn close_preview_session(&mut self) {
        self.preview_playing = false;
        self.preview_cache = None;
    }

    /// 循环切换实时预览播放倍速：`1× -> 2× -> 4× -> 0.5× -> 1×`。
    pub fn cycle_preview_speed(&mut self) {
        self.preview_speed = if self.preview_speed < 0.75 {
            1.0
        } else if self.preview_speed < 1.5 {
            2.0
        } else if self.preview_speed < 3.0 {
            4.0
        } else {
            0.5
        };
    }

    pub fn set_locale(&mut self, locale: &str) {
        if self.ui_locale != locale {
            self.ui_locale = locale.to_string();
            if let Some(cache) = &mut self.preview_cache {
                cache.text_cache = HudTextCache::default();
            }
        }
    }

    pub fn render_config(&self) -> TimelapseRenderConfig {
        TimelapseRenderConfig {
            export_resolution: self.export_resolution.clone(),
            aspect_ratio: self.aspect_ratio.clone(),
            layer_hud_position: self.layer_hud_position.clone(),
            layer_hud_layout: self.layer_hud_layout.clone(),
            layer_hud_scope: self.layer_hud_scope.clone(),
            layer_hud_opacity: self.layer_hud_opacity,
            action_hud_position: self.action_hud_position.clone(),
            locale: self.ui_locale.clone(),
        }
    }

    fn safe_doc_key(doc_id: &str) -> String {
        doc_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    }

    #[cfg(not(target_family = "wasm"))]
    fn doc_dir(&self, doc_id: &str) -> PathBuf {
        self.cache_root.join(Self::safe_doc_key(doc_id))
    }

    #[cfg(not(target_family = "wasm"))]
    fn frames_path(&self, doc_id: &str) -> PathBuf {
        self.doc_dir(doc_id).join("frames.mrtl")
    }

    #[cfg(not(target_family = "wasm"))]
    fn meta_path(&self, doc_id: &str) -> PathBuf {
        self.doc_dir(doc_id).join("meta.mrmeta")
    }

    /// 确保某文档存在过程元数据，并自动探测本地缓存中的历史录制实现断点续录。
    pub fn ensure_doc_registered(
        &mut self,
        doc_id: &str,
        default_auto_record: bool,
        default_res: TimelapseResolution,
        default_embed_in_rin: bool,
    ) {
        if self.docs.contains_key(doc_id) {
            return;
        }
        let mut meta =
            DocTimelapseMeta::new(default_auto_record, default_res, default_embed_in_rin);
        if let Some((f_bytes, m_bytes)) = self.read_raw_streams(doc_id) {
            if let Ok((_hdr, entries)) = scan_frame_stream(&f_bytes) {
                meta.total_frames = entries.len() as u32;
                meta.filtered_frames =
                    filter_active_frame_indices(&entries, self.filter_undo).len() as u32;
                meta.storage_bytes = (f_bytes.len() + m_bytes.len()) as u64;
                let parsed_meta = parse_meta_jsonl(&m_bytes);
                if let Some(last_l) = parsed_meta.iter().rev().find_map(|m| m.layers.clone()) {
                    meta.last_layers = last_l;
                }
                meta.initialized = !entries.is_empty();
            }
        }
        self.docs.insert(doc_id.to_string(), meta);
    }

    /// 切换文档标签页时立刻释放非活跃文档的大缓冲，保持多 Tab 恒定 $O(1)$ 内存。
    pub fn on_active_doc_switched(&mut self, active_doc_id: &str) {
        if self
            .active_buf
            .as_ref()
            .is_some_and(|b| b.doc_id != active_doc_id)
        {
            self.close_recorder();
            self.active_buf = None;
        }
        self.preview_playing = false;
        self.preview_cache = None;
    }

    /// 清除指定文档已录制的全部过程帧与元数据。
    pub fn clear_doc(&mut self, doc_id: &str) {
        self.preview_cache = None;
        if self.active_buf.as_ref().is_some_and(|b| b.doc_id == doc_id) {
            self.close_recorder();
            self.active_buf = None;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            if let Err(err) = compact::clear(&self.doc_dir(doc_id)) {
                self.last_error = err.to_string();
                return;
            }
        }
        #[cfg(target_family = "wasm")]
        {
            self.mem_streams.remove(doc_id);
        }
        if let Some(meta) = self.docs.get_mut(doc_id) {
            meta.total_frames = 0;
            meta.filtered_frames = 0;
            meta.storage_bytes = 0;
            meta.last_layers.clear();
            meta.initialized = false;
        }
        self.preview_playing = false;
        self.preview_frame_pos = 0;
        self.preview_progress = 0.0;
        self.preview_url = MediaSource::new("");
        self.preview_revision = self.preview_revision.saturating_add(1);
    }

    fn read_raw_streams(&self, doc_id: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        self.try_read_raw_streams(doc_id)
            .ok()
            .filter(|(frames, _)| !frames.is_empty())
    }

    fn try_read_raw_streams(&self, doc_id: &str) -> std::io::Result<(Vec<u8>, Vec<u8>)> {
        #[cfg(not(target_family = "wasm"))]
        {
            if self
                .active_buf
                .as_ref()
                .is_some_and(|buf| buf.doc_id == doc_id)
                && let Some(writer) = &self.recorder
            {
                writer.wait()?;
            }
            compact::recover(&self.doc_dir(doc_id))?;
            fn read(path: PathBuf) -> std::io::Result<Vec<u8>> {
                match std::fs::read(path) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
                    other => other,
                }
            }
            Ok((
                read(self.frames_path(doc_id))?,
                read(self.meta_path(doc_id))?,
            ))
        }
        #[cfg(target_family = "wasm")]
        {
            Ok(self.mem_streams.get(doc_id).cloned().unwrap_or_default())
        }
    }

    #[cfg(target_family = "wasm")]
    fn append_raw_streams(
        &mut self,
        doc_id: &str,
        header_prefix: Option<&[u8; 24]>,
        frame_chunk: &[u8],
        meta_line: Option<&[u8]>,
    ) -> u64 {
        let mut added = 0u64;
        {
            let entry = self
                .mem_streams
                .entry(doc_id.to_string())
                .or_insert_with(|| (Vec::new(), Vec::new()));
            if let Some(hdr) = header_prefix {
                entry.0.extend_from_slice(hdr);
                added += hdr.len() as u64;
            }
            entry.0.extend_from_slice(frame_chunk);
            added += frame_chunk.len() as u64;
            if let Some(ml) = meta_line {
                entry.1.extend_from_slice(ml);
                added += ml.len() as u64;
            }
        }
        added
    }

    fn replace_raw_streams(&mut self, doc_id: &str, frames: &[u8], meta: &[u8]) {
        self.close_recorder();
        #[cfg(not(target_family = "wasm"))]
        {
            let dir = self.doc_dir(doc_id);
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(self.frames_path(doc_id), frames);
            let _ = std::fs::write(self.meta_path(doc_id), meta);
        }
        #[cfg(target_family = "wasm")]
        {
            self.mem_streams
                .insert(doc_id.to_string(), (frames.to_vec(), meta.to_vec()));
        }
    }

    /// 当用户开启「保存 .rin 时内嵌过程录像」时，导出双轨数据包。
    pub fn export_embedded_bundle(&self, doc_id: &str) -> Option<TimelapseEmbeddedBundle> {
        let embed = self.docs.get(doc_id).is_some_and(|m| m.embed_in_rin);
        if !embed {
            return None;
        }
        let (frames_bytes, meta_bytes) = self.read_raw_streams(doc_id)?;
        if frames_bytes.is_empty() {
            return None;
        }
        Some(TimelapseEmbeddedBundle {
            frames_bytes,
            meta_bytes,
        })
    }

    /// 打开含 `b"TLAP"` 块的 `.rin` 文件时自动解包到独立缓存目录，实现跨设备断点续录。
    pub fn import_embedded_bundle(
        &mut self,
        doc_id: &str,
        bundle: &TimelapseEmbeddedBundle,
        default_auto_record: bool,
        default_res: TimelapseResolution,
    ) {
        self.replace_raw_streams(doc_id, &bundle.frames_bytes, &bundle.meta_bytes);
        if self.active_buf.as_ref().is_some_and(|b| b.doc_id == doc_id) {
            self.active_buf = None;
        }
        let mut meta = DocTimelapseMeta::new(default_auto_record, default_res, true);
        if let Ok((_hdr, entries)) = scan_frame_stream(&bundle.frames_bytes) {
            meta.total_frames = entries.len() as u32;
            meta.filtered_frames =
                filter_active_frame_indices(&entries, self.filter_undo).len() as u32;
            meta.storage_bytes = (bundle.frames_bytes.len() + bundle.meta_bytes.len()) as u64;
            let parsed_meta = parse_meta_jsonl(&bundle.meta_bytes);
            if let Some(last_l) = parsed_meta.iter().rev().find_map(|m| m.layers.clone()) {
                meta.last_layers = last_l;
            }
            meta.initialized = !entries.is_empty();
        }
        self.docs.insert(doc_id.to_string(), meta);
        self.preview_cache = None;
    }

    pub fn to_protocol_state(&self, doc_id: &str) -> TimelapseState {
        let meta = self.docs.get(doc_id);
        let counts = (
            meta.map_or(0, |m| m.total_frames as i64),
            meta.map_or(0, |m| m.filtered_frames as i64),
            meta.map_or(0, |m| m.storage_bytes),
        );
        #[cfg(not(target_family = "wasm"))]
        let counts = if self.active_buf.as_ref().is_some_and(|b| b.doc_id == doc_id)
            && let Some(writer) = &self.recorder
        {
            writer.counts(counts, self.filter_undo)
        } else {
            counts
        };
        let (total_frames, filtered_frames, bytes) = counts;
        let filtered_usize = filtered_frames.max(0) as usize;
        let total_secs = estimated_motion_secs(filtered_usize, &self.duration_preset);
        let cur_secs = if filtered_usize > 0 {
            (self.preview_progress.clamp(0.0, 1.0) * total_secs).round() as u32
        } else {
            0
        };
        let total_secs_u32 = if filtered_usize > 0 {
            total_secs.round().max(1.0) as u32
        } else {
            0
        };
        let display_pos = if filtered_frames > 0 {
            (self.preview_frame_pos + 1).clamp(1, filtered_frames)
        } else {
            0
        };
        TimelapseState {
            recording_enabled: meta.map_or(true, |m| m.recording_enabled),
            record_resolution: meta
                .map(|m| m.record_resolution.clone())
                .unwrap_or(self.export_resolution.clone()),
            embed_in_rin: meta.map_or(false, |m| m.embed_in_rin),
            total_frames,
            filtered_frames,
            storage_bytes: bytes as i64,
            storage_label: format_byte_size(bytes),
            duration_preset: self.duration_preset.clone(),
            export_resolution: self.export_resolution.clone(),
            aspect_ratio: self.aspect_ratio.clone(),
            filter_undo: self.filter_undo,
            layer_hud_position: self.layer_hud_position.clone(),
            layer_hud_layout: self.layer_hud_layout.clone(),
            layer_hud_scope: self.layer_hud_scope.clone(),
            layer_hud_opacity: self.layer_hud_opacity,
            action_hud_position: self.action_hud_position.clone(),
            preview_playing: self.preview_playing,
            preview_frame_pos: self.preview_frame_pos,
            preview_progress: self.preview_progress,
            preview_can_step_prev: filtered_frames > 1 && self.preview_frame_pos > 0,
            preview_can_step_next: filtered_frames > 1
                && self.preview_frame_pos + 1 < filtered_frames,
            preview_speed: self.preview_speed,
            preview_speed_label: format_speed_label(self.preview_speed),
            preview_time_label: format!(
                "{} / {}",
                format_mm_ss(cur_secs),
                format_mm_ss(total_secs_u32)
            ),
            preview_frame_label: format!("{display_pos} / {filtered_frames}"),
            layer_hud_opacity_label: format!(
                "{}%",
                (self.layer_hud_opacity * 100.0).round() as i64
            ),
            preview_url: self.preview_url.clone(),
            preview_revision: self.preview_revision,
            exporting: self.exporting,
            export_stage: self.export_stage.clone(),
            export_progress: self.export_progress,
            export_rail_width: if self.exporting {
                (self.export_progress.clamp(0.0, 1.0) * EXPORT_MODAL_WIDTH_PX)
                    .round()
                    .clamp(0.0, EXPORT_MODAL_WIDTH_PX)
            } else {
                0.0
            },
            export_current_frame: self.export_current_frame,
            export_total_frames: self.export_total_frames,
            export_percent: if self.exporting {
                (self.export_progress.clamp(0.0, 1.0) * 100.0).round() as i64
            } else {
                0
            },
            export_status: self.export_status.clone(),
            last_error: self.last_error.clone(),
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    #[test]
    fn async_export_reports_progress_and_writes_mp4() {
        let base = std::env::temp_dir().join(format!(
            "misarin_tl_async_test_{}_{}",
            std::process::id(),
            TEST_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::create_dir_all(&base);
        let mut rt = TimelapseRuntime::new(&base, TimelapseResolution::P720);
        let doc_id = "doc_async_test";
        rt.ensure_doc_registered(doc_id, true, TimelapseResolution::P720, false);

        // 写入 4 帧真实 64×64 压缩流
        let mut f_bytes = Vec::new();
        let hdr = TimelapseStreamHeader {
            version: TIMELAPSE_FORMAT_VERSION,
            frame_width: 64,
            frame_height: 64,
            canvas_width: 64,
            canvas_height: 64,
        };
        f_bytes.extend_from_slice(&hdr.encode());
        for i in 0u32..4 {
            let mut rgba = vec![0u8; 64 * 64 * 4];
            for px in rgba.chunks_exact_mut(4) {
                px[0] = (40 + i * 50) as u8;
                px[1] = 120;
                px[2] = 200;
                px[3] = 255;
            }
            let payload = encode_full_frame_zlib(&rgba).expect("encode frame");
            append_encoded_frame(
                &mut f_bytes,
                i,
                (i as u64) * 100,
                i as u64,
                TL_FLAG_KEYFRAME,
                TimelapseFrameEncoding::FullZlibRgba,
                &payload,
            )
            .expect("append frame");
        }
        rt.replace_raw_streams(doc_id, &f_bytes, &[]);

        let out_mp4 = base.join("out.mp4");
        rt.start_async_export(
            doc_id,
            TimelapseExportTarget::File(out_mp4.to_string_lossy().to_string()),
            None,
        )
        .expect("start async export");
        assert!(rt.exporting);
        let init_state = rt.to_protocol_state(doc_id);
        assert!(init_state.exporting);
        assert!(init_state.export_rail_width > 0.0);

        let mut saw_progress = false;
        let deadline = Instant::now() + Duration::from_secs(20);
        while rt.exporting {
            assert!(Instant::now() < deadline, "async export timed out");
            let poll = rt.poll_export_job();
            if poll.changed {
                let st = rt.to_protocol_state(doc_id);
                if st.export_total_frames > 0 {
                    saw_progress = true;
                }
                assert!(
                    st.export_rail_width >= 0.0 && st.export_rail_width <= EXPORT_MODAL_WIDTH_PX
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        assert!(saw_progress, "expected intermediate frame progress");
        assert!(
            rt.last_error.is_empty(),
            "unexpected error: {}",
            rt.last_error
        );
        assert!(
            rt.export_status.contains("out.mp4"),
            "status={}",
            rt.export_status
        );
        assert!(
            std::fs::metadata(&out_mp4).map(|m| m.len()).unwrap_or(0) > 100,
            "exported mp4 should be non-empty"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
