use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[cfg(not(target_family = "wasm"))]
use crate::FormatError;
use crate::Result;
use crate::brush_library::BrushShape;

use super::types::{
    default_brush_cursor_follows_pressure, default_bucket_pattern_density,
    default_bucket_pattern_size, default_bucket_plaid_angle_deg, default_bucket_plaid_tile_size,
    default_bucket_plaid_twill, default_grab_stroke_width, default_lasso_mask_enabled,
    default_scatter_aspect_ratio, default_scatter_density, default_scatter_opacity_jitter,
    default_scatter_particle_size, default_scatter_rotation_jitter, default_scatter_size_jitter,
    default_scatter_slider_range, default_scatter_stroke_width,
    default_selection_pen_pressure_enabled, default_spray_flow, default_spray_screentone_angle,
    default_spray_screentone_spacing,
};
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppPreferences {
    #[serde(default)]
    pub enclose: EncloseFillPreferences,
    pub bucket_sample_all_layers: bool,
    pub bucket_contiguous: bool,
    pub history_limit: u16,
    pub theme_mode: ThemeMode,
    pub locale_override: Option<LocaleOverride>,
    pub pen_stroke_width: f64,
    pub simulate_pen_pressure: bool,
    pub pen_pressure_profile: StrokePressureProfile,
    pub pen_antialias_level: u8,
    pub stylus_pressure_enabled: bool,
    pub stylus_pressure_curve: f64,
    /// 兼容旧存档的保留位，不参与笔触生成。
    pub auto_sharp_peak_enabled: bool,
    pub pen_stroke_slider_range: PenStrokeSliderRange,
    pub spray_stroke_slider_range: PenStrokeSliderRange,
    pub eraser_stroke_slider_range: PenStrokeSliderRange,
    pub stroke_stabilizer_strength: f64,
    pub streamline_strength: f64,
    pub brush_shape: BrushShape,
    pub brush_random_rotation_enabled: bool,
    pub hollow_stroke_enabled: bool,
    pub hollow_stroke_ratio: f64,
    pub hollow_stroke_erase_occluded_parts: bool,
    pub spray_stroke_width: f64,
    pub eraser_stroke_width: f64,
    #[serde(default)]
    pub liquify_options: LiquifyOptions,
    #[serde(default = "default_grab_stroke_width")]
    pub grab_stroke_width: f64,
    pub liquify_stroke_width: f64,
    pub liquify_strength: f64,
    pub liquify_softness: f64,
    pub liquify_mix: f64,
    pub smudge_stroke_width: f64,
    pub smudge_strength: f64,
    pub smudge_softness: f64,
    pub spray_mode: SprayMode,
    #[serde(default)]
    pub spray_texture: SprayTexturePreference,
    #[serde(default = "default_spray_flow")]
    pub spray_flow: u8,
    #[serde(default)]
    pub spray_hardness: u8,
    #[serde(default = "default_spray_screentone_spacing")]
    pub spray_screentone_spacing: f64,
    #[serde(default = "default_spray_screentone_angle")]
    pub spray_screentone_angle: u8,
    #[serde(default)]
    pub spray_screentone_softness: u8,
    #[serde(default = "default_scatter_stroke_width")]
    pub scatter_stroke_width: f64,
    #[serde(default = "default_scatter_slider_range")]
    pub scatter_stroke_slider_range: PenStrokeSliderRange,
    #[serde(default)]
    pub scatter_texture: ScatterTexturePreference,
    #[serde(default = "default_scatter_particle_size")]
    pub scatter_particle_size: u8,
    #[serde(default = "default_scatter_density")]
    pub scatter_density: u8,
    #[serde(default = "default_scatter_size_jitter")]
    pub scatter_size_jitter: u8,
    #[serde(default = "default_scatter_rotation_jitter")]
    pub scatter_rotation_jitter: u8,
    #[serde(default)]
    pub scatter_angle: i16,
    #[serde(default = "default_scatter_opacity_jitter")]
    pub scatter_opacity_jitter: u8,
    #[serde(default)]
    pub scatter_hue_jitter: u8,
    #[serde(default)]
    pub scatter_lightness_jitter: u8,
    #[serde(default = "default_scatter_aspect_ratio")]
    pub scatter_aspect_ratio: u8,
    pub new_canvas_width: u16,
    pub new_canvas_height: u16,
    /// ARGB (`0xAARRGGBB`)
    pub new_canvas_background_color: u32,
    pub canvas_backend: CanvasBackend,
    pub layer_adjust_crop_outside: bool,
    /// ARGB (`0xAARRGGBB`)
    pub color_line_color: u32,
    pub bucket_swallow_color_line: bool,
    pub bucket_swallow_color_line_mode: BucketSwallowColorLineMode,
    #[serde(default)]
    pub bucket_texture: BucketTexturePreference,
    #[serde(default = "default_bucket_pattern_size")]
    pub bucket_pattern_size: f64,
    #[serde(default = "default_bucket_pattern_density")]
    pub bucket_pattern_density: u8,
    #[serde(default)]
    pub bucket_plaid_preset_id: String,
    #[serde(default = "default_bucket_plaid_tile_size")]
    pub bucket_plaid_tile_size: f64,
    #[serde(default = "default_bucket_plaid_angle_deg")]
    pub bucket_plaid_angle_deg: f64,
    #[serde(default)]
    pub bucket_plaid_color_mode: PlaidColorModePreference,
    #[serde(default = "default_bucket_plaid_twill")]
    pub bucket_plaid_twill: bool,
    #[serde(default)]
    pub bucket_plaid_drag_scale: bool,
    /// ARGB (`0xAARRGGBB`)
    pub primary_color: u32,
    pub shape_tool_fill_enabled: bool,
    #[serde(default)]
    pub shape_tool_origin: ShapeOriginPreference,
    pub bucket_tolerance: u8,
    pub bucket_fill_gap: u8,
    pub magic_wand_tolerance: u8,
    pub brush_tools_eraser_mode: bool,
    pub touch_drawing_enabled: bool,
    pub block_ui_touch_while_drawing: bool,
    #[serde(default = "default_selection_pen_pressure_enabled")]
    pub selection_pen_pressure_enabled: bool,
    /// 绘画时画笔光标环跟随实时有效笔刷直径（关闭后固定显示最大直径）。
    #[serde(default = "default_brush_cursor_follows_pressure")]
    pub brush_cursor_follows_pressure: bool,
    /// 吸管工具是否无视图层效果（混合模式、不透明度、剪贴蒙版），直接吸取图层原始像素颜色。
    #[serde(default)]
    pub eyedropper_ignore_layer_effects: bool,
    /// 套索工具是否显示半透明紫色选区遮罩（默认开启，关闭时仅显示蚂蚁线）。
    #[serde(default = "default_lasso_mask_enabled")]
    pub lasso_mask_enabled: bool,
    pub bucket_antialias_level: u8,
    pub show_fps_overlay: bool,
    pub pixel_grid_visible: bool,
    pub auto_save_cleanup_threshold_mb: u16,
    pub workspace_layout: WorkspaceLayoutPreference,
    pub floating_color_panel_height: Option<f64>,
    pub sai2_color_panel_height: Option<f64>,
    pub sai2_tool_panel_split: f64,
    pub sai2_layer_panel_width_split: f64,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            enclose: EncloseFillPreferences::default(),
            bucket_sample_all_layers: false,
            bucket_contiguous: true,
            history_limit: DEFAULT_HISTORY_LIMIT,
            theme_mode: ThemeMode::Dark,
            locale_override: None,
            pen_stroke_width: 3.0,
            simulate_pen_pressure: false,
            pen_pressure_profile: StrokePressureProfile::Auto,
            pen_antialias_level: 1,
            stylus_pressure_enabled: true,
            stylus_pressure_curve: 1.0,
            auto_sharp_peak_enabled: false,
            pen_stroke_slider_range: PenStrokeSliderRange::Compact,
            spray_stroke_slider_range: PenStrokeSliderRange::Huge,
            eraser_stroke_slider_range: PenStrokeSliderRange::Medium,
            stroke_stabilizer_strength: 0.0,
            streamline_strength: 1.0,
            brush_shape: BrushShape::Circle,
            brush_random_rotation_enabled: false,
            hollow_stroke_enabled: false,
            hollow_stroke_ratio: 0.7,
            hollow_stroke_erase_occluded_parts: false,
            spray_stroke_width: 120.0,
            eraser_stroke_width: 3.0,
            liquify_options: LiquifyOptions::default(),
            grab_stroke_width: default_grab_stroke_width(),
            liquify_stroke_width: 90.0,
            liquify_strength: 0.45,
            liquify_softness: 0.65,
            liquify_mix: 0.0,
            smudge_stroke_width: 72.0,
            smudge_strength: 0.42,
            smudge_softness: 0.78,
            spray_mode: SprayMode::Smudge,
            spray_texture: SprayTexturePreference::Solid,
            spray_flow: default_spray_flow(),
            spray_hardness: 0,
            spray_screentone_spacing: SPRAY_SCREENTONE_DEFAULT_SPACING,
            spray_screentone_angle: SPRAY_SCREENTONE_DEFAULT_ANGLE,
            spray_screentone_softness: 0,
            scatter_stroke_width: SCATTER_DEFAULT_WIDTH,
            scatter_stroke_slider_range: PenStrokeSliderRange::Huge,
            scatter_texture: ScatterTexturePreference::Circle,
            scatter_particle_size: SCATTER_DEFAULT_PARTICLE_SIZE,
            scatter_density: SCATTER_DEFAULT_DENSITY,
            scatter_size_jitter: SCATTER_DEFAULT_SIZE_JITTER,
            scatter_rotation_jitter: SCATTER_DEFAULT_ROTATION_JITTER,
            scatter_angle: 0,
            scatter_opacity_jitter: SCATTER_DEFAULT_OPACITY_JITTER,
            scatter_hue_jitter: 0,
            scatter_lightness_jitter: 0,
            scatter_aspect_ratio: SCATTER_DEFAULT_ASPECT_RATIO,
            new_canvas_width: DEFAULT_NEW_CANVAS_WIDTH,
            new_canvas_height: DEFAULT_NEW_CANVAS_HEIGHT,
            new_canvas_background_color: 0xFFFF_FFFF,
            canvas_backend: CanvasBackend::RustWgpu,
            layer_adjust_crop_outside: false,
            color_line_color: DEFAULT_COLOR_LINE_COLOR,
            bucket_swallow_color_line: false,
            bucket_swallow_color_line_mode: BucketSwallowColorLineMode::All,
            bucket_texture: BucketTexturePreference::Solid,
            bucket_pattern_size: BUCKET_PATTERN_DEFAULT_SIZE,
            bucket_pattern_density: BUCKET_PATTERN_DEFAULT_DENSITY,
            bucket_plaid_preset_id: String::new(),
            bucket_plaid_tile_size: BUCKET_PLAID_PREF_DEFAULT_TILE_SIZE,
            bucket_plaid_angle_deg: BUCKET_PLAID_PREF_DEFAULT_ANGLE_DEG,
            bucket_plaid_color_mode: PlaidColorModePreference::PresetFull,
            bucket_plaid_twill: true,
            bucket_plaid_drag_scale: false,
            primary_color: 0xFF00_0000,
            shape_tool_fill_enabled: false,
            shape_tool_origin: ShapeOriginPreference::TopLeft,
            bucket_tolerance: 0,
            bucket_fill_gap: 0,
            magic_wand_tolerance: 0,
            brush_tools_eraser_mode: false,
            touch_drawing_enabled: true,
            block_ui_touch_while_drawing: true,
            selection_pen_pressure_enabled: true,
            brush_cursor_follows_pressure: true,
            eyedropper_ignore_layer_effects: false,
            lasso_mask_enabled: true,
            bucket_antialias_level: 2,
            show_fps_overlay: false,
            pixel_grid_visible: false,
            auto_save_cleanup_threshold_mb: DEFAULT_AUTOSAVE_CLEANUP_THRESHOLD_MB,
            workspace_layout: WorkspaceLayoutPreference::Floating,
            floating_color_panel_height: None,
            sai2_color_panel_height: None,
            sai2_tool_panel_split: 0.5,
            sai2_layer_panel_width_split: 0.5,
        }
    }
}

