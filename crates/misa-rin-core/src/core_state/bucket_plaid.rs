//! Bucket plaid texture presets, plugin sync, thumbnail rendering, custom preset editor,
//! and Plan B interactive locked-region drag preview session.

use super::*;
use misa_rin_engine::api::bucket_fill::{
    PlaidBand, PlaidBandAxis, PlaidBandRole, PlaidColorMode as EnginePlaidColorMode, PlaidPattern,
    default_plaid_bands, render_plaid_preview_rgba,
};
use misa_rin_formats::bucket_plaid::{
    BucketPlaidPreset, PlaidBandAxisSpec, PlaidBandRoleSpec, PlaidBandSpec, format_hex_rgb,
    parse_hex_argb as parse_plaid_hex_argb, save_custom_plaid_presets,
};
use misa_rin_formats::preferences::{
    BUCKET_PLAID_PREF_MAX_ANGLE_DEG, BUCKET_PLAID_PREF_MAX_TILE_SIZE,
    BUCKET_PLAID_PREF_MIN_ANGLE_DEG, BUCKET_PLAID_PREF_MIN_TILE_SIZE, PlaidColorModePreference,
};
use misa_rin_protocol::misarin::{
    BucketPlaidPresetItem, PlaidColorMode as ProtoPlaidColorMode, PlaidEditorState,
};

const PLAID_THUMB_W: u32 = 96;
const PLAID_THUMB_H: u32 = 64;
const PLAID_ACTIVE_PREVIEW_W: u32 = 160;
const PLAID_ACTIVE_PREVIEW_H: u32 = 44;
const PLAID_EDITOR_PREVIEW_W: u32 = 280;
const PLAID_EDITOR_PREVIEW_H: u32 = 140;

/// Runtime draft state for the custom bucket plaid preset editor dialog.
#[derive(Clone, Debug)]
pub struct PlaidEditorRuntime {
    pub editing_preset_id: String,
    pub editing_is_custom: bool,
    pub name: String,
    pub structure_id: String,
    pub base_hex: String,
    pub primary_hex: String,
    pub secondary_hex: String,
    pub accent_hex: String,
    pub tile_size: f64,
    pub twill: bool,
    pub preview_image: bern::media::MediaSource,
    pub error_message: String,
}

impl Default for PlaidEditorRuntime {
    fn default() -> Self {
        Self {
            editing_preset_id: String::new(),
            editing_is_custom: false,
            name: String::new(),
            structure_id: String::new(),
            base_hex: "#8B1E2D".to_string(),
            primary_hex: "#1F2A44".to_string(),
            secondary_hex: "#2B5B3F".to_string(),
            accent_hex: "#F2D16B".to_string(),
            tile_size: 96.0,
            twill: true,
            preview_image: mem_images::blank_placeholder(),
            error_message: String::new(),
        }
    }
}

/// Active Plan B interactive locked-region bucket plaid drag session.
pub struct BucketDragSession {
    pub doc_id: String,
    pub preview: crate::document::DocumentBucketPreview,
    pub anchor: Point2,
    pub current: Point2,
    pub fill_color_argb: u32,
    pub preset: BucketPlaidPreset,
    pub color_mode: PlaidColorModePreference,
    pub twill_enabled: bool,
    pub angle_deg: f32,
    pub tile_size: f32,
    pub last_rendered_angle_deg: f32,
    pub last_rendered_tile_size: f32,
    pub dragged: bool,
    pub scale_unlocked: bool,
    pub history_limit: usize,
    pub tolerance: i32,
    pub fill_gap: i32,
    pub antialias_level: i32,
    pub sample_all_layers: bool,
    pub contiguous: bool,
    pub swallow_color_line: bool,
}

pub fn plaid_color_mode_from_pref(mode: PlaidColorModePreference) -> ProtoPlaidColorMode {
    match mode {
        PlaidColorModePreference::PresetFull => ProtoPlaidColorMode::PresetFull,
        PlaidColorModePreference::TransparentOverlay => ProtoPlaidColorMode::TransparentOverlay,
        PlaidColorModePreference::ForegroundDerived => ProtoPlaidColorMode::ForegroundDerived,
    }
}

pub fn plaid_color_mode_to_pref(mode: ProtoPlaidColorMode) -> PlaidColorModePreference {
    match mode {
        ProtoPlaidColorMode::PresetFull => PlaidColorModePreference::PresetFull,
        ProtoPlaidColorMode::TransparentOverlay => PlaidColorModePreference::TransparentOverlay,
        ProtoPlaidColorMode::ForegroundDerived => PlaidColorModePreference::ForegroundDerived,
    }
}

pub fn plaid_color_mode_to_engine(mode: PlaidColorModePreference) -> EnginePlaidColorMode {
    match mode {
        PlaidColorModePreference::PresetFull => EnginePlaidColorMode::PresetFull,
        PlaidColorModePreference::TransparentOverlay => EnginePlaidColorMode::TransparentOverlay,
        PlaidColorModePreference::ForegroundDerived => EnginePlaidColorMode::ForegroundDerived,
    }
}

pub fn plaid_color_mode_action_tag(mode: PlaidColorModePreference) -> &'static str {
    match mode {
        PlaidColorModePreference::PresetFull => "preset_full",
        PlaidColorModePreference::TransparentOverlay => "transparent_overlay",
        PlaidColorModePreference::ForegroundDerived => "foreground_derived",
    }
}

pub fn plaid_color_mode_from_action_tag(tag: &str) -> PlaidColorModePreference {
    match tag.trim().to_ascii_lowercase().as_str() {
        "transparent_overlay" | "transparentoverlay" => {
            PlaidColorModePreference::TransparentOverlay
        }
        "foreground_derived" | "foregroundderived" => PlaidColorModePreference::ForegroundDerived,
        _ => PlaidColorModePreference::PresetFull,
    }
}

pub fn plaid_bands_from_specs(specs: &[PlaidBandSpec]) -> Vec<PlaidBand> {
    if specs.is_empty() {
        return default_plaid_bands();
    }
    specs
        .iter()
        .map(|s| {
            let role = match s.role {
                PlaidBandRoleSpec::Primary => PlaidBandRole::Primary,
                PlaidBandRoleSpec::Secondary => PlaidBandRole::Secondary,
                PlaidBandRoleSpec::Accent => PlaidBandRole::Accent,
            };
            let axis = match s.axis {
                PlaidBandAxisSpec::Both => PlaidBandAxis::Both,
                PlaidBandAxisSpec::Warp => PlaidBandAxis::Warp,
                PlaidBandAxisSpec::Weft => PlaidBandAxis::Weft,
            };
            PlaidBand::new(s.center, s.width, role, s.opacity, axis)
        })
        .collect()
}

pub fn round_plaid_tile_size(size: f64) -> f64 {
    if !size.is_finite() {
        return 96.0;
    }
    (size.clamp(
        BUCKET_PLAID_PREF_MIN_TILE_SIZE,
        BUCKET_PLAID_PREF_MAX_TILE_SIZE,
    ) * 10.0)
        .round()
        / 10.0
}

