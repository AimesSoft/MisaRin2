//! Selection, clipboard, free transform, canvas geometry, filters, view, perspective, and symmetry handlers.

use crate::actions::{self, WaitingDialogTarget};
use crate::core_state::{
    ClipboardPixels, PendingPerspectiveTransaction, log_pos_to_zoom, make_layer_from_rgba,
};
use crate::document::{perspective_guide_eq, sanitize_perspective_guide};
use crate::file_io;
use bern::CommandError;
use misa_rin_creative::{PerspectiveGuideMode as CreativePerspectiveMode, Point2};
use misa_rin_formats::actions::LayerTargetRef;
use misa_rin_formats::blend::{argb_to_rgba, rgba_to_argb};
use misa_rin_formats::export::{decode_bitmap_or_svg, encode_png_rgba};
use misa_rin_protocol::misarin::{
    CanvasAnchor, CanvasCommands as _, ColorRangeEyedropperMode, ColorRangePreviewMode,
    ColorRangeSelectMode, ColorRangeThumbView, DialogKind, FilterKind, FilterSessionState,
    PerspectiveMode, ResampleMode, SymmetryMode,
};
use serde_json::json;

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // Selection & Clipboard
    // =========================================================================

    pub(super) fn cmd_select_all(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            if !core.active_doc_mut().select_all(limit) {
                return Ok(());
            }
            core.actions.record_command(
                "misarin.select_all",
                json!({}),
                None,
                "全选",
                "全选整个画布",
                vec!["选区: 全部".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_deselect(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let had_mask = doc.selection_mask.is_some();
            if had_mask {
                let before = doc.selection_mask.clone();
                doc.push_selection_undo(before, limit);
            }
            doc.set_selection_mask_owned(None);
            doc.selection_preview = None;
            doc.polygon_selection_points.clear();
            doc.polygon_last_tap_ms = None;
            doc.polygon_last_tap_pos = None;
            doc.mark_overlay_changed();
            core.actions.record_command(
                "misarin.deselect",
                json!({}),
                None,
                "取消选择",
                "清除当前选区",
                vec!["选区: 无".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_invert_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            if !core.active_doc_mut().invert_selection(limit) {
                return Ok(());
            }
            core.actions.record_command(
                "misarin.invert_selection",
                json!({}),
                None,
                "反选",
                "反转当前选区",
                vec!["操作: 反选".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_select_similar_color_with_fringe(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let limit = core.prefs.history_limit as usize;
            let tol = core.prefs.magic_wand_tolerance;
            if !core
                .active_doc_mut()
                .apply_select_similar_color_with_fringe(tol, limit)
            {
                return Ok(());
            }
            core.status_notice = "已选中画布全部同色区域（含毛边）".to_string();
            core.actions.record_command(
                "misarin.select_similar_color_with_fringe",
                json!({ "tolerance": tol }),
                None,
                "选取同色（含毛边）",
                format!("全画布选取当前选区同色（容差 {tol}，含毛边）"),
                vec![format!("容差: {tol}"), "自动包含毛边".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_begin_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.active_doc().filter_backup.is_some() {
                core.cancel_active_filter();
            }
            if core.active_doc().free_transform.is_some() {
                let _ = core.active_doc_mut().cancel_free_transform();
            }
            core.active_dialog = DialogKind::None;
            let primary = core.prefs.primary_color;
            core.active_doc_mut().begin_color_range_selection(primary);
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_update_color_range_selection(
        &mut self,
        select_mode: ColorRangeSelectMode,
        eyedropper_mode: ColorRangeEyedropperMode,
        fuzziness: i64,
        localized_clusters: bool,
        localized_range: i64,
        range_min: i64,
        range_max: i64,
        invert: bool,
        preview_mode: ColorRangePreviewMode,
        thumb_view: ColorRangeThumbView,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.active_doc_mut().update_color_range_selection(
                select_mode,
                eyedropper_mode,
                fuzziness,
                localized_clusters,
                localized_range,
                range_min,
                range_max,
                invert,
                preview_mode,
                thumb_view,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_reset_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let primary = core.prefs.primary_color;
            core.active_doc_mut().begin_color_range_selection(primary);
            Ok(())
        })
    }

    pub(super) fn cmd_commit_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            if core.active_doc_mut().commit_color_range_selection(limit) {
                core.status_notice = "已应用色彩范围选区".to_string();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_cancel_color_range_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.active_doc_mut().cancel_color_range_selection();
            Ok(())
        })
    }

    pub(super) fn cmd_delete_selection_pixels(&mut self) -> Result<(), CommandError> {
        let sel_id = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.active_doc().selected_layer_id.clone()
        };
        self.clear_layer(sel_id)
    }

    pub(super) fn cmd_copy_selection(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let _ = core.copy_selection_to_clipboard()?;
            core.status_notice = "已复制到剪贴板".to_string();
            core.actions.record_command(
                "misarin.copy_selection",
                json!({}),
                Some(LayerTargetRef::Active),
                "拷贝",
                "拷贝当前选区或图层",
                vec!["操作: 拷贝到剪贴板".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_cut_selection(&mut self) -> Result<(), CommandError> {
        let (has_layer, is_group, locked, is_editable_text) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.require_committed_selection()?;
            let doc = g.active_doc();
            match doc.selected_layer_index() {
                Some(idx) => {
                    let layer = &doc.layers[idx];
                    let eff_locked = doc.is_effective_locked(idx);
                    (
                        true,
                        layer.is_group,
                        eff_locked,
                        !eff_locked && layer.text.is_some(),
                    )
                }
                None => (false, false, false, false),
            }
        };
        if !has_layer {
            return Err(CommandError::new("not_found", "没有选中的图层"));
        }
        if is_editable_text {
            return self.with_core(false, |core| {
                core.trigger_text_layer_guard(None);
                Ok(())
            });
        }
        if locked {
            return Err(CommandError::new("layer_locked", "图层已锁定"));
        }
        self.copy_selection()?;
        if is_group {
            return Ok(());
        }
        self.delete_selection_pixels()
    }

    pub(super) fn cmd_paste_as_new_layer(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.require_committed_selection()?;
            let from_os = core.paste_clipboard_as_new_layer()?;
            core.status_notice = if from_os {
                "已从系统剪贴板粘贴为新图层".to_string()
            } else {
                "已粘贴为新图层".to_string()
            };
            core.actions.record_command(
                "misarin.paste_as_new_layer",
                json!({}),
                None,
                "粘贴为新图层",
                "粘贴剪贴板图像",
                vec!["操作: 粘贴为新图层".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_new_canvas_from_clipboard(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let (w, h) = core.create_new_canvas_from_clipboard()?;
            core.actions.record_command(
                "misarin.new_canvas_from_clipboard",
                json!({ "width": w, "height": h }),
                None,
                "从剪贴板新建画布",
                format!("{w} × {h} px"),
                vec![format!("尺寸: {w} × {h} px")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_refresh_clipboard_state(&mut self) -> Result<(), CommandError> {
        let probe = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.begin_os_clipboard_image_probe(true)
        };
        let changed = if probe {
            let result = bern::platform::has_clipboard_image();
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.apply_os_clipboard_image_probe(result)
        } else {
            false
        };
        if changed {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            self.state = guard.build_protocol_state();
        }
        Ok(())
    }

    pub(super) fn cmd_import_clipboard_image(
        &mut self,
        path_or_uri: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let trimmed = path_or_uri.trim();
            let limit = core.prefs.history_limit as usize;
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("clipboard") {
                if let Ok(Some(bytes)) = bern::platform::read_clipboard_image() {
                    if !bytes.is_empty() {
                        let decoded =
                            decode_bitmap_or_svg(&bytes, Some(core.svg_raster_size_px as u32))
                                .map_err(|e| CommandError::new("decode_failed", e.to_string()))?;
                        core.clipboard = Some(ClipboardPixels {
                            width: decoded.width,
                            height: decoded.height,
                            origin_x: 0,
                            origin_y: 0,
                            source_doc_id: None,
                            pixels: rgba_to_argb(&decoded.rgba),
                        });
                        core.has_os_clipboard_image = true;
                        let doc = core.active_doc_mut();
                        doc.push_undo(limit);
                        let layer = make_layer_from_rgba(
                            "剪贴板图像",
                            &decoded.rgba,
                            decoded.width,
                            decoded.height,
                            doc.width,
                            doc.height,
                        );
                        let new_id = layer.id.clone();
                        doc.layers.push(layer);
                        doc.selected_layer_id = new_id;
                        doc.mark_changed(true);
                        core.schedule_thumbnail_refresh();
                        core.status_notice = "已从系统剪贴板导入图像为新图层".to_string();
                        return Ok(());
                    }
                }
                if let Some(clip) = core.clipboard.clone() {
                    let rgba = argb_to_rgba(&clip.pixels);
                    let doc = core.active_doc_mut();
                    doc.push_undo(limit);
                    let layer = make_layer_from_rgba(
                        "剪贴板图像",
                        &rgba,
                        clip.width,
                        clip.height,
                        doc.width,
                        doc.height,
                    );
                    let new_id = layer.id.clone();
                    doc.layers.push(layer);
                    doc.selected_layer_id = new_id;
                    doc.mark_changed(true);
                    core.schedule_thumbnail_refresh();
                    core.status_notice = "已导入剪贴板图像为新图层".to_string();
                    return Ok(());
                }
                return Err(CommandError::new("empty_clipboard", "剪贴板为空"));
            }

            let bytes = file_io::read_bytes(trimmed)?;
            let decoded = decode_bitmap_or_svg(&bytes, Some(core.svg_raster_size_px as u32))
                .map_err(|e| CommandError::new("decode_failed", e.to_string()))?;
            let doc = core.active_doc_mut();
            doc.push_undo(limit);
            let layer = make_layer_from_rgba(
                "剪贴板图像",
                &decoded.rgba,
                decoded.width,
                decoded.height,
                doc.width,
                doc.height,
            );
            let new_id = layer.id.clone();
            doc.layers.push(layer);
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.status_notice = "已导入剪贴板图像为新图层".to_string();
            Ok(())
        })
    }

    pub(super) fn cmd_export_clipboard_image(
        &mut self,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let (w, h, rgba) = {
                let doc = core.active_doc_mut();
                (doc.width, doc.height, doc.ensure_composite_rgba(false))
            };
            let png = encode_png_rgba(&rgba, w, h)
                .map_err(|e| CommandError::new("encode_failed", e.to_string()))?;
            core.clipboard = Some(ClipboardPixels {
                width: w,
                height: h,
                origin_x: 0,
                origin_y: 0,
                source_doc_id: Some(core.active_doc().id.clone()),
                pixels: rgba_to_argb(&rgba),
            });
            let copied_to_host = bern::platform::copy_image(&png).is_ok();
            if copied_to_host {
                core.has_os_clipboard_image = true;
                core.os_clipboard_synced_from_app = true;
            }
            core.clipboard_revision = core.clipboard_revision.saturating_add(1);
            let trimmed = output_path.trim();
            if !trimmed.is_empty() {
                let target = file_io::normalize_download_ext(trimmed, "png");
                let display = file_io::write_bytes(&target, &png)?;
                core.status_notice = format!("已导出剪贴板图像: {display}");
            } else if copied_to_host {
                core.status_notice = "已复制画布图像到系统剪贴板".to_string();
            } else {
                core.status_notice = "已复制画布图像到内部剪贴板".to_string();
            }
            Ok(())
        })
    }

    // =========================================================================
    // Free Transform (10 Handles) & Canvas Geometry
    // =========================================================================

    pub(super) fn cmd_begin_free_transform(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core
                .active_doc()
                .selected_layer()
                .is_some_and(|l| !l.locked && l.text.is_some())
            {
                core.trigger_text_layer_guard(None);
                return Ok(());
            }
            let _ = core.active_doc_mut().cancel_color_range_selection();
            core.active_doc_mut()
                .begin_free_transform()
                .map_err(|e| CommandError::new("transform_failed", e))?;
            core.clear_touch_modifiers();
            Ok(())
        })
    }

    pub(super) fn cmd_update_free_transform(
        &mut self,
        translate_x: f64,
        translate_y: f64,
        scale_x: f64,
        scale_y: f64,
        rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.active_doc_mut()
                .update_free_transform(translate_x, translate_y, scale_x, scale_y, rotation_deg)
                .map_err(|e| CommandError::new("transform_failed", e))?;
            Ok(())
        })
    }

    pub(super) fn cmd_reset_free_transform(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.active_doc_mut()
                .reset_free_transform()
                .map_err(|e| CommandError::new("transform_failed", e))?;
            Ok(())
        })
    }

    pub(super) fn cmd_apply_free_transform(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let ft_view = core.active_doc().free_transform_view();
            let limit = core.prefs.history_limit as usize;
            if core.active_doc_mut().apply_free_transform(limit) {
                core.schedule_thumbnail_refresh();
                if ft_view.active {
                    core.actions.record_command(
                        "misarin.apply_free_transform_direct",
                        json!({
                            "translate_x": ft_view.translate_x,
                            "translate_y": ft_view.translate_y,
                            "scale_x": ft_view.scale_x,
                            "scale_y": ft_view.scale_y,
                            "rotation_deg": ft_view.rotation_deg,
                        }),
                        Some(LayerTargetRef::Active),
                        "自由变换",
                        format!(
                            "缩放 {:.0}%×{:.0}%, 旋转 {:.1}°",
                            ft_view.scale_x * 100.0,
                            ft_view.scale_y * 100.0,
                            ft_view.rotation_deg
                        ),
                        vec![
                            format!(
                                "平移: ({:.1}, {:.1})",
                                ft_view.translate_x, ft_view.translate_y
                            ),
                            format!("缩放: ({:.2}, {:.2})", ft_view.scale_x, ft_view.scale_y),
                            format!("旋转: {:.1}°", ft_view.rotation_deg),
                        ],
                        true,
                    );
                }
            }
            core.clear_touch_modifiers();
            core.status_notice = "已应用自由变换".to_string();
            if core
                .actions
                .on_dialog_confirmed(WaitingDialogTarget::FreeTransform)
            {
                actions::advance_actions(core);
            }
            Ok(())
        })
    }

    pub(super) fn cmd_commit_free_transform(&mut self) -> Result<(), CommandError> {
        self.apply_free_transform()
    }

    pub(super) fn cmd_cancel_free_transform(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.active_doc_mut().cancel_free_transform() {
                core.schedule_thumbnail_refresh();
            }
            core.clear_touch_modifiers();
            core.actions
                .on_dialog_cancelled(Some(WaitingDialogTarget::FreeTransform));
            Ok(())
        })
    }

    pub(super) fn cmd_rotate_canvas_90_cw(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().rotate_90(true, limit);
            let (w, h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            core.export_options.width = w;
            core.export_options.height = h;
            core.actions.record_command(
                "misarin.rotate_canvas_90_cw",
                json!({}),
                None,
                "顺时针旋转画布 90°",
                "顺时针 90°",
                vec!["角度: +90°".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_rotate_canvas_90_ccw(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().rotate_90(false, limit);
            let (w, h) = (
                core.active_doc().width as i64,
                core.active_doc().height as i64,
            );
            core.export_options.width = w;
            core.export_options.height = h;
            core.actions.record_command(
                "misarin.rotate_canvas_90_ccw",
                json!({}),
                None,
                "逆时针旋转画布 90°",
                "逆时针 90°",
                vec!["角度: -90°".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_rotate_canvas_180(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().rotate_180(limit);
            core.actions.record_command(
                "misarin.rotate_canvas_180",
                json!({}),
                None,
                "旋转画布 180°",
                "旋转 180°",
                vec!["角度: 180°".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_flip_canvas_horizontal(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().flip_horizontal(limit);
            core.actions.record_command(
                "misarin.flip_canvas_horizontal",
                json!({}),
                None,
                "水平翻转画布",
                "水平翻转",
                vec!["方向: 水平".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_flip_canvas_vertical(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut().flip_vertical(limit);
            core.actions.record_command(
                "misarin.flip_canvas_vertical",
                json!({}),
                None,
                "垂直翻转画布",
                "垂直翻转",
                vec!["方向: 垂直".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_resize_image(
        &mut self,
        width: i64,
        height: i64,
        resample: ResampleMode,
    ) -> Result<(), CommandError> {
        if width <= 0 || height <= 0 || width > 16000 || height > 16000 {
            return Err(CommandError::invalid_params(
                "dimensions must be in 1..=16000",
            ));
        }
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            let resample_name = actions::resample_mode_name(&resample);
            core.active_doc_mut()
                .resize_image(width as u32, height as u32, resample, limit)
                .map_err(|e| CommandError::new("resize_failed", e))?;
            core.export_options.width = width;
            core.export_options.height = height;
            core.active_dialog = DialogKind::None;
            core.actions.record_command(
                "misarin.resize_image",
                json!({
                    "width": width,
                    "height": height,
                    "resample": resample_name,
                }),
                None,
                "图像大小",
                format!("{width} × {height} px · {resample_name}"),
                vec![
                    format!("宽度: {width} px"),
                    format!("高度: {height} px"),
                    format!("重采样: {resample_name}"),
                ],
                true,
            );
            if core
                .actions
                .on_dialog_confirmed(WaitingDialogTarget::Dialog(DialogKind::ImageSize))
            {
                actions::advance_actions(core);
            }
            Ok(())
        })
    }

    pub(super) fn cmd_resize_canvas(
        &mut self,
        width: i64,
        height: i64,
        anchor: CanvasAnchor,
    ) -> Result<(), CommandError> {
        if width <= 0 || height <= 0 || width > 16000 || height > 16000 {
            return Err(CommandError::invalid_params(
                "dimensions must be in 1..=16000",
            ));
        }
        self.with_core(true, |core| {
            core.cancel_incompatible_canvas_previews();
            let limit = core.prefs.history_limit as usize;
            let anchor_name = actions::canvas_anchor_name(&anchor);
            core.active_doc_mut()
                .resize_canvas(width as u32, height as u32, anchor, limit);
            core.export_options.width = width;
            core.export_options.height = height;
            core.active_dialog = DialogKind::None;
            core.actions.record_command(
                "misarin.resize_canvas",
                json!({
                    "width": width,
                    "height": height,
                    "anchor": anchor_name,
                    "relative": false,
                }),
                None,
                "画布大小",
                format!("{width} × {height} px ({anchor_name})"),
                vec![
                    format!("宽度: {width} px"),
                    format!("高度: {height} px"),
                    format!("锚点: {anchor_name}"),
                ],
                true,
            );
            if core
                .actions
                .on_dialog_confirmed(WaitingDialogTarget::Dialog(DialogKind::CanvasSize))
            {
                actions::advance_actions(core);
            }
            Ok(())
        })
    }

    // =========================================================================
    // 14 Filters & Cel Algorithms
    // =========================================================================

    pub(super) fn cmd_begin_filter(&mut self, kind: FilterKind) -> Result<(), CommandError> {
        if kind == FilterKind::Invert {
            return self.apply_invert_immediately();
        }
        self.with_core(false, |core| {
            if core
                .active_doc()
                .selected_layer()
                .is_some_and(|l| !l.locked && l.text.is_some())
            {
                core.trigger_text_layer_guard(None);
                return Ok(());
            }
            core.begin_filter_async(kind)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            // Live filter uses a non-modal floating canvas overlay instead of a blocking dialog.
            core.active_dialog = DialogKind::None;
            Ok(())
        })
    }

    pub(super) fn cmd_update_filter_params(
        &mut self,
        session: FilterSessionState,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.schedule_filter_preview(session)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            Ok(())
        })
    }

    pub(super) fn cmd_set_filter_params(
        &mut self,
        p1: f64,
        p2: f64,
        p3: f64,
        int_param: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let mut session = core
                .active_doc()
                .filter_backup
                .as_ref()
                .map(|b| b.session.clone())
                .ok_or_else(|| CommandError::new("filter_failed", "未处于滤镜预览状态"))?;
            match session.kind {
                FilterKind::BlackWhite | FilterKind::ScanPaperDrawing => {
                    let prev_black = session.bw_black;
                    let prev_white = session.bw_white;
                    let mut black = p1.clamp(0.0, 100.0);
                    let mut white = p2.clamp(0.0, 100.0);
                    if white < black + 1.0 {
                        if (black - prev_black).abs() >= (white - prev_white).abs() {
                            black = black.min(99.0);
                            white = (black + 1.0).min(100.0);
                        } else {
                            white = white.max(1.0);
                            black = (white - 1.0).max(0.0);
                        }
                    }
                    session.bw_black = black;
                    session.bw_white = white;
                    session.bw_midtone = p3.clamp(-100.0, 100.0);
                }
                _ => actions::apply_scalar_filter_params(&mut session, p1, p2, p3, int_param),
            }
            core.schedule_filter_preview(session)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            Ok(())
        })
    }

    pub(super) fn cmd_commit_filter(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let committed_session = core
                .active_doc()
                .filter_backup
                .as_ref()
                .map(|b| b.session.clone());
            core.commit_active_filter();
            if core.active_dialog == DialogKind::Filter {
                core.active_dialog = DialogKind::None;
            }
            core.status_notice = "已应用滤镜".to_string();
            if let Some(session) = committed_session {
                let (p1, p2, p3, int_param) = actions::extract_scalar_filter_params(&session);
                let (title, summary, details) =
                    actions::describe_filter_step(&session.kind, p1, p2, p3, int_param);
                core.actions.record_command(
                    "misarin.apply_filter_direct",
                    json!({
                        "kind": actions::filter_kind_name(&session.kind),
                        "p1": p1,
                        "p2": p2,
                        "p3": p3,
                        "int_param": int_param,
                    }),
                    Some(LayerTargetRef::Active),
                    title,
                    summary,
                    details,
                    session.kind != FilterKind::Invert,
                );
                if core
                    .actions
                    .on_dialog_confirmed(WaitingDialogTarget::Filter(session.kind))
                {
                    actions::advance_actions(core);
                }
            }
            Ok(())
        })
    }

    pub(super) fn cmd_cancel_filter(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let cancelled_kind = core
                .active_doc()
                .filter_backup
                .as_ref()
                .map(|b| b.session.kind.clone());
            core.cancel_active_filter();
            if core.active_dialog == DialogKind::Filter {
                core.active_dialog = DialogKind::None;
            }
            if let Some(kind) = cancelled_kind {
                core.actions
                    .on_dialog_cancelled(Some(WaitingDialogTarget::Filter(kind)));
            }
            Ok(())
        })
    }

    pub(super) fn cmd_apply_invert_immediately(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core
                .active_doc()
                .selected_layer()
                .is_some_and(|l| !l.locked && l.text.is_some())
            {
                core.trigger_text_layer_guard(None);
                return Ok(());
            }
            core.invalidate_filter_jobs();
            let limit = core.prefs.history_limit as usize;
            core.active_doc_mut()
                .begin_filter(FilterKind::Invert)
                .map_err(|e| CommandError::new("filter_failed", e))?;
            if core.active_doc_mut().commit_filter(limit) {
                core.schedule_thumbnail_refresh();
            }
            core.status_notice = "已反相当前图层颜色".to_string();
            core.actions.record_command(
                "misarin.apply_filter_direct",
                json!({ "kind": "Invert", "p1": 0.0, "p2": 0.0, "p3": 0.0, "int_param": 0 }),
                Some(LayerTargetRef::Active),
                "颜色反相",
                "反转当前图层 RGB 通道",
                vec!["滤镜: Invert".to_string()],
                false,
            );
            Ok(())
        })
    }

    // =========================================================================
    // View & Perspective Ruler
    // =========================================================================

    pub(super) fn cmd_set_view_zoom(&mut self, zoom: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            let old_zoom = doc.view_zoom.max(0.05);
            let new_zoom = if zoom.is_finite() {
                zoom.clamp(0.05, 64.0)
            } else {
                old_zoom
            };
            let ratio = new_zoom / old_zoom;
            doc.view_zoom = new_zoom;
            doc.view_pan_x = (doc.view_pan_x * ratio).clamp(-1e6, 1e6);
            doc.view_pan_y = (doc.view_pan_y * ratio).clamp(-1e6, 1e6);
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    pub(super) fn cmd_set_view_zoom_pos(&mut self, pos: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            let old_zoom = doc.view_zoom.max(0.05);
            let new_zoom = if pos.is_finite() {
                log_pos_to_zoom(pos)
            } else {
                old_zoom
            };
            let ratio = new_zoom / old_zoom;
            doc.view_zoom = new_zoom;
            doc.view_pan_x = (doc.view_pan_x * ratio).clamp(-1e6, 1e6);
            doc.view_pan_y = (doc.view_pan_y * ratio).clamp(-1e6, 1e6);
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    pub(super) fn cmd_set_view_pan(&mut self, pan_x: f64, pan_y: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            if pan_x.is_finite() {
                doc.view_pan_x = pan_x.clamp(-1e6, 1e6);
            }
            if pan_y.is_finite() {
                doc.view_pan_y = pan_y.clamp(-1e6, 1e6);
            }
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    pub(super) fn cmd_set_view_rotation(&mut self, rotation_deg: f64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            if rotation_deg.is_finite() {
                doc.view_rotation_deg = rotation_deg.clamp(-180.0, 180.0);
            }
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    pub(super) fn cmd_reset_view(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let doc = core.active_doc_mut();
            doc.view_zoom = 1.0;
            doc.view_pan_x = 0.0;
            doc.view_pan_y = 0.0;
            doc.view_rotation_deg = 0.0;
            doc.view_user_adjusted = true;
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_pixel_grid(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next = !core.active_doc().pixel_grid_visible;
            core.active_doc_mut().pixel_grid_visible = next;
            core.prefs.pixel_grid_visible = next;
            core.save_preferences_best_effort();
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_black_white_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            doc.black_white_preview = !doc.black_white_preview;
            doc.mark_present_full_dirty();
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_mirror_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            doc.mirror_preview = !doc.mirror_preview;
            doc.mark_present_full_dirty();
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_tile_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let doc = core.active_doc_mut();
            doc.tile_preview = !doc.tile_preview;
            Ok(())
        })
    }

    pub(super) fn cmd_set_perspective_mode(
        &mut self,
        mode: PerspectiveMode,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let cm = match mode {
                PerspectiveMode::Off => CreativePerspectiveMode::Off,
                PerspectiveMode::OnePoint => CreativePerspectiveMode::OnePoint,
                PerspectiveMode::TwoPoint => CreativePerspectiveMode::TwoPoint,
                PerspectiveMode::ThreePoint => CreativePerspectiveMode::ThreePoint,
            };
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = sanitize_perspective_guide(&doc.perspective);
            doc.perspective.set_mode(cm);
            if cm == CreativePerspectiveMode::Off {
                doc.perspective_pen_preview = None;
                doc.perspective.reset_lock();
            }
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
            }
            doc.mark_overlay_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_perspective_visible(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = sanitize_perspective_guide(&doc.perspective);
            doc.perspective.toggle();
            if !doc.perspective.visible || doc.perspective.mode == CreativePerspectiveMode::Off {
                doc.perspective_pen_preview = None;
                doc.perspective.reset_lock();
            }
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
            }
            doc.mark_overlay_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_set_perspective_horizon(
        &mut self,
        horizon_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let canvas_h = (doc.height.max(1)) as f64;
            let px_y = if horizon_y.is_finite() {
                horizon_y.clamp(0.0, 1.0) * canvas_h
            } else {
                doc.perspective.horizon_y
            };
            let before = sanitize_perspective_guide(&doc.perspective);
            doc.perspective.set_horizon_y(px_y, true);
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
                doc.overlay_revision = doc.overlay_revision.saturating_add(1);
            }
            Ok(())
        })
    }

    pub(super) fn cmd_preview_perspective_horizon(
        &mut self,
        horizon_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core_raw(false, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_text_draft_transaction();
            let active_doc_id = core.active_doc().id.clone();
            let same_tx = core
                .pending_perspective_undo
                .as_ref()
                .is_some_and(|tx| tx.doc_id == active_doc_id);
            if !same_tx {
                let _ = core.flush_pending_perspective_transaction();
            }
            let initial_guide = {
                let doc = core.active_doc_mut();
                let init = if !same_tx {
                    Some(sanitize_perspective_guide(&doc.perspective))
                } else {
                    None
                };
                let canvas_h = (doc.height.max(1)) as f64;
                let px_y = if horizon_y.is_finite() {
                    horizon_y.clamp(0.0, 1.0) * canvas_h
                } else {
                    doc.perspective.horizon_y
                };
                if (doc.perspective.horizon_y - px_y).abs() > 1e-6 {
                    doc.perspective.set_horizon_y(px_y, true);
                    doc.overlay_revision = doc.overlay_revision.saturating_add(1);
                }
                init
            };
            if let Some(guide) = initial_guide {
                core.pending_perspective_undo = Some(PendingPerspectiveTransaction {
                    doc_id: active_doc_id,
                    initial_guide: guide,
                });
            }
            Ok(())
        })
    }

    pub(super) fn cmd_commit_perspective_horizon(
        &mut self,
        horizon_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core_raw(false, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_text_draft_transaction();
            let active_doc_id = core.active_doc().id.clone();
            let same_tx = core
                .pending_perspective_undo
                .as_ref()
                .is_some_and(|tx| tx.doc_id == active_doc_id);
            let pending = if same_tx {
                core.pending_perspective_undo.take()
            } else {
                let _ = core.flush_pending_perspective_transaction();
                None
            };
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let before = pending
                .map(|tx| tx.initial_guide)
                .unwrap_or_else(|| sanitize_perspective_guide(&doc.perspective));
            let canvas_h = (doc.height.max(1)) as f64;
            let px_y = if horizon_y.is_finite() {
                horizon_y.clamp(0.0, 1.0) * canvas_h
            } else {
                doc.perspective.horizon_y
            };
            doc.perspective.set_horizon_y(px_y, true);
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
            } else {
                doc.sync_dirty_from_revision();
            }
            doc.overlay_revision = doc.overlay_revision.saturating_add(1);
            Ok(())
        })
    }

    pub(super) fn cmd_set_perspective_vp(
        &mut self,
        index: i64,
        x: f64,
        y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let pt = Point2::new(x, y);
            let doc = core.active_doc_mut();
            let before = sanitize_perspective_guide(&doc.perspective);
            match index {
                1 => doc.perspective.vp1 = pt,
                2 => doc.perspective.vp2 = Some(pt),
                3 => doc.perspective.vp3 = Some(pt),
                _ => return Err(CommandError::invalid_params("vp index must be 1, 2, or 3")),
            }
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_reset_perspective(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            let (w, h) = (doc.width as f64, doc.height as f64);
            let mode = doc.perspective.mode;
            let before = sanitize_perspective_guide(&doc.perspective);
            doc.perspective = misa_rin_creative::PerspectiveGuide::defaults(w, h);
            doc.perspective.set_mode(mode);
            if !perspective_guide_eq(&before, &doc.perspective) {
                doc.push_perspective_undo(before, limit);
                doc.mark_overlay_changed();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_symmetry_mode(&mut self, mode: SymmetryMode) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.symmetry.mode = mode.clone();
            core.symmetry.enabled = mode != SymmetryMode::Off;
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_symmetry_visible(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.symmetry.visible = !core.symmetry.visible;
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_set_symmetry_axis(&mut self, x: f64, y: f64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let (w, h) = {
                let doc = core.active_doc();
                (doc.width.max(1) as f64, doc.height.max(1) as f64)
            };
            if x.is_finite() {
                core.symmetry.axis_x = x.clamp(0.0, w);
            }
            if y.is_finite() {
                core.symmetry.axis_y = y.clamp(0.0, h);
            }
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_set_symmetry_radial_count(&mut self, count: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.symmetry.radial_count = count.clamp(2, 16);
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }

    pub(super) fn cmd_reset_symmetry(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.symmetry.mode = SymmetryMode::Off;
            core.symmetry.enabled = false;
            core.symmetry.visible = true;
            core.symmetry.radial_count = 6;
            core.reset_symmetry_axis_to_active_doc();
            core.active_doc_mut().mark_overlay_changed();
            Ok(())
        })
    }
}
