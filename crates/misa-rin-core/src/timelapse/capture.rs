//! 作画过程录制采帧、脏矩形下采样与图层元数据差分。

use std::collections::HashMap;

use misa_rin_formats::timelapse::{
    TIMELAPSE_FORMAT_VERSION, TIMELAPSE_TILE_SIZE, TL_FLAG_KEYFRAME, TL_FLAG_MID_STROKE,
    TL_FLAG_REDO, TL_FLAG_UNDO, TimelapseActionCategory, TimelapseActionEvent,
    TimelapseFrameEncoding, TimelapseHistory, TimelapseLayerChangeKind, TimelapseLayerSummary,
    TimelapseLayerThumb, TimelapseMetaEntry, TimelapseResolutionPreset, TimelapseStreamHeader,
    collect_delta_tiles, encode_meta_entry_line, reconstruct_frame_rgba, scan_frame_stream,
};
use misa_rin_protocol::misarin::TimelapseResolution;

use crate::document::LiveDocument;

#[cfg(not(target_family = "wasm"))]
use super::recorder;
#[cfg(target_family = "wasm")]
use misa_rin_formats::timelapse::{append_encoded_frame, encode_full_frame_zlib};

use super::{
    ActiveCaptureBuffer, KEYFRAME_INTERVAL, MID_STROKE_MIN_INTERVAL_MS,
    MINI_THUMB_SIZE, TimelapseRuntime, compact, resolution_from_protocol,
};
#[cfg(target_family = "wasm")]
use super::MAX_TIMELAPSE_FRAMES;

impl TimelapseRuntime {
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

    pub(super) fn capture_frame_internal(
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
    pub(super) fn complete_frame(&mut self, result: recorder::Completion) {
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
    pub(super) fn finish_recording_writes(&mut self, flush: bool) {
        while let Some(done) = self.recorder.as_mut().and_then(|r| r.finish(flush)) {
            self.complete_frame(done);
        }
    }

    pub(super) fn close_recorder(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        {
            self.finish_recording_writes(true);
            if let Some(result) = self.recorder.take().and_then(|mut writer| writer.close()) {
                self.apply_compaction(result);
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

pub(super) fn advance_reference(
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

pub(super) fn format_byte_size(bytes: u64) -> String {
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

