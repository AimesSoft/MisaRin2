//! MisaRin2 双轨作画过程录制（Timelapse）核心运行时。
//!
//! 职责：
//! 1. **轨道 1（视频帧流 `frames.mrtl`）**：基于常驻低分双缓冲（恒定 $O(1)$ 内存）+ 脏矩形增量下采样
//!    + 64×64 瓦片增量编码 + 笔中按距离采帧（流畅笔画生长），追加写入本地缓存目录 / Web OPFS；
//! 2. **轨道 2（元数据流 `meta.mrmeta`）**：记录图层增删/剪贴/混合模式/不透明度/合并变化、
//!    活跃层 `32×32` 压缩缩略图与角落操作提示事件；
//! 3. **实时预览与全六端 MP4 导出**：支持自动过滤撤回废帧、随机拖动进度条实时预览 HUD 效果，
//!    并经由各平台原生硬件编码器输出标准 H.264 MP4。

mod compact;
pub mod encoder;
pub mod hud;
#[cfg(not(target_family = "wasm"))]
mod recorder;
pub mod web_host;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
#[cfg(not(target_family = "wasm"))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_family = "wasm"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_family = "wasm"))]
use std::time::{Duration, Instant};

use bern::media::MediaSource;
use misa_rin_creative::text_engine::TextEngine;
use misa_rin_formats::timelapse::{
    TIMELAPSE_FORMAT_VERSION, TIMELAPSE_TILE_SIZE, TL_FLAG_KEYFRAME, TL_FLAG_MID_STROKE,
    TL_FLAG_REDO, TL_FLAG_UNDO, TimelapseActionCategory, TimelapseActionEvent,
    TimelapseEmbeddedBundle, TimelapseFrameEncoding, TimelapseFrameIndexEntry, TimelapseHistory,
    TimelapseLayerChangeKind, TimelapseLayerSummary, TimelapseLayerThumb, TimelapseMetaEntry,
    TimelapseResolutionPreset, TimelapseStreamHeader, TimelapseTileDelta, append_encoded_frame,
    collect_delta_tiles, decode_frame_into, encode_full_frame_zlib, encode_meta_entry_line,
    filter_active_frame_indices, parse_meta_jsonl, reconstruct_frame_rgba, scan_frame_stream,
};
use misa_rin_protocol::misarin::{
    TimelapseActionHudPosition, TimelapseAspectRatio, TimelapseDurationPreset,
    TimelapseExportStage, TimelapseLayerHudLayout, TimelapseLayerHudPosition,
    TimelapseLayerHudScope, TimelapseResolution, TimelapseState,
};

use crate::document::LiveDocument;
use crate::{file_io, mem_images};

use self::encoder::PlatformMp4Writer;
use self::hud::{
    HudTextCache, TimelapseHudFrameState, TimelapseRenderConfig, compose_timelapse_output_frame,
    compute_output_dimensions,
};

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

/// 预解码完成的单条过程元数据（避免每次拖动/播放重复 base64 + zlib 解压图层缩略图）。
struct PredecodedMetaEntry {
    layers: Option<Vec<TimelapseLayerSummary>>,
    thumb: Option<(String, u16, u16, Vec<u8>)>,
    action: Option<TimelapseActionEvent>,
}

/// 预览弹窗打开期间复用的常驻会话缓存：
/// - 一次读取并扫描双轨流、预解码缩略图；
/// - 增量顺序解码游标 + 有界关键帧/最近帧缓存，支持 30fps 播放与毫秒级来回拖动；
/// - 跨帧复用 `HudTextCache` 与增量 HUD 状态游标，彻底消除重复文字光栅化与全量重放；
/// - 关闭弹窗或产生新录制帧时立即释放/失效。
struct PreviewSessionCache {
    doc_id: String,
    filter_undo: bool,
    header: TimelapseStreamHeader,
    frames_bytes: Vec<u8>,
    storage_bytes: u64,
    entries: Vec<TimelapseFrameIndexEntry>,
    active_indices: Vec<usize>,
    meta_by_frame: HashMap<u32, Vec<PredecodedMetaEntry>>,
    /// 有界关键帧解码缓存（`(entry_idx, rgba)`，LRU 队尾最新）。
    keyframe_cache: VecDeque<(usize, Vec<u8>)>,
    /// 有界最近解码帧缓存（`(entry_idx, rgba)`，便于局部来回拖动零解压命中）。
    recent_frames: VecDeque<(usize, Vec<u8>)>,
    /// 顺序增量解码游标。
    decoded_cursor: Option<usize>,
    decoded_rgba: Vec<u8>,
    /// 增量 HUD 状态游标（对应 `active_indices` 中的 `pos`）。
    hud_cursor_pos: Option<usize>,
    hud_state: TimelapseHudFrameState,
    /// 跨帧持久化的文字光栅化缓存。
    text_cache: HudTextCache,
    /// 同帧同配置短路键，避免连续 Slider 拖动在同一整数帧上重复合成编码。
    last_rendered_pos: Option<usize>,
    last_rendered_config: Option<TimelapseRenderConfig>,
}

impl PreviewSessionCache {
    fn from_raw(
        doc_id: &str,
        filter_undo: bool,
        frames_bytes: Vec<u8>,
        meta_bytes: Vec<u8>,
    ) -> Option<Self> {
        let storage_bytes = (frames_bytes.len() + meta_bytes.len()) as u64;
        let (header, entries) = scan_frame_stream(&frames_bytes).ok()?;
        if entries.is_empty() {
            return None;
        }
        let active_indices = filter_active_frame_indices(&entries, filter_undo);
        let parsed_meta = parse_meta_jsonl(&meta_bytes);
        let mut meta_by_frame: HashMap<u32, Vec<PredecodedMetaEntry>> = HashMap::new();
        for m in parsed_meta {
            let thumb = m.thumb.and_then(|t| {
                t.decode_rgba()
                    .ok()
                    .map(|rgba| (t.layer_id, t.width, t.height, rgba))
            });
            meta_by_frame
                .entry(m.frame_index)
                .or_default()
                .push(PredecodedMetaEntry {
                    layers: m.layers,
                    thumb,
                    action: m.action,
                });
        }
        let px_len = (header.frame_width as usize) * (header.frame_height as usize) * 4;
        Some(Self {
            doc_id: doc_id.to_string(),
            filter_undo,
            header,
            frames_bytes,
            storage_bytes,
            entries,
            active_indices,
            meta_by_frame,
            keyframe_cache: VecDeque::with_capacity(MAX_CACHED_KEYFRAMES + 1),
            recent_frames: VecDeque::with_capacity(MAX_RECENT_DECODED_FRAMES + 1),
            decoded_cursor: None,
            decoded_rgba: vec![0u8; px_len],
            hud_cursor_pos: None,
            hud_state: TimelapseHudFrameState::default(),
            text_cache: HudTextCache::default(),
            last_rendered_pos: None,
            last_rendered_config: None,
        })
    }

    fn set_filter_undo(&mut self, filter_undo: bool) {
        if self.filter_undo == filter_undo {
            return;
        }
        self.filter_undo = filter_undo;
        self.active_indices = filter_active_frame_indices(&self.entries, filter_undo);
        self.hud_cursor_pos = None;
        self.hud_state = TimelapseHudFrameState::default();
        self.last_rendered_pos = None;
    }

    fn find_keyframe_index(&self, target_entry_idx: usize) -> usize {
        let mut kf_pos = target_entry_idx;
        while kf_pos > 0 {
            let e = &self.entries[kf_pos];
            if e.encoding == TimelapseFrameEncoding::FullZlibRgba
                || (e.flags & TL_FLAG_KEYFRAME) != 0
            {
                break;
            }
            kf_pos -= 1;
        }
        kf_pos
    }

    fn lookup_cached_frame(queue: &mut VecDeque<(usize, Vec<u8>)>, idx: usize) -> Option<Vec<u8>> {
        let pos = queue.iter().position(|(k, _)| *k == idx)?;
        let item = queue.remove(pos)?;
        let cloned = item.1.clone();
        queue.push_back(item);
        Some(cloned)
    }

    fn insert_cached_frame(
        queue: &mut VecDeque<(usize, Vec<u8>)>,
        max_len: usize,
        idx: usize,
        rgba: &[u8],
    ) {
        if let Some(pos) = queue.iter().position(|(k, _)| *k == idx) {
            queue.remove(pos);
        }
        while queue.len() >= max_len {
            queue.pop_front();
        }
        queue.push_back((idx, rgba.to_vec()));
    }

    fn decode_entry_into_cursor(&mut self, target_entry_idx: usize) -> Result<(), String> {
        if self.decoded_cursor == Some(target_entry_idx) {
            return Ok(());
        }
        if let Some(hit) = Self::lookup_cached_frame(&mut self.recent_frames, target_entry_idx) {
            self.decoded_rgba = hit;
            self.decoded_cursor = Some(target_entry_idx);
            return Ok(());
        }

        let fw = self.header.frame_width;
        let fh = self.header.frame_height;
        let kf_idx = self.find_keyframe_index(target_entry_idx);

        let can_step_forward = matches!(
            self.decoded_cursor,
            Some(prev) if prev >= kf_idx && prev < target_entry_idx
        );

        let start_step = if can_step_forward {
            self.decoded_cursor.unwrap() + 1
        } else if let Some(kf_rgba) = Self::lookup_cached_frame(&mut self.keyframe_cache, kf_idx) {
            self.decoded_rgba = kf_rgba;
            kf_idx + 1
        } else {
            let e = &self.entries[kf_idx];
            let s = e.payload_offset as usize;
            let end = s + e.payload_len as usize;
            decode_frame_into(
                e.encoding,
                &self.frames_bytes[s..end],
                fw,
                fh,
                &mut self.decoded_rgba,
            )
            .map_err(|err| err.to_string())?;
            Self::insert_cached_frame(
                &mut self.keyframe_cache,
                MAX_CACHED_KEYFRAMES,
                kf_idx,
                &self.decoded_rgba,
            );
            kf_idx + 1
        };

        for step in start_step..=target_entry_idx {
            let e = &self.entries[step];
            let s = e.payload_offset as usize;
            let end = s + e.payload_len as usize;
            decode_frame_into(
                e.encoding,
                &self.frames_bytes[s..end],
                fw,
                fh,
                &mut self.decoded_rgba,
            )
            .map_err(|err| err.to_string())?;
        }
        self.decoded_cursor = Some(target_entry_idx);
        Self::insert_cached_frame(
            &mut self.recent_frames,
            MAX_RECENT_DECODED_FRAMES,
            target_entry_idx,
            &self.decoded_rgba,
        );
        Ok(())
    }

