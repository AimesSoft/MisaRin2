//! 实时预览会话缓存、增量解码与逐帧/定时播放控制。

use std::collections::{HashMap, VecDeque};

use bern::media::MediaSource;
use misa_rin_creative::text_engine::TextEngine;
use misa_rin_formats::timelapse::{
    TL_FLAG_KEYFRAME, TimelapseActionEvent, TimelapseFrameEncoding, TimelapseFrameIndexEntry,
    TimelapseLayerChangeKind, TimelapseLayerSummary, TimelapseStreamHeader, decode_frame_into,
    filter_active_frame_indices, parse_meta_jsonl, scan_frame_stream,
};

use crate::mem_images;

use super::export::estimated_motion_secs;
use super::hud::{
    HudTextCache, TimelapseHudFrameState, TimelapseRenderConfig, compose_timelapse_output_frame,
    compute_output_dimensions,
};
use super::{
    MAX_CACHED_KEYFRAMES, MAX_RECENT_DECODED_FRAMES, PREVIEW_MAX_EDGE, PREVIEW_MIN_TICK_MS,
    TimelapseRuntime,
};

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
pub(super) struct PreviewSessionCache {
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
    pub(super) text_cache: HudTextCache,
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


impl TimelapseRuntime {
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

}

pub(super) fn format_mm_ss(total_secs: u32) -> String {
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

pub(super) fn format_speed_label(speed: f64) -> String {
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

