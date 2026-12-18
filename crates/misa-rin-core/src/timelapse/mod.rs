//! MisaRin2 双轨作画过程录制（Timelapse）核心运行时。
//!
//! 职责：
//! 1. **轨道 1（视频帧流 `frames.mrtl`）**：基于常驻低分双缓冲（恒定 $O(1)$ 内存）+ 脏矩形增量下采样
//!    + 64×64 瓦片增量编码 + 笔中按距离采帧（流畅笔画生长），追加写入本地缓存目录 / Web OPFS；
//! 2. **轨道 2（元数据流 `meta.mrmeta`）**：记录图层增删/剪贴/混合模式/不透明度/合并变化、
//!    活跃层 `32×32` 压缩缩略图与角落操作提示事件；
//! 3. **实时预览与全六端 MP4 导出**：支持自动过滤撤回废帧、随机拖动进度条实时预览 HUD 效果，
//!    并经由各平台原生硬件编码器输出标准 H.264 MP4。

pub mod encoder;
pub mod hud;
pub mod web_host;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use misa_rin_creative::text_engine::TextEngine;
use misa_rin_formats::timelapse::{
    append_encoded_frame, decode_frame_into, encode_delta_tiles_zlib, encode_full_frame_zlib,
    encode_meta_entry_line, filter_active_frame_indices, parse_meta_jsonl, reconstruct_frame_rgba,
    scan_frame_stream, TimelapseActionCategory, TimelapseActionEvent, TimelapseEmbeddedBundle,
    TimelapseFrameEncoding, TimelapseFrameIndexEntry, TimelapseLayerChangeKind,
    TimelapseLayerSummary, TimelapseLayerThumb, TimelapseMetaEntry, TimelapseResolutionPreset,
    TimelapseStreamHeader, TIMELAPSE_FORMAT_VERSION, TL_FLAG_KEYFRAME, TL_FLAG_MID_STROKE,
    TL_FLAG_REDO, TL_FLAG_UNDO,
};
use bern::media::MediaSource;
use misa_rin_protocol::misarin::{
    TimelapseActionHudPosition, TimelapseAspectRatio, TimelapseDurationPreset,
    TimelapseLayerHudLayout, TimelapseLayerHudPosition, TimelapseLayerHudScope,
    TimelapseResolution, TimelapseState,
};

use crate::document::LiveDocument;
use crate::{file_io, mem_images};

use self::encoder::PlatformMp4Writer;
use self::hud::{
    compose_timelapse_output_frame, compute_output_dimensions, HudTextCache,
    TimelapseHudFrameState, TimelapseRenderConfig,
};

const KEYFRAME_INTERVAL: u32 = 60;
const MAX_TIMELAPSE_FRAMES: usize = 4800;
const EXPORT_FPS: u32 = 30;
const MINI_THUMB_SIZE: u16 = 32;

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
    last_mid_stroke_ms: f64,
    accum_stroke_dist_px: f64,
    last_stroke_pos: Option<(f64, f64)>,
}

/// 全局作画过程录制与预览/导出运行时，挂在 `CoreState` 内。
pub struct TimelapseRuntime {
    pub cache_root: PathBuf,
    pub docs: HashMap<String, DocTimelapseMeta>,
    active_buf: Option<ActiveCaptureBuffer>,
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

    // 实时预览状态
    pub preview_playing: bool,
    pub preview_frame_pos: i64,
    pub preview_progress: f64,
    pub preview_url: MediaSource,
    pub preview_revision: i64,
    pub exporting: bool,
    pub export_progress: f64,
    pub export_status: String,
    pub last_error: String,
    /// 记录最后一次预览帧时间戳用于定时步进播放。
    pub last_preview_tick_ms: f64,
}

impl TimelapseRuntime {
    pub fn new(user_data_dir: &Path, default_res: TimelapseResolution) -> Self {
        web_host::install_web_timelapse_host();
        Self {
            cache_root: user_data_dir.join("timelapse"),
            docs: HashMap::new(),
            active_buf: None,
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
            preview_playing: false,
            preview_frame_pos: 0,
            preview_progress: 1.0,
            preview_url: MediaSource::new(""),
            preview_revision: 0,
            exporting: false,
            export_progress: 0.0,
            export_status: String::new(),
            last_error: String::new(),
            last_preview_tick_ms: 0.0,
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
        let mut meta = DocTimelapseMeta::new(default_auto_record, default_res, default_embed_in_rin);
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
            self.active_buf = None;
        }
        self.preview_playing = false;
    }