    fn advance_hud_to_pos(&mut self, pos: usize) {
        if self.hud_cursor_pos == Some(pos) {
            return;
        }
        let start = match self.hud_cursor_pos {
            Some(prev) if prev < pos => prev + 1,
            _ => {
                self.hud_state = TimelapseHudFrameState::default();
                0
            }
        };
        for p in start..=pos {
            let fidx = self.entries[self.active_indices[p]].frame_index;
            apply_predecoded_meta_for_frame(&mut self.hud_state, fidx, &self.meta_by_frame);
        }
        self.hud_cursor_pos = Some(pos);
    }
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

#[derive(Clone, Debug)]
pub enum TimelapseExportTarget {
    File(String),
    #[cfg(not(target_family = "wasm"))]
    Photos,
}

#[derive(Default)]
pub struct TimelapseExportPoll {
    pub changed: bool,
    pub notice: Option<String>,
}

#[cfg(not(target_family = "wasm"))]
struct ExportJobDone {
    export_status: String,
    status_notice: String,
}

#[cfg(not(target_family = "wasm"))]
struct ExportJobShared {
    stage: TimelapseExportStage,
    current_frame: u32,
    total_frames: u32,
    progress: f64,
    finished: Option<Result<ExportJobDone, String>>,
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

    /// 若该文档录制开启，重置笔中距离追踪器（落笔时调用）。
    pub fn begin_stroke_tracking(&mut self, doc_id: &str, x: f64, y: f64, timestamp_ms: f64) {
        if let Some(buf) = self.active_buf.as_mut() {
            if buf.doc_id == doc_id {
                buf.accum_stroke_dist_px = 0.0;
                buf.last_stroke_pos = Some((x, y));
                buf.last_mid_stroke_ms = timestamp_ms;
            }
        }
    }

    /// 笔中按累计绘制距离 + 时间节流顺手采中间帧，实现丝滑“笔画生长”效果。
    pub fn maybe_capture_mid_stroke(
        &mut self,
        doc: &mut LiveDocument,
        x: f64,
        y: f64,
        timestamp_ms: f64,
        dirty_rect_hint: Option<(u32, u32, u32, u32)>,
        action: Option<TimelapseActionEvent>,
    ) {
        let doc_id = doc.id.clone();
        let enabled = self.docs.get(&doc_id).is_some_and(|m| m.recording_enabled);
        if !enabled {
            return;
        }
        let effective_dirty = dirty_rect_hint.or(doc.recording_dirty_rect);
        if effective_dirty.is_none() {
            return;
        }
        let threshold_px = (doc.width.max(doc.height) as f64 * 0.035).clamp(18.0, 120.0);
        let should_capture = if let Some(buf) = self.active_buf.as_mut() {
            if buf.doc_id != doc_id {
                false
            } else {
                if let Some((lx, ly)) = buf.last_stroke_pos {
                    let dx = x - lx;
                    let dy = y - ly;
                    buf.accum_stroke_dist_px += (dx * dx + dy * dy).sqrt();
                }
                buf.last_stroke_pos = Some((x, y));
                let dt = (timestamp_ms - buf.last_mid_stroke_ms).abs();
                if buf.accum_stroke_dist_px >= threshold_px && dt >= MID_STROKE_MIN_INTERVAL_MS {
                    buf.accum_stroke_dist_px = 0.0;
                    buf.last_mid_stroke_ms = timestamp_ms;
                    true
                } else {
                    false
                }
            }
        } else {
            false
        };

        if should_capture {
            self.capture_frame_internal(
                doc,
                TL_FLAG_MID_STROKE,
                effective_dirty,
                action,
                false,
                timestamp_ms.max(0.0) as u64,
            );
        }
    }

    /// 在抬笔 / Undo 提交 / 图层变更 / 滤镜 / 变换 / 3D 操作提交时记录一帧过程与元数据。
    pub fn capture_commit_frame(
        &mut self,
        doc: &mut LiveDocument,
        flags: u8,
        dirty_rect_hint: Option<(u32, u32, u32, u32)>,
        action: Option<TimelapseActionEvent>,
        include_active_layer_thumb: bool,
        timestamp_ms: u64,
    ) {
        let doc_id = doc.id.clone();
        let enabled = self.docs.get(&doc_id).is_some_and(|m| m.recording_enabled);
        if !enabled {
            return;
        }
        self.capture_frame_internal(
            doc,
            flags,
            dirty_rect_hint,
            action,
            include_active_layer_thumb,
            timestamp_ms,
        );
    }

