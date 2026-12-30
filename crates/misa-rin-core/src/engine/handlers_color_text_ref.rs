//! Color picker, palette cards, text tool/layers, and reference card command handlers.

use crate::core_state::{
    PendingTextDraftTransaction, argb_to_hex, build_palette_swatch, create_palette_card,
    create_reference_card, normalize_opaque_color_argb, parse_hex_argb,
    rebuild_palette_card_swatches,
};
use crate::document::LiveLayer;
use crate::{file_io, mem_images, native_bridge};
use bern::CommandError;
use misa_rin_formats::export::decode_bitmap_or_svg;
use misa_rin_formats::palette::{
    PaletteColor, PaletteFormat, build_gradient_palette_from_primary, export_palette,
    extract_palette_from_rgba, is_builtin_palette_id,
};
use misa_rin_protocol::misarin::{
    CanvasTool, ColorPickerMode, PaletteExportFormat, TextAlign, TextOrientation, TextToolState,
};
use serde_json::json;

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // Color, Picker & Floating Palettes
    // =========================================================================

    pub(super) fn cmd_set_primary_color_argb(&mut self, argb: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let norm = normalize_opaque_color_argb(argb);
            core.set_primary_color(norm);
            let hex = crate::core_state::argb_to_hex(norm);
            core.actions.record_command(
                "misarin.set_primary_color_argb",
                json!({ "argb": norm as i64, "hex": hex }),
                None,
                "设置前景色",
                format!("前景色 {hex}"),
                vec![format!("颜色: {hex}")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_set_primary_color_hsv(
        &mut self,
        h: f64,
        s: f64,
        v: f64,
        alpha: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_primary_color_hsv_live(h, s, v, alpha);
            let hex = crate::core_state::argb_to_hex(core.prefs.primary_color);
            core.actions.record_command(
                "misarin.set_primary_color_hsv",
                json!({ "h": h, "s": s, "v": v, "alpha": alpha }),
                None,
                "设置前景色 (HSV)",
                format!("前景色 {hex}"),
                vec![format!(
                    "HSV: ({h:.0}°, {:.0}%, {:.0}%)",
                    s * 100.0,
                    v * 100.0
                )],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_set_primary_color_hex(&mut self, hex: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let argb = parse_hex_argb(&hex)
                .ok_or_else(|| CommandError::invalid_params("无效 HEX 颜色值"))?;
            core.set_primary_color(argb);
            core.actions.record_command(
                "misarin.set_primary_color_argb",
                json!({ "argb": argb as i64, "hex": hex }),
                None,
                "设置前景色",
                format!("前景色 {hex}"),
                vec![format!("颜色: {hex}")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_set_secondary_color_argb(&mut self, argb: i64) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let norm = normalize_opaque_color_argb(argb);
            core.secondary_color_argb = norm;
            let hex = crate::core_state::argb_to_hex(norm);
            core.actions.record_command(
                "misarin.set_secondary_color_argb",
                json!({ "argb": norm as i64, "hex": hex }),
                None,
                "设置背景色",
                format!("背景色 {hex}"),
                vec![format!("颜色: {hex}")],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_swap_primary_secondary_colors(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let prev_primary = core.prefs.primary_color;
            let prev_secondary = core.secondary_color_argb;
            core.secondary_color_argb = prev_primary;
            core.set_primary_color(prev_secondary);
            core.actions.record_command(
                "misarin.swap_primary_secondary_colors",
                json!({}),
                None,
                "交换前背景色",
                "交换前景色与背景色",
                vec!["操作: 交换前背景色".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_reset_default_colors(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.secondary_color_argb = 0xFFFF_FFFF;
            core.prefs.brush_tools_eraser_mode = false;
            core.set_primary_color(0xFF14_1416);
            core.actions.record_command(
                "misarin.reset_default_colors",
                json!({}),
                None,
                "重置默认颜色",
                "默认黑白前背景色",
                vec!["前景色 #141416 / 背景色 #FFFFFF".to_string()],
                false,
            );
            Ok(())
        })
    }

    pub(super) fn cmd_set_color_picker_mode(
        &mut self,
        mode: ColorPickerMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.color_picker_mode = mode;
            Ok(())
        })
    }

    pub(super) fn cmd_select_cel_color_line(
        &mut self,
        preset_index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let color = match preset_index {
                0 => 0xFFFF_0000u32,
                1 => 0xFF00_00FFu32,
                2 => 0xFF00_FF00u32,
                _ => {
                    return Err(CommandError::invalid_params(
                        "preset_index must be 0, 1, or 2",
                    ));
                }
            };
            core.prefs.color_line_color = color;
            core.set_primary_color(color);
            Ok(())
        })
    }

    pub(super) fn cmd_create_palette_card(&mut self, name: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let trimmed = name.trim();
            let final_name = if trimmed.is_empty() {
                format!("自定义色板 {}", core.palette_cards.len() + 1)
            } else {
                trimmed.to_string()
            };
            let card = create_palette_card(final_name.clone(), &[], core.palette_cards.len());
            core.add_palette_card_and_activate(card, true);
            core.status_notice = format!("已新建调色盘: {final_name}");
            Ok(())
        })
    }

    pub(super) fn cmd_rename_palette_card(
        &mut self,
        card_id: String,
        name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err(CommandError::invalid_params("调色盘名称不能为空"));
            }
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            core.palette_cards[idx].name = trimmed.to_string();
            core.save_palette_library();
            core.status_notice = format!("已重命名调色盘: {trimmed}");
            Ok(())
        })
    }

    pub(super) fn cmd_select_palette_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .palette_cards
                .iter()
                .position(|c| c.id == card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            core.active_palette_id = core.palette_cards[idx].id.clone();
            core.save_palette_library();
            Ok(())
        })
    }

    pub(super) fn cmd_select_palette_category(
        &mut self,
        card_id: String,
        category_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let card = &mut core.palette_cards[idx];
            if !card
                .swatches
                .iter()
                .any(|s| category_id.strip_prefix("category:") == Some(s.category.as_str()))
            {
                return Err(CommandError::invalid_params("未找到色板分类"));
            }
            card.selected_category = category_id;
            core.palette_revision += 1;
            Ok(())
        })
    }

    pub(super) fn cmd_edit_palette_swatch(
        &mut self,
        card_id: String,
        swatch_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let edit = if swatch_id.is_empty() {
                None
            } else {
                Some(
                    core.palette_cards[idx]
                        .swatches
                        .iter()
                        .find(|s| s.id == swatch_id)
                        .ok_or_else(|| CommandError::new("not_found", "未找到色块"))?
                        .clone(),
                )
            };
            for card in &mut core.palette_cards {
                card.editing_swatch = None;
            }
            core.palette_cards[idx].editing_swatch = edit;
            core.palette_revision += 1;
            Ok(())
        })
    }

    pub(super) fn cmd_set_palette_swatch_group(
        &mut self,
        card_id: String,
        swatch_id: String,
        category: String,
        group: String,
        tone: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let card = &core.palette_cards[idx];
            let index = card
                .swatches
                .iter()
                .position(|s| s.id == swatch_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到色块"))?;
            let mut category = category.trim().to_string();
            let mut group = group.trim().to_string();
            if !card.pack_id.is_empty() {
                // Editing localized labels must not fork an existing set after a locale switch.
                let display = core.localized_palette_card(card);
                let indices = std::iter::once(index).chain(0..card.swatches.len());
                if let Some(i) = indices
                    .clone()
                    .find(|&i| display.swatches[i].category == category)
                {
                    category.clone_from(&card.swatches[i].category);
                }
                if let Some(i) = indices.into_iter().find(|&i| {
                    display.swatches[i].group == group && card.swatches[i].category == category
                }) {
                    group.clone_from(&card.swatches[i].group);
                }
            }
            let card = &mut core.palette_cards[idx];
            card.selected_category = crate::palette_groups::category_id(&category);
            let swatch = &mut card.swatches[index];
            swatch.category = category;
            swatch.group = group;
            swatch.tone = tone.trim().to_string();
            card.editing_swatch = None;
            core.save_palette_library();
            Ok(())
        })
    }

    pub(super) fn cmd_open_palette_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .palette_cards
                .iter()
                .position(|c| c.id == card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            core.active_palette_id = core.palette_cards[idx].id.clone();
            core.save_palette_library();
            core.bump_palette_open_revision();
            Ok(())
        })
    }

    pub(super) fn cmd_add_primary_color_to_palette(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let primary = core.prefs.primary_color;
            let idx = match core.resolve_palette_card_index(&card_id) {
                Some(idx) => idx,
                None if card_id.trim().is_empty() => {
                    let card = create_palette_card(
                        format!("自定义色板 {}", core.palette_cards.len() + 1),
                        &[],
                        core.palette_cards.len(),
                    );
                    core.add_palette_card_and_activate(card, false);
                    core.palette_cards.len() - 1
                }
                None => return Err(CommandError::new("not_found", "未找到调色盘卡片")),
            };
            let card = &mut core.palette_cards[idx];
            card.selected_category = crate::palette_groups::category_id("");
            let next_index = card.swatches.len();
            let card_id_owned = card.id.clone();
            card.swatches.push(build_palette_swatch(
                &card_id_owned,
                next_index,
                primary,
                String::new(),
            ));
            rebuild_palette_card_swatches(card);
            let card_name = card.name.clone();
            let hex = argb_to_hex(primary);
            core.save_palette_library();
            core.status_notice = format!("已将 {hex} 加入「{card_name}」");
            Ok(())
        })
    }

    pub(super) fn cmd_add_color_to_palette(
        &mut self,
        card_id: String,
        argb: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let norm = normalize_opaque_color_argb(argb);
            let idx = match core.resolve_palette_card_index(&card_id) {
                Some(idx) => idx,
                None if card_id.trim().is_empty() => {
                    let card = create_palette_card(
                        format!("自定义色板 {}", core.palette_cards.len() + 1),
                        &[],
                        core.palette_cards.len(),
                    );
                    core.add_palette_card_and_activate(card, false);
                    core.palette_cards.len() - 1
                }
                None => return Err(CommandError::new("not_found", "未找到调色盘卡片")),
            };
            let card = &mut core.palette_cards[idx];
            card.selected_category = crate::palette_groups::category_id("");
            let next_index = card.swatches.len();
            let card_id_owned = card.id.clone();
            card.swatches.push(build_palette_swatch(
                &card_id_owned,
                next_index,
                norm,
                String::new(),
            ));
            rebuild_palette_card_swatches(card);
            let card_name = card.name.clone();
            let hex = argb_to_hex(norm);
            core.save_palette_library();
            core.status_notice = format!("已将 {hex} 加入「{card_name}」");
            Ok(())
        })
    }

    pub(super) fn cmd_remove_color_from_palette(
        &mut self,
        card_id: String,
        index: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let card = &mut core.palette_cards[idx];
            if index < 0 || (index as usize) >= card.swatches.len() {
                return Err(CommandError::invalid_params("色块索引越界"));
            }
            card.swatches.remove(index as usize);
            rebuild_palette_card_swatches(card);
            let card_name = card.name.clone();
            core.save_palette_library();
            core.status_notice = format!("已从「{card_name}」移除色块");
            Ok(())
        })
    }

    pub(super) fn cmd_set_palette_extract_count(
        &mut self,
        color_count: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.palette_extract_count = color_count.clamp(2, 32);
            Ok(())
        })
    }

    pub(super) fn cmd_extract_palette_from_canvas(
        &mut self,
        color_count: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let count = color_count.clamp(2, 32) as usize;
            let (w, h, rgba) = {
                let doc = core.active_doc_mut();
                (doc.width, doc.height, doc.ensure_composite_rgba(false))
            };
            let colors = extract_palette_from_rgba(&rgba, w, h, count);
            if colors.len() < 2 {
                core.status_notice =
                    "画布有效颜色不足（至少需要 2 种不透明颜色），未创建调色盘".to_string();
                return Ok(());
            }
            let card =
                create_palette_card("画布提色".to_string(), &colors, core.palette_cards.len());
            let extracted_len = colors.len();
            core.add_palette_card_and_activate(card, true);
            core.status_notice = format!("已提取 {extracted_len} 色调色盘");
            Ok(())
        })
    }

    pub(super) fn cmd_generate_gradient_palette(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let primary = PaletteColor::from_argb32(core.prefs.primary_color);
            let colors = build_gradient_palette_from_primary(primary);
            let name = format!("主色渐变 {}", primary.with_alpha(0xFF).to_hex());
            let card = create_palette_card(name, &colors, core.palette_cards.len());
            let count = card.color_count;
            core.add_palette_card_and_activate(card, true);
            core.status_notice = format!("已生成 {count} 色主色渐变调色盘");
            Ok(())
        })
    }

    pub(super) fn cmd_import_palette_file(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| Self::import_palette_into_core(core, &path))
    }

    pub(super) fn cmd_export_palette_file(
        &mut self,
        card_id: String,
        format: PaletteExportFormat,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let idx = core
                .resolve_palette_card_index(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到调色盘卡片"))?;
            let card = &core.palette_cards[idx];
            let colors: Vec<PaletteColor> = card
                .colors_argb
                .iter()
                .map(|&c| PaletteColor::from_argb32(c as u32))
                .collect();
            let (fmt, ext) = match format {
                PaletteExportFormat::Gpl => (PaletteFormat::Gimp, "gpl"),
                PaletteExportFormat::Ase => (PaletteFormat::Aseprite, "ase"),
                PaletteExportFormat::Aseprite => (PaletteFormat::Aseprite, "aseprite"),
                PaletteExportFormat::Json => (PaletteFormat::Json, "json"),
            };
            let bytes = if fmt == PaletteFormat::Json {
                crate::palette_groups::encode_json(card, &card.name)
            } else {
                export_palette(fmt, &card.name, &colors)
            }
            .map_err(|e| CommandError::new("palette_export_failed", e.to_string()))?;
            let target = file_io::normalize_export_path_ext(&path, ext);
            let display = file_io::write_bytes(&target, &bytes)?;
            core.status_notice = format!("已导出调色盘: {display}");
            Ok(())
        })
    }

    pub(super) fn cmd_remove_palette_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some(card) = core.palette_cards.iter().find(|c| c.id == card_id) {
                if card.is_builtin || is_builtin_palette_id(&card.id) {
                    return Err(CommandError::new(
                        "cannot_delete_builtin_palette",
                        "无法删除内置调色盘",
                    ));
                }
            }
            let prev_len = core.palette_cards.len();
            core.palette_cards.retain(|c| c.id != card_id);
            if core.palette_cards.len() != prev_len {
                core.ensure_valid_active_palette();
                core.save_palette_library();
                core.status_notice = "已删除调色盘".to_string();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_move_palette_card(
        &mut self,
        card_id: String,
        x: f64,
        y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some(card) = core.palette_cards.iter_mut().find(|c| c.id == card_id) {
                card.pos_x = x;
                card.pos_y = y;
                core.save_palette_library();
            }
            Ok(())
        })
    }

    // =========================================================================
    // Manga Horizontal / Vertical Text Tool
    // =========================================================================

    pub(super) fn cmd_update_text_tool(
        &mut self,
        draft: TextToolState,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let before = core
                .text_tool
                .session_active
                .then(|| core.capture_text_draft_snapshot());
            let fonts = std::mem::take(&mut core.text_tool.available_fonts);
            let session_active = core.text_tool.session_active;
            let session_seq = core.text_tool.session_seq;
            core.text_tool = draft;
            core.text_tool.available_fonts = fonts;
            core.text_tool.font_items.clear();
            core.text_tool.session_active = session_active;
            core.text_tool.session_seq = session_seq;
            if core.text_tool.session_active {
                core.text_editor.sync_bounds(&core.text_tool.text);
                if let Some(prev) = before {
                    let after = core.capture_text_draft_snapshot();
                    if prev != after {
                        core.text_editor.push_undo_snapshot(prev);
                        core.rebuild_active_text_preview();
                    }
                }
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_text_tool_content(
        &mut self,
        text: String,
        font_family: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next_font = if !font_family.trim().is_empty() {
                Some(font_family)
            } else {
                None
            };
            let text_changed = core.text_tool.text != text;
            let font_changed = next_font
                .as_deref()
                .is_some_and(|f| core.text_tool.font_family != f);
            if !text_changed && !font_changed {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            let old_len = core.text_tool.text.len();
            let caret_was_at_end =
                core.text_editor.cursor_byte == old_len && core.text_editor.anchor_byte == old_len;
            core.text_tool.text = text;
            if let Some(f) = next_font {
                core.text_tool.font_family = f;
            }
            if core.text_tool.session_active {
                core.text_editor.clear_preedit();
                if caret_was_at_end {
                    let new_len = core.text_tool.text.len();
                    core.text_editor.cursor_byte = new_len;
                    core.text_editor.anchor_byte = new_len;
                } else {
                    core.text_editor.sync_bounds(&core.text_tool.text);
                }
                core.text_editor.bump_caret_rev();
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_set_text_tool_style(
        &mut self,
        font_size: f64,
        line_height: f64,
        letter_spacing: f64,
        align: TextAlign,
        orientation: TextOrientation,
        antialias: bool,
        stroke_enabled: bool,
        stroke_color_argb: i64,
        stroke_width: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next_font_size = font_size.clamp(6.0, 1000.0);
            let next_line_height = line_height.clamp(0.5, 3.0);
            let next_letter_spacing = letter_spacing.clamp(-100.0, 200.0);
            let next_stroke_color = normalize_opaque_color_argb(stroke_color_argb) as i64;
            let next_stroke_width = stroke_width.clamp(0.5, 20.0);
            let changed = (core.text_tool.font_size - next_font_size).abs() > 1e-6
                || (core.text_tool.line_height - next_line_height).abs() > 1e-6
                || (core.text_tool.letter_spacing - next_letter_spacing).abs() > 1e-6
                || core.text_tool.align != align
                || core.text_tool.orientation != orientation
                || core.text_tool.antialias != antialias
                || core.text_tool.stroke_enabled != stroke_enabled
                || core.text_tool.stroke_color_argb != next_stroke_color
                || (core.text_tool.stroke_width - next_stroke_width).abs() > 1e-6;
            if !changed {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            core.text_tool.font_size = next_font_size;
            core.text_tool.line_height = next_line_height;
            core.text_tool.letter_spacing = next_letter_spacing;
            core.text_tool.align = align;
            core.text_tool.orientation = orientation;
            core.text_tool.antialias = antialias;
            core.text_tool.stroke_enabled = stroke_enabled;
            core.text_tool.stroke_color_argb = next_stroke_color;
            core.text_tool.stroke_width = next_stroke_width;
            if core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_preview_text_tool_style(
        &mut self,
        font_size: f64,
        line_height: f64,
        letter_spacing: f64,
        align: TextAlign,
        orientation: TextOrientation,
        antialias: bool,
        stroke_enabled: bool,
        stroke_color_argb: i64,
        stroke_width: f64,
    ) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_perspective_transaction();
            if core.text_tool.session_active && core.pending_text_draft_undo.is_none() {
                core.pending_text_draft_undo = Some(PendingTextDraftTransaction {
                    initial_snapshot: core.capture_text_draft_snapshot(),
                });
            }
            let next_font_size = font_size.clamp(6.0, 1000.0);
            let next_line_height = line_height.clamp(0.5, 3.0);
            let next_letter_spacing = letter_spacing.clamp(-100.0, 200.0);
            let next_stroke_color = normalize_opaque_color_argb(stroke_color_argb) as i64;
            let next_stroke_width = stroke_width.clamp(0.5, 20.0);
            let changed = (core.text_tool.font_size - next_font_size).abs() > 1e-6
                || (core.text_tool.line_height - next_line_height).abs() > 1e-6
                || (core.text_tool.letter_spacing - next_letter_spacing).abs() > 1e-6
                || core.text_tool.align != align
                || core.text_tool.orientation != orientation
                || core.text_tool.antialias != antialias
                || core.text_tool.stroke_enabled != stroke_enabled
                || core.text_tool.stroke_color_argb != next_stroke_color
                || (core.text_tool.stroke_width - next_stroke_width).abs() > 1e-6;
            core.text_tool.font_size = next_font_size;
            core.text_tool.line_height = next_line_height;
            core.text_tool.letter_spacing = next_letter_spacing;
            core.text_tool.align = align;
            core.text_tool.orientation = orientation;
            core.text_tool.antialias = antialias;
            core.text_tool.stroke_enabled = stroke_enabled;
            core.text_tool.stroke_color_argb = next_stroke_color;
            core.text_tool.stroke_width = next_stroke_width;
            if changed && core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_commit_text_tool_style(
        &mut self,
        font_size: f64,
        line_height: f64,
        letter_spacing: f64,
        align: TextAlign,
        orientation: TextOrientation,
        antialias: bool,
        stroke_enabled: bool,
        stroke_color_argb: i64,
        stroke_width: f64,
    ) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_perspective_transaction();
            let before = core
                .pending_text_draft_undo
                .take()
                .map(|tx| tx.initial_snapshot)
                .or_else(|| {
                    core.text_tool
                        .session_active
                        .then(|| core.capture_text_draft_snapshot())
                });
            let next_font_size = font_size.clamp(6.0, 1000.0);
            let next_line_height = line_height.clamp(0.5, 3.0);
            let next_letter_spacing = letter_spacing.clamp(-100.0, 200.0);
            let next_stroke_color = normalize_opaque_color_argb(stroke_color_argb) as i64;
            let next_stroke_width = stroke_width.clamp(0.5, 20.0);
            let live_changed = (core.text_tool.font_size - next_font_size).abs() > 1e-6
                || (core.text_tool.line_height - next_line_height).abs() > 1e-6
                || (core.text_tool.letter_spacing - next_letter_spacing).abs() > 1e-6
                || core.text_tool.align != align
                || core.text_tool.orientation != orientation
                || core.text_tool.antialias != antialias
                || core.text_tool.stroke_enabled != stroke_enabled
                || core.text_tool.stroke_color_argb != next_stroke_color
                || (core.text_tool.stroke_width - next_stroke_width).abs() > 1e-6;
            core.text_tool.font_size = next_font_size;
            core.text_tool.line_height = next_line_height;
            core.text_tool.letter_spacing = next_letter_spacing;
            core.text_tool.align = align;
            core.text_tool.orientation = orientation;
            core.text_tool.antialias = antialias;
            core.text_tool.stroke_enabled = stroke_enabled;
            core.text_tool.stroke_color_argb = next_stroke_color;
            core.text_tool.stroke_width = next_stroke_width;
            if core.text_tool.session_active {
                if let Some(prev) = before {
                    let after = core.capture_text_draft_snapshot();
                    if prev != after {
                        core.text_editor.push_undo_snapshot(prev);
                    }
                }
                if live_changed {
                    core.rebuild_active_text_preview();
                }
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_text_tool_font(
        &mut self,
        font_family: String,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.text_tool.font_family == font_family {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            core.text_tool.font_family = font_family;
            if core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_text_tool_decorations(
        &mut self,
        bold: bool,
        italic: bool,
        underline: bool,
        strikethrough: bool,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.text_tool.bold == bold
                && core.text_tool.italic == italic
                && core.text_tool.underline == underline
                && core.text_tool.strikethrough == strikethrough
            {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            core.text_tool.bold = bold;
            core.text_tool.italic = italic;
            core.text_tool.underline = underline;
            core.text_tool.strikethrough = strikethrough;
            if core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_text_tool_rotation(
        &mut self,
        rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next_rot = crate::text_editor::normalize_rotation_deg(rotation_deg);
            if (core.text_tool.rotation_deg - next_rot).abs() <= 1e-6 {
                return Ok(());
            }
            if core.text_tool.session_active {
                let snap = core.capture_text_draft_snapshot();
                core.text_editor.push_undo_snapshot(snap);
            }
            core.text_tool.rotation_deg = next_rot;
            if core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_preview_text_tool_rotation(
        &mut self,
        rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_perspective_transaction();
            if core.text_tool.session_active && core.pending_text_draft_undo.is_none() {
                core.pending_text_draft_undo = Some(PendingTextDraftTransaction {
                    initial_snapshot: core.capture_text_draft_snapshot(),
                });
            }
            let next_rot = crate::text_editor::normalize_rotation_deg(rotation_deg);
            let changed = (core.text_tool.rotation_deg - next_rot).abs() > 1e-6;
            core.text_tool.rotation_deg = next_rot;
            if changed && core.text_tool.session_active {
                core.rebuild_active_text_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_commit_text_tool_rotation(
        &mut self,
        rotation_deg: f64,
    ) -> Result<(), CommandError> {
        self.with_core_raw(true, |core| {
            let _ = core.flush_pending_opacity_transaction();
            let _ = core.flush_pending_perspective_transaction();
            let before = core
                .pending_text_draft_undo
                .take()
                .map(|tx| tx.initial_snapshot)
                .or_else(|| {
                    core.text_tool
                        .session_active
                        .then(|| core.capture_text_draft_snapshot())
                });
            let next_rot = crate::text_editor::normalize_rotation_deg(rotation_deg);
            let live_changed = (core.text_tool.rotation_deg - next_rot).abs() > 1e-6;
            core.text_tool.rotation_deg = next_rot;
            if core.text_tool.session_active {
                if let Some(prev) = before {
                    let after = core.capture_text_draft_snapshot();
                    if prev != after {
                        core.text_editor.push_undo_snapshot(prev);
                    }
                }
                if live_changed {
                    core.rebuild_active_text_preview();
                }
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_text_tool_color(&mut self, argb: i64) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let next = normalize_opaque_color_argb(argb);
            if core.prefs.primary_color == next {
                return Ok(());
            }
            core.set_primary_color(next);
            Ok(())
        })
    }

    pub(super) fn cmd_toggle_text_box_mode(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.toggle_text_box_mode();
            Ok(())
        })
    }

    pub(super) fn cmd_create_or_update_text_layer(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            if core.text_tool.session_active {
                core.commit_text_session()
                    .map_err(|e| CommandError::new("text_render_failed", e))?;
                return Ok(());
            }

            // Backward-compatible direct creation/update path when no live session is active.
            let limit = core.prefs.history_limit as usize;
            let text_data = core.current_text_data();
            let locale = core.effective_locale_tag();
            let target_id = if let Some(edit_id) = core.text_tool.editing_layer_id.clone() {
                if core.active_doc().layer_index(&edit_id).is_some() {
                    core.active_doc_mut().push_undo(limit);
                    edit_id
                } else {
                    let doc = core.active_doc_mut();
                    doc.push_undo(limit);
                    let layer = LiveLayer::blank(
                        crate::i18n::text_layer_default_name(locale),
                        doc.width,
                        doc.height,
                    );
                    let id = layer.id.clone();
                    doc.layers.push(layer);
                    doc.selected_layer_id = id.clone();
                    doc.invalidate_tier_cache();
                    id
                }
            } else {
                let doc = core.active_doc_mut();
                doc.push_undo(limit);
                let title_preview: String = text_data.text.chars().take(12).collect();
                let name = if title_preview.trim().is_empty() {
                    crate::i18n::text_layer_default_name(locale).to_string()
                } else {
                    crate::i18n::text_layer_titled_name(locale, &title_preview)
                };
                let layer = LiveLayer::blank(name, doc.width, doc.height);
                let id = layer.id.clone();
                doc.layers.push(layer);
                doc.selected_layer_id = id.clone();
                doc.invalidate_tier_cache();
                id
            };

            let td_for_record = text_data.clone();
            let active_idx = core.active_doc_index;
            let text_engine = &mut core.text_engine;
            let doc = &mut core.documents[active_idx];
            doc.render_text_into_layer(text_engine, &target_id, text_data)
                .map_err(|e| CommandError::new("text_render_failed", e))?;
            core.text_tool.editing_layer_id = Some(target_id);
            core.schedule_thumbnail_refresh();
            core.record_text_layer_step(&td_for_record);
            core.status_notice = "已渲染文本图层".to_string();
            Ok(())
        })
    }

    pub(super) fn cmd_commit_text_session(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.commit_text_session()
                .map_err(|e| CommandError::new("text_render_failed", e))?;
            Ok(())
        })
    }

    pub(super) fn cmd_cancel_text_session(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.cancel_text_session();
            Ok(())
        })
    }

    pub(super) fn cmd_edit_text_layer(&mut self, layer_id: String) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            core.begin_edit_text_layer(&layer_id)
                .map_err(|e| CommandError::new("edit_text_failed", e))?;
            core.active_tool = CanvasTool::Text;
            core.dismiss_text_layer_guard();
            Ok(())
        })
    }

    // =========================================================================
    // Floating Reference Image Cards
    // =========================================================================

    pub(super) fn cmd_add_reference_from_canvas(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let (doc_id, w, h, rgba, title) = {
                let doc = core.active_doc_mut();
                (
                    doc.id.clone(),
                    doc.width,
                    doc.height,
                    doc.ensure_composite_rgba(false),
                    doc.title.clone(),
                )
            };
            let card = create_reference_card(
                format!("快照: {title}"),
                w,
                h,
                rgba,
                core.reference_cards.len(),
                Some(doc_id),
            );
            core.active_reference_id = card.id.clone();
            core.reference_cards.push(card);
            core.sync_live_canvas_ref_flag();
            core.panels.reference_panel_open = true;
            core.panels.reference_open_revision =
                core.panels.reference_open_revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            core.status_notice = "已从画布创建实时参考图卡片".to_string();
            Ok(())
        })
    }

    pub(super) fn cmd_import_reference_image(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = file_io::read_bytes(&path)?;
            let decoded = decode_bitmap_or_svg(&bytes, Some(core.svg_raster_size_px as u32))
                .map_err(|e| CommandError::new("decode_failed", e.to_string()))?;
            let name = file_io::display_name(&path);
            let title = if name.trim().is_empty() {
                "参考图".to_string()
            } else {
                name
            };
            let card = create_reference_card(
                title,
                decoded.width,
                decoded.height,
                decoded.rgba,
                core.reference_cards.len(),
                None,
            );
            core.active_reference_id = card.id.clone();
            core.reference_cards.push(card);
            core.panels.reference_panel_open = true;
            core.panels.reference_open_revision =
                core.panels.reference_open_revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            core.status_notice = "已导入参考图卡片".to_string();
            Ok(())
        })
    }

    pub(super) fn cmd_select_reference_card(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.reference_cards.iter().any(|c| c.id == card_id) {
                return Err(CommandError::new("not_found", "未找到参考图卡片"));
            }
            core.active_reference_id = card_id;
            core.panels.reference_panel_open = true;
            core.panels.reference_open_revision =
                core.panels.reference_open_revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            Ok(())
        })
    }

    pub(super) fn cmd_zoom_reference_card(
        &mut self,
        card_id: String,
        factor: f64,
    ) -> Result<(), CommandError> {
        if !factor.is_finite() || factor <= 0.0 {
            return Err(CommandError::invalid_params("factor must be positive"));
        }
        self.with_core(false, |core| {
            let card = core
                .resolve_reference_card_mut(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到参考图卡片"))?;
            card.zoom = (card.zoom * factor).clamp(
                crate::core_state::REF_CARD_ZOOM_MIN,
                crate::core_state::REF_CARD_ZOOM_MAX,
            );
            card.revision = card.revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            Ok(())
        })
    }

    pub(super) fn cmd_reset_reference_card_view(
        &mut self,
        card_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let card = core
                .resolve_reference_card_mut(&card_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到参考图卡片"))?;
            card.zoom = 1.0;
            card.pan_x = 0.0;
            card.pan_y = 0.0;
            card.revision = card.revision.saturating_add(1);
            native_bridge::bump_ref_revision();
            Ok(())
        })
    }

    pub(super) fn cmd_update_reference_card(
        &mut self,
        card_id: String,
        pos_x: f64,
        pos_y: f64,
        width: f64,
        height: f64,
        zoom: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if let Some(card) = core.resolve_reference_card_mut(&card_id) {
                card.pos_x = pos_x;
                card.pos_y = pos_y;
                card.width = width.clamp(80.0, 2000.0);
                card.height = height.clamp(80.0, 2000.0);
                card.zoom = zoom.clamp(
                    crate::core_state::REF_CARD_ZOOM_MIN,
                    crate::core_state::REF_CARD_ZOOM_MAX,
                );
                card.pan_x = pan_x;
                card.pan_y = pan_y;
                card.revision = card.revision.saturating_add(1);
                native_bridge::bump_ref_revision();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_close_reference_card(&mut self, card_id: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.reference_cards.retain(|c| c.id != card_id);
            mem_images::remove_slot(&format!("ref/{card_id}"));
            if core.active_reference_id == card_id {
                core.active_reference_id = core
                    .reference_cards
                    .last()
                    .map(|c| c.id.clone())
                    .unwrap_or_default();
            }
            core.sync_live_canvas_ref_flag();
            native_bridge::bump_ref_revision();
            Ok(())
        })
    }

    pub(super) fn cmd_eyedrop_reference_preview(
        &mut self,
        card_id: String,
        u: f64,
        v: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let argb = core
                .sample_reference_card_argb(&card_id, u, v)
                .ok_or_else(|| CommandError::new("not_found", "未找到参考图卡片或采样越界"))?;
            core.set_primary_color_preview(argb);
            Ok(())
        })
    }

    pub(super) fn cmd_eyedrop_reference_card(
        &mut self,
        card_id: String,
        u: f64,
        v: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let argb = core
                .sample_reference_card_argb(&card_id, u, v)
                .ok_or_else(|| CommandError::new("not_found", "未找到参考图卡片或采样越界"))?;
            core.set_primary_color(argb);
            Ok(())
        })
    }
}