impl AppPreferences {
    /// 获取默认配置文件路径 `<Documents>/MisaRin/app_preferences.rinconfig`。
    pub fn default_file_path() -> Result<PathBuf> {
        #[cfg(not(target_family = "wasm"))]
        let base = dirs::document_dir()
            .or_else(dirs::data_local_dir)
            .ok_or_else(|| FormatError::NotFound("无法定位系统文档目录".into()))?;
        #[cfg(target_family = "wasm")]
        let base = PathBuf::from(".");
        Ok(base
            .join(PREFERENCES_FOLDER_NAME)
            .join(PREFERENCES_FILE_NAME))
    }

    /// 裁剪并规范化所有字段至有效范围。
    pub fn sanitize(&mut self) {
        self.history_limit = clamp_history_limit(self.history_limit);
        self.pen_stroke_width = round_stroke_width(clamp_finite(
            self.pen_stroke_width,
            3.0,
            PEN_STROKE_MIN,
            PEN_STROKE_MAX,
        ));
        self.spray_stroke_width = round_stroke_width(clamp_finite(
            self.spray_stroke_width,
            120.0,
            SPRAY_STROKE_MIN,
            SPRAY_STROKE_MAX,
        ));
        self.spray_flow = self.spray_flow.clamp(1, 100);
        self.spray_hardness = self.spray_hardness.min(100);
        self.spray_screentone_spacing = round_bucket_pattern_size(clamp_finite(
            self.spray_screentone_spacing,
            SPRAY_SCREENTONE_DEFAULT_SPACING,
            SPRAY_SCREENTONE_MIN_SPACING,
            SPRAY_SCREENTONE_MAX_SPACING,
        ));
        self.spray_screentone_angle = self.spray_screentone_angle.min(90);
        self.spray_screentone_softness = self.spray_screentone_softness.min(100);
        self.scatter_stroke_width = round_stroke_width(clamp_finite(
            self.scatter_stroke_width,
            SCATTER_DEFAULT_WIDTH,
            SCATTER_STROKE_MIN,
            SCATTER_STROKE_MAX,
        ));
        self.scatter_particle_size = self
            .scatter_particle_size
            .clamp(SCATTER_MIN_PARTICLE_SIZE, SCATTER_MAX_PARTICLE_SIZE);
        self.scatter_density = self
            .scatter_density
            .clamp(SCATTER_MIN_DENSITY, SCATTER_MAX_DENSITY);
        self.scatter_size_jitter = self.scatter_size_jitter.min(100);
        self.scatter_rotation_jitter = self.scatter_rotation_jitter.min(100);
        self.scatter_angle = self.scatter_angle.clamp(-180, 180);
        self.scatter_opacity_jitter = self.scatter_opacity_jitter.min(100);
        self.scatter_hue_jitter = self.scatter_hue_jitter.min(100);
        self.scatter_lightness_jitter = self.scatter_lightness_jitter.min(100);
        self.scatter_aspect_ratio = self
            .scatter_aspect_ratio
            .clamp(SCATTER_MIN_ASPECT_RATIO, SCATTER_MAX_ASPECT_RATIO);
        self.eraser_stroke_width = round_stroke_width(clamp_finite(
            self.eraser_stroke_width,
            3.0,
            ERASER_STROKE_MIN,
            ERASER_STROKE_MAX,
        ));
        self.grab_stroke_width = round_stroke_width_clamped(
            clamp_finite(
                self.grab_stroke_width,
                default_grab_stroke_width(),
                8.0,
                500.0,
            ),
            8.0,
            500.0,
        );
        self.liquify_stroke_width = round_stroke_width_clamped(
            clamp_finite(self.liquify_stroke_width, 90.0, 8.0, 500.0),
            8.0,
            500.0,
        );
        self.liquify_strength = round_ratio(clamp_finite(self.liquify_strength, 0.45, 0.0, 1.0));
        self.liquify_softness = round_ratio(clamp_finite(self.liquify_softness, 0.65, 0.0, 1.0));
        self.liquify_mix = round_ratio(clamp_finite(self.liquify_mix, 0.0, 0.0, 1.0));
        self.smudge_stroke_width = round_stroke_width_clamped(
            clamp_finite(self.smudge_stroke_width, 72.0, 8.0, 500.0),
            8.0,
            500.0,
        );
        self.smudge_strength = round_ratio(clamp_finite(self.smudge_strength, 0.42, 0.0, 1.0));
        self.smudge_softness = round_ratio(clamp_finite(self.smudge_softness, 0.78, 0.0, 1.0));
        self.stylus_pressure_curve = round_stylus_curve(clamp_finite(
            self.stylus_pressure_curve,
            0.85,
            STYLUS_CURVE_LOWER_BOUND,
            STYLUS_CURVE_UPPER_BOUND,
        ));
        self.stroke_stabilizer_strength =
            round_ratio(clamp_finite(self.stroke_stabilizer_strength, 0.0, 0.0, 1.0));
        self.streamline_strength =
            round_ratio(clamp_finite(self.streamline_strength, 1.0, 0.0, 1.0));
        self.hollow_stroke_ratio =
            round_ratio(clamp_finite(self.hollow_stroke_ratio, 0.7, 0.0, 1.0));
        self.pen_antialias_level = self.pen_antialias_level.min(9);
        self.enclose.sanitize();
        self.bucket_antialias_level = self.bucket_antialias_level.min(9);
        self.bucket_fill_gap = self.bucket_fill_gap.min(64);
        self.bucket_pattern_size = round_bucket_pattern_size(clamp_finite(
            self.bucket_pattern_size,
            BUCKET_PATTERN_DEFAULT_SIZE,
            BUCKET_PATTERN_MIN_SIZE,
            BUCKET_PATTERN_MAX_SIZE,
        ));
        self.bucket_pattern_density = self
            .bucket_pattern_density
            .clamp(BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MAX_DENSITY);
        self.bucket_plaid_preset_id =
            sanitize_bucket_plaid_preset_id(&self.bucket_plaid_preset_id);
        self.bucket_plaid_tile_size = round_bucket_plaid_tile_size(clamp_finite(
            self.bucket_plaid_tile_size,
            BUCKET_PLAID_PREF_DEFAULT_TILE_SIZE,
            BUCKET_PLAID_PREF_MIN_TILE_SIZE,
            BUCKET_PLAID_PREF_MAX_TILE_SIZE,
        ));
        self.bucket_plaid_angle_deg = round_bucket_plaid_angle_deg(clamp_finite(
            self.bucket_plaid_angle_deg,
            BUCKET_PLAID_PREF_DEFAULT_ANGLE_DEG,
            BUCKET_PLAID_PREF_MIN_ANGLE_DEG,
            BUCKET_PLAID_PREF_MAX_ANGLE_DEG,
        ));
        self.new_canvas_width =
            decode_new_canvas_dimension(self.new_canvas_width, DEFAULT_NEW_CANVAS_WIDTH);
        self.new_canvas_height =
            decode_new_canvas_dimension(self.new_canvas_height, DEFAULT_NEW_CANVAS_HEIGHT);
        self.auto_save_cleanup_threshold_mb =
            clamp_autosave_threshold_mb(self.auto_save_cleanup_threshold_mb);
        self.sai2_tool_panel_split =
            round_ratio(clamp_finite(self.sai2_tool_panel_split, 0.5, 0.0, 1.0));
        self.sai2_layer_panel_width_split = round_ratio(clamp_finite(
            self.sai2_layer_panel_width_split,
            0.5,
            0.0,
            1.0,
        ));
        self.canvas_backend = CanvasBackend::RustWgpu;
    }