    fn capture_frame_internal(
        &mut self,
        doc: &mut LiveDocument,
        flags: u8,
        dirty_rect_hint: Option<(u32, u32, u32, u32)>,
        action: Option<TimelapseActionEvent>,
        include_active_layer_thumb: bool,
        timestamp_ms: u64,
    ) {
        let doc_id = doc.id.clone();
        let cw = doc.width.max(2);
        let ch = doc.height.max(2);
        let res = self
            .docs
            .get(&doc_id)
            .map(|m| m.record_resolution.clone())
            .unwrap_or(TimelapseResolution::P1080);
        let (target_fw, target_fh) = resolution_from_protocol(res).fit_dimensions(cw, ch);

        // Only another recording sample needs the two buffers back. Never
        // block a pointer down or a canvas presentation on the encoder.
        #[cfg(not(target_family = "wasm"))]
        self.finish_recording_writes(false);

        // 1. 准备或切换当前文档的常驻低分双缓冲（若原流画布尺寸变更或首次录制则重建）
        let need_init_buf = match self.active_buf.as_ref() {
            Some(b) => b.doc_id != doc_id || b.canvas_width != cw || b.canvas_height != ch,
            None => true,
        };
        if need_init_buf {
            self.close_recorder();
            self.active_buf = None;
            if let Err(err) = self.load_or_init_active_buffer(&doc_id, target_fw, target_fh, cw, ch)
            {
                self.last_error = format!("无法续录，保留原始录像。{err}");
                return;
            }
            // A failed asynchronous write, an imported recording or a tab
            // switch can leave the live document ahead of the last disk frame.
            // The first comparison must include changes outside the new hint.
            doc.recording_dirty_rect = Some((0, 0, cw, ch));
        }
        #[cfg(not(target_family = "wasm"))]
        if self.recorder.is_none() {
            self.recorder = recorder::Recorder::open(&self.doc_dir(&doc_id)).ok();
        }

        // 确保画布合成缓存为最新（只合 dirty_rect，零全图重算）
        doc.ensure_composite_cache_rgba();
        let src_rgba = &doc.composite_cache_rgba;
        if src_rgba.len() != (cw as usize) * (ch as usize) * 4 {
            return;
        }

        let Some(buf) = self.active_buf.as_mut() else {
            return;
        };
        let fw = buf.frame_width;
        let fh = buf.frame_height;
        let is_first_frame = buf.next_frame_index == 0;
        // A display pull clears doc.dirty_rect. Include all permanent changes
        // since the last recording sample, even those already shown on screen.
        let mid_stroke = flags & TL_FLAG_MID_STROKE != 0;
        // An action or undo/redo always emits a frame, except empty mid-stroke
        // samples: off-canvas / smoothing-only pointer moves must not add blank
        // video frames just because they carry an action HUD event.
        let required =
            flags & (TL_FLAG_UNDO | TL_FLAG_REDO) != 0 || (action.is_some() && !mid_stroke);
        let dirty_rect_hint = match (doc.recording_dirty_rect, dirty_rect_hint) {
            (Some((a, b, c, d)), Some((x, y, z, w))) => {
                Some((a.min(x), b.min(y), c.max(z), d.max(w)))
            }
            (changed, None) if mid_stroke => changed,
            (_, hint) => hint,
        };
        if mid_stroke && !is_first_frame && !required && dirty_rect_hint.is_none() {
            return;
        }
        let scaled_dirty = if is_first_frame || dirty_rect_hint.is_none() {
            downsample_rect_bilinear_into(
                src_rgba,
                cw,
                ch,
                &mut buf.curr_rgba,
                fw,
                fh,
                (0, 0, fw, fh),
            );
            None
        } else {
            let (dx0, dy0, dx1, dy1) = dirty_rect_hint.unwrap();
            let sx = fw as f64 / cw as f64;
            let sy = fh as f64 / ch as f64;
            let fx0 = ((dx0 as f64 * sx).floor() as i64 - 2).clamp(0, fw as i64) as u32;
            let fy0 = ((dy0 as f64 * sy).floor() as i64 - 2).clamp(0, fh as i64) as u32;
            let fx1 = ((dx1 as f64 * sx).ceil() as i64 + 2).clamp(0, fw as i64) as u32;
            let fy1 = ((dy1 as f64 * sy).ceil() as i64 + 2).clamp(0, fh as i64) as u32;
            if fx0 < fx1 && fy0 < fy1 {
                downsample_rect_bilinear_into(
                    src_rgba,
                    cw,
                    ch,
                    &mut buf.curr_rgba,
                    fw,
                    fh,
                    (fx0, fy0, fx1, fy1),
                );
                Some((fx0, fy0, fx1, fy1))
            } else {
                None
            }
        };

        let frame_index = buf.next_frame_index;
        let force_keyframe = is_first_frame || buf.frames_since_keyframe >= KEYFRAME_INTERVAL;

        let actual_flags = if force_keyframe {
            flags | TL_FLAG_KEYFRAME
        } else {
            flags
        };
        // Small dirty regions own a handful of tiles. The live buffers
        // stay available for a second sample even during a file handover.
        let small_patch = scaled_dirty.is_some_and(|(x0, y0, x1, y1)| {
            let tiles_x = x1
                .div_ceil(TIMELAPSE_TILE_SIZE)
                .saturating_sub(x0 / TIMELAPSE_TILE_SIZE);
            let tiles_y = y1
                .div_ceil(TIMELAPSE_TILE_SIZE)
                .saturating_sub(y0 / TIMELAPSE_TILE_SIZE);
            tiles_x.saturating_mul(tiles_y) <= 16
        });
        let defer_diff = cfg!(not(target_family = "wasm")) && required && !small_patch;
        let delta = if force_keyframe {
            if mid_stroke && !is_first_frame && !required {
                let Ok(tiles) =
                    collect_delta_tiles(&buf.prev_rgba, &buf.curr_rgba, fw, fh, scaled_dirty)
                else {
                    return;
                };
                if tiles.is_empty() {
                    doc.recording_dirty_rect = None;
                    return;
                }
            }
            None
        } else if defer_diff {
            None
        } else {
            let Ok(tiles) =
                collect_delta_tiles(&buf.prev_rgba, &buf.curr_rgba, fw, fh, scaled_dirty)
            else {
                return;
            };
            if tiles.is_empty() && !required {
                doc.recording_dirty_rect = None;
                return;
            }
            Some(tiles)
        };
        let mut frame_chunk = Vec::new();
        #[cfg(target_family = "wasm")]
        {
            let (encoding, payload) = if let Some(tiles) = &delta {
                let Ok(p) = tiles.encode_zlib() else { return };
                (TimelapseFrameEncoding::DeltaTilesZlib, p)
            } else {
                let Ok(p) = encode_full_frame_zlib(&buf.curr_rgba) else {
                    return;
                };
                (TimelapseFrameEncoding::FullZlibRgba, p)
            };
            frame_chunk.reserve(32 + payload.len());
            if append_encoded_frame(
                &mut frame_chunk,
                frame_index,
                timestamp_ms,
                doc.history_revision,
                actual_flags,
                encoding,
                &payload,
            )
            .is_err()
            {
                return;
            }
        }

        if cfg!(target_family = "wasm") || delta.is_some() {
            advance_reference(&buf.curr_rgba, &mut buf.prev_rgba, fw, scaled_dirty);
        }
        doc.recording_dirty_rect = None;
        #[cfg(not(target_family = "wasm"))]
        let pending = recorder::PendingImage {
            image: match delta {
                Some(tiles) => recorder::Image::Tiles(tiles),
                None => recorder::Image::Buffers {
                    previous: std::mem::take(&mut buf.prev_rgba),
                    current: std::mem::take(&mut buf.curr_rgba),
                    width: fw,
                    height: fh,
                    dirty: scaled_dirty,
                },
            },
            index: frame_index,
            time_ms: timestamp_ms,
            revision: doc.history_revision,
            flags: actual_flags,
        };
        buf.next_frame_index += 1;
        buf.history.push(doc.history_revision, actual_flags);
        let filtered_frames = buf.history.frame_count(self.filter_undo) as u32;
        buf.frames_since_keyframe = if force_keyframe {
            1
        } else {
            buf.frames_since_keyframe + 1
        };

        // 2. 构建轨道 2 元数据（图层变化 diff + 32×32 活跃层缩略图 + 操作 HUD）
        let prev_layers = self
            .docs
            .get(&doc_id)
            .map(|m| m.last_layers.clone())
            .unwrap_or_default();
        let (curr_layers, layers_changed) =
            build_layer_snapshot_with_diff(doc, &prev_layers, is_first_frame);
        let thumb = if include_active_layer_thumb || is_first_frame {
            sample_active_layer_mini_thumb(doc)
        } else {
            None
        };
        let meta_entry = if layers_changed || thumb.is_some() || action.is_some() || is_first_frame
        {
            Some(TimelapseMetaEntry {
                frame_index,
                timestamp_ms,
                history_rev: doc.history_revision,
                flags: actual_flags,
                layers: if layers_changed || is_first_frame {
                    Some(curr_layers.clone())
                } else {
                    None
                },
                thumb,
                action,
            })
        } else {
            None
        };

        // 3. 追加落盘到双轨流
        let header_prefix = if is_first_frame {
            Some(
                TimelapseStreamHeader {
                    version: TIMELAPSE_FORMAT_VERSION,
                    frame_width: fw,
                    frame_height: fh,
                    canvas_width: cw,
                    canvas_height: ch,
                }
                .encode(),
            )
        } else {
            None
        };
        let meta_line = meta_entry
            .as_ref()
            .and_then(|e| encode_meta_entry_line(e).ok());

        #[cfg(target_family = "wasm")]
        let added_bytes = self.append_raw_streams(
            &doc_id,
            header_prefix.as_ref(),
            &frame_chunk,
            meta_line.as_deref(),
        );
        #[cfg(not(target_family = "wasm"))]
        {
            if let Some(header) = header_prefix {
                frame_chunk.splice(..0, header);
            }
            let frame = recorder::Frame {
                chunk: frame_chunk,
                pending,
                meta: meta_line.unwrap_or_default(),
            };
            if let Some(writer) = &mut self.recorder {
                if writer.write(frame).is_err() {
                    // The worker stopped with earlier samples still queued.
                    // A delta based on them cannot be appended independently.
                    self.finish_recording_writes(true);
                    self.recorder = None;
                    self.active_buf = None;
                    doc.recording_dirty_rect = Some((0, 0, cw, ch));
                    self.last_error = "录像写入线程已停止，正在恢复上次记录".into();
                    return;
                }
            } else {
                let result = recorder::Recorder::append_sync(&self.doc_dir(&doc_id), frame);
                self.complete_frame(result);
                if self.active_buf.is_none() {
                    doc.recording_dirty_rect = Some((0, 0, cw, ch));
                    return;
                }
            }
        }

        if let Some(dmeta) = self.docs.get_mut(&doc_id) {
            dmeta.total_frames = frame_index + 1;
            dmeta.filtered_frames = filtered_frames;
            #[cfg(target_family = "wasm")]
            {
                dmeta.storage_bytes = dmeta.storage_bytes.saturating_add(added_bytes);
            }
            if layers_changed || is_first_frame {
                dmeta.last_layers = curr_layers;
            }
            dmeta.initialized = true;
        }
        self.preview_cache = None;

        // Native compression is scheduled by the writer on a separate worker.
        // The single-threaded web build instead advances a few records per sample.
        #[cfg(target_family = "wasm")]
        if frame_index as usize >= MAX_TIMELAPSE_FRAMES {
            self.advance_compaction(&doc_id, frame_index as usize + 1);
        }
    }

    fn load_or_init_active_buffer(
        &mut self,
        doc_id: &str,
        target_fw: u32,
        target_fh: u32,
        cw: u32,
        ch: u32,
    ) -> std::io::Result<()> {
        use std::io::{Error, ErrorKind};
        let invalid = |msg| Error::new(ErrorKind::InvalidData, msg);
        // A permissive seek may ignore a torn tail for playback. Appending
        // behind it would make every following frame invisible to the reader.
        let (frames, metadata) = self.try_read_raw_streams(doc_id)?;
        if !frames.is_empty() || !metadata.is_empty() {
            let (hdr, entries) = scan_frame_stream(&frames).map_err(Error::other)?;
            let last = entries.last().ok_or_else(|| invalid("无完整录像帧"))?;
            if last.payload_offset + last.payload_len as u64 != frames.len() as u64
                || entries[0].encoding != TimelapseFrameEncoding::FullZlibRgba
                || entries
                    .iter()
                    .enumerate()
                    .any(|(i, e)| e.frame_index as usize != i)
                || hdr.frame_width.max(hdr.frame_height)
                    > TimelapseResolutionPreset::K2.max_long_edge()
            {
                return Err(invalid("录像帧尺寸、序号或长度无效"));
            }
            if !metadata.is_empty() && !metadata.ends_with(b"\n") {
                return Err(invalid("录像元数据尾部不完整"));
            }
            let mut layers = Vec::new();
            for line in metadata.rsplit(|&c| c == b'\n') {
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                let entry: TimelapseMetaEntry =
                    serde_json::from_slice(line).map_err(Error::other)?;
                if entry.frame_index > last.frame_index {
                    return Err(invalid("录像元数据与帧号不符"));
                }
                if let Some(snapshot) = entry.layers {
                    layers = snapshot;
                    break;
                }
            }
            let rgba = reconstruct_frame_rgba(&frames, &hdr, &entries, entries.len() - 1)
                .map_err(Error::other)?;
            if hdr.canvas_width == cw && hdr.canvas_height == ch {
                let last_key = entries
                    .iter()
                    .rposition(|e| e.encoding == TimelapseFrameEncoding::FullZlibRgba)
                    .unwrap_or(0);
                let history = TimelapseHistory::from_entries(&entries);
                if let Some(meta) = self.docs.get_mut(doc_id) {
                    meta.storage_bytes = (frames.len() + metadata.len()) as u64;
                    meta.total_frames = entries.len() as u32;
                    meta.filtered_frames = history.frame_count(self.filter_undo) as u32;
                    meta.last_layers = layers;
                    meta.initialized = true;
                }
                self.active_buf = Some(ActiveCaptureBuffer {
                    doc_id: doc_id.to_string(),
                    frame_width: hdr.frame_width,
                    frame_height: hdr.frame_height,
                    canvas_width: cw,
                    canvas_height: ch,
                    prev_rgba: rgba.clone(),
                    curr_rgba: rgba,
                    frames_since_keyframe: (entries.len() - last_key) as u32,
                    next_frame_index: entries.len() as u32,
                    history,
                    #[cfg(target_family = "wasm")]
                    pending_compaction: None,
                    last_mid_stroke_ms: 0.0,
                    accum_stroke_dist_px: 0.0,
                    last_stroke_pos: None,
                });
                return Ok(());
            }
        }

        // 新建空白录制流（若此前存在不同尺寸的旧缓存则清理重建）
        #[cfg(not(target_family = "wasm"))]
        {
            compact::clear(&self.doc_dir(doc_id))?;
        }
        #[cfg(target_family = "wasm")]
        {
            self.mem_streams.remove(doc_id);
        }
        let byte_len = (target_fw as usize) * (target_fh as usize) * 4;
        if let Some(meta) = self.docs.get_mut(doc_id) {
            meta.storage_bytes = 0;
            meta.total_frames = 0;
            meta.filtered_frames = 0;
            meta.last_layers.clear();
        }
        self.active_buf = Some(ActiveCaptureBuffer {
            doc_id: doc_id.to_string(),
            frame_width: target_fw,
            frame_height: target_fh,
            canvas_width: cw,
            canvas_height: ch,
            prev_rgba: vec![0u8; byte_len],
            curr_rgba: vec![0u8; byte_len],
            frames_since_keyframe: 0,
            next_frame_index: 0,
            history: TimelapseHistory::default(),
            #[cfg(target_family = "wasm")]
            pending_compaction: None,
            last_mid_stroke_ms: 0.0,
            accum_stroke_dist_px: 0.0,
            last_stroke_pos: None,
        });
        Ok(())
    }