    /// 清除指定文档已录制的全部过程帧与元数据。
    pub fn clear_doc(&mut self, doc_id: &str) {
        if self.active_buf.as_ref().is_some_and(|b| b.doc_id == doc_id) {
            self.active_buf = None;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let _ = std::fs::remove_dir_all(self.doc_dir(doc_id));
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
        let enabled = self
            .docs
            .get(&doc_id)
            .is_some_and(|m| m.recording_enabled);
        if !enabled {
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
                dirty_rect_hint,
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
        let enabled = self
            .docs
            .get(&doc_id)
            .is_some_and(|m| m.recording_enabled);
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

        // 1. 准备或切换当前文档的常驻低分双缓冲（若原流画布尺寸变更或首次录制则重建）
        let need_init_buf = match self.active_buf.as_ref() {
            Some(b) => b.doc_id != doc_id || b.canvas_width != cw || b.canvas_height != ch,
            None => true,
        };
        if need_init_buf {
            self.load_or_init_active_buffer(&doc_id, target_fw, target_fh, cw, ch);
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
        let is_full_update = is_first_frame || dirty_rect_hint.is_none();

        let scaled_dirty = if is_full_update {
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

        let (actual_flags, encoding, payload) = if force_keyframe {
            let Ok(p) = encode_full_frame_zlib(&buf.curr_rgba) else {
                return;
            };
            (flags | TL_FLAG_KEYFRAME, TimelapseFrameEncoding::FullZlibRgba, p)
        } else {
            match encode_delta_tiles_zlib(&buf.prev_rgba, &buf.curr_rgba, fw, fh, scaled_dirty) {
                Ok((0, _)) if (flags & (TL_FLAG_UNDO | TL_FLAG_REDO)) == 0 && action.is_none() => {
                    // 画面像素无任何可见变化且非结构事件，跳过空帧节省空间
                    return;
                }
                Ok((_cnt, p)) => (flags, TimelapseFrameEncoding::DeltaTilesZlib, p),
                Err(_) => return,
            }
        };

        let mut frame_chunk = Vec::with_capacity(32 + payload.len());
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

        // 更新双缓冲（仅复制脏区或整帧）
        if let Some((fx0, fy0, fx1, fy1)) = scaled_dirty {
            copy_rect_rgba(&buf.curr_rgba, &mut buf.prev_rgba, fw, fx0, fy0, fx1, fy1);
        } else {
            buf.prev_rgba.copy_from_slice(&buf.curr_rgba);
        }
        buf.next_frame_index += 1;
        buf.frames_since_keyframe = if force_keyframe { 1 } else { buf.frames_since_keyframe + 1 };

        // 2. 构建轨道 2 元数据（图层变化 diff + 32×32 活跃层缩略图 + 操作 HUD）
        let prev_layers = self
            .docs
            .get(&doc_id)
            .map(|m| m.last_layers.clone())
            .unwrap_or_default();
        let (curr_layers, layers_changed) = build_layer_snapshot_with_diff(doc, &prev_layers, is_first_frame);
        let thumb = if include_active_layer_thumb || is_first_frame {
            sample_active_layer_mini_thumb(doc)
        } else {
            None
        };
        let meta_entry = if layers_changed || thumb.is_some() || action.is_some() || is_first_frame {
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

        let added_bytes = self.append_raw_streams(&doc_id, header_prefix.as_ref(), &frame_chunk, meta_line.as_deref());

        let exact_filtered_after_undo = if (actual_flags & TL_FLAG_UNDO) != 0 && self.filter_undo {
            self.read_raw_streams(&doc_id)
                .and_then(|(f_bytes, _)| scan_frame_stream(&f_bytes).ok())
                .map(|(_hdr, entries)| {
                    filter_active_frame_indices(&entries, self.filter_undo).len() as u32
                })
        } else {
            None
        };

        if let Some(dmeta) = self.docs.get_mut(&doc_id) {
            dmeta.total_frames = frame_index + 1;
            if let Some(exact) = exact_filtered_after_undo {
                dmeta.filtered_frames = exact;
            } else if !self.filter_undo {
                dmeta.filtered_frames = dmeta.total_frames;
            } else if (actual_flags & TL_FLAG_UNDO) == 0 {
                dmeta.filtered_frames = dmeta.filtered_frames.saturating_add(1);
            }
            dmeta.storage_bytes = dmeta.storage_bytes.saturating_add(added_bytes);
            if layers_changed || is_first_frame {
                dmeta.last_layers = curr_layers;
            }
            dmeta.initialized = true;
        }

        // 超过帧预算上限时自动做一次 2:1 抽稀压缩，控死 50 小时大作体积
        if frame_index as usize >= MAX_TIMELAPSE_FRAMES {
            self.compact_stream_if_needed(&doc_id);
        }
    }

    fn load_or_init_active_buffer(
        &mut self,
        doc_id: &str,
        target_fw: u32,
        target_fh: u32,
        cw: u32,
        ch: u32,
    ) {
        // 尝试从已有缓存流恢复最后一帧，实现无缝跨会话断点续录
        if let Some((f_bytes, _)) = self.read_raw_streams(doc_id) {
            if let Ok((hdr, entries)) = scan_frame_stream(&f_bytes) {
                if !entries.is_empty() && hdr.canvas_width == cw && hdr.canvas_height == ch {
                    if let Ok(last_rgba) =
                        reconstruct_frame_rgba(&f_bytes, &hdr, &entries, entries.len() - 1)
                    {
                        let mut since_kf = 0u32;
                        for e in entries.iter().rev() {
                            since_kf += 1;
                            if e.encoding == TimelapseFrameEncoding::FullZlibRgba {
                                break;
                            }
                        }
                        self.active_buf = Some(ActiveCaptureBuffer {
                            doc_id: doc_id.to_string(),
                            frame_width: hdr.frame_width,
                            frame_height: hdr.frame_height,
                            canvas_width: cw,
                            canvas_height: ch,
                            prev_rgba: last_rgba.clone(),
                            curr_rgba: last_rgba,
                            frames_since_keyframe: since_kf,
                            next_frame_index: entries.last().map_or(0, |e| e.frame_index + 1),
                            last_mid_stroke_ms: 0.0,
                            accum_stroke_dist_px: 0.0,
                            last_stroke_pos: None,
                        });
                        return;
                    }
                }
            }
        }

        // 新建空白录制流（若此前存在不同尺寸的旧缓存则清理重建）
        #[cfg(not(target_family = "wasm"))]
        {
            let _ = std::fs::remove_dir_all(self.doc_dir(doc_id));
        }
        #[cfg(target_family = "wasm")]
        {
            self.mem_streams.remove(doc_id);
        }
        let byte_len = (target_fw as usize) * (target_fh as usize) * 4;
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
            last_mid_stroke_ms: 0.0,
            accum_stroke_dist_px: 0.0,
            last_stroke_pos: None,
        });
    }

    fn compact_stream_if_needed(&mut self, doc_id: &str) {
        let Some((f_bytes, m_bytes)) = self.read_raw_streams(doc_id) else {
            return;
        };
        let Ok((hdr, entries)) = scan_frame_stream(&f_bytes) else {
            return;
        };
        if entries.len() < MAX_TIMELAPSE_FRAMES {
            return;
        }
        let meta_entries = parse_meta_jsonl(&m_bytes);
        let mut meta_by_idx: HashMap<u32, TimelapseMetaEntry> = HashMap::new();
        for m in meta_entries {
            meta_by_idx.insert(m.frame_index, m);
        }

        let mut new_frames = Vec::with_capacity(f_bytes.len() / 2);
        new_frames.extend_from_slice(&hdr.encode());
        let mut new_meta = Vec::with_capacity(m_bytes.len());

        let px_len = (hdr.frame_width as usize) * (hdr.frame_height as usize) * 4;
        let mut cur_rgba = vec![0u8; px_len];
        let mut prev_kept = vec![0u8; px_len];
        let mut new_idx = 0u32;
        let mut since_kf = 0u32;

        for (i, e) in entries.iter().enumerate() {
            let start = e.payload_offset as usize;
            let end = start + e.payload_len as usize;
            if decode_frame_into(
                e.encoding,
                &f_bytes[start..end],
                hdr.frame_width,
                hdr.frame_height,
                &mut cur_rgba,
            )
            .is_err()
            {
                break;
            }
            // 2:1 抽稀：始终保留首尾帧与偶数帧，优先跳过奇数中间笔触帧
            let is_mid = (e.flags & TL_FLAG_MID_STROKE) != 0;
            let keep = i == 0 || i + 1 == entries.len() || (!is_mid && i % 2 == 0) || (i % 4 == 0);
            if !keep {
                continue;
            }
            let force_kf = new_idx == 0 || since_kf >= KEYFRAME_INTERVAL;
            let (enc, payload, fl) = if force_kf {
                let Ok(p) = encode_full_frame_zlib(&cur_rgba) else {
                    break;
                };
                (TimelapseFrameEncoding::FullZlibRgba, p, e.flags | TL_FLAG_KEYFRAME)
            } else {
                let Ok((_, p)) = encode_delta_tiles_zlib(
                    &prev_kept,
                    &cur_rgba,
                    hdr.frame_width,
                    hdr.frame_height,
                    None,
                ) else {
                    break;
                };
                (TimelapseFrameEncoding::DeltaTilesZlib, p, e.flags & !TL_FLAG_KEYFRAME)
            };
            let _ = append_encoded_frame(
                &mut new_frames,
                new_idx,
                e.timestamp_ms,
                e.history_rev,
                fl,
                enc,
                &payload,
            );
            if let Some(mut m) = meta_by_idx.remove(&e.frame_index) {
                m.frame_index = new_idx;
                if let Ok(line) = encode_meta_entry_line(&m) {
                    new_meta.extend_from_slice(&line);
                }
            }
            prev_kept.copy_from_slice(&cur_rgba);
            new_idx += 1;
            since_kf = if force_kf { 1 } else { since_kf + 1 };
        }

        self.replace_raw_streams(doc_id, &new_frames, &new_meta);
        if let Some(buf) = self.active_buf.as_mut() {
            if buf.doc_id == doc_id {
                buf.prev_rgba.copy_from_slice(&cur_rgba);
                buf.curr_rgba.copy_from_slice(&cur_rgba);
                buf.next_frame_index = new_idx;
                buf.frames_since_keyframe = since_kf;
            }
        }
        if let Some(dmeta) = self.docs.get_mut(doc_id) {
            dmeta.total_frames = new_idx;
            dmeta.storage_bytes = (new_frames.len() + new_meta.len()) as u64;
        }
    }

    fn read_raw_streams(&self, doc_id: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        #[cfg(not(target_family = "wasm"))]
        {
            let f_bytes = std::fs::read(self.frames_path(doc_id)).ok()?;
            let m_bytes = std::fs::read(self.meta_path(doc_id)).unwrap_or_default();
            Some((f_bytes, m_bytes))
        }
        #[cfg(target_family = "wasm")]
        {
            self.mem_streams.get(doc_id).cloned()
        }
    }

    fn append_raw_streams(
        &mut self,
        doc_id: &str,
        header_prefix: Option<&[u8; 24]>,
        frame_chunk: &[u8],
        meta_line: Option<&[u8]>,
    ) -> u64 {
        let mut added = 0u64;
        #[cfg(not(target_family = "wasm"))]
        {
            use std::fs::OpenOptions;
            use std::io::Write;
            let dir = self.doc_dir(doc_id);
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(mut f) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.frames_path(doc_id))
            {
                if let Some(hdr) = header_prefix {
                    if f.write_all(hdr).is_ok() {
                        added += hdr.len() as u64;
                    }
                }
                if f.write_all(frame_chunk).is_ok() {
                    added += frame_chunk.len() as u64;
                }
            }
            if let Some(ml) = meta_line {
                if let Ok(mut mf) = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(self.meta_path(doc_id))
                {
                    if mf.write_all(ml).is_ok() {
                        added += ml.len() as u64;
                    }
                }
            }
        }
        #[cfg(target_family = "wasm")]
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
    }

    /// 刷新实时预览帧（叠加当前配置的图层 HUD、操作提示 HUD 与画幅构图）并发布到 `mem_images`。
    pub fn refresh_preview_frame(&mut self, doc_id: &str, text_engine: &mut TextEngine) {
        let Some((f_bytes, m_bytes)) = self.read_raw_streams(doc_id) else {
            self.preview_url = MediaSource::new("");
            self.preview_frame_pos = 0;
            return;
        };
        let Ok((hdr, entries)) = scan_frame_stream(&f_bytes) else {
            return;
        };
        if entries.is_empty() {
            return;
        }
        let active_indices = filter_active_frame_indices(&entries, self.filter_undo);
        if let Some(dm) = self.docs.get_mut(doc_id) {
            dm.total_frames = entries.len() as u32;
            dm.filtered_frames = active_indices.len() as u32;
            dm.storage_bytes = (f_bytes.len() + m_bytes.len()) as u64;
        }
        if active_indices.is_empty() {
            return;
        }

        let progress = self.preview_progress.clamp(0.0, 1.0);
        let pos = ((progress * (active_indices.len().saturating_sub(1) as f64)).round() as usize)
            .min(active_indices.len() - 1);
        self.preview_frame_pos = pos as i64;
        let target_entry_idx = active_indices[pos];

        let Ok(src_rgba) = reconstruct_frame_rgba(&f_bytes, &hdr, &entries, target_entry_idx)
        else {
            return;
        };

        let meta_entries = parse_meta_jsonl(&m_bytes);
        let hud_state = rebuild_hud_state_at(&entries, &active_indices[..=pos], &meta_entries);
        let config = self.render_config();
        let (out_w, out_h) = compute_output_dimensions(
            hdr.frame_width,
            hdr.frame_height,
            config.export_resolution.clone(),
            config.aspect_ratio.clone(),
            Some(960),
        );
        let mut text_cache = HudTextCache::default();
        let out_rgba = compose_timelapse_output_frame(
            &src_rgba,
            hdr.frame_width,
            hdr.frame_height,
            out_w,
            out_h,
            &config,
            &hud_state,
            text_engine,
            &mut text_cache,
        );
        self.preview_url = mem_images::put_rgba("timelapse_preview", &out_rgba, out_w, out_h);
        self.preview_revision = self.preview_revision.saturating_add(1);
    }

    /// 预览播放器时钟步进（约 12–15 fps 预览，不卡 UI）。
    pub fn tick_preview_playback(
        &mut self,
        doc_id: &str,
        now_ms: f64,
        text_engine: &mut TextEngine,
    ) -> bool {
        if !self.preview_playing {
            return false;
        }
        if (now_ms - self.last_preview_tick_ms).abs() < 66.0 {
            return false;
        }
        self.last_preview_tick_ms = now_ms;
        let filtered = self
            .docs
            .get(doc_id)
            .map(|m| m.filtered_frames as usize)
            .unwrap_or(0);
        if filtered <= 1 {
            self.preview_playing = false;
            return false;
        }
        let step = (1.0 / (filtered.min(180) as f64)).max(1.0 / (filtered as f64));
        let mut next = self.preview_progress + step;
        if next > 1.0001 {
            next = 0.0;
        }
        self.preview_progress = next.clamp(0.0, 1.0);
        self.refresh_preview_frame(doc_id, text_engine);
        true
    }

    /// 将当前文档的作画过程导出为标准 H.264 MP4 视频（按配置叠加图层与操作 HUD）。
    pub fn export_video(
        &mut self,
        doc_id: &str,
        raw_target_path: &str,
        text_engine: &mut TextEngine,
    ) -> Result<String, String> {
        let Some((f_bytes, m_bytes)) = self.read_raw_streams(doc_id) else {
            return Err("当前画布暂无可导出的作画过程录像".to_string());
        };
        let (hdr, entries) =
            scan_frame_stream(&f_bytes).map_err(|e| format!("读取过程录像流失败: {e}"))?;
        if entries.is_empty() {
            return Err("过程录像帧数为空".to_string());
        }
        let active_indices = filter_active_frame_indices(&entries, self.filter_undo);
        if active_indices.is_empty() {
            return Err("过滤撤回后无可导出帧".to_string());
        }

        let target_frame_indices = select_output_frame_schedule(&active_indices, &self.duration_preset);
        let config = self.render_config();
        let (out_w, out_h) = compute_output_dimensions(
            hdr.frame_width,
            hdr.frame_height,
            config.export_resolution.clone(),
            config.aspect_ratio.clone(),
            None,
        );

        let normalized_target = file_io::normalize_export_path_ext(raw_target_path, "mp4");
        let use_url_bridge = file_io::is_url_target(&normalized_target);
        let write_path: PathBuf = if cfg!(target_family = "wasm") {
            PathBuf::from(&normalized_target)
        } else if use_url_bridge {
            #[cfg(not(target_family = "wasm"))]
            let _ = std::fs::create_dir_all(&self.cache_root);
            self.cache_root
                .join(format!("export_tmp_{}.mp4", Self::safe_doc_key(doc_id)))
        } else {
            PathBuf::from(&normalized_target)
        };

        self.exporting = true;
        self.export_progress = 0.0;
        self.export_status = "正在编码作画过程视频…".to_string();
        self.last_error.clear();

        let mut writer = match PlatformMp4Writer::create(&write_path, out_w, out_h, EXPORT_FPS) {
            Ok(w) => w,
            Err(err) => {
                self.exporting = false;
                self.last_error = err.clone();
                return Err(err);
            }
        };

        let meta_entries = parse_meta_jsonl(&m_bytes);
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

        let total_out = target_frame_indices.len().max(1);
        for (out_idx, &active_pos) in target_frame_indices.iter().enumerate() {
            let entry_idx = active_indices[active_pos];
            // 推进源像素帧
            if decoded_cursor != Some(entry_idx) {
                let need_full_seek = match decoded_cursor {
                    Some(prev) if entry_idx > prev && entry_idx - prev <= KEYFRAME_INTERVAL as usize => {
                        false
                    }
                    _ => true,
                };
                if need_full_seek {
                    decoded_rgba = reconstruct_frame_rgba(&f_bytes, &hdr, &entries, entry_idx)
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

            // 推进 HUD 元数据状态到 active_pos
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
                &config,
                &hud_state,
                text_engine,
                &mut text_cache,
            );
            if let Err(err) = writer.push_rgba_frame(&out_rgba) {
                self.exporting = false;
                self.last_error = err.clone();
                return Err(err);
            }
            self.export_progress = (out_idx + 1) as f64 / total_out as f64;
        }

        if let Err(err) = writer.finish() {
            self.exporting = false;
            self.last_error = err.clone();
            return Err(err);
        }

        // 若目标为 Bern URL 句柄（如 iOS/Android SAF 句柄），将编好的临时 MP4 转写到目标句柄
        #[cfg(not(target_family = "wasm"))]
        if use_url_bridge {
            let mp4_bytes = std::fs::read(&write_path)
                .map_err(|e| format!("读取临时 MP4 失败: {e}"))?;
            let _ = std::fs::remove_file(&write_path);
            file_io::write_bytes(&normalized_target, &mp4_bytes)
                .map_err(|e| format!("写入导出视频目标失败: {e}"))?;
        }

        self.exporting = false;
        self.export_progress = 1.0;
        self.export_status = "已导出作画过程 MP4".to_string();
        Ok(normalized_target)
    }

    pub fn to_protocol_state(&self, doc_id: &str) -> TimelapseState {
        let meta = self.docs.get(doc_id);
        let bytes = meta.map_or(0, |m| m.storage_bytes);
        TimelapseState {
            recording_enabled: meta.map_or(true, |m| m.recording_enabled),
            record_resolution: meta
                .map(|m| m.record_resolution.clone())
                .unwrap_or(self.export_resolution.clone()),
            embed_in_rin: meta.map_or(false, |m| m.embed_in_rin),
            total_frames: meta.map_or(0, |m| m.total_frames as i64),
            filtered_frames: meta.map_or(0, |m| m.filtered_frames as i64),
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
            preview_url: self.preview_url.clone(),
            preview_revision: self.preview_revision,
            exporting: self.exporting,
            export_progress: self.export_progress,
            export_status: self.export_status.clone(),
            last_error: self.last_error.clone(),
        }
    }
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

fn rebuild_hud_state_at(
    entries: &[TimelapseFrameIndexEntry],
    active_prefix: &[usize],
    meta_entries: &[TimelapseMetaEntry],
) -> TimelapseHudFrameState {
    let mut meta_map: HashMap<u32, Vec<&TimelapseMetaEntry>> = HashMap::new();
    for m in meta_entries {
        meta_map.entry(m.frame_index).or_default().push(m);
    }
    let mut state = TimelapseHudFrameState::default();
    for &entry_idx in active_prefix {
        let fidx = entries[entry_idx].frame_index;
        apply_meta_for_frame(&mut state, fidx, &meta_map);
    }
    state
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