pub fn round_plaid_angle_deg(angle: f64) -> f64 {
    if !angle.is_finite() {
        return 0.0;
    }
    let mut wrapped = angle;
    if wrapped > 180.0 || wrapped < -180.0 {
        wrapped = (wrapped + 180.0).rem_euclid(360.0) - 180.0;
    }
    let rounded = (wrapped.clamp(
        BUCKET_PLAID_PREF_MIN_ANGLE_DEG,
        BUCKET_PLAID_PREF_MAX_ANGLE_DEG,
    ) * 10.0)
        .round()
        / 10.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn shortest_angle_diff_deg(a: f32, b: f32) -> f32 {
    ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs()
}

fn build_plaid_pattern(
    preset: &BucketPlaidPreset,
    fallback_bands: Option<&[PlaidBandSpec]>,
    tile_size: f32,
    angle_deg: f32,
    origin_x: f32,
    origin_y: f32,
    color_mode: PlaidColorModePreference,
    twill_enabled: bool,
) -> PlaidPattern {
    let band_specs = if !preset.bands.is_empty() {
        preset.bands.as_slice()
    } else if let Some(fb) = fallback_bands {
        fb
    } else {
        &[]
    };
    PlaidPattern {
        tile_size,
        angle_deg,
        origin_x,
        origin_y,
        base_color: preset.base_color,
        primary_color: preset.primary_color,
        secondary_color: preset.secondary_color,
        accent_color: preset.accent_color,
        color_mode: plaid_color_mode_to_engine(color_mode),
        twill_enabled,
        bands: plaid_bands_from_specs(band_specs),
    }
}

impl CoreState {
    #[inline]
    pub fn bucket_plaid_available(&self) -> bool {
        !self.plugin_bucket_plaid_presets.is_empty()
    }

    pub fn find_bucket_plaid_preset(&self, preset_id: &str) -> Option<&BucketPlaidPreset> {
        let needle = preset_id.trim();
        if needle.is_empty() {
            return None;
        }
        self.plugin_bucket_plaid_presets
            .iter()
            .find(|p| p.id == needle)
            .or_else(|| {
                self.custom_bucket_plaid_presets
                    .iter()
                    .find(|p| p.id == needle)
            })
    }

    pub fn active_bucket_plaid_preset(&self) -> Option<&BucketPlaidPreset> {
        if !self.bucket_plaid_available() {
            return None;
        }
        self.find_bucket_plaid_preset(&self.prefs.bucket_plaid_preset_id)
            .or_else(|| self.plugin_bucket_plaid_presets.first())
            .or_else(|| self.custom_bucket_plaid_presets.first())
    }

    fn resolve_structure_bands(&self, structure_id: &str) -> Option<&[PlaidBandSpec]> {
        let sid = structure_id.trim();
        if !sid.is_empty() {
            if let Some(found) = self
                .plugin_bucket_plaid_presets
                .iter()
                .find(|p| (p.structure_id == sid || p.id == sid) && !p.bands.is_empty())
            {
                return Some(found.bands.as_slice());
            }
        }
        self.plugin_bucket_plaid_presets
            .iter()
            .find(|p| !p.bands.is_empty())
            .map(|p| p.bands.as_slice())
    }

    pub(crate) fn build_bucket_plaid_pattern(
        &self,
        preset: &BucketPlaidPreset,
        tile_size: f32,
        angle_deg: f32,
        origin_x: f32,
        origin_y: f32,
        color_mode: PlaidColorModePreference,
        twill_enabled: bool,
    ) -> BucketPattern {
        let fallback = if preset.bands.is_empty() {
            self.resolve_structure_bands(&preset.structure_id)
        } else {
            None
        };
        BucketPattern::plaid(build_plaid_pattern(
            preset,
            fallback,
            tile_size,
            angle_deg,
            origin_x,
            origin_y,
            color_mode,
            twill_enabled,
        ))
    }

    pub fn current_bucket_plaid_pattern_at(&self, origin_x: f32, origin_y: f32) -> BucketPattern {
        let Some(preset) = self.active_bucket_plaid_preset().cloned() else {
            return BucketPattern::SOLID;
        };
        self.build_bucket_plaid_pattern(
            &preset,
            self.prefs.bucket_plaid_tile_size as f32,
            self.prefs.bucket_plaid_angle_deg as f32,
            origin_x,
            origin_y,
            self.prefs.bucket_plaid_color_mode,
            self.prefs.bucket_plaid_twill,
        )
    }

    /// Synchronize enabled plugin bucket textures, fallback unavailable Plaid mode to Solid,
    /// ensure valid active preset id, and re-render all plaid thumbnails & previews.
    pub fn sync_bucket_texture_plugins(&mut self) {
        let prev_ids: Vec<String> = self.bucket_plaid_preset_previews.keys().cloned().collect();
        self.plugin_bucket_plaid_presets = self.plugins.collect_enabled_bucket_textures();
        let available = self.bucket_plaid_available();

        if !available {
            self.cancel_bucket_drag_session();
            if self.active_dialog == DialogKind::PlaidPresetEditor {
                self.active_dialog = DialogKind::None;
            }
            if self.prefs.bucket_texture == BucketTexturePreference::Plaid {
                self.prefs.bucket_texture = BucketTexturePreference::Solid;
                self.refresh_bucket_texture_preview();
                self.save_preferences_best_effort();
            }
            for id in prev_ids {
                mem_images::remove_slot(&format!("bucket_plaid_preset_{id}"));
            }
            self.bucket_plaid_preset_previews.clear();
            self.bucket_plaid_active_preview = mem_images::blank_placeholder();
            return;
        }

        let valid_current = self
            .find_bucket_plaid_preset(&self.prefs.bucket_plaid_preset_id)
            .is_some();
        if !valid_current {
            if let Some(first_id) = self
                .plugin_bucket_plaid_presets
                .first()
                .map(|p| p.id.clone())
            {
                self.prefs.bucket_plaid_preset_id = first_id;
                self.save_preferences_best_effort();
            }
        }

        self.refresh_all_bucket_plaid_previews();
        if self.active_dialog == DialogKind::PlaidPresetEditor {
            self.refresh_bucket_plaid_editor_preview();
        }
    }

    pub fn refresh_all_bucket_plaid_previews(&mut self) {
        if !self.bucket_plaid_available() {
            self.bucket_plaid_preset_previews.clear();
            self.bucket_plaid_active_preview = mem_images::blank_placeholder();
            return;
        }
        let mut next_previews = HashMap::with_capacity(
            self.plugin_bucket_plaid_presets.len() + self.custom_bucket_plaid_presets.len(),
        );
        let presets: Vec<BucketPlaidPreset> = self
            .plugin_bucket_plaid_presets
            .iter()
            .chain(self.custom_bucket_plaid_presets.iter())
            .cloned()
            .collect();
        for preset in &presets {
            if next_previews.contains_key(&preset.id) {
                continue;
            }
            let thumb_tile = (preset.default_tile_size * 0.55).clamp(28.0, 64.0);
            let fallback = if preset.bands.is_empty() {
                self.resolve_structure_bands(&preset.structure_id)
            } else {
                None
            };
            let pat = build_plaid_pattern(
                preset,
                fallback,
                thumb_tile,
                0.0,
                0.0,
                0.0,
                PlaidColorModePreference::PresetFull,
                preset.default_twill,
            );
            let rgba = render_plaid_preview_rgba(
                &pat,
                self.prefs.primary_color,
                PLAID_THUMB_W,
                PLAID_THUMB_H,
            );
            let slot = format!("bucket_plaid_preset_{}", preset.id);
            let src = mem_images::put_rgba(&slot, &rgba, PLAID_THUMB_W, PLAID_THUMB_H);
            next_previews.insert(preset.id.clone(), src);
        }
        for old_id in self.bucket_plaid_preset_previews.keys() {
            if !next_previews.contains_key(old_id) {
                mem_images::remove_slot(&format!("bucket_plaid_preset_{old_id}"));
            }
        }
        self.bucket_plaid_preset_previews = next_previews;
        self.refresh_bucket_plaid_active_preview();
    }

    pub fn refresh_bucket_plaid_active_preview(&mut self) {
        let Some(preset) = self.active_bucket_plaid_preset().cloned() else {
            self.bucket_plaid_active_preview = mem_images::blank_placeholder();
            return;
        };
        let fallback = if preset.bands.is_empty() {
            self.resolve_structure_bands(&preset.structure_id)
        } else {
            None
        };
        let preview_tile = (self.prefs.bucket_plaid_tile_size as f32 * 0.5).clamp(16.0, 160.0);
        let pat = build_plaid_pattern(
            &preset,
            fallback,
            preview_tile,
            self.prefs.bucket_plaid_angle_deg as f32,
            0.0,
            0.0,
            self.prefs.bucket_plaid_color_mode,
            self.prefs.bucket_plaid_twill,
        );
        let rgba = render_plaid_preview_rgba(
            &pat,
            self.prefs.primary_color,
            PLAID_ACTIVE_PREVIEW_W,
            PLAID_ACTIVE_PREVIEW_H,
        );
        let src = mem_images::put_rgba(
            "bucket_plaid_active",
            &rgba,
            PLAID_ACTIVE_PREVIEW_W,
            PLAID_ACTIVE_PREVIEW_H,
        );
        self.bucket_plaid_active_preview = src.clone();
        if self.prefs.bucket_texture == BucketTexturePreference::Plaid {
            self.bucket_texture_preview_url = src;
        }
    }

    pub(crate) fn on_primary_color_changed_for_plaid(&mut self) {
        if self.bucket_plaid_available()
            && self.prefs.bucket_plaid_color_mode == PlaidColorModePreference::ForegroundDerived
        {
            self.refresh_bucket_plaid_active_preview();
        }
    }

    pub fn refresh_bucket_plaid_editor_preview(&mut self) {
        let (Ok(base_c), Ok(primary_c), Ok(secondary_c), Ok(accent_c)) = (
            parse_plaid_hex_argb(&self.plaid_editor.base_hex),
            parse_plaid_hex_argb(&self.plaid_editor.primary_hex),
            parse_plaid_hex_argb(&self.plaid_editor.secondary_hex),
            parse_plaid_hex_argb(&self.plaid_editor.accent_hex),
        ) else {
            return;
        };

        let bands = self
            .resolve_structure_bands(&self.plaid_editor.structure_id)
            .or_else(|| {
                self.find_bucket_plaid_preset(&self.plaid_editor.editing_preset_id)
                    .filter(|p| !p.bands.is_empty())
                    .map(|p| p.bands.as_slice())
            })
            .map(plaid_bands_from_specs)
            .unwrap_or_else(default_plaid_bands);

        let pat = PlaidPattern {
            tile_size: (self.plaid_editor.tile_size as f32 * 0.85).clamp(24.0, 220.0),
            angle_deg: 0.0,
            origin_x: 0.0,
            origin_y: 0.0,
            base_color: base_c,
            primary_color: primary_c,
            secondary_color: secondary_c,
            accent_color: accent_c,
            color_mode: EnginePlaidColorMode::PresetFull,
            twill_enabled: self.plaid_editor.twill,
            bands,
        };
        let rgba = render_plaid_preview_rgba(
            &pat,
            self.prefs.primary_color,
            PLAID_EDITOR_PREVIEW_W,
            PLAID_EDITOR_PREVIEW_H,
        );
        self.plaid_editor.preview_image = mem_images::put_rgba(
            "bucket_plaid_editor",
            &rgba,
            PLAID_EDITOR_PREVIEW_W,
            PLAID_EDITOR_PREVIEW_H,
        );
    }

    pub fn build_bucket_plaid_preset_items(&self) -> Vec<BucketPlaidPresetItem> {
        if !self.bucket_plaid_available() {
            return Vec::new();
        }
        let locale = self.effective_locale_tag();
        let mut seen = std::collections::HashSet::new();
        let mut items = Vec::with_capacity(
            self.plugin_bucket_plaid_presets.len() + self.custom_bucket_plaid_presets.len(),
        );
        for preset in self
            .plugin_bucket_plaid_presets
            .iter()
            .chain(self.custom_bucket_plaid_presets.iter())
        {
            if !seen.insert(preset.id.as_str()) {
                continue;
            }
            let display_name = if preset.is_custom {
                preset.name.clone()
            } else {
                preset.localized_name(locale).to_string()
            };
            let preview_image = self
                .bucket_plaid_preset_previews
                .get(&preset.id)
                .cloned()
                .unwrap_or_else(mem_images::blank_placeholder);
            items.push(BucketPlaidPresetItem {
                id: preset.id.clone(),
                name: display_name,
                is_custom: preset.is_custom,
                structure_id: if preset.structure_id.is_empty() {
                    preset.id.clone()
                } else {
                    preset.structure_id.clone()
                },
                base_hex: format_hex_rgb(preset.base_color),
                primary_hex: format_hex_rgb(preset.primary_color),
                secondary_hex: format_hex_rgb(preset.secondary_color),
                accent_hex: format_hex_rgb(preset.accent_color),
                default_tile_size: f64::from(preset.default_tile_size),
                default_twill: preset.default_twill,
                preview_image,
            });
        }
        items
    }

    pub fn active_bucket_plaid_preset_name(&self) -> String {
        let locale = self.effective_locale_tag();
        self.active_bucket_plaid_preset()
            .map(|p| {
                if p.is_custom {
                    p.name.clone()
                } else {
                    p.localized_name(locale).to_string()
                }
            })
            .unwrap_or_default()
    }

    pub fn build_plaid_editor_state(&self) -> PlaidEditorState {
        PlaidEditorState {
            open: self.active_dialog == DialogKind::PlaidPresetEditor,
            editing_preset_id: self.plaid_editor.editing_preset_id.clone(),
            editing_is_custom: self.plaid_editor.editing_is_custom,
            name: self.plaid_editor.name.clone(),
            structure_id: self.plaid_editor.structure_id.clone(),
            base_hex: self.plaid_editor.base_hex.clone(),
            primary_hex: self.plaid_editor.primary_hex.clone(),
            secondary_hex: self.plaid_editor.secondary_hex.clone(),
            accent_hex: self.plaid_editor.accent_hex.clone(),
            base_argb: i64::from(
                parse_plaid_hex_argb(&self.plaid_editor.base_hex).unwrap_or(0xFF80_8080)
                    & 0x00FF_FFFF,
            ),
            primary_argb: i64::from(
                parse_plaid_hex_argb(&self.plaid_editor.primary_hex).unwrap_or(0xFF80_8080)
                    & 0x00FF_FFFF,
            ),
            secondary_argb: i64::from(
                parse_plaid_hex_argb(&self.plaid_editor.secondary_hex).unwrap_or(0xFF80_8080)
                    & 0x00FF_FFFF,
            ),
            accent_argb: i64::from(
                parse_plaid_hex_argb(&self.plaid_editor.accent_hex).unwrap_or(0xFF80_8080)
                    & 0x00FF_FFFF,
            ),
            tile_size: self.plaid_editor.tile_size,
            twill: self.plaid_editor.twill,
            preview_image: self.plaid_editor.preview_image.clone(),
            error_message: self.plaid_editor.error_message.clone(),
        }
    }

    // -------------------------------------------------------------------------
    // Custom Plaid Preset Editor Operations
    // -------------------------------------------------------------------------

    pub fn open_bucket_plaid_editor_for(&mut self, preset_id: &str) {
        if !self.bucket_plaid_available() {
            self.status_notice = "请先安装并启用油漆桶格纹纹理插件".to_string();
            return;
        }
        let target = if !preset_id.trim().is_empty() {
            self.find_bucket_plaid_preset(preset_id).cloned()
        } else {
            None
        }
        .or_else(|| self.active_bucket_plaid_preset().cloned());

        let Some(preset) = target else {
            self.status_notice = "当前没有可用的格纹预设".to_string();
            return;
        };

        let locale = self.effective_locale_tag();
        let display_name = if preset.is_custom {
            preset.name.clone()
        } else {
            preset.localized_name(locale).to_string()
        };
        let structure_id = if !preset.structure_id.is_empty() {
            preset.structure_id.clone()
        } else {
            preset.id.clone()
        };

        self.plaid_editor.editing_preset_id = preset.id.clone();
        self.plaid_editor.editing_is_custom = preset.is_custom;
        self.plaid_editor.name = display_name;
        self.plaid_editor.structure_id = structure_id;
        self.plaid_editor.base_hex = format_hex_rgb(preset.base_color);
        self.plaid_editor.primary_hex = format_hex_rgb(preset.primary_color);
        self.plaid_editor.secondary_hex = format_hex_rgb(preset.secondary_color);
        self.plaid_editor.accent_hex = format_hex_rgb(preset.accent_color);
        self.plaid_editor.tile_size = f64::from(preset.default_tile_size);
        self.plaid_editor.twill = preset.default_twill;
        self.plaid_editor.error_message.clear();

        self.active_dialog = DialogKind::PlaidPresetEditor;
        self.refresh_bucket_plaid_editor_preview();
    }

    pub fn close_bucket_plaid_editor(&mut self) {
        self.plaid_editor.error_message.clear();
        if self.active_dialog == DialogKind::PlaidPresetEditor {
            self.active_dialog = DialogKind::None;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_bucket_plaid_editor_draft(
        &mut self,
        name: String,
        structure_id: String,
        base_hex: String,
        primary_hex: String,
        secondary_hex: String,
        accent_hex: String,
        tile_size: f64,
        twill: bool,
    ) {
        self.plaid_editor.name = name;
        self.plaid_editor.structure_id = structure_id.trim().to_string();
        self.plaid_editor.base_hex = base_hex;
        self.plaid_editor.primary_hex = primary_hex;
        self.plaid_editor.secondary_hex = secondary_hex;
        self.plaid_editor.accent_hex = accent_hex;
        if tile_size.is_finite() {
            self.plaid_editor.tile_size = round_plaid_tile_size(tile_size);
        }
        self.plaid_editor.twill = twill;

        if let Err(err) = self.validate_plaid_editor_colors() {
            self.plaid_editor.error_message = err;
        } else {
            self.plaid_editor.error_message.clear();
            self.refresh_bucket_plaid_editor_preview();
        }
    }

    pub fn pick_foreground_for_plaid_editor_slot(&mut self, slot: &str) -> Result<(), String> {
        self.set_plaid_editor_slot_argb(slot, self.prefs.primary_color)
    }

    pub fn set_plaid_editor_slot_argb(&mut self, slot: &str, argb: u32) -> Result<(), String> {
        let hex = format_hex_rgb(argb | 0xFF00_0000);
        match slot.trim().to_ascii_lowercase().as_str() {
            "base" => self.plaid_editor.base_hex = hex,
            "primary" => self.plaid_editor.primary_hex = hex,
            "secondary" => self.plaid_editor.secondary_hex = hex,
            "accent" => self.plaid_editor.accent_hex = hex,
            other => return Err(format!("未知的格纹配色槽位: {other}")),
        }
        if let Err(err) = self.validate_plaid_editor_colors() {
            self.plaid_editor.error_message = err;
        } else {
            self.plaid_editor.error_message.clear();
            self.refresh_bucket_plaid_editor_preview();
        }
        Ok(())
    }

    fn validate_plaid_editor_colors(&self) -> Result<(u32, u32, u32, u32), String> {
        let base = parse_plaid_hex_argb(&self.plaid_editor.base_hex)
            .map_err(|_| "底色格式无效，请输入 #RRGGBB".to_string())?;
        let primary = parse_plaid_hex_argb(&self.plaid_editor.primary_hex)
            .map_err(|_| "主条纹颜色格式无效，请输入 #RRGGBB".to_string())?;
        let secondary = parse_plaid_hex_argb(&self.plaid_editor.secondary_hex)
            .map_err(|_| "副条纹颜色格式无效，请输入 #RRGGBB".to_string())?;
        let accent = parse_plaid_hex_argb(&self.plaid_editor.accent_hex)
            .map_err(|_| "细点缀线颜色格式无效，请输入 #RRGGBB".to_string())?;
        Ok((base, primary, secondary, accent))
    }

    fn generate_custom_plaid_preset_id(&mut self) -> String {
        let ts = misa_rin_formats::rin::now_micros().max(0) as u64;
        loop {
            self.next_custom_plaid_seq = self.next_custom_plaid_seq.wrapping_add(1).max(1);
            let candidate = format!("custom_{}_{}", ts, self.next_custom_plaid_seq);
            if self.find_bucket_plaid_preset(&candidate).is_none() {
                return candidate;
            }
        }
    }

    pub fn save_bucket_plaid_custom_preset_from_editor(&mut self, as_new: bool) -> bool {
        let (base_color, primary_color, secondary_color, accent_color) =
            match self.validate_plaid_editor_colors() {
                Ok(colors) => colors,
                Err(err) => {
                    self.plaid_editor.error_message = err;
                    return false;
                }
            };

        let trimmed_name = self.plaid_editor.name.trim().to_string();
        let final_name = if trimmed_name.is_empty() {
            format!("自定义格纹 {}", self.custom_bucket_plaid_presets.len() + 1)
        } else {
            trimmed_name
        };

        let structure_id = if !self.plaid_editor.structure_id.trim().is_empty() {
            self.plaid_editor.structure_id.trim().to_string()
        } else {
            self.plugin_bucket_plaid_presets
                .first()
                .map(|p| {
                    if !p.structure_id.is_empty() {
                        p.structure_id.clone()
                    } else {
                        p.id.clone()
                    }
                })
                .unwrap_or_else(|| "tartan_classic".to_string())
        };

        let bands = self
            .resolve_structure_bands(&structure_id)
            .or_else(|| {
                self.find_bucket_plaid_preset(&self.plaid_editor.editing_preset_id)
                    .filter(|p| !p.bands.is_empty())
                    .map(|p| p.bands.as_slice())
            })
            .map(|b| b.to_vec())
            .unwrap_or_default();

        let update_idx = if !as_new
            && self.plaid_editor.editing_is_custom
            && !self.plaid_editor.editing_preset_id.is_empty()
        {
            self.custom_bucket_plaid_presets
                .iter()
                .position(|p| p.id == self.plaid_editor.editing_preset_id)
        } else {
            None
        };

        let saved_id = if let Some(idx) = update_idx {
            let existing_id = self.custom_bucket_plaid_presets[idx].id.clone();
            let mut updated = BucketPlaidPreset {
                id: existing_id.clone(),
                name: final_name.clone(),
                i18n_names: HashMap::new(),
                plugin_id: None,
                is_custom: true,
                structure_id: structure_id.clone(),
                base_color,
                primary_color,
                secondary_color,
                accent_color,
                default_tile_size: self.plaid_editor.tile_size as f32,
                default_angle_deg: 0.0,
                default_twill: self.plaid_editor.twill,
                bands,
            };
            updated.sanitize();
            self.custom_bucket_plaid_presets[idx] = updated;
            existing_id
        } else {
            let new_id = self.generate_custom_plaid_preset_id();
            let mut created = BucketPlaidPreset {
                id: new_id.clone(),
                name: final_name.clone(),
                i18n_names: HashMap::new(),
                plugin_id: None,
                is_custom: true,
                structure_id: structure_id.clone(),
                base_color,
                primary_color,
                secondary_color,
                accent_color,
                default_tile_size: self.plaid_editor.tile_size as f32,
                default_angle_deg: 0.0,
                default_twill: self.plaid_editor.twill,
                bands,
            };
            created.sanitize();
            self.custom_bucket_plaid_presets.push(created);
            new_id
        };

        #[cfg(not(target_family = "wasm"))]
        if let Err(err) =
            save_custom_plaid_presets(&self.user_data_dir, &self.custom_bucket_plaid_presets)
        {
            self.plaid_editor.error_message = format!("保存自定义格纹失败: {err}");
            return false;
        }

        self.prefs.bucket_plaid_preset_id = saved_id.clone();
        if self.bucket_plaid_available() {
            self.prefs.bucket_texture = BucketTexturePreference::Plaid;
        }
        self.save_preferences_best_effort();

        self.plaid_editor.editing_preset_id = saved_id;
        self.plaid_editor.editing_is_custom = true;
        self.plaid_editor.name = final_name.clone();
        self.plaid_editor.structure_id = structure_id;
        self.plaid_editor.error_message.clear();

        self.refresh_all_bucket_plaid_previews();
        if self.active_dialog == DialogKind::PlaidPresetEditor {
            self.active_dialog = DialogKind::None;
        }
        self.status_notice = format!("已保存自定义格纹: {final_name}");
        true
    }

    pub fn delete_bucket_plaid_custom_preset_by_id(&mut self, preset_id: &str) -> bool {
        let needle = preset_id.trim();
        if needle.is_empty() {
            return false;
        }
        let Some(pos) = self
            .custom_bucket_plaid_presets
            .iter()
            .position(|p| p.id == needle && p.is_custom)
        else {
            return false;
        };
        let removed = self.custom_bucket_plaid_presets.remove(pos);
        mem_images::remove_slot(&format!("bucket_plaid_preset_{}", removed.id));
        self.bucket_plaid_preset_previews.remove(&removed.id);

        #[cfg(not(target_family = "wasm"))]
        let _ = save_custom_plaid_presets(&self.user_data_dir, &self.custom_bucket_plaid_presets);

        if self.prefs.bucket_plaid_preset_id == removed.id {
            self.prefs.bucket_plaid_preset_id = self
                .plugin_bucket_plaid_presets
                .first()
                .or_else(|| self.custom_bucket_plaid_presets.first())
                .map(|p| p.id.clone())
                .unwrap_or_default();
            self.save_preferences_best_effort();
        }
        if self.plaid_editor.editing_preset_id == removed.id {
            if let Some(fallback) = self.active_bucket_plaid_preset().cloned() {
                let locale = self.effective_locale_tag();
                self.plaid_editor.editing_preset_id = fallback.id.clone();
                self.plaid_editor.editing_is_custom = fallback.is_custom;
                self.plaid_editor.name = if fallback.is_custom {
                    fallback.name.clone()
                } else {
                    fallback.localized_name(locale).to_string()
                };
                self.plaid_editor.structure_id = if !fallback.structure_id.is_empty() {
                    fallback.structure_id.clone()
                } else {
                    fallback.id.clone()
                };
                self.plaid_editor.base_hex = format_hex_rgb(fallback.base_color);
                self.plaid_editor.primary_hex = format_hex_rgb(fallback.primary_color);
                self.plaid_editor.secondary_hex = format_hex_rgb(fallback.secondary_color);
                self.plaid_editor.accent_hex = format_hex_rgb(fallback.accent_color);
                self.plaid_editor.tile_size = f64::from(fallback.default_tile_size);
                self.plaid_editor.twill = fallback.default_twill;
                self.plaid_editor.error_message.clear();
                if self.active_dialog == DialogKind::PlaidPresetEditor {
                    self.refresh_bucket_plaid_editor_preview();
                }
            } else {
                self.close_bucket_plaid_editor();
            }
        }
        self.refresh_bucket_plaid_active_preview();
        self.status_notice = format!("已删除自定义格纹: {}", removed.name);
        true
    }

    // -------------------------------------------------------------------------
    // Plan B: Interactive Locked-Region Bucket Plaid Drag Preview
    // -------------------------------------------------------------------------

    pub fn begin_bucket_drag_at(
        &mut self,
        pos: Point2,
        primary_color: u32,
        history_limit: usize,
    ) -> bool {
        self.cancel_bucket_drag_session();

        let Some((locked, is_text, is_3d)) = self.active_doc().selected_layer_index().map(|idx| {
            let doc = self.active_doc();
            let l = &doc.layers[idx];
            (
                l.is_group || doc.is_effective_locked(idx),
                l.text.is_some(),
                l.scene_3d.is_some(),
            )
        }) else {
            return false;
        };
        if locked || is_3d {
            return false;
        }
        if is_text {
            self.trigger_text_layer_guard(Some(pos));
            return true;
        }
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return false;
        }
        if !self.active_doc().is_point_inside_selection(pos) {
            return false;
        }
        let Some(preset) = self.active_bucket_plaid_preset().cloned() else {
            return false;
        };

        let fx = pos.x.floor() as i32;
        let fy = pos.y.floor() as i32;
        let tol = self.prefs.bucket_tolerance as i32;
        let gap = self.prefs.bucket_fill_gap as i32;
        let aa = self.prefs.bucket_antialias_level as i32;
        let all_layers = self.prefs.bucket_sample_all_layers;
        let contiguous = self.prefs.bucket_contiguous;
        let swallow = self.prefs.bucket_swallow_color_line;
        let swallow_mode = swallow_mode_from_pref(self.prefs.bucket_swallow_color_line_mode);
        let color_mode = self.prefs.bucket_plaid_color_mode;
        let twill_enabled = self.prefs.bucket_plaid_twill;
        let angle_deg = self.prefs.bucket_plaid_angle_deg as f32;
        let tile_size = self.prefs.bucket_plaid_tile_size as f32;
        let initial_pattern = self.build_bucket_plaid_pattern(
            &preset,
            tile_size,
            angle_deg,
            pos.x as f32,
            pos.y as f32,
            color_mode,
            twill_enabled,
        );

        let doc_id = self.active_doc().id.clone();
        let Some(preview) = self.active_doc_mut().begin_locked_bucket_preview(
            fx,
            fy,
            primary_color,
            tol,
            gap,
            aa,
            all_layers,
            contiguous,
            swallow,
            swallow_mode,
            initial_pattern,
        ) else {
            return false;
        };

        self.bucket_drag_session = Some(BucketDragSession {
            doc_id,
            preview,
            anchor: pos,
            current: pos,
            fill_color_argb: primary_color,
            preset,
            color_mode,
            twill_enabled,
            angle_deg,
            tile_size,
            last_rendered_angle_deg: angle_deg,
            last_rendered_tile_size: tile_size,
            dragged: false,
            scale_unlocked: self.prefs.bucket_plaid_drag_scale,
            history_limit,
            tolerance: tol,
            fill_gap: gap,
            antialias_level: aa,
            sample_all_layers: all_layers,
            contiguous,
            swallow_color_line: swallow,
        });
        self.active_doc_mut().mark_overlay_changed();
        true
    }

    pub fn update_bucket_drag_at(&mut self, pos: Point2, modifiers: u32) -> bool {
        let Some(mut session) = self.bucket_drag_session.take() else {
            return false;
        };
        if !pos.x.is_finite() || !pos.y.is_finite() {
            self.bucket_drag_session = Some(session);
            return false;
        }
        let zoom = self.active_doc().view_zoom.max(0.05);
        let dx = pos.x - session.anchor.x;
        let dy = pos.y - session.anchor.y;
        let dist = dx.hypot(dy);
        let drag_threshold = 6.0f64.min(5.0 / zoom);

        session.current = pos;
        session.scale_unlocked = self.prefs.bucket_plaid_drag_scale || (modifiers & MOD_SHIFT) != 0;
        if !session.dragged && dist >= drag_threshold {
            session.dragged = true;
        }

        if session.dragged {
            let next_angle = dy.atan2(dx).to_degrees() as f32;
            let next_tile = if session.scale_unlocked {
                (dist as f32).clamp(
                    BUCKET_PLAID_PREF_MIN_TILE_SIZE as f32,
                    BUCKET_PLAID_PREF_MAX_TILE_SIZE as f32,
                )
            } else {
                self.prefs.bucket_plaid_tile_size as f32
            };
            session.angle_deg = next_angle;
            session.tile_size = next_tile;

            let angle_delta = shortest_angle_diff_deg(next_angle, session.last_rendered_angle_deg);
            let tile_delta = (next_tile - session.last_rendered_tile_size).abs();
            if angle_delta >= 0.2 || tile_delta >= 0.5 {
                let pattern = self.build_bucket_plaid_pattern(
                    &session.preset,
                    next_tile,
                    next_angle,
                    session.anchor.x as f32,
                    session.anchor.y as f32,
                    session.color_mode,
                    session.twill_enabled,
                );
                if let Some(doc) = self.documents.iter_mut().find(|d| d.id == session.doc_id) {
                    doc.update_locked_bucket_preview(
                        &mut session.preview,
                        session.fill_color_argb,
                        pattern,
                    );
                }
                session.last_rendered_angle_deg = next_angle;
                session.last_rendered_tile_size = next_tile;
            }
        }

        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == session.doc_id) {
            doc.mark_overlay_changed();
        }
        self.bucket_drag_session = Some(session);
        true
    }

    pub fn commit_bucket_drag_session(&mut self) -> bool {
        let Some(session) = self.bucket_drag_session.take() else {
            return false;
        };
        let committed = if let Some(doc) = self.documents.iter_mut().find(|d| d.id == session.doc_id)
        {
            let ok = doc.commit_locked_bucket_preview(session.preview, session.history_limit);
            doc.mark_overlay_changed();
            ok
        } else {
            false
        };
        if committed {
            self.schedule_thumbnail_refresh();
            if self.actions.is_recording_active() {
                let fx = session.anchor.x.floor() as i64;
                let fy = session.anchor.y.floor() as i64;
                self.actions.record_command(
                    "misarin.canvas_bucket_fill",
                    json!({
                        "x": fx,
                        "y": fy,
                        "tolerance": session.tolerance as i64,
                        "fill_gap": session.fill_gap as i64,
                        "antialias_level": session.antialias_level as i64,
                        "sample_all_layers": session.sample_all_layers,
                        "contiguous": session.contiguous,
                        "swallow_color_line": session.swallow_color_line,
                        "texture": "plaid",
                        "plaid_preset_id": session.preset.id,
                        "plaid_tile_size": f64::from(session.tile_size),
                        "plaid_angle_deg": f64::from(session.angle_deg),
                        "plaid_color_mode": plaid_color_mode_action_tag(session.color_mode),
                        "plaid_twill": session.twill_enabled,
                        "plaid_origin_x": session.anchor.x,
                        "plaid_origin_y": session.anchor.y,
                        "erase": false,
                    }),
                    Some(misa_rin_formats::actions::LayerTargetRef::Active),
                    "油漆桶格纹填充",
                    format!(
                        "坐标 ({fx}, {fy}) · 角度 {:.1}° · 格距 {:.0}px",
                        session.angle_deg, session.tile_size
                    ),
                    vec![
                        format!("预设: {}", session.preset.name),
                        format!(
                            "角度: {:.1}°, 格距: {:.1} px",
                            session.angle_deg, session.tile_size
                        ),
                    ],
                    false,
                );
            }
        }
        committed
    }

    pub fn cancel_bucket_drag_session(&mut self) -> bool {
        let Some(session) = self.bucket_drag_session.take() else {
            return false;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == session.doc_id) {
            doc.cancel_locked_bucket_preview(session.preview);
            doc.mark_overlay_changed();
        }
        true
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::engine::MisaRinEngine;
    use misa_rin_protocol::misarin::{
        CanvasCommands as _, Engine as _, SystemCommands as _, WorkspaceCommands as _,
    };

    const SAMPLE_BUCKET_TEXTURES_JSON: &str = r##"{
        "schema_version": 1,
        "presets": [
            {
                "id": "royal_stewart",
                "name": "Royal Stewart",
                "i18n_names": {
                    "zh-Hans": "皇家红格",
                    "en": "Royal Stewart"
                },
                "structure_id": "tartan_classic",
                "base_color": "#8B1E2D",
                "primary_color": "#1E2D42",
                "secondary_color": "#1F4D36",
                "accent_color": "#E8C96B",
                "default_tile_size": 96.0,
                "default_twill": true,
                "bands": [
                    { "center": 0.25, "width": 0.24, "role": "primary", "opacity": 0.88, "axis": "both" },
                    { "center": 0.72, "width": 0.14, "role": "secondary", "opacity": 0.78, "axis": "both" },
                    { "center": 0.25, "width": 0.03, "role": "accent", "opacity": 0.95, "axis": "both" }
                ]
            },
            {
                "id": "jk_navy_mint",
                "name": "Navy Mint JK",
                "i18n_names": {
                    "zh-Hans": "绀青薄荷",
                    "en": "Navy Mint JK"
                },
                "structure_id": "jk_pleated",
                "base_color": "#1B2A4A",
                "primary_color": "#2E4A7D",
                "secondary_color": "#7BC8B2",
                "accent_color": "#F5F7FA",
                "default_tile_size": 72.0,
                "default_twill": false,
                "bands": [
                    { "center": 0.50, "width": 0.22, "role": "primary", "opacity": 0.90, "axis": "both" },
                    { "center": 0.15, "width": 0.08, "role": "secondary", "opacity": 0.85, "axis": "both" },
                    { "center": 0.50, "width": 0.025, "role": "accent", "opacity": 0.95, "axis": "both" }
                ]
            }
        ]
    }"##;

    fn make_temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "misarin2_bucket_plaid_core_{tag}_{}_{}",
            std::process::id(),
            misa_rin_formats::rin::now_micros()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn install_test_plaid_plugin(user_root: &Path, plugin_id: &str) {
        let plugin_dir = user_root.join("plugins").join(plugin_id);
        std::fs::create_dir_all(&plugin_dir).unwrap();
        let manifest = format!(
            r#"{{
                "schema_version": 1,
                "id": "{plugin_id}",
                "title": "Test Plaid Pack",
                "version": "1.0.0",
                "default_enabled": true,
                "bucket_textures": "bucket_textures.json"
            }}"#
        );
        std::fs::write(plugin_dir.join("pack.json"), manifest).unwrap();
        std::fs::write(
            plugin_dir.join("bucket_textures.json"),
            SAMPLE_BUCKET_TEXTURES_JSON,
        )
        .unwrap();
    }

    #[test]
    fn plugin_bucket_textures_load_disable_fallback_and_path_traversal_guard() {
        let root = make_temp_dir("plugin_lifecycle");
        // Write a rogue file outside plugin dir + traversal plugin to verify traversal rejection.
        std::fs::write(root.join("escape.json"), SAMPLE_BUCKET_TEXTURES_JSON).unwrap();
        let bad_dir = root.join("plugins").join("bad-traversal");
        std::fs::create_dir_all(&bad_dir).unwrap();
        std::fs::write(
            bad_dir.join("pack.json"),
            r#"{
                "schema_version": 1,
                "id": "bad-traversal",
                "title": "Traversal Test",
                "default_enabled": true,
                "bucket_textures": "../../escape.json"
            }"#,
        )
        .unwrap();

        let mut engine_no_valid = MisaRinEngine::with_user_data_dir(Some(root.clone()));
        assert!(
            !engine_no_valid.state().tools.bucket_plaid_available,
            "path-traversal bucket_textures must be ignored"
        );
        engine_no_valid
            .set_bucket_texture(BucketTexture::Plaid)
            .unwrap();
        assert_eq!(
            engine_no_valid.state().tools.bucket_texture,
            BucketTexture::Solid,
            "cannot switch to Plaid when no plugin provides bucket textures"
        );
        drop(engine_no_valid);

        install_test_plaid_plugin(&root, "test-plaid-pack");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(root.clone()));
        assert!(engine.state().tools.bucket_plaid_available);
        assert_eq!(engine.state().tools.bucket_plaid_presets.len(), 2);
        assert_eq!(
            engine.state().tools.bucket_plaid_preset_id,
            "royal_stewart"
        );
        assert!(!mem_images::is_blank_placeholder(
            &engine.state().tools.bucket_plaid_preview
        ));

        engine.set_bucket_texture(BucketTexture::Plaid).unwrap();
        assert_eq!(engine.state().tools.bucket_texture, BucketTexture::Plaid);

        // Disabling the plugin must disable Plaid availability and fall back to Solid.
        engine
            .set_plugin_enabled("test-plaid-pack".to_string(), false)
            .unwrap();
        assert!(!engine.state().tools.bucket_plaid_available);
        assert_eq!(engine.state().tools.bucket_texture, BucketTexture::Solid);
        assert!(engine.state().tools.bucket_plaid_presets.is_empty());

        // Re-enabling restores presets immediately.
        engine
            .set_plugin_enabled("test-plaid-pack".to_string(), true)
            .unwrap();
        assert!(engine.state().tools.bucket_plaid_available);
        assert_eq!(engine.state().tools.bucket_plaid_presets.len(), 2);

        drop(engine);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn custom_plaid_preset_crud_validation_foreground_refresh_and_persistence() {
        let root = make_temp_dir("custom_crud");
        install_test_plaid_plugin(&root, "test-plaid-pack");

        let mut engine = MisaRinEngine::with_user_data_dir(Some(root.clone()));
        engine.set_bucket_texture(BucketTexture::Plaid).unwrap();

        // ForegroundDerived mode refreshes active preview whenever primary color changes.
        engine
            .set_bucket_plaid_color_mode(ProtoPlaidColorMode::ForegroundDerived)
            .unwrap();
        let preview_before = engine.state().tools.bucket_plaid_preview.url.clone();
        engine.set_primary_color_argb(0xFF33_AA66).unwrap();
        let preview_after = engine.state().tools.bucket_plaid_preview.url.clone();
        assert_ne!(
            preview_before, preview_after,
            "ForegroundDerived active preview must refresh on primary color change"
        );

        // Open editor on active built-in preset.
        engine.open_bucket_plaid_editor(String::new()).unwrap();
        assert_eq!(
            engine.state().active_dialog,
            DialogKind::PlaidPresetEditor
        );
        assert!(engine.state().plaid_editor.open);
        assert!(!engine.state().plaid_editor.editing_is_custom);

        // Invalid hex displays error without crashing and preserves raw text.
        engine
            .update_bucket_plaid_editor(
                "樱花格".to_string(),
                "jk_pleated".to_string(),
                "#ZZZZZZ".to_string(),
                "#112233".to_string(),
                "#445566".to_string(),
                "#778899".to_string(),
                80.0,
                true,
            )
            .unwrap();
        assert_eq!(engine.state().plaid_editor.base_hex, "#ZZZZZZ");
        assert!(!engine.state().plaid_editor.error_message.is_empty());

        // Picking foreground color for the invalid slot repairs it and clears the error.
        engine.set_primary_color_argb(0xFFF6_D8E2).unwrap();
        engine
            .pick_foreground_for_plaid_slot("base".to_string())
            .unwrap();
        assert_eq!(engine.state().plaid_editor.base_hex, "#F6D8E2");
        assert!(engine.state().plaid_editor.error_message.is_empty());

        // Save creates first custom preset, selects it, and closes editor.
        engine.save_bucket_plaid_custom_preset(false).unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::None);
        assert_eq!(engine.state().tools.bucket_plaid_presets.len(), 3);
        let custom_id_1 = engine.state().tools.bucket_plaid_preset_id.clone();
        assert!(custom_id_1.starts_with("custom_"));

        // Edit in place (as_new = false) updates the same custom preset without duplicating.
        engine
            .open_bucket_plaid_editor(custom_id_1.clone())
            .unwrap();
        assert!(engine.state().plaid_editor.editing_is_custom);
        engine
            .update_bucket_plaid_editor(
                "樱花格 V2".to_string(),
                "jk_pleated".to_string(),
                "#F6D8E2".to_string(),
                "#993355".to_string(),
                "#FFFFFF".to_string(),
                "#E6B422".to_string(),
                88.0,
                false,
            )
            .unwrap();
        engine.save_bucket_plaid_custom_preset(false).unwrap();
        assert_eq!(engine.state().tools.bucket_plaid_presets.len(), 3);
        assert_eq!(engine.state().tools.bucket_plaid_preset_id, custom_id_1);
        assert_eq!(engine.state().tools.bucket_plaid_preset_name, "樱花格 V2");

        // Save as new (as_new = true) creates a second custom preset.
        engine
            .open_bucket_plaid_editor(custom_id_1.clone())
            .unwrap();
        engine
            .update_bucket_plaid_editor(
                "".to_string(),
                "tartan_classic".to_string(),
                "#223344".to_string(),
                "#112233".to_string(),
                "#334455".to_string(),
                "#EEDDCC".to_string(),
                96.0,
                true,
            )
            .unwrap();
        engine.save_bucket_plaid_custom_preset(true).unwrap();
        assert_eq!(engine.state().tools.bucket_plaid_presets.len(), 4);
        let custom_id_2 = engine.state().tools.bucket_plaid_preset_id.clone();
        assert_ne!(custom_id_2, custom_id_1);

        drop(engine);

        // Restart engine on the same user_data_dir: both custom presets persist!
        let mut reloaded = MisaRinEngine::with_user_data_dir(Some(root.clone()));
        assert_eq!(reloaded.state().tools.bucket_plaid_presets.len(), 4);
        assert!(
            reloaded
                .state()
                .tools
                .bucket_plaid_presets
                .iter()
                .any(|p| p.id == custom_id_1 && p.name == "樱花格 V2" && p.is_custom)
        );
        assert!(
            reloaded
                .state()
                .tools
                .bucket_plaid_presets
                .iter()
                .any(|p| p.id == custom_id_2 && p.is_custom)
        );

        // Built-in preset cannot be deleted.
        reloaded
            .delete_bucket_plaid_custom_preset("royal_stewart".to_string())
            .unwrap();
        assert_eq!(reloaded.state().tools.bucket_plaid_presets.len(), 4);

        // Deleting currently selected custom preset falls back cleanly to built-in preset.
        reloaded
            .set_bucket_plaid_preset(custom_id_2.clone())
            .unwrap();
        reloaded
            .delete_bucket_plaid_custom_preset(custom_id_2.clone())
            .unwrap();
        assert_eq!(reloaded.state().tools.bucket_plaid_presets.len(), 3);
        assert_eq!(
            reloaded.state().tools.bucket_plaid_preset_id,
            "royal_stewart"
        );

        drop(reloaded);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn plan_b_bucket_drag_begin_update_commit_and_undo_redo_roundtrip() {
        let root = make_temp_dir("plan_b_commit");
        install_test_plaid_plugin(&root, "test-plaid-pack");

        let mut engine = MisaRinEngine::with_user_data_dir(Some(root.clone()));
        engine.new_canvas(128, 128).unwrap();
        engine.select_tool(CanvasTool::Bucket).unwrap();
        engine.set_bucket_texture(BucketTexture::Plaid).unwrap();
        engine.set_bucket_plaid_tile_size(48.0).unwrap();
        engine.set_bucket_plaid_angle_deg(0.0).unwrap();

        let core = engine.shared_core();
        let (before_pixels, before_undo_len) = {
            let g = core.lock().unwrap();
            let doc = g.active_doc();
            (
                doc.selected_layer().unwrap().pixels.as_ref().clone(),
                doc.undo_stack.len(),
            )
        };
        assert_eq!(before_undo_len, 0);

        // Phase 1: POINTER_DOWN locks region and renders initial preview without pushing undo.
        let (pixels_after_down, overlay_down) = {
            let mut g = core.lock().unwrap();
            let (changed, wake, overlay) = g.handle_pointer_event_detailed(
                POINTER_DOWN,
                64.0,
                64.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                0,
                100.0,
            );
            assert!(changed && wake && overlay);
            assert!(g.bucket_drag_session.is_some());
            assert_eq!(g.active_doc().undo_stack.len(), 0);
            assert!(!g.active_doc().dirty);
            let px = g
                .active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .as_ref()
                .clone();
            let ov: Value = serde_json::from_str(&g.build_overlay_json()).unwrap();
            (px, ov)
        };
        assert_ne!(pixels_after_down, before_pixels);
        assert!(overlay_down["bucket_plaid_drag_preview"].is_object());
        assert_eq!(
            overlay_down["bucket_plaid_drag_preview"]["dragged"],
            Value::Bool(false)
        );

        // Phase 2: POINTER_MOVE drags at 45° with Shift (scale_unlocked = true) and updates preview.
        let (pixels_after_drag, overlay_drag) = {
            let mut g = core.lock().unwrap();
            let (changed, wake, overlay) = g.handle_pointer_event_detailed(
                POINTER_MOVE,
                104.0,
                104.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                MOD_SHIFT,
                116.0,
            );
            assert!(changed && !wake && overlay);
            assert_eq!(g.active_doc().undo_stack.len(), 0);
            let px = g
                .active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .as_ref()
                .clone();
            let ov: Value = serde_json::from_str(&g.build_overlay_json()).unwrap();
            (px, ov)
        };
        assert_ne!(
            pixels_after_drag, pixels_after_down,
            "rotating & scaling during drag must re-shade locked region"
        );
        assert_eq!(
            overlay_drag["bucket_plaid_drag_preview"]["dragged"],
            Value::Bool(true)
        );
        assert_eq!(
            overlay_drag["bucket_plaid_drag_preview"]["scale_unlocked"],
            Value::Bool(true)
        );
        let angle = overlay_drag["bucket_plaid_drag_preview"]["angle_deg"]
            .as_f64()
            .unwrap();
        assert!((angle - 45.0).abs() < 0.1, "expected ~45 deg, got {angle}");

        // Phase 3: POINTER_UP commits 1 Undo step and clears overlay preview.
        let committed_pixels = {
            let mut g = core.lock().unwrap();
            let (changed, wake, overlay) = g.handle_pointer_event_detailed(
                POINTER_UP,
                104.0,
                104.0,
                0.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                MOD_SHIFT,
                132.0,
            );
            assert!(changed && wake && overlay);
            assert!(g.bucket_drag_session.is_none());
            assert_eq!(g.active_doc().undo_stack.len(), 1);
            assert!(g.active_doc().dirty);
            let ov: Value = serde_json::from_str(&g.build_overlay_json()).unwrap();
            assert!(ov["bucket_plaid_drag_preview"].is_null());
            g.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .as_ref()
                .clone()
        };
        assert_eq!(committed_pixels, pixels_after_drag);

        // Undo restores original pixels bit-for-bit and clears dirty flag.
        engine.undo().unwrap();
        {
            let g = core.lock().unwrap();
            let doc = g.active_doc();
            assert_eq!(doc.selected_layer().unwrap().pixels.as_ref(), &before_pixels);
            assert!(!doc.dirty);
            assert_eq!(doc.undo_stack.len(), 0);
            assert_eq!(doc.redo_stack.len(), 1);
        }

        // Redo restores the exact committed plaid fill.
        engine.redo().unwrap();
        {
            let g = core.lock().unwrap();
            let doc = g.active_doc();
            assert_eq!(
                doc.selected_layer().unwrap().pixels.as_ref(),
                &committed_pixels
            );
            assert!(doc.dirty);
        }

        drop(engine);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn plan_b_bucket_drag_cancel_via_right_click_esc_and_pointer_cancel_is_lossless() {
        let root = make_temp_dir("plan_b_cancel");
        install_test_plaid_plugin(&root, "test-plaid-pack");

        let mut engine = MisaRinEngine::with_user_data_dir(Some(root.clone()));
        engine.new_canvas(128, 128).unwrap();
        engine.select_tool(CanvasTool::Bucket).unwrap();
        engine.set_bucket_texture(BucketTexture::Plaid).unwrap();

        let core = engine.shared_core();
        let before_pixels = {
            let g = core.lock().unwrap();
            g.active_doc()
                .selected_layer()
                .unwrap()
                .pixels
                .as_ref()
                .clone()
        };

        // 1) Right-click cancel during drag.
        {
            let mut g = core.lock().unwrap();
            assert!(g.handle_pointer_event(POINTER_DOWN, 64.0, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 10.0));
            assert!(g.handle_pointer_event(POINTER_MOVE, 96.0, 72.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 20.0));
            assert!(g.bucket_drag_session.is_some());
            assert!(g.handle_pointer_event(
                POINTER_DOWN,
                96.0,
                72.0,
                1.0,
                0.0,
                0.0,
                DEVICE_MOUSE,
                MOD_SECONDARY,
                30.0,
            ));
            assert!(g.bucket_drag_session.is_none());
            assert_eq!(g.active_tool, CanvasTool::Bucket);
            assert_eq!(g.active_doc().undo_stack.len(), 0);
            assert_eq!(g.active_doc().redo_stack.len(), 0);
            assert!(!g.active_doc().dirty);
            assert_eq!(
                g.active_doc().selected_layer().unwrap().pixels.as_ref(),
                &before_pixels
            );
        }

        // 2) Esc command (`cancel_bucket_drag`) cancel.
        {
            let mut g = core.lock().unwrap();
            assert!(g.handle_pointer_event(POINTER_DOWN, 64.0, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 40.0));
            assert!(g.handle_pointer_event(POINTER_MOVE, 88.0, 88.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 50.0));
            assert!(g.bucket_drag_session.is_some());
        }
        engine.cancel_bucket_drag().unwrap();
        {
            let g = core.lock().unwrap();
            assert!(g.bucket_drag_session.is_none());
            assert_eq!(g.active_doc().undo_stack.len(), 0);
            assert!(!g.active_doc().dirty);
            assert_eq!(
                g.active_doc().selected_layer().unwrap().pixels.as_ref(),
                &before_pixels
            );
        }

        // 3) POINTER_CANCEL cancel.
        {
            let mut g = core.lock().unwrap();
            assert!(g.handle_pointer_event(POINTER_DOWN, 64.0, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 60.0));
            assert!(g.handle_pointer_event(POINTER_MOVE, 100.0, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 70.0));
            assert!(g.handle_pointer_event(POINTER_CANCEL, 100.0, 64.0, 0.0, 0.0, 0.0, DEVICE_MOUSE, 0, 80.0));
            assert!(g.bucket_drag_session.is_none());
            assert_eq!(g.active_doc().undo_stack.len(), 0);
            assert!(!g.active_doc().dirty);
            assert_eq!(
                g.active_doc().selected_layer().unwrap().pixels.as_ref(),
                &before_pixels
            );
        }

        // 4) Switching tool safely cancels dangling drag session.
        {
            let mut g = core.lock().unwrap();
            assert!(g.handle_pointer_event(POINTER_DOWN, 64.0, 64.0, 1.0, 0.0, 0.0, DEVICE_MOUSE, 0, 90.0));
            assert!(g.bucket_drag_session.is_some());
        }
        engine.select_tool(CanvasTool::Pen).unwrap();
        {
            let g = core.lock().unwrap();
            assert!(g.bucket_drag_session.is_none());
            assert_eq!(g.active_doc().undo_stack.len(), 0);
            assert!(!g.active_doc().dirty);
            assert_eq!(
                g.active_doc().selected_layer().unwrap().pixels.as_ref(),
                &before_pixels
            );
        }

        drop(engine);
        let _ = std::fs::remove_dir_all(&root);
    }
}