    #[cfg(target_family = "wasm")]
    fn advance_compaction(&mut self, doc_id: &str, count: usize) {
        let Some(buf) = self.active_buf.as_mut() else {
            return;
        };
        let Some(streams) = self.mem_streams.get_mut(doc_id) else {
            return;
        };
        let step = (|| {
            if buf.pending_compaction.is_none() {
                buf.pending_compaction = Some(compact::Incremental::start(&streams.0, count)?);
            }
            buf.pending_compaction
                .as_mut()
                .unwrap()
                .advance(&streams.0, &streams.1, 4)
        })();
        match step {
            Ok(false) => {}
            Ok(true) => {
                let (pair, summary) = buf.pending_compaction.take().unwrap().finish();
                *streams = pair;
                self.apply_compaction(Ok(summary));
            }
            Err(e) => {
                buf.pending_compaction = None;
                self.last_error = e.to_string();
            }
        }
    }

    fn apply_compaction(&mut self, result: std::io::Result<compact::Summary>) {
        let Some(buf) = self.active_buf.as_mut() else {
            return;
        };
        let summary = match result {
            Ok(s) => s,
            Err(e) => {
                self.last_error = format!("整理过程录像失败，保留原始记录。{e}");
                return;
            }
        };
        // The final image was preserved. Live pixel buffers, stroke timing
        // and dirty state must not be reset when the new stream takes over.
        buf.next_frame_index = summary.history.frame_count(false) as u32;
        buf.frames_since_keyframe = summary.since_key;
        buf.history = summary.history;
        if let Some(meta) = self.docs.get_mut(&buf.doc_id) {
            meta.total_frames = buf.next_frame_index;
            meta.filtered_frames = buf.history.frame_count(self.filter_undo) as u32;
            meta.storage_bytes = summary.bytes;
        }
        self.preview_cache = None;
    }