    /// 从指定文件路径加载偏好设置（不存在时返回默认值）。
    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = fs::read(path)?;
        Ok(Self::decode(&bytes))
    }

    /// 保存偏好设置到指定文件路径（自动创建父目录）。
    pub fn save_to_path(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, self.encode())?;
        Ok(())
    }
}

pub(super) fn clamp_history_limit(v: u16) -> u16 {
    if v == HISTORY_LIMIT_AUTO {
        HISTORY_LIMIT_AUTO
    } else {
        v.clamp(MIN_HISTORY_LIMIT, MAX_HISTORY_LIMIT)
    }
}

pub(super) fn decode_history_limit(version: u8, raw: u16) -> u16 {
    if version < 59 && raw == LEGACY_DEFAULT_HISTORY_LIMIT {
        HISTORY_LIMIT_AUTO
    } else {
        clamp_history_limit(raw)
    }
}

pub(super) fn decode_new_canvas_dimension(v: u16, fallback: u16) -> u16 {
    if v == 0 {
        fallback
    } else {
        v.clamp(MIN_NEW_CANVAS_DIMENSION, MAX_NEW_CANVAS_DIMENSION)
    }
}

pub(super) fn clamp_autosave_threshold_mb(v: u16) -> u16 {
    if v == 0 {
        0
    } else {
        v.clamp(
            MIN_AUTOSAVE_CLEANUP_THRESHOLD_MB,
            MAX_AUTOSAVE_CLEANUP_THRESHOLD_MB,
        )
    }
}

