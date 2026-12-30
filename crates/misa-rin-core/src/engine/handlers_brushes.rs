//! Brush preset selection, brush editor draft, and brush asset import/export handlers.

use crate::core_state::{brush_preset_from_info, brush_shape_to_proto};
use crate::file_io;
use bern::CommandError;
use misa_rin_formats::brush_library::{BrushShape, BrushShapeFileType};
use misa_rin_protocol::misarin::{BlendMode, BrushPresetInfo, BrushShapeKind, DialogKind};
use serde_json::json;
use std::path::Path;

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // Brush Library & 23-Attribute Editor
    // =========================================================================

    pub(super) fn cmd_select_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.brush_library.select_preset(&brush_id) {
                return Err(CommandError::new("not_found", "未找到指定笔刷预设"));
            }
            let preset = core.active_brush_preset();
            core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            let locale = core.effective_locale_tag();
            let preset_name = core.brush_library.display_name_for(&preset, locale);
            core.sync_brush_editor_draft_from_id(&brush_id);
            core.save_brush_library_state_wasm_if_needed();
            core.actions.record_command(
                "misarin.select_brush",
                json!({ "brush_id": brush_id }),
                None,
                "切换笔刷预设",
                preset_name.clone(),
                vec![format!("笔刷: {preset_name}")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_begin_edit_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core
                .brush_library
                .presets()
                .iter()
                .any(|p| p.id == brush_id)
            {
                return Err(CommandError::new("not_found", "未找到指定笔刷预设"));
            }
            core.brush_library.select_preset(&brush_id);
            let preset = core.active_brush_preset();
            core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&brush_id);
            core.save_brush_library_state_wasm_if_needed();
            core.active_dialog = DialogKind::BrushEditor;
            Ok(())
        })
    }

    pub(super) fn cmd_select_brush_for_editing(
        &mut self,
        brush_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.brush_library.select_preset(&brush_id) {
                return Err(CommandError::new("not_found", "未找到指定笔刷预设"));
            }
            let preset = core.active_brush_preset();
            core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&brush_id);
            core.save_brush_library_state_wasm_if_needed();
            Ok(())
        })
    }

    pub(super) fn cmd_create_new_brush(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let base_name = match core.effective_locale_tag() {
                "zh-Hant" => "新建筆刷",
                "en" => "New Brush",
                "ja" => "新規ブラシ",
                "ko" => "새 브러시",
                _ => "新建笔刷",
            };
            let created = core
                .brush_library
                .create_new_preset(base_name)
                .map_err(|e| CommandError::new("brush_create_failed", e.to_string()))?;
            core.prefs.pen_antialias_level = created.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&created.id);
            core.save_brush_library_state_wasm_if_needed();
            core.status_notice = format!("已新建笔刷: {}", created.name);
            Ok(())
        })
    }

    pub(super) fn cmd_reset_brush_preset(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let target_id = if brush_id.trim().is_empty() {
                core.brush_editor_draft.id.clone()
            } else {
                brush_id
            };
            let restored = core
                .brush_library
                .reset_preset(&target_id)
                .map_err(|e| CommandError::new("brush_reset_failed", e.to_string()))?
                .ok_or_else(|| CommandError::new("not_found", "未找到指定笔刷预设"))?;
            core.prefs.pen_antialias_level = restored.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&restored.id);
            core.save_brush_library_state_wasm_if_needed();
            let locale = core.effective_locale_tag();
            let display = core.brush_library.display_name_for(&restored, locale);
            core.status_notice = format!("已重置笔刷: {display}");
            Ok(())
        })
    }

    pub(super) fn cmd_select_brush_draft_shape(
        &mut self,
        shape_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let trimmed = shape_id.trim();
            if trimmed.is_empty() {
                return Ok(());
            }
            let d = &mut core.brush_editor_draft;
            d.shape_id = trimmed.to_string();
            if let Some(builtin) = BrushShape::from_id(trimmed) {
                d.shape = brush_shape_to_proto(builtin);
            }
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_update_brush_draft(
        &mut self,
        draft: BrushPresetInfo,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.brush_editor_draft = draft;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_set_brush_draft_basic(
        &mut self,
        name: String,
        shape: BrushShapeKind,
        shape_id: String,
        author: String,
        version: String,
        spacing: f64,
        hardness: f64,
        flow: f64,
        scatter: f64,
        antialias_level: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            if !name.trim().is_empty() {
                d.name = name;
            }
            d.shape = shape;
            if !shape_id.trim().is_empty() {
                d.shape_id = shape_id;
            }
            d.author = author;
            d.version = version;
            let prev_hard = d.hardness;
            d.spacing = spacing.clamp(0.02, 2.5);
            d.hardness = hardness.clamp(0.0, 1.0);
            if (d.hfade - prev_hard).abs() < 1e-4 {
                d.hfade = d.hardness;
            }
            if (d.vfade - prev_hard).abs() < 1e-4 {
                d.vfade = d.hardness;
            }
            d.flow = flow.clamp(0.01, 1.0);
            d.scatter = scatter.clamp(0.0, 1.0);
            d.antialias_level = antialias_level.clamp(0, 9);
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_rotation(
        &mut self,
        random_rotation: bool,
        smooth_rotation: bool,
        rotation_jitter: f64,
        snap_to_pixel: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.random_rotation = random_rotation;
            d.smooth_rotation = smooth_rotation;
            d.rotation_jitter = rotation_jitter.clamp(0.0, 1.0);
            d.snap_to_pixel = snap_to_pixel;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_hollow(
        &mut self,
        hollow_enabled: bool,
        hollow_ratio: f64,
        hollow_erase_occluded_parts: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.hollow_enabled = hollow_enabled;
            d.hollow_ratio = hollow_ratio.clamp(0.0, 1.0);
            d.hollow_erase_occluded_parts = hollow_erase_occluded_parts;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_screentone(
        &mut self,
        screentone_enabled: bool,
        screentone_shape: BrushShapeKind,
        screentone_spacing: f64,
        screentone_dot_size: f64,
        screentone_rotation: f64,
        screentone_softness: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.screentone_enabled = screentone_enabled;
            d.screentone_shape = screentone_shape;
            d.screentone_spacing = screentone_spacing.clamp(2.0, 200.0);
            d.screentone_dot_size = screentone_dot_size.clamp(0.05, 1.0);
            d.screentone_rotation = screentone_rotation.clamp(-180.0, 180.0);
            d.screentone_softness = screentone_softness.clamp(0.0, 1.0);
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_tip_optics(
        &mut self,
        ratio: f64,
        hfade: f64,
        vfade: f64,
        spikes: i64,
        density: f64,
        randomness: f64,
        use_auto_spacing: bool,
        auto_spacing_coeff: f64,
        isotropic_spacing: bool,
        paint_mode: i64,
        creamy_alpha_darken: bool,
        opacity: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.ratio = ratio.clamp(0.01, 1.0);
            d.hfade = hfade.clamp(0.0, 1.0);
            d.vfade = vfade.clamp(0.0, 1.0);
            d.hardness = (d.hfade + d.vfade) * 0.5;
            d.spikes = spikes.clamp(2, 20);
            d.density = density.clamp(0.0, 1.0);
            d.randomness = randomness.clamp(0.0, 1.0);
            d.use_auto_spacing = use_auto_spacing;
            d.auto_spacing_coeff = auto_spacing_coeff.clamp(0.05, 5.0);
            d.isotropic_spacing = isotropic_spacing;
            d.paint_mode = paint_mode.clamp(0, 1);
            d.creamy_alpha_darken = creamy_alpha_darken;
            d.opacity = opacity.clamp(0.0, 1.0);
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_dynamics_channel(
        &mut self,
        channel: String,
        enabled: bool,
        curve: String,
        sensor: String,
        combine_mode: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            let c = if curve.trim().is_empty() {
                "0,0;1,1;".to_string()
            } else {
                curve.trim().to_string()
            };
            let s = sensor.trim().to_string();
            d.curve_combine_mode = combine_mode.clamp(0, 4);
            match channel.as_str() {
                "size" => {
                    d.size_dynamics_enabled = enabled;
                    d.size_curve = c;
                    if !s.is_empty() {
                        d.size_sensor = s;
                    }
                }
                "opacity" => {
                    d.opacity_dynamics_enabled = enabled;
                    d.opacity_curve = c;
                    if !s.is_empty() {
                        d.opacity_sensor = s;
                    }
                }
                "flow" => {
                    d.flow_dynamics_enabled = enabled;
                    d.flow_curve = c;
                    if !s.is_empty() {
                        d.flow_sensor = s;
                    }
                }
                "softness" => {
                    d.softness_dynamics_enabled = enabled;
                    d.softness_curve = c;
                    if !s.is_empty() {
                        d.softness_sensor = s;
                    }
                }
                "rotation" => {
                    d.rotation_dynamics_enabled = enabled;
                    d.rotation_curve = c;
                    if !s.is_empty() {
                        d.rotation_sensor = s;
                    }
                }
                "ratio" => {
                    d.ratio_dynamics_enabled = enabled;
                    d.ratio_curve = c;
                    if !s.is_empty() {
                        d.ratio_sensor = s;
                    }
                }
                "spacing" => {
                    d.spacing_dynamics_enabled = enabled;
                    d.spacing_curve = c;
                    if !s.is_empty() {
                        d.spacing_sensor = s;
                    }
                }
                "scatter" => {
                    d.scatter_dynamics_enabled = enabled;
                    d.scatter_curve = c;
                    if !s.is_empty() {
                        d.scatter_sensor = s;
                    }
                }
                "hue" => {
                    d.hue_dynamics_enabled = enabled;
                    d.hue_curve = c;
                    if !s.is_empty() {
                        d.hue_sensor = s;
                    }
                }
                "saturation" => {
                    d.saturation_dynamics_enabled = enabled;
                    d.saturation_curve = c;
                    if !s.is_empty() {
                        d.saturation_sensor = s;
                    }
                }
                "value" => {
                    d.value_dynamics_enabled = enabled;
                    d.value_curve = c;
                    if !s.is_empty() {
                        d.value_sensor = s;
                    }
                }
                _ => {}
            }
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_blend_mode(
        &mut self,
        mode: BlendMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.brush_editor_draft.blend_mode = mode;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_set_brush_draft_masked_brush(
        &mut self,
        enabled: bool,
        shape: i64,
        shape_id: String,
        size_scale: f64,
        hardness: f64,
        ratio: f64,
        rotation: f64,
        rotation_jitter: f64,
        scatter: f64,
        blend_mode: i64,
        opacity: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.masked_brush_enabled = enabled;
            d.masked_brush_shape = shape.clamp(0, 3);
            let trimmed_sid = shape_id.trim();
            if !trimmed_sid.is_empty() {
                d.masked_brush_shape_id = trimmed_sid.to_string();
            } else {
                d.masked_brush_shape_id = BrushShape::from_u8(d.masked_brush_shape as u8)
                    .as_id()
                    .to_string();
            }
            if size_scale.is_finite() {
                d.masked_brush_size_scale = size_scale.clamp(0.05, 4.0);
            }
            if hardness.is_finite() {
                d.masked_brush_hardness = hardness.clamp(0.0, 1.0);
            }
            if ratio.is_finite() {
                d.masked_brush_ratio = ratio.clamp(0.01, 1.0);
            }
            if rotation.is_finite() {
                d.masked_brush_rotation = rotation.clamp(-180.0, 180.0);
            }
            if rotation_jitter.is_finite() {
                d.masked_brush_rotation_jitter = rotation_jitter.clamp(0.0, 1.0);
            }
            if scatter.is_finite() {
                d.masked_brush_scatter = scatter.clamp(0.0, 2.0);
            }
            d.masked_brush_blend_mode = blend_mode.clamp(0, 3);
            if opacity.is_finite() {
                d.masked_brush_opacity = opacity.clamp(0.0, 1.0);
            }
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_pattern(
        &mut self,
        enabled: bool,
        pattern_id: String,
        scale: f64,
        strength: f64,
        mode: i64,
        invert: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.pattern_enabled = enabled;
            let trimmed_pid = pattern_id.trim();
            if !trimmed_pid.is_empty() {
                d.pattern_id = trimmed_pid.to_string();
            } else if d.pattern_id.trim().is_empty() {
                d.pattern_id = "paper_fine".to_string();
            }
            if scale.is_finite() {
                d.pattern_scale = scale.clamp(0.1, 10.0);
            }
            if strength.is_finite() {
                d.pattern_strength = strength.clamp(0.0, 1.0);
            }
            d.pattern_mode = mode.clamp(0, 2);
            d.pattern_invert = invert;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_color_jitter(
        &mut self,
        enabled: bool,
        hue_jitter: f64,
        saturation_jitter: f64,
        value_jitter: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.color_dynamics_enabled = enabled;
            if hue_jitter.is_finite() {
                d.hue_jitter = hue_jitter.clamp(0.0, 1.0);
            }
            if saturation_jitter.is_finite() {
                d.saturation_jitter = saturation_jitter.clamp(0.0, 1.0);
            }
            if value_jitter.is_finite() {
                d.value_jitter = value_jitter.clamp(0.0, 1.0);
            }
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_eraser(
        &mut self,
        is_eraser: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.brush_editor_draft.is_eraser = is_eraser;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_draft_smudge(
        &mut self,
        enabled: bool,
        smudge_rate: f64,
        color_rate: f64,
        dulling: bool,
        overlay: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let d = &mut core.brush_editor_draft;
            d.smudge_enabled = enabled;
            if smudge_rate.is_finite() {
                d.smudge_rate = smudge_rate.clamp(0.0, 1.0);
            }
            if color_rate.is_finite() {
                d.color_rate = color_rate.clamp(0.0, 1.0);
            }
            d.smudge_dulling = dulling;
            d.smudge_overlay = overlay;
            core.refresh_brush_previews();
            Ok(())
        })
    }

    pub(super) fn cmd_set_brush_editor_curve_channel(
        &mut self,
        channel: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let normalized = match channel.trim() {
                "size" | "opacity" | "flow" | "softness" | "rotation" | "ratio" | "spacing"
                | "scatter" | "hue" | "saturation" | "value" => channel.trim().to_string(),
                _ => "size".to_string(),
            };
            core.brush_editor_curve_channel = normalized;
            Ok(())
        })
    }

    pub(super) fn cmd_save_brush_draft(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let locale = core.effective_locale_tag();
            let mut preset = brush_preset_from_info(&core.brush_editor_draft);
            if let Some(orig) = core
                .brush_library
                .presets()
                .iter()
                .find(|p| p.id == preset.id)
            {
                if core.brush_library.is_name_localized(orig, locale)
                    && preset.name == core.brush_library.display_name_for(orig, locale)
                {
                    preset.name = orig.name.clone();
                }
            }
            let saved = core
                .brush_library
                .save_preset(preset)
                .map_err(|e| CommandError::new("brush_save_failed", e.to_string()))?;
            core.brush_library.select_preset(&saved.id);
            core.prefs.pen_antialias_level = saved.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&saved.id);
            core.save_brush_library_state_wasm_if_needed();
            let display = core.brush_library.display_name_for(&saved, locale);
            core.status_notice = format!("已保存笔刷: {display}");
            Ok(())
        })
    }

    pub(super) fn cmd_duplicate_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = core
                .brush_library
                .export_mrb_bytes(&brush_id, true)
                .map_err(|e| CommandError::new("brush_duplicate_failed", e.to_string()))?;
            let mut cloned = core
                .brush_library
                .import_mrb_bytes(&bytes)
                .map_err(|e| CommandError::new("brush_duplicate_failed", e.to_string()))?;
            let locale = core.effective_locale_tag();
            if let Some(orig) = core
                .brush_library
                .presets()
                .iter()
                .find(|p| p.id == brush_id)
                .cloned()
            {
                if core.brush_library.is_name_localized(&orig, locale) {
                    let localized = core.brush_library.display_name_for(&orig, locale);
                    let suffix = match locale {
                        "zh-Hant" => "副本",
                        "en" => "Copy",
                        "ja" => "コピー",
                        "ko" => "복사본",
                        _ => "副本",
                    };
                    let mut cand = format!("{localized} {suffix}");
                    let used: std::collections::HashSet<String> = core
                        .brush_library
                        .presets()
                        .iter()
                        .filter(|p| p.id != cloned.id)
                        .map(|p| p.name.clone())
                        .collect();
                    if used.contains(&cand) {
                        let mut n = 2usize;
                        while used.contains(&format!("{localized} {suffix} {n}")) {
                            n += 1;
                        }
                        cand = format!("{localized} {suffix} {n}");
                    }
                    cloned.name = cand;
                    cloned = core
                        .brush_library
                        .save_preset(cloned)
                        .map_err(|e| CommandError::new("brush_duplicate_failed", e.to_string()))?;
                }
            }
            core.brush_library.select_preset(&cloned.id);
            core.prefs.pen_antialias_level = cloned.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&cloned.id);
            core.save_brush_library_state_wasm_if_needed();
            core.status_notice = format!("已复制笔刷: {}", cloned.name);
            Ok(())
        })
    }

    pub(super) fn cmd_delete_brush(&mut self, brush_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let removed = core
                .brush_library
                .remove_preset(&brush_id)
                .map_err(|e| CommandError::new("brush_delete_failed", e.to_string()))?;
            if !removed {
                return Err(CommandError::new(
                    "cannot_delete_brush",
                    "无法删除内置笔刷或最后一个笔刷",
                ));
            }
            let sel_id = core.brush_library.selected_id().to_string();
            let preset = core.active_brush_preset();
            core.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            core.sync_brush_editor_draft_from_id(&sel_id);
            core.save_brush_library_state_wasm_if_needed();
            core.status_notice = "已删除自定义笔刷".to_string();
            Ok(())
        })
    }

    pub(super) fn cmd_import_brush_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| Self::open_file_into_core(core, &path))
    }

    pub(super) fn cmd_export_brush_file(
        &mut self,
        brush_id: String,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = core
                .brush_library
                .export_mrb_bytes(&brush_id, true)
                .map_err(|e| CommandError::new("brush_export_failed", e.to_string()))?;
            let target = file_io::normalize_download_ext(&path, "mrb");
            let display = file_io::write_bytes(&target, &bytes)?;
            core.status_notice = format!("已导出笔刷: {display}");
            Ok(())
        })
    }

    pub(super) fn cmd_import_brush_shape_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let name = file_io::display_name(&path);
            let file_type = BrushShapeFileType::from_path(&name)
                .ok_or_else(|| CommandError::invalid_params("仅支持 .svg 或 .png 笔尖"))?;
            let bytes = file_io::read_bytes(&path)?;
            let stem = Path::new(&name)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("custom_tip");
            let id = core
                .brush_library
                .shape_library_mut()
                .import_shape_bytes(stem, &bytes, file_type)
                .map_err(|e| CommandError::new("shape_import_failed", e.to_string()))?;
            core.brush_editor_draft.shape_id = id.clone();
            core.refresh_brush_previews();
            core.status_notice = format!("已导入笔尖: {id}");
            Ok(())
        })
    }

    pub(super) fn cmd_import_brush_pattern_file(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let name = file_io::display_name(&path);
            let bytes = file_io::read_bytes(&path)?;
            let stem = Path::new(&name)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("custom_pattern");
            let def = core
                .pattern_library
                .import_pattern_bytes(stem, &bytes)
                .map_err(|e| CommandError::new("pattern_import_failed", e))?;
            core.refresh_brush_pattern_previews();
            core.brush_editor_draft.pattern_id = def.id.clone();
            core.brush_editor_draft.pattern_enabled = true;
            core.refresh_brush_previews();
            core.status_notice = format!("已导入纸张纹理: {}", def.name);
            Ok(())
        })
    }
}