    #[cfg(not(target_family = "wasm"))]
    fn complete_frame(&mut self, result: recorder::Completion) {
        let Some(buf) = self.active_buf.as_mut() else {
            return;
        };
        if let Some((previous, current)) = result.pixels {
            buf.prev_rgba = previous;
            buf.curr_rgba = current;
        }
        match result.written {
            Ok(bytes) => {
                if let Some(meta) = self.docs.get_mut(&buf.doc_id) {
                    meta.storage_bytes = meta.storage_bytes.saturating_add(bytes);
                }
            }
            Err(err) => {
                self.last_error = err.to_string();
                self.recorder = None;
                // A failed append invalidates the queued deltas. Rebuild
                // the reference from the last complete pair on the next sample.
                self.active_buf = None;
                return;
            }
        }
        if let Some(result) = result.maintenance {
            self.apply_compaction(result);
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn finish_recording_writes(&mut self, flush: bool) {
        while let Some(done) = self.recorder.as_mut().and_then(|r| r.finish(flush)) {
            self.complete_frame(done);
        }
    }

    fn close_recorder(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        {
            self.finish_recording_writes(true);
            if let Some(result) = self.recorder.take().and_then(|mut writer| writer.close()) {
                self.apply_compaction(result);
            }
        }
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

    fn ensure_preview_cache(&mut self, doc_id: &str) -> bool {
        let needs_load = match self.preview_cache.as_ref() {
            Some(c) => c.doc_id != doc_id,
            None => true,
        };
        if needs_load {
            #[cfg(not(target_family = "wasm"))]
            self.finish_recording_writes(true);
            let Some((f_bytes, m_bytes)) = self.read_raw_streams(doc_id) else {
                self.preview_cache = None;
                return false;
            };
            let Some(cache) =
                PreviewSessionCache::from_raw(doc_id, self.filter_undo, f_bytes, m_bytes)
            else {
                self.preview_cache = None;
                return false;
            };
            self.preview_cache = Some(cache);
        }
        if let Some(cache) = self.preview_cache.as_mut() {
            cache.set_filter_undo(self.filter_undo);
            if let Some(dm) = self.docs.get_mut(doc_id) {
                dm.total_frames = cache.entries.len() as u32;
                dm.filtered_frames = cache.active_indices.len() as u32;
                dm.storage_bytes = cache.storage_bytes;
            }
            return !cache.active_indices.is_empty();
        }
        false
    }

    /// 刷新实时预览帧（叠加当前配置的图层 HUD、操作提示 HUD 与画幅构图）并发布到 `mem_images`。
    /// 复用常驻 `PreviewSessionCache`（增量解码 + 预解码元数据 + 持久化文字缓存 + 同帧短路），
    /// 返回 `true` 表示确实输出了新预览帧。
    pub fn refresh_preview_frame(&mut self, doc_id: &str, text_engine: &mut TextEngine) -> bool {
        if !self.ensure_preview_cache(doc_id) {
            let had_url = !self.preview_url.url.is_empty();
            self.preview_url = MediaSource::new("");
            self.preview_frame_pos = 0;
            return had_url;
        }

        let config = self.render_config();
        let progress = self.preview_progress.clamp(0.0, 1.0);
        let Some(cache) = self.preview_cache.as_mut() else {
            return false;
        };
        let active_len = cache.active_indices.len();
        if active_len == 0 {
            return false;
        }

        let pos = ((progress * (active_len.saturating_sub(1) as f64)).round() as usize)
            .min(active_len - 1);
        self.preview_frame_pos = pos as i64;

        if cache.last_rendered_pos == Some(pos)
            && cache.last_rendered_config.as_ref() == Some(&config)
            && !self.preview_url.url.is_empty()
        {
            return false;
        }

        let target_entry_idx = cache.active_indices[pos];
        if cache.decode_entry_into_cursor(target_entry_idx).is_err() {
            return false;
        }
        cache.advance_hud_to_pos(pos);

        let (out_w, out_h) = compute_output_dimensions(
            cache.header.frame_width,
            cache.header.frame_height,
            config.export_resolution.clone(),
            config.aspect_ratio.clone(),
            Some(PREVIEW_MAX_EDGE),
        );
        let out_rgba = compose_timelapse_output_frame(
            &cache.decoded_rgba,
            cache.header.frame_width,
            cache.header.frame_height,
            out_w,
            out_h,
            &config,
            &cache.hud_state,
            text_engine,
            &mut cache.text_cache,
        );
        self.preview_url = mem_images::put_fast_rgba("timelapse_preview", &out_rgba, out_w, out_h);
        self.preview_revision = self.preview_revision.saturating_add(1);
        cache.last_rendered_pos = Some(pos);
        cache.last_rendered_config = Some(config);
        true
    }

    /// 逐帧步进预览（如 `-1` 上一帧 / `+1` 下一帧）并自动暂停播放。
    pub fn step_preview_frame(
        &mut self,
        doc_id: &str,
        delta: i64,
        text_engine: &mut TextEngine,
    ) -> bool {
        self.preview_playing = false;
        if !self.ensure_preview_cache(doc_id) {
            return false;
        }
        let active_len = self
            .preview_cache
            .as_ref()
            .map_or(0, |c| c.active_indices.len());
        if active_len == 0 {
            return false;
        }
        let max_idx = (active_len - 1) as i64;
        let cur = self.preview_frame_pos.clamp(0, max_idx);
        let next_pos = (cur + delta).clamp(0, max_idx);
        self.preview_progress = if max_idx > 0 {
            next_pos as f64 / max_idx as f64
        } else {
            0.0
        };
        self.refresh_preview_frame(doc_id, text_engine)
    }

    /// 预览播放器时钟步进（由弹窗 30fps `Timer` 驱动，按目标时长与倍速平滑推进）。
    pub fn tick_preview_playback(
        &mut self,
        doc_id: &str,
        now_ms: f64,
        text_engine: &mut TextEngine,
    ) -> bool {
        if !self.preview_playing {
            return false;
        }
        let elapsed_ms = if self.last_preview_tick_ms <= 0.0 {
            33.0
        } else {
            now_ms - self.last_preview_tick_ms
        };
        if (0.0..PREVIEW_MIN_TICK_MS).contains(&elapsed_ms) {
            return false;
        }
        self.last_preview_tick_ms = now_ms;
        if !self.ensure_preview_cache(doc_id) {
            self.preview_playing = false;
            return false;
        }
        let filtered = self
            .preview_cache
            .as_ref()
            .map_or(0, |c| c.active_indices.len());
        if filtered <= 1 {
            self.preview_playing = false;
            return false;
        }

        let dt_sec = if elapsed_ms.is_finite() && elapsed_ms > 0.0 {
            (elapsed_ms / 1000.0).clamp(0.016, 0.12)
        } else {
            0.033
        };
        let speed = self.preview_speed.clamp(0.25, 8.0);
        let motion_secs = estimated_motion_secs(filtered, &self.duration_preset).max(0.5);
        let delta_progress = (dt_sec * speed) / motion_secs;
        let mut next = self.preview_progress + delta_progress;
        if next > 1.0001 {
            next = 0.0;
        }
        let next = next.clamp(0.0, 1.0);
        let progress_changed = (next - self.preview_progress).abs() > 1e-6;
        self.preview_progress = next;
        let frame_rendered = self.refresh_preview_frame(doc_id, text_engine);
        progress_changed || frame_rendered
    }

    #[cfg(not(target_family = "wasm"))]
    fn make_staging_mp4_path(&self, doc_id: &str) -> Result<PathBuf, String> {
        static EXPORT_SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = if std::fs::create_dir_all(&self.cache_root).is_ok() {
            self.cache_root.clone()
        } else {
            let fallback = std::env::temp_dir().join("misarin2-timelapse");
            std::fs::create_dir_all(&fallback)
                .map_err(|e| format!("无法创建视频导出临时目录: {e}"))?;
            fallback
        };
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = EXPORT_SEQ.fetch_add(1, Ordering::Relaxed);
        Ok(dir.join(format!(
            "export_tmp_{}_{stamp}_{seq}.mp4",
            Self::safe_doc_key(doc_id)
        )))
    }

    fn encode_video_to_path(
        &mut self,
        doc_id: &str,
        write_path: &Path,
        text_engine: &mut TextEngine,
    ) -> Result<(), String> {
        let Some((f_bytes, m_bytes)) = self.read_raw_streams(doc_id) else {
            return Err("当前画布暂无可导出的作画过程录像".to_string());
        };
        let config = self.render_config();
        let duration_preset = self.duration_preset.clone();
        let filter_undo = self.filter_undo;

        self.exporting = true;
        self.export_stage = TimelapseExportStage::Preparing;
        self.export_progress = 0.0;
        self.export_current_frame = 0;
        self.export_total_frames = 0;
        self.export_status.clear();
        self.last_error.clear();

        let result = encode_streams_to_mp4(
            &f_bytes,
            &m_bytes,
            write_path,
            &config,
            &duration_preset,
            filter_undo,
            text_engine,
            |stage, cur, total, progress| {
                self.export_stage = stage;
                self.export_current_frame = cur as i64;
                self.export_total_frames = total as i64;
                self.export_progress = progress;
            },
        );

        self.exporting = false;
        self.export_stage = TimelapseExportStage::Idle;
        match result {
            Ok(_) => {
                self.export_progress = 1.0;
                Ok(())
            }
            Err(err) => {
                self.export_progress = 0.0;
                self.last_error = err.clone();
                Err(err)
            }
        }
    }

    /// 原生端在独立后台工作线程中启动作画过程视频导出，逐帧节流更新进度并通过 `waker` 唤醒 UI 刷新。
    #[cfg(not(target_family = "wasm"))]
    pub fn start_async_export(
        &mut self,
        doc_id: &str,
        target: TimelapseExportTarget,
        wake: Option<bern::wake::Waker>,
    ) -> Result<(), String> {
        if self.exporting || self.active_export.is_some() {
            return Err("正在导出作画过程视频，请等待完成".to_string());
        }
        if self
            .active_buf
            .as_ref()
            .is_some_and(|buf| buf.doc_id == doc_id)
            && let Some(writer) = &self.recorder
        {
            let _ = writer.wait();
        }
        let doc_dir = self.doc_dir(doc_id);
        let frames_path = self.frames_path(doc_id);
        let meta_path = self.meta_path(doc_id);
        let staging_path = self.make_staging_mp4_path(doc_id)?;
        let config = self.render_config();
        let duration_preset = self.duration_preset.clone();
        let filter_undo = self.filter_undo;
        let host_fonts = bern::platform::system_fonts().unwrap_or_default();

        self.preview_playing = false;
        self.exporting = true;
        self.export_stage = TimelapseExportStage::Preparing;
        self.export_progress = 0.02;
        self.export_current_frame = 0;
        self.export_total_frames = 0;
        self.export_status.clear();
        self.last_error.clear();

        let shared = Arc::new(Mutex::new(ExportJobShared {
            stage: TimelapseExportStage::Preparing,
            current_frame: 0,
            total_frames: 0,
            progress: 0.02,
            finished: None,
        }));
        self.active_export = Some(Arc::clone(&shared));

        let worker_shared = Arc::clone(&shared);
        let spawn_res = std::thread::Builder::new()
            .name("misarin-timelapse-export".to_string())
            .spawn(move || {
                let notify_ui = || {
                    if let Some(ref w) = wake {
                        w.wake();
                    }
                    crate::native_bridge::wake_ui();
                };

                let mut last_notify = Instant::now() - Duration::from_secs(1);
                let mut last_stage = TimelapseExportStage::Preparing;

                let run = || -> Result<ExportJobDone, String> {
                    compact::recover(&doc_dir)
                        .map_err(|e| format!("读取过程录像流失败: {e}"))?;
                    let f_bytes = match std::fs::read(&frames_path) {
                        Ok(bytes) => bytes,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                        Err(e) => return Err(format!("读取过程录像流失败: {e}")),
                    };
                    if f_bytes.is_empty() {
                        return Err("当前画布暂无可导出的作画过程录像".to_string());
                    }
                    let m_bytes = match std::fs::read(&meta_path) {
                        Ok(bytes) => bytes,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                        Err(e) => return Err(format!("读取过程元数据流失败: {e}")),
                    };

                    let mut text_engine = TextEngine::new_with_system_fonts();
                    if !host_fonts.is_empty() {
                        let _ = crate::core_state::merge_platform_system_fonts(
                            &mut text_engine,
                            host_fonts,
                        );
                    }
                    let encode_res = encode_streams_to_mp4(
                        &f_bytes,
                        &m_bytes,
                        &staging_path,
                        &config,
                        &duration_preset,
                        filter_undo,
                        &mut text_engine,
                        |stage, cur, total, progress| {
                            let stage_changed = stage != last_stage;
                            let should_flush = stage_changed
                                || cur == total
                                || last_notify.elapsed() >= Duration::from_millis(33);
                            if should_flush {
                                last_stage = stage.clone();
                                last_notify = Instant::now();
                                let mut s = worker_shared
                                    .lock()
                                    .unwrap_or_else(|poison| poison.into_inner());
                                s.stage = stage;
                                s.current_frame = cur;
                                s.total_frames = total;
                                s.progress = progress;
                                drop(s);
                                notify_ui();
                            }
                        },
                    );
                    if let Err(err) = encode_res {
                        let _ = std::fs::remove_file(&staging_path);
                        return Err(err);
                    }

                    match target {
                        TimelapseExportTarget::File(raw_target_path) => {
                            let normalized_target = if cfg!(target_os = "ios") {
                                file_io::normalize_download_ext(&raw_target_path, "mp4")
                            } else {
                                file_io::normalize_export_path_ext(&raw_target_path, "mp4")
                            };
                            let deliver_res = if file_io::is_url_target(&normalized_target) {
                                std::fs::read(&staging_path)
                                    .map_err(|e| format!("读取临时 MP4 失败: {e}"))
                                    .and_then(|mp4_bytes| {
                                        file_io::write_bytes(&normalized_target, &mp4_bytes)
                                            .map(|_| ())
                                            .map_err(|e| format!("写入导出视频目标失败: {e}"))
                                    })
                            } else {
                                copy_file_in_place(&staging_path, Path::new(&normalized_target))
                            };
                            let _ = std::fs::remove_file(&staging_path);
                            deliver_res?;
                            let display = file_io::display_name(&normalized_target);
                            Ok(ExportJobDone {
                                export_status: format!("已导出 {display}"),
                                status_notice: format!("已导出作画过程视频: {display}"),
                            })
                        }
                        TimelapseExportTarget::Photos => {
                            {
                                let mut s = worker_shared
                                    .lock()
                                    .unwrap_or_else(|poison| poison.into_inner());
                                s.stage = TimelapseExportStage::SavingPhotos;
                                s.progress = 0.98;
                            }
                            notify_ui();
                            let save_res = bern::platform::save_video(&staging_path);
                            let _ = std::fs::remove_file(&staging_path);
                            if let Err(err) = save_res {
                                if err.code == "refused" {
                                    return Err(
                                        "未获得相册写入权限，请在系统设置中允许 MisaRin2 添加照片与视频"
                                            .to_string(),
                                    );
                                }
                                return Err(err.message);
                            }
                            Ok(ExportJobDone {
                                export_status: "已保存到相册".to_string(),
                                status_notice: "已保存作画过程视频到相册".to_string(),
                            })
                        }
                    }
                };

                let outcome = run();
                {
                    let mut s = worker_shared
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    s.finished = Some(outcome);
                }
                notify_ui();
            });

        if let Err(err) = spawn_res {
            self.active_export = None;
            self.exporting = false;
            self.export_stage = TimelapseExportStage::Idle;
            self.export_progress = 0.0;
            let msg = format!("无法启动视频导出线程: {err}");
            self.last_error = msg.clone();
            return Err(msg);
        }
        Ok(())
    }

    /// 在主引擎 `wake()` 周期内同步后台视频导出进度与终态。
    pub fn poll_export_job(&mut self) -> TimelapseExportPoll {
        #[cfg(target_family = "wasm")]
        {
            TimelapseExportPoll::default()
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let Some(shared) = &self.active_export else {
                return TimelapseExportPoll::default();
            };
            let (stage, cur, total, progress, finished) = {
                let mut s = shared
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                (
                    s.stage.clone(),
                    s.current_frame as i64,
                    s.total_frames as i64,
                    s.progress,
                    s.finished.take(),
                )
            };

            let mut poll = TimelapseExportPoll::default();
            if self.export_stage != stage
                || self.export_current_frame != cur
                || self.export_total_frames != total
                || (self.export_progress - progress).abs() > 1e-4
            {
                self.export_stage = stage;
                self.export_current_frame = cur;
                self.export_total_frames = total;
                self.export_progress = progress;
                poll.changed = true;
            }

            if let Some(outcome) = finished {
                self.active_export = None;
                self.exporting = false;
                self.export_stage = TimelapseExportStage::Idle;
                poll.changed = true;
                match outcome {
                    Ok(done) => {
                        self.export_progress = 1.0;
                        self.export_status = done.export_status;
                        self.last_error.clear();
                        poll.notice = Some(done.status_notice);
                    }
                    Err(err) => {
                        self.export_progress = 0.0;
                        self.export_status.clear();
                        self.last_error = err.clone();
                        poll.notice = Some(err);
                    }
                }
            }
            poll
        }
    }

    /// 将当前文档的作画过程编码到本地应用沙盒内的临时 MP4 文件（供相册保存等平台接口消费）。
    #[cfg(not(target_family = "wasm"))]
    pub fn export_video_to_staging_file(
        &mut self,
        doc_id: &str,
        text_engine: &mut TextEngine,
    ) -> Result<PathBuf, String> {
        let staging_path = self.make_staging_mp4_path(doc_id)?;
        if let Err(err) = self.encode_video_to_path(doc_id, &staging_path, text_engine) {
            let _ = std::fs::remove_file(&staging_path);
            return Err(err);
        }
        Ok(staging_path)
    }

    /// 将当前文档的作画过程导出为标准 H.264 MP4 视频（按配置叠加图层与操作 HUD）。
    pub fn export_video(
        &mut self,
        doc_id: &str,
        raw_target_path: &str,
        text_engine: &mut TextEngine,
    ) -> Result<String, String> {
        #[cfg(target_family = "wasm")]
        {
            let normalized_target = file_io::normalize_export_path_ext(raw_target_path, "mp4");
            self.encode_video_to_path(doc_id, Path::new(&normalized_target), text_engine)?;
            self.export_status = "已导出作画过程 MP4".to_string();
            Ok(normalized_target)
        }

        #[cfg(not(target_family = "wasm"))]
        {
            // iOS/iPadOS 的 `UIDocumentPicker` 已在用户选定位置创建占位文件并仅对该精确路径授予单文件安全作用域；
            // 保持原路径不改写扩展名，避免偏离已授权目标。
            let normalized_target = if cfg!(target_os = "ios") {
                file_io::normalize_download_ext(raw_target_path, "mp4")
            } else {
                file_io::normalize_export_path_ext(raw_target_path, "mp4")
            };

            // 全原生端统一先在应用沙盒内完成 MP4 编码（避免 AVAssetWriter 在 iOS/macOS 外部 FileProvider、
            // iCloud Drive 或单文件安全作用域目录中直接删建文件触发 NSURLErrorFileDoesNotExist -1100，
            // 也防止编码中途失败污染目标文件），封包完成后再流式写入最终目标。
            let staging_path = self.make_staging_mp4_path(doc_id)?;
            if let Err(err) = self.encode_video_to_path(doc_id, &staging_path, text_engine) {
                let _ = std::fs::remove_file(&staging_path);
                return Err(err);
            }

            let deliver_res = if file_io::is_url_target(&normalized_target) {
                std::fs::read(&staging_path)
                    .map_err(|e| format!("读取临时 MP4 失败: {e}"))
                    .and_then(|mp4_bytes| {
                        file_io::write_bytes(&normalized_target, &mp4_bytes)
                            .map(|_| ())
                            .map_err(|e| format!("写入导出视频目标失败: {e}"))
                    })
            } else {
                copy_file_in_place(&staging_path, Path::new(&normalized_target))
            };
            let _ = std::fs::remove_file(&staging_path);
            if let Err(err) = deliver_res {
                self.last_error = err.clone();
                return Err(err);
            }

            self.export_status = "已导出作画过程 MP4".to_string();
            Ok(normalized_target)
        }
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

/// 纯函数：将双轨录像字节流解码、合成 HUD 并编码为 H.264 MP4，逐帧回调进度与阶段。
#[allow(clippy::too_many_arguments)]
fn encode_streams_to_mp4<F>(
    f_bytes: &[u8],
    m_bytes: &[u8],
    write_path: &Path,
    config: &TimelapseRenderConfig,
    duration_preset: &TimelapseDurationPreset,
    filter_undo: bool,
    text_engine: &mut TextEngine,
    mut on_progress: F,
) -> Result<u32, String>
where
    F: FnMut(TimelapseExportStage, u32, u32, f64),
{
    let (hdr, entries) =
        scan_frame_stream(f_bytes).map_err(|e| format!("读取过程录像流失败: {e}"))?;
    if entries.is_empty() {
        return Err("过程录像帧数为空".to_string());
    }
    let active_indices = filter_active_frame_indices(&entries, filter_undo);
    if active_indices.is_empty() {
        return Err("过滤撤回后无可导出帧".to_string());
    }

    let target_frame_indices = select_output_frame_schedule(&active_indices, duration_preset);
    let (out_w, out_h) = compute_output_dimensions(
        hdr.frame_width,
        hdr.frame_height,
        config.export_resolution.clone(),
        config.aspect_ratio.clone(),
        None,
    );

    #[cfg(not(target_family = "wasm"))]
    if let Some(parent) = write_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("无法创建视频输出目录: {e}"))?;
    }

    let total_out = target_frame_indices.len().max(1);
    on_progress(TimelapseExportStage::Encoding, 0, total_out as u32, 0.02);

    let mut writer = PlatformMp4Writer::create(write_path, out_w, out_h, EXPORT_FPS)?;

    let meta_entries = parse_meta_jsonl(m_bytes);
    let mut meta_map: HashMap<u32, Vec<&TimelapseMetaEntry>> = HashMap::new();
    for m in &meta_entries {
        meta_map.entry(m.frame_index).or_default().push(m);
    }

    // 增量顺序解码器状态（线性一遍扫完，绝不每帧从头回溯！）
    let px_len = (hdr.frame_width as usize) * (hdr.frame_height as usize) * 4;
    let mut decoded_rgba = vec![0u8; px_len];
    let mut decoded_cursor: Option<usize> = None;
    let mut hud_state = TimelapseHudFrameState::default();
    let mut meta_cursor_active_pos: usize = 0;
    let mut text_cache = HudTextCache::default();

    for (out_idx, &active_pos) in target_frame_indices.iter().enumerate() {
        let entry_idx = active_indices[active_pos];
        if decoded_cursor != Some(entry_idx) {
            let need_full_seek = match decoded_cursor {
                Some(prev)
                    if entry_idx > prev && entry_idx - prev <= KEYFRAME_INTERVAL as usize =>
                {
                    false
                }
                _ => true,
            };
            if need_full_seek {
                decoded_rgba = reconstruct_frame_rgba(f_bytes, &hdr, &entries, entry_idx)
                    .map_err(|e| format!("解码过程帧失败: {e}"))?;
            } else {
                let prev = decoded_cursor.unwrap();
                for step in (prev + 1)..=entry_idx {
                    let e = &entries[step];
                    let s = e.payload_offset as usize;
                    let end = s + e.payload_len as usize;
                    decode_frame_into(
                        e.encoding,
                        &f_bytes[s..end],
                        hdr.frame_width,
                        hdr.frame_height,
                        &mut decoded_rgba,
                    )
                    .map_err(|e| format!("增量解码过程帧失败: {e}"))?;
                }
            }
            decoded_cursor = Some(entry_idx);
        }

        while meta_cursor_active_pos <= active_pos {
            let fidx = entries[active_indices[meta_cursor_active_pos]].frame_index;
            apply_meta_for_frame(&mut hud_state, fidx, &meta_map);
            meta_cursor_active_pos += 1;
        }

        let out_rgba = compose_timelapse_output_frame(
            &decoded_rgba,
            hdr.frame_width,
            hdr.frame_height,
            out_w,
            out_h,
            config,
            &hud_state,
            text_engine,
            &mut text_cache,
        );
        if let Err(err) = writer.push_rgba_frame(&out_rgba) {
            drop(writer);
            #[cfg(not(target_family = "wasm"))]
            let _ = std::fs::remove_file(write_path);
            return Err(err);
        }
        let encoded = (out_idx + 1) as u32;
        let progress = 0.02 + (encoded as f64 / total_out as f64) * 0.94;
        on_progress(
            TimelapseExportStage::Encoding,
            encoded,
            total_out as u32,
            progress,
        );
    }

    on_progress(
        TimelapseExportStage::Muxing,
        total_out as u32,
        total_out as u32,
        0.97,
    );
    if let Err(err) = writer.finish() {
        #[cfg(not(target_family = "wasm"))]
        let _ = std::fs::remove_file(write_path);
        return Err(err);
    }

    Ok(total_out as u32)
}

/// 根据目标时长预设对有效帧序列做均匀重采样（并在末尾定格 1 秒展示成画）。
pub fn select_output_frame_schedule(
    active_indices: &[usize],
    preset: &TimelapseDurationPreset,
) -> Vec<usize> {
    let n = active_indices.len();
    if n == 0 {
        return Vec::new();
    }
    let hold_tail = EXPORT_FPS as usize; // 结尾定格 1 秒
    let target_motion_frames: usize = match preset {
        TimelapseDurationPreset::Sec15 => (15 * EXPORT_FPS as usize).saturating_sub(hold_tail),
        TimelapseDurationPreset::Sec30 => (30 * EXPORT_FPS as usize).saturating_sub(hold_tail),
        TimelapseDurationPreset::Sec60 => (60 * EXPORT_FPS as usize).saturating_sub(hold_tail),
        TimelapseDurationPreset::Full => n,
    };

    let mut schedule = Vec::with_capacity(target_motion_frames + hold_tail);
    if n == 1 {
        schedule.push(0);
    } else if matches!(preset, TimelapseDurationPreset::Full) || n <= target_motion_frames {
        // 帧数不多时保持节奏自然（每帧重复 1–3 次避免 0.5 秒一闪而过）
        let repeat = if n < 45 {
            3
        } else if n < 120 {
            2
        } else {
            1
        };
        for pos in 0..n {
            for _ in 0..repeat {
                schedule.push(pos);
            }
        }
    } else {
        for i in 0..target_motion_frames {
            let pos = ((i as f64) * ((n - 1) as f64) / ((target_motion_frames - 1).max(1) as f64))
                .round() as usize;
            schedule.push(pos.min(n - 1));
        }
    }
    let last_pos = n - 1;
    for _ in 0..hold_tail {
        schedule.push(last_pos);
    }
    schedule
}

/// 估算导出视频主体动态时长（秒），与 `select_output_frame_schedule` 保持一致，
/// 用于实时预览播放节奏与时间码显示。
fn estimated_motion_secs(filtered_frames: usize, preset: &TimelapseDurationPreset) -> f64 {
    if filtered_frames == 0 {
        return 0.0;
    }
    let hold_tail = EXPORT_FPS as usize;
    let target_motion_frames: usize = match preset {
        TimelapseDurationPreset::Sec15 => (15 * EXPORT_FPS as usize).saturating_sub(hold_tail),
        TimelapseDurationPreset::Sec30 => (30 * EXPORT_FPS as usize).saturating_sub(hold_tail),
        TimelapseDurationPreset::Sec60 => (60 * EXPORT_FPS as usize).saturating_sub(hold_tail),
        TimelapseDurationPreset::Full => filtered_frames,
    };
    let out_frames = if filtered_frames == 1 {
        1
    } else if matches!(preset, TimelapseDurationPreset::Full)
        || filtered_frames <= target_motion_frames
    {
        let repeat = if filtered_frames < 45 {
            3
        } else if filtered_frames < 120 {
            2
        } else {
            1
        };
        filtered_frames * repeat
    } else {
        target_motion_frames
    };
    out_frames as f64 / EXPORT_FPS as f64
}

fn format_mm_ss(total_secs: u32) -> String {
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

fn format_speed_label(speed: f64) -> String {
    if (speed - 0.5).abs() < 0.05 {
        "0.5×".to_string()
    } else if (speed - 2.0).abs() < 0.05 {
        "2×".to_string()
    } else if (speed - 4.0).abs() < 0.05 {
        "4×".to_string()
    } else {
        "1×".to_string()
    }
}

fn apply_predecoded_meta_for_frame(
    state: &mut TimelapseHudFrameState,
    frame_index: u32,
    meta_map: &HashMap<u32, Vec<PredecodedMetaEntry>>,
) {
    for (_, age) in &mut state.recent_actions {
        *age = age.saturating_add(1);
    }
    for layer in &mut state.layers {
        layer.change_kind = TimelapseLayerChangeKind::None;
    }

    let Some(list) = meta_map.get(&frame_index) else {
        return;
    };
    for m in list {
        if let Some(layers) = &m.layers {
            state.layers = layers.clone();
        }
        if let Some((layer_id, w, h, rgba)) = &m.thumb {
            state
                .thumbs
                .insert(layer_id.clone(), (*w, *h, rgba.clone()));
        }
        if let Some(act) = &m.action {
            if let Some((last, age)) = state.recent_actions.last_mut() {
                if !act.merge_key.is_empty() && last.merge_key == act.merge_key {
                    *last = act.clone();
                    *age = 0;
                    continue;
                }
            }
            state.recent_actions.push((act.clone(), 0));
            if state.recent_actions.len() > 3 {
                let drop_n = state.recent_actions.len() - 3;
                state.recent_actions.drain(0..drop_n);
            }
        }
    }
}

fn apply_meta_for_frame(
    state: &mut TimelapseHudFrameState,
    frame_index: u32,
    meta_map: &HashMap<u32, Vec<&TimelapseMetaEntry>>,
) {
    // 已有操作胶囊年龄 +1（用于自然渐隐），并清除上帧短暂变化高亮
    for (_, age) in &mut state.recent_actions {
        *age = age.saturating_add(1);
    }
    for layer in &mut state.layers {
        layer.change_kind = TimelapseLayerChangeKind::None;
    }

    let Some(list) = meta_map.get(&frame_index) else {
        return;
    };
    for m in list {
        if let Some(layers) = &m.layers {
            state.layers = layers.clone();
        }
        if let Some(thumb) = &m.thumb {
            if let Ok(rgba) = thumb.decode_rgba() {
                state
                    .thumbs
                    .insert(thumb.layer_id.clone(), (thumb.width, thumb.height, rgba));
            }
        }
        if let Some(act) = &m.action {
            // 高频相同 merge_key 原地刷新，避免连续画 50 笔刷屏
            if let Some((last, age)) = state.recent_actions.last_mut() {
                if !act.merge_key.is_empty() && last.merge_key == act.merge_key {
                    *last = act.clone();
                    *age = 0;
                    continue;
                }
            }
            state.recent_actions.push((act.clone(), 0));
            if state.recent_actions.len() > 3 {
                let drop_n = state.recent_actions.len() - 3;
                state.recent_actions.drain(0..drop_n);
            }
        }
    }
}

fn build_layer_snapshot_with_diff(
    doc: &LiveDocument,
    prev: &[TimelapseLayerSummary],
    force_emit: bool,
) -> (Vec<TimelapseLayerSummary>, bool) {
    let prev_map: HashMap<&str, (usize, &TimelapseLayerSummary)> = prev
        .iter()
        .enumerate()
        .map(|(i, l)| (l.id.as_str(), (i, l)))
        .collect();

    let mut changed = force_emit || doc.layers.len() != prev.len();
    let mut out = Vec::with_capacity(doc.layers.len());
    let merged_hint = prev.len() == doc.layers.len() + 1;

    for (idx, layer) in doc.layers.iter().enumerate() {
        let is_active = layer.id == doc.selected_layer_id;
        let blend_str = format!("{:?}", layer.blend_mode);
        let mut change_kind = TimelapseLayerChangeKind::None;
        if let Some(&(prev_idx, pl)) = prev_map.get(layer.id.as_str()) {
            if pl.visible != layer.visible {
                change_kind = TimelapseLayerChangeKind::Visibility;
                changed = true;
            } else if pl.blend_mode != blend_str {
                change_kind = TimelapseLayerChangeKind::BlendMode;
                changed = true;
            } else if (pl.opacity - layer.opacity as f32).abs() > 0.005 {
                change_kind = TimelapseLayerChangeKind::Opacity;
                changed = true;
            } else if pl.clipping_mask != layer.clipping_mask {
                change_kind = TimelapseLayerChangeKind::Clipping;
                changed = true;
            } else if pl.name != layer.name {
                change_kind = TimelapseLayerChangeKind::Renamed;
                changed = true;
            } else if prev_idx != idx {
                change_kind = TimelapseLayerChangeKind::Reordered;
                changed = true;
            } else if pl.is_active != is_active {
                change_kind = if is_active {
                    TimelapseLayerChangeKind::Selected
                } else {
                    TimelapseLayerChangeKind::None
                };
                changed = true;
            } else if merged_hint && is_active {
                change_kind = TimelapseLayerChangeKind::Merged;
                changed = true;
            }
        } else {
            change_kind = TimelapseLayerChangeKind::Created;
            changed = true;
        }
        out.push(TimelapseLayerSummary {
            id: layer.id.clone(),
            name: layer.name.clone(),
            visible: layer.visible,
            opacity: layer.opacity as f32,
            blend_mode: blend_str,
            clipping_mask: layer.clipping_mask,
            is_active,
            is_3d: layer.scene_3d.is_some(),
            is_text: layer.text.is_some(),
            change_kind,
        });
    }
    (out, changed)
}

fn sample_active_layer_mini_thumb(doc: &LiveDocument) -> Option<TimelapseLayerThumb> {
    let layer = doc.selected_layer()?;
    let cw = doc.width as usize;
    let ch = doc.height as usize;
    if cw == 0 || ch == 0 || layer.pixels.len() != cw * ch {
        return None;
    }
    let tw = MINI_THUMB_SIZE as usize;
    let th = MINI_THUMB_SIZE as usize;
    let mut rgba = vec![0u8; tw * th * 4];
    for y in 0..th {
        let sy = (y * ch) / th;
        let row = sy * cw;
        for x in 0..tw {
            let sx = (x * cw) / tw;
            let px = layer.pixels[row + sx];
            let off = (y * tw + x) * 4;
            rgba[off] = ((px >> 16) & 0xff) as u8;
            rgba[off + 1] = ((px >> 8) & 0xff) as u8;
            rgba[off + 2] = (px & 0xff) as u8;
            rgba[off + 3] = ((px >> 24) & 0xff) as u8;
        }
    }
    TimelapseLayerThumb::encode_rgba(layer.id.clone(), MINI_THUMB_SIZE, MINI_THUMB_SIZE, &rgba).ok()
}

#[test]
fn recording_at_original_size_preserves_alpha_and_dirty_bounds() {
    let src: Vec<u8> = (0..24).collect();
    let mut dst = vec![255; 24];
    downsample_rect_bilinear_into(&src, 3, 2, &mut dst, 3, 2, (1, 0, 2, 2));
    for i in 0..6 {
        let range = 4 * i..4 * (i + 1);
        let expected = if i % 3 == 1 {
            &src[range.clone()]
        } else {
            &[255; 4]
        };
        assert_eq!(&dst[range], expected);
    }
    downsample_rect_bilinear_into(&src, 3, 2, &mut dst, 3, 2, (0, 0, 3, 2));
    assert_eq!(src, dst);
}

#[test]
fn integer_recording_scales_match_bilinear_centres_and_rounding() {
    for (step, w, h) in [(2, 513, 515), (3, 11, 9), (4, 11, 9), (5, 11, 9)] {
        let (sw, sh) = (step * w, step * h);
        let src: Vec<u8> = (0..sw * sh * 4)
            .map(|n: u32| (n.wrapping_mul(1664525).wrapping_add(1013904223) >> 24) as u8)
            .collect();
        for rect in [
            (0, 0, w, h),
            (2, 1, w - 2, h - 1),
            (w - 1, h - 1, w, h),
            (4, 1, 4, h),
        ] {
            let mut dst = vec![197; (w * h * 4) as usize];
            downsample_rect_bilinear_into(&src, sw, sh, &mut dst, w, h, rect);
            let mut expected = vec![197; dst.len()];
            for y in rect.1..rect.3 {
                for x in rect.0..rect.2 {
                    let centre = |v| (v as f32 + 0.5) * step as f32 - 0.5;
                    let (u, v) = (centre(x), centre(y));
                    for c in 0..4 {
                        let sample = |x: f32, y: f32| {
                            src[((y as u32 * sw + x as u32) * 4 + c) as usize] as f32
                        };
                        let top = sample(u.floor(), v.floor()) + sample(u.ceil(), v.floor());
                        let bottom = sample(u.floor(), v.ceil()) + sample(u.ceil(), v.ceil());
                        expected[((y * w + x) * 4 + c) as usize] =
                            ((top + bottom) * 0.25).round() as u8;
                    }
                }
            }
            assert!(dst == expected, "scale {step}, rect {rect:?}");
        }
    }
}

fn downsample_rect_bilinear_into(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst_rgba: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    rect: (u32, u32, u32, u32),
) {
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let (rx0, ry0, rx1, ry1) = rect;
    // The default recording and canvas are both 1920×1080. An identity
    // transform preserves every byte, including partially transparent pixels.
    if sw == dw && sh == dh {
        if rect == (0, 0, dst_w, dst_h) {
            dst_rgba.copy_from_slice(src_rgba);
        } else {
            copy_rect_rgba(
                src_rgba,
                dst_rgba,
                dst_w,
                rx0,
                ry0,
                rx1.min(dst_w),
                ry1.min(dst_h),
            );
        }
        return;
    }
    // An integer scale maps the output centre either to an exact texel
    // (odd) or to four equally weighted samples (even). Round each RGBA
    // channel only once, just as in the floating-point path below.
    if dw > 0
        && dh > 0
        && sw > 0
        && sh > 0
        && sw.is_multiple_of(dw)
        && sh.is_multiple_of(dh)
        && sw / dw == sh / dh
    {
        let step = sw / dw;
        let (x0, x1) = (rx0 as usize, (rx1 as usize).min(dw));
        let (y0, y1) = (ry0 as usize, (ry1 as usize).min(dh));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let sample_row = |(offset, dst): (usize, &mut [u8])| {
            let centre_y = (offset + y0) * step + step / 2;
            let dst = &mut dst[x0 * 4..x1 * 4];
            if step % 2 != 0 {
                let start = (centre_y * sw + x0 * step) * 4;
                let span = &src_rgba[start..start + dst.len() * step];
                let middle = step / 2 * 4;
                for (out, block) in dst.chunks_exact_mut(4).zip(span.chunks_exact(step * 4)) {
                    out.copy_from_slice(&block[middle..middle + 4]);
                }
                return;
            }
            let y = centre_y - 1;
            let src_start = (y * sw + x0 * step) * 4;
            let src_end = (y * sw + x1 * step) * 4;
            let top = &src_rgba[src_start..src_end];
            let bottom = &src_rgba[src_start + sw * 4..src_end + sw * 4];
            let pair = (step / 2 - 1) * 4;
            for ((out, a), b) in dst
                .chunks_exact_mut(4)
                .zip(top.chunks_exact(step * 4))
                .zip(bottom.chunks_exact(step * 4))
            {
                let a = &a[pair..pair + 8];
                let b = &b[pair..pair + 8];
                for c in 0..4 {
                    let sum = a[c] as u16 + a[c + 4] as u16 + b[c] as u16 + b[c + 4] as u16;
                    out[c] = ((sum + 2) / 4) as u8;
                }
            }
        };
        let rows = &mut dst_rgba[y0 * dw * 4..y1 * dw * 4];
        #[cfg(not(target_family = "wasm"))]
        if (x1 - x0) * (y1 - y0) >= 256 * 1024 {
            use rayon::prelude::*;
            rows.par_chunks_exact_mut(dw * 4)
                .enumerate()
                .with_min_len(((y1 - y0) / 4).max(1))
                .for_each(sample_row);
            return;
        }
        rows.chunks_exact_mut(dw * 4)
            .enumerate()
            .for_each(sample_row);
        return;
    }

    let x_ratio = sw as f32 / dw as f32;
    let y_ratio = sh as f32 / dh as f32;

    for y in (ry0 as usize)..(ry1 as usize).min(dh) {
        let fy = ((y as f32 + 0.5) * y_ratio - 0.5).clamp(0.0, (sh - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy - y0 as f32;
        let wy0 = 1.0 - wy;
        for x in (rx0 as usize)..(rx1 as usize).min(dw) {
            let fx = ((x as f32 + 0.5) * x_ratio - 0.5).clamp(0.0, (sw - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = fx - x0 as f32;
            let wx0 = 1.0 - wx;
            let i00 = (y0 * sw + x0) * 4;
            let i10 = (y0 * sw + x1) * 4;
            let i01 = (y1 * sw + x0) * 4;
            let i11 = (y1 * sw + x1) * 4;
            let doff = (y * dw + x) * 4;
            for c in 0..4 {
                let top = src_rgba[i00 + c] as f32 * wx0 + src_rgba[i10 + c] as f32 * wx;
                let bot = src_rgba[i01 + c] as f32 * wx0 + src_rgba[i11 + c] as f32 * wx;
                dst_rgba[doff + c] = (top * wy0 + bot * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn advance_reference(
    current: &[u8],
    previous: &mut [u8],
    width: u32,
    dirty: Option<(u32, u32, u32, u32)>,
) {
    if let Some((x0, y0, x1, y1)) = dirty {
        copy_rect_rgba(current, previous, width, x0, y0, x1, y1);
    } else {
        previous.copy_from_slice(current);
    }
}

fn copy_rect_rgba(src: &[u8], dst: &mut [u8], stride_w: u32, x0: u32, y0: u32, x1: u32, y1: u32) {
    let w = stride_w as usize;
    let row_bytes = (x1.saturating_sub(x0) as usize) * 4;
    if row_bytes == 0 {
        return;
    }
    for y in y0..y1 {
        let off = ((y as usize) * w + (x0 as usize)) * 4;
        dst[off..off + row_bytes].copy_from_slice(&src[off..off + row_bytes]);
    }
}

fn format_byte_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// 根据常见工具生成简洁的操作 HUD 事件。
pub fn make_tool_action_event(
    tool_label: &str,
    brush_name: Option<&str>,
    size_px: Option<f64>,
    color_argb: Option<u32>,
    merge_key: &str,
) -> TimelapseActionEvent {
    let title = match brush_name {
        Some(bn) if !bn.is_empty() && bn != tool_label => format!("{tool_label} · {bn}"),
        _ => tool_label.to_string(),
    };
    let detail = size_px
        .map(|s| format!("{:.0} px", s.max(1.0)))
        .unwrap_or_default();
    TimelapseActionEvent {
        category: TimelapseActionCategory::Tool,
        title,
        detail,
        color_argb,
        merge_key: merge_key.to_string(),
    }
}

pub fn make_simple_action_event(
    category: TimelapseActionCategory,
    title: impl Into<String>,
    detail: impl Into<String>,
    merge_key: impl Into<String>,
) -> TimelapseActionEvent {
    TimelapseActionEvent {
        category,
        title: title.into(),
        detail: detail.into(),
        color_argb: None,
        merge_key: merge_key.into(),
    }
}

/// 将应用沙盒内编码好的临时 MP4 流式写入最终本地路径（原地截断覆写，不先删除目标文件，
/// 以兼容 iOS/iPadOS `UIDocumentPicker` 单文件安全作用域与外部 FileProvider 占位项，
/// 同时避免整文件读入内存导致移动端内存峰值过大）。
#[cfg(not(target_family = "wasm"))]
fn copy_file_in_place(src: &Path, dst: &Path) -> Result<(), String> {
    use std::io::{ErrorKind, Write};

    let mut reader = std::fs::File::open(src).map_err(|e| format!("打开临时 MP4 失败: {e}"))?;
    let open_dst = || {
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(dst)
    };
    let mut writer = match open_dst() {
        Ok(f) => f,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            if let Some(parent) = dst.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("无法创建视频导出目录: {e}"))?;
            }
            open_dst().map_err(|e| format!("写入导出视频目标失败: {e}"))?
        }
        Err(err) => return Err(format!("写入导出视频目标失败: {err}")),
    };
    std::io::copy(&mut reader, &mut writer).map_err(|e| format!("写入导出视频内容失败: {e}"))?;
    writer
        .flush()
        .map_err(|e| format!("刷新导出视频数据失败: {e}"))?;
    Ok(())
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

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