pub(super) fn round_bucket_pattern_size(v: f64) -> f64 {
    (v.clamp(BUCKET_PATTERN_MIN_SIZE, BUCKET_PATTERN_MAX_SIZE) * 10.0).round() / 10.0
}

pub(super) fn round_bucket_plaid_tile_size(v: f64) -> f64 {
    (v.clamp(
        BUCKET_PLAID_PREF_MIN_TILE_SIZE,
        BUCKET_PLAID_PREF_MAX_TILE_SIZE,
    ) * 10.0)
        .round()
        / 10.0
}

pub(super) fn round_bucket_plaid_angle_deg(v: f64) -> f64 {
    let rounded = (v.clamp(
        BUCKET_PLAID_PREF_MIN_ANGLE_DEG,
        BUCKET_PLAID_PREF_MAX_ANGLE_DEG,
    ) * 10.0)
        .round()
        / 10.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

pub(super) fn sanitize_bucket_plaid_preset_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() <= BUCKET_PLAID_PRESET_ID_MAX_BYTES {
        return trimmed.to_string();
    }
    let mut end = BUCKET_PLAID_PRESET_ID_MAX_BYTES;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    trimmed[..end].to_string()
}

pub(super) fn clamp_finite(value: f64, fallback: f64, min: f64, max: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

/// 将笔刷直径规范化到干净数值（`< 60.0` 按 `0.5` 步进吸附，`>= 60.0` 四舍五入为整数），消除 IEEE754 长尾浮点噪声。
pub fn round_stroke_width(value: f64) -> f64 {
    round_stroke_width_clamped(value, PEN_STROKE_MIN, PEN_STROKE_MAX)
}

/// 将笔刷直径夹紧至 `[min, max]` 并做干净舍入（`< 60.0` 按 `0.5` 步进，`>= 60.0` 取整）。
pub fn round_stroke_width_clamped(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() {
        return min;
    }
    let clamped = value.clamp(min, max);
    let rounded = if clamped < 60.0 {
        (clamped * 2.0).round() / 2.0
    } else {
        clamped.round()
    };
    rounded.clamp(min, max)
}

/// 将 `0.0..=1.0` 比例四舍五入至 2 位小数（整数百分比 `0.00..=1.00`）。
pub fn round_ratio(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = (value.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

/// 将压感曲线系数夹紧并四舍五入至 2 位小数。
pub fn round_stylus_curve(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.85;
    }
    let clamped = value.clamp(STYLUS_CURVE_LOWER_BOUND, STYLUS_CURVE_UPPER_BOUND);
    ((clamped * 100.0).round() / 100.0).clamp(STYLUS_CURVE_LOWER_BOUND, STYLUS_CURVE_UPPER_BOUND)
}
