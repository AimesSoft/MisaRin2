//! 作画过程 MP4 同步与异步后台导出流水线。

use std::collections::HashMap;
use std::path::Path;
#[cfg(not(target_family = "wasm"))]
use std::path::PathBuf;
#[cfg(not(target_family = "wasm"))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_family = "wasm"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_family = "wasm"))]
use std::time::{Duration, Instant};

use misa_rin_creative::text_engine::TextEngine;
use misa_rin_formats::timelapse::{
    TimelapseLayerChangeKind, TimelapseMetaEntry, decode_frame_into, filter_active_frame_indices,
    parse_meta_jsonl, reconstruct_frame_rgba, scan_frame_stream,
};
use misa_rin_protocol::misarin::{TimelapseDurationPreset, TimelapseExportStage};

use crate::file_io;

#[cfg(not(target_family = "wasm"))]
use super::compact;
use super::encoder::PlatformMp4Writer;
use super::hud::{
    HudTextCache, TimelapseHudFrameState, TimelapseRenderConfig, compose_timelapse_output_frame,
    compute_output_dimensions,
};
use super::{EXPORT_FPS, KEYFRAME_INTERVAL, TimelapseRuntime};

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
pub(super) struct ExportJobShared {
    stage: TimelapseExportStage,
    current_frame: u32,
    total_frames: u32,
    progress: f64,
    finished: Option<Result<ExportJobDone, String>>,
}

impl TimelapseRuntime {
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

                    // Query platform fonts from this worker, not under the core
                    // lock held by the caller that started the export.
                    let host_fonts = bern::platform::system_fonts().unwrap_or_default();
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
                let mut s = shared.lock().unwrap_or_else(|poison| poison.into_inner());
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
pub(super) fn estimated_motion_secs(
    filtered_frames: usize,
    preset: &TimelapseDurationPreset,
) -> f64 {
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
