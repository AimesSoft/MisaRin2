//! Preference-to-protocol enum bridges, texture preview renderers, darkroom palette generator, and color math.

use super::*;

pub fn slider_range_from_pref(r: PenStrokeSliderRange) -> StrokeSliderRange {
    match r {
        PenStrokeSliderRange::Compact => StrokeSliderRange::Compact,
        PenStrokeSliderRange::Medium => StrokeSliderRange::Medium,
        PenStrokeSliderRange::Full => StrokeSliderRange::Full,
        PenStrokeSliderRange::Huge => StrokeSliderRange::Huge,
    }
}

pub fn slider_range_to_pref(r: StrokeSliderRange) -> PenStrokeSliderRange {
    match r {
        StrokeSliderRange::Compact => PenStrokeSliderRange::Compact,
        StrokeSliderRange::Medium => PenStrokeSliderRange::Medium,
        StrokeSliderRange::Full => PenStrokeSliderRange::Full,
        StrokeSliderRange::Huge => PenStrokeSliderRange::Huge,
    }
}

pub(super) fn liquify_mode_from_pref(mode: PrefLiquifyMode) -> LiquifyMode {
    match mode {
        PrefLiquifyMode::Push => LiquifyMode::Push,
        PrefLiquifyMode::Expand => LiquifyMode::Expand,
        PrefLiquifyMode::Pinch => LiquifyMode::Pinch,
        PrefLiquifyMode::TwirlClockwise => LiquifyMode::TwirlClockwise,
        PrefLiquifyMode::TwirlCounterclockwise => LiquifyMode::TwirlCounterclockwise,
        PrefLiquifyMode::Restore => LiquifyMode::Restore,
    }
}

pub(crate) fn liquify_mode_to_pref(mode: LiquifyMode) -> PrefLiquifyMode {
    match mode {
        LiquifyMode::Push => PrefLiquifyMode::Push,
        LiquifyMode::Expand => PrefLiquifyMode::Expand,
        LiquifyMode::Pinch => PrefLiquifyMode::Pinch,
        LiquifyMode::TwirlClockwise => PrefLiquifyMode::TwirlClockwise,
        LiquifyMode::TwirlCounterclockwise => PrefLiquifyMode::TwirlCounterclockwise,
        LiquifyMode::Restore => PrefLiquifyMode::Restore,
    }
}

pub fn spray_mode_from_pref(m: PrefSprayMode) -> SprayMode {
    match m {
        PrefSprayMode::Smudge => SprayMode::Smudge,
        PrefSprayMode::Splatter => SprayMode::Splatter,
    }
}

pub fn spray_mode_to_pref(m: SprayMode) -> PrefSprayMode {
    match m {
        SprayMode::Smudge => PrefSprayMode::Smudge,
        SprayMode::Splatter => PrefSprayMode::Splatter,
    }
}

pub fn swallow_mode_from_pref(m: BucketSwallowColorLineMode) -> SwallowColorLineMode {
    match m {
        BucketSwallowColorLineMode::All => SwallowColorLineMode::All,
        BucketSwallowColorLineMode::Red => SwallowColorLineMode::Red,
        BucketSwallowColorLineMode::Green => SwallowColorLineMode::Green,
        BucketSwallowColorLineMode::Blue => SwallowColorLineMode::Blue,
    }
}

pub fn swallow_mode_to_pref(m: SwallowColorLineMode) -> BucketSwallowColorLineMode {
    match m {
        SwallowColorLineMode::All => BucketSwallowColorLineMode::All,
        SwallowColorLineMode::Red => BucketSwallowColorLineMode::Red,
        SwallowColorLineMode::Green => BucketSwallowColorLineMode::Green,
        SwallowColorLineMode::Blue => BucketSwallowColorLineMode::Blue,
    }
}

pub fn bucket_texture_from_pref(t: BucketTexturePreference) -> BucketTexture {
    match t {
        BucketTexturePreference::Solid => BucketTexture::Solid,
        BucketTexturePreference::Screentone => BucketTexture::Screentone,
        BucketTexturePreference::MangaGrid => BucketTexture::MangaGrid,
        BucketTexturePreference::Plaid => BucketTexture::Plaid,
    }
}

pub fn bucket_texture_to_pref(t: BucketTexture) -> BucketTexturePreference {
    match t {
        BucketTexture::Solid => BucketTexturePreference::Solid,
        BucketTexture::Screentone => BucketTexturePreference::Screentone,
        BucketTexture::MangaGrid => BucketTexturePreference::MangaGrid,
        BucketTexture::Plaid => BucketTexturePreference::Plaid,
    }
}

pub fn bucket_texture_kind_from_pref(t: BucketTexturePreference) -> BucketTextureKind {
    match t {
        BucketTexturePreference::Solid => BucketTextureKind::Solid,
        BucketTexturePreference::Screentone => BucketTextureKind::Screentone,
        BucketTexturePreference::MangaGrid => BucketTextureKind::MangaGrid,
        BucketTexturePreference::Plaid => BucketTextureKind::Plaid,
    }
}

pub fn bucket_texture_action_tag(t: BucketTexturePreference) -> &'static str {
    match t {
        BucketTexturePreference::Solid => "solid",
        BucketTexturePreference::Screentone => "screentone",
        BucketTexturePreference::MangaGrid => "manga_grid",
        BucketTexturePreference::Plaid => "plaid",
    }
}

pub fn bucket_texture_from_action_tag(tag: &str) -> BucketTexturePreference {
    match tag {
        "screentone" => BucketTexturePreference::Screentone,
        "manga_grid" => BucketTexturePreference::MangaGrid,
        "plaid" => BucketTexturePreference::Plaid,
        _ => BucketTexturePreference::Solid,
    }
}

pub fn round_bucket_pattern_size_px(size: f64) -> f64 {
    let clamped = if size.is_finite() {
        size.clamp(BUCKET_PATTERN_MIN_SIZE, BUCKET_PATTERN_MAX_SIZE)
    } else {
        misa_rin_formats::preferences::BUCKET_PATTERN_DEFAULT_SIZE
    };
    if clamped < 10.0 {
        (clamped * 2.0).round() / 2.0
    } else {
        clamped.round()
    }
}

pub fn format_bucket_pattern_size(size: f64) -> String {
    let rounded = (size * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 1e-6 {
        format!("{}", rounded.round() as i64)
    } else {
        format!("{rounded:.1}")
    }
}

pub fn bucket_density_to_pos(density: u8) -> f64 {
    let span = f64::from(BUCKET_PATTERN_MAX_DENSITY - BUCKET_PATTERN_MIN_DENSITY);
    let clamped = density.clamp(BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MAX_DENSITY);
    ((f64::from(clamped - BUCKET_PATTERN_MIN_DENSITY) / span) * 100.0).clamp(0.0, 100.0)
}

pub fn bucket_pos_to_density(pos: f64) -> u8 {
    let p = if pos.is_finite() {
        pos.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let span = f64::from(BUCKET_PATTERN_MAX_DENSITY - BUCKET_PATTERN_MIN_DENSITY);
    (f64::from(BUCKET_PATTERN_MIN_DENSITY) + (p / 100.0) * span)
        .round()
        .clamp(
            f64::from(BUCKET_PATTERN_MIN_DENSITY),
            f64::from(BUCKET_PATTERN_MAX_DENSITY),
        ) as u8
}

pub(super) fn render_bucket_texture_preview(
    slot: &str,
    kind: BucketTextureKind,
    element_size: f32,
    density: f32,
) -> bern::media::MediaSource {
    const W: usize = 160;
    const H: usize = 44;
    const INSET: usize = 2;
    let prepared = BucketPattern::new(kind, element_size, density).prepare();
    let mut rgba = vec![0u8; W * H * 4];
    for y in INSET..(H - INSET) {
        let on_y_edge = y == INSET || y == H - INSET - 1;
        for x in INSET..(W - INSET) {
            let on_x_edge = x == INSET || x == W - INSET - 1;
            // Subtle 1px chamfered corners.
            if on_y_edge && on_x_edge {
                continue;
            }
            let alpha = if kind == BucketTextureKind::Solid {
                230u8
            } else {
                let cov = prepared.coverage_at_xy(x as f32 + 0.5, y as f32 + 0.5, 4);
                let fill_a = (cov * 235.0).round().clamp(0.0, 235.0) as u8;
                if on_x_edge || on_y_edge {
                    fill_a.max(76)
                } else {
                    fill_a
                }
            };
            if alpha > 0 {
                let off = (y * W + x) * 4;
                rgba[off] = 255;
                rgba[off + 1] = 255;
                rgba[off + 2] = 255;
                rgba[off + 3] = alpha;
            }
        }
    }
    mem_images::put_rgba(slot, &rgba, W as u32, H as u32)
}

pub fn render_active_bucket_texture_preview(
    texture: BucketTexturePreference,
    element_size: f64,
    density: u8,
) -> bern::media::MediaSource {
    let kind = bucket_texture_kind_from_pref(texture);
    let preview_elem = match kind {
        BucketTextureKind::Solid | BucketTextureKind::Plaid => 7.0,
        BucketTextureKind::Screentone => (element_size as f32 * 1.4).clamp(3.0, 20.0),
        BucketTextureKind::MangaGrid => (element_size as f32 * 0.9).clamp(2.0, 14.0),
    };
    let render_kind = if kind == BucketTextureKind::Plaid {
        BucketTextureKind::Solid
    } else {
        kind
    };
    render_bucket_texture_preview(
        "bucket_tex_active",
        render_kind,
        preview_elem,
        f32::from(density),
    )
}

impl CoreState {
    pub fn current_bucket_pattern(&self) -> BucketPattern {
        if self.prefs.bucket_texture == BucketTexturePreference::Plaid {
            return self.current_bucket_plaid_pattern_at(0.0, 0.0);
        }
        BucketPattern::new(
            bucket_texture_kind_from_pref(self.prefs.bucket_texture),
            self.prefs.bucket_pattern_size as f32,
            f32::from(self.prefs.bucket_pattern_density),
        )
    }

    pub fn refresh_bucket_texture_preview(&mut self) {
        if self.prefs.bucket_texture == BucketTexturePreference::Solid {
            self.bucket_texture_preview_url = self.bucket_solid_preview_url.clone();
        } else if self.prefs.bucket_texture == BucketTexturePreference::Plaid {
            self.refresh_bucket_plaid_active_preview();
            self.bucket_texture_preview_url = self.bucket_plaid_active_preview.clone();
        } else {
            self.bucket_texture_preview_url = render_active_bucket_texture_preview(
                self.prefs.bucket_texture,
                self.prefs.bucket_pattern_size,
                self.prefs.bucket_pattern_density,
            );
        }
    }

    pub fn refresh_spray_texture_preview(&mut self) {
        if self.prefs.spray_texture == SprayTexturePreference::Solid {
            self.spray_texture_preview_url = self.spray_solid_preview_url.clone();
        } else {
            self.spray_texture_preview_url = render_active_spray_texture_preview(&self.prefs);
        }
    }

    pub fn refresh_scatter_texture_preview(&mut self) {
        self.scatter_texture_preview_url = render_active_scatter_texture_preview(&self.prefs);
    }
}

pub fn spray_texture_from_pref(t: SprayTexturePreference) -> SprayTexture {
    match t {
        SprayTexturePreference::Solid => SprayTexture::Solid,
        SprayTexturePreference::Screentone => SprayTexture::Screentone,
    }
}

pub fn spray_texture_to_pref(t: SprayTexture) -> SprayTexturePreference {
    match t {
        SprayTexture::Solid => SprayTexturePreference::Solid,
        SprayTexture::Screentone => SprayTexturePreference::Screentone,
    }
}

pub fn scatter_texture_from_pref(t: ScatterTexturePreference) -> ScatterTexture {
    match t {
        ScatterTexturePreference::Circle => ScatterTexture::Circle,
        ScatterTexturePreference::Leaf => ScatterTexture::Leaf,
    }
}

pub fn scatter_texture_to_pref(t: ScatterTexture) -> ScatterTexturePreference {
    match t {
        ScatterTexture::Circle => ScatterTexturePreference::Circle,
        ScatterTexture::Leaf => ScatterTexturePreference::Leaf,
    }
}

pub fn scatter_texture_kind_from_pref(t: ScatterTexturePreference) -> ScatterTextureKind {
    match t {
        ScatterTexturePreference::Circle => ScatterTextureKind::Circle,
        ScatterTexturePreference::Leaf => ScatterTextureKind::Leaf,
    }
}

pub fn range_u8_to_pos(val: u8, min: u8, max: u8) -> f64 {
    let span = f64::from(max.saturating_sub(min)).max(1.0);
    ((f64::from(val.clamp(min, max) - min)) / span * 100.0).clamp(0.0, 100.0)
}

pub fn pos_to_range_u8(pos: f64, min: u8, max: u8) -> u8 {
    let p = if pos.is_finite() {
        pos.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let span = f64::from(max.saturating_sub(min));
    (f64::from(min) + (p * 0.01) * span)
        .round()
        .clamp(f64::from(min), f64::from(max)) as u8
}

pub fn scatter_angle_to_pos(angle: i16) -> f64 {
    ((f64::from(angle.clamp(-180, 180)) + 180.0) / 360.0 * 100.0).clamp(0.0, 100.0)
}

pub fn pos_to_scatter_angle(pos: f64) -> i16 {
    let p = if pos.is_finite() {
        pos.clamp(0.0, 100.0)
    } else {
        50.0
    };
    (-180.0 + (p * 0.01) * 360.0).round().clamp(-180.0, 180.0) as i16
}

pub fn round_spray_screentone_spacing(spacing: f64) -> f64 {
    if !spacing.is_finite() {
        return 12.0;
    }
    let clamped = spacing.clamp(SPRAY_SCREENTONE_MIN_SPACING, SPRAY_SCREENTONE_MAX_SPACING);
    if clamped < 10.0 {
        (clamped * 2.0).round() / 2.0
    } else {
        clamped.round()
    }
}

pub(super) fn render_spray_texture_preview(
    slot: &str,
    kind: SprayTextureKind,
    params: SprayHalftoneParams,
) -> bern::media::MediaSource {
    const W: usize = 160;
    const H: usize = 44;
    let rgba = render_spray_texture_preview_rgba(kind, params, W, H);
    mem_images::put_rgba(slot, &rgba, W as u32, H as u32)
}

pub(super) fn render_active_spray_texture_preview(
    prefs: &AppPreferences,
) -> bern::media::MediaSource {
    let kind = match prefs.spray_texture {
        SprayTexturePreference::Solid => SprayTextureKind::Solid,
        SprayTexturePreference::Screentone => SprayTextureKind::Screentone,
    };
    let params = SprayHalftoneParams {
        spacing: prefs.spray_screentone_spacing as f32,
        angle_deg: f32::from(prefs.spray_screentone_angle),
        dot_softness: f32::from(prefs.spray_screentone_softness) * 0.01,
        brush_softness: f32::from(100u8.saturating_sub(prefs.spray_hardness)) * 0.01,
    };
    render_spray_texture_preview("spray_tex_active", kind, params)
}

pub(super) fn render_scatter_texture_preview(
    slot: &str,
    kind: ScatterTextureKind,
    aspect_ratio: f32,
    angle_deg: f32,
    rotation_jitter_pct: u8,
) -> bern::media::MediaSource {
    const W: usize = 160;
    const H: usize = 44;
    let rgba = render_scatter_texture_preview_rgba(
        kind,
        aspect_ratio,
        angle_deg,
        rotation_jitter_pct,
        W,
        H,
    );
    mem_images::put_rgba(slot, &rgba, W as u32, H as u32)
}

pub(super) fn render_active_scatter_texture_preview(
    prefs: &AppPreferences,
) -> bern::media::MediaSource {
    let kind = scatter_texture_kind_from_pref(prefs.scatter_texture);
    let aspect = (f32::from(prefs.scatter_aspect_ratio) * 0.01).clamp(0.2, 1.0);
    render_scatter_texture_preview(
        "scatter_tex_active",
        kind,
        aspect,
        f32::from(prefs.scatter_angle),
        prefs.scatter_rotation_jitter,
    )
}

pub fn layout_from_pref(l: WorkspaceLayoutPreference) -> WorkspaceLayout {
    match l {
        WorkspaceLayoutPreference::Floating => WorkspaceLayout::Floating,
        WorkspaceLayoutPreference::Sai2 => WorkspaceLayout::Sai2,
        WorkspaceLayoutPreference::Csp => WorkspaceLayout::Csp,
    }
}

pub fn layout_to_pref(l: WorkspaceLayout) -> WorkspaceLayoutPreference {
    match l {
        WorkspaceLayout::Floating => WorkspaceLayoutPreference::Floating,
        WorkspaceLayout::Sai2 => WorkspaceLayoutPreference::Sai2,
        WorkspaceLayout::Csp => WorkspaceLayoutPreference::Csp,
    }
}

pub fn locale_from_pref(loc: Option<LocaleOverride>) -> AppLocale {
    match loc {
        None => AppLocale::System,
        Some(LocaleOverride::ZhCn) => AppLocale::ZhHans,
        Some(LocaleOverride::ZhTw) => AppLocale::ZhHant,
        Some(LocaleOverride::En) => AppLocale::En,
        Some(LocaleOverride::Ja) => AppLocale::Ja,
        Some(LocaleOverride::Ko) => AppLocale::Ko,
    }
}

pub fn locale_to_pref(loc: AppLocale) -> Option<LocaleOverride> {
    match loc {
        AppLocale::System => None,
        AppLocale::ZhHans => Some(LocaleOverride::ZhCn),
        AppLocale::ZhHant => Some(LocaleOverride::ZhTw),
        AppLocale::En => Some(LocaleOverride::En),
        AppLocale::Ja => Some(LocaleOverride::Ja),
        AppLocale::Ko => Some(LocaleOverride::Ko),
    }
}

pub fn theme_from_pref(t: PrefThemeMode) -> AppThemeMode {
    match t {
        PrefThemeMode::System => AppThemeMode::System,
        PrefThemeMode::Dark => AppThemeMode::Dark,
        PrefThemeMode::Light => AppThemeMode::Light,
    }
}

pub fn theme_to_pref(t: AppThemeMode) -> PrefThemeMode {
    match t {
        AppThemeMode::System => PrefThemeMode::System,
        AppThemeMode::Dark => PrefThemeMode::Dark,
        AppThemeMode::Light => PrefThemeMode::Light,
    }
}

pub fn dark_tone_from_pref(t: PrefDarkThemeTone) -> DarkThemeTone {
    match t {
        PrefDarkThemeTone::DeepGraphite => DarkThemeTone::DeepGraphite,
        PrefDarkThemeTone::BalancedGray => DarkThemeTone::BalancedGray,
        PrefDarkThemeTone::SoftNeutral => DarkThemeTone::SoftNeutral,
    }
}

pub fn dark_tone_to_pref(t: DarkThemeTone) -> PrefDarkThemeTone {
    match t {
        DarkThemeTone::DeepGraphite => PrefDarkThemeTone::DeepGraphite,
        DarkThemeTone::BalancedGray => PrefDarkThemeTone::BalancedGray,
        DarkThemeTone::SoftNeutral => PrefDarkThemeTone::SoftNeutral,
    }
}

pub fn canvas_filter_mode_from_pref(m: PrefCanvasFilterMode) -> CanvasFilterMode {
    match m {
        PrefCanvasFilterMode::Smart => CanvasFilterMode::Smart,
        PrefCanvasFilterMode::Smooth => CanvasFilterMode::Smooth,
        PrefCanvasFilterMode::Nearest => CanvasFilterMode::Nearest,
    }
}

pub fn canvas_filter_mode_to_pref(m: CanvasFilterMode) -> PrefCanvasFilterMode {
    match m {
        CanvasFilterMode::Smart => PrefCanvasFilterMode::Smart,
        CanvasFilterMode::Smooth => PrefCanvasFilterMode::Smooth,
        CanvasFilterMode::Nearest => PrefCanvasFilterMode::Nearest,
    }
}

pub fn exit_confirm_mode_from_pref(m: PrefExitConfirmMode) -> ExitConfirmMode {
    match m {
        PrefExitConfirmMode::Never => ExitConfirmMode::Never,
        PrefExitConfirmMode::CurrentCanvas => ExitConfirmMode::CurrentCanvas,
        PrefExitConfirmMode::AllCanvases => ExitConfirmMode::AllCanvases,
    }
}

pub fn exit_confirm_mode_to_pref(m: ExitConfirmMode) -> PrefExitConfirmMode {
    match m {
        ExitConfirmMode::Never => PrefExitConfirmMode::Never,
        ExitConfirmMode::CurrentCanvas => PrefExitConfirmMode::CurrentCanvas,
        ExitConfirmMode::AllCanvases => PrefExitConfirmMode::AllCanvases,
    }
}

pub fn touch_action_bar_mode_from_pref(m: PrefTouchActionBarMode) -> TouchActionBarMode {
    match m {
        PrefTouchActionBarMode::Auto => TouchActionBarMode::Auto,
        PrefTouchActionBarMode::Always => TouchActionBarMode::Always,
        PrefTouchActionBarMode::Off => TouchActionBarMode::Off,
    }
}

pub fn touch_action_bar_mode_to_pref(m: TouchActionBarMode) -> PrefTouchActionBarMode {
    match m {
        TouchActionBarMode::Auto => PrefTouchActionBarMode::Auto,
        TouchActionBarMode::Always => PrefTouchActionBarMode::Always,
        TouchActionBarMode::Off => PrefTouchActionBarMode::Off,
    }
}

/// 分段线性插值（锚点：`0.0`, `0.25` 方案 A, `0.50` 方案 B, `0.80` 方案 C, `1.0`），
/// 返回纯中性无彩色单通道字节 `v`（满足 `R = G = B = v`，零蓝偏）。
pub(super) fn interpolate_neutral_gray(brightness: f64, anchors: [u8; 5]) -> u8 {
    let b = if brightness.is_finite() {
        brightness.clamp(0.0, 1.0)
    } else {
        0.50
    };
    const KNOTS: [f64; 5] = [0.0, 0.25, 0.50, 0.80, 1.0];
    let (i0, i1) = if b <= KNOTS[1] {
        (0, 1)
    } else if b <= KNOTS[2] {
        (1, 2)
    } else if b <= KNOTS[3] {
        (2, 3)
    } else {
        (3, 4)
    };
    let span = KNOTS[i1] - KNOTS[i0];
    let t = if span <= 0.0 {
        0.0
    } else {
        ((b - KNOTS[i0]) / span).clamp(0.0, 1.0)
    };
    let v0 = anchors[i0] as f64;
    let v1 = anchors[i1] as f64;
    (v0 + (v1 - v0) * t).round().clamp(0.0, 255.0) as u8
}

#[inline]
pub(super) fn gray_to_rgb(v: u8) -> u32 {
    let b = v as u32;
    (b << 16) | (b << 8) | b
}

#[inline]
pub(super) fn gray_to_hex(v: u8) -> String {
    format!("#{v:02X}{v:02X}{v:02X}")
}

// 5-anchor neutral gray tables: [0.0, 0.25(A), 0.50(B), 0.80(C), 1.0]
pub(super) const DARK_SURFACE_CANVAS_ANCHORS: [u8; 5] = [0x14, 0x1E, 0x28, 0x34, 0x3C];
pub(super) const DARK_SURFACE_PANEL_ANCHORS: [u8; 5] = [0x1C, 0x27, 0x32, 0x3F, 0x48];
pub(super) const DARK_SURFACE_RAISED_ANCHORS: [u8; 5] = [0x22, 0x2E, 0x3A, 0x47, 0x50];
pub(super) const DARK_FILL_SUBTLE_ANCHORS: [u8; 5] = [0x2E, 0x3A, 0x46, 0x55, 0x5F];
pub(super) const DARK_FILL_STRONG_ANCHORS: [u8; 5] = [0x36, 0x42, 0x4E, 0x5D, 0x67];
pub(super) const DARK_CONTROL_BORDER_ANCHORS: [u8; 5] = [0x3E, 0x4A, 0x56, 0x66, 0x70];
pub(super) const DARK_CONTROL_THUMB_ANCHORS: [u8; 5] = [0x2B, 0x36, 0x42, 0x50, 0x5A];
pub(super) const DARK_TEXT_PRIMARY_ANCHORS: [u8; 5] = [0xE8, 0xEA, 0xEC, 0xF0, 0xF4];
pub(super) const DARK_TEXT_SECONDARY_ANCHORS: [u8; 5] = [0xAC, 0xB4, 0xBC, 0xC8, 0xD0];
pub(super) const DARK_DISABLED_FG_ANCHORS: [u8; 5] = [0x62, 0x70, 0x7E, 0x8E, 0x98];
pub(super) const DARK_DISABLED_SURFACE_ANCHORS: [u8; 5] = [0x18, 0x24, 0x30, 0x3B, 0x44];
pub(super) const DARK_ACCENT_ANCHORS: [u8; 5] = [0xE6, 0xE8, 0xEA, 0xEF, 0xF3];
pub(super) const DARK_ON_ACCENT_ANCHORS: [u8; 5] = [0x12, 0x18, 0x1E, 0x22, 0x26];
pub(super) const DARK_SELECTION_BG_ANCHORS: [u8; 5] = [0x36, 0x42, 0x4E, 0x5D, 0x67];
pub(super) const DARK_SELECTION_FG_ANCHORS: [u8; 5] = [0xEC, 0xF0, 0xF4, 0xF8, 0xFA];

/// 计算当前暗色亮度对应的画布暗房底色 `0x00RRGGBB`（`surface.canvas`）。
pub fn dark_canvas_bg_rgb(brightness: f64) -> u32 {
    gray_to_rgb(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_CANVAS_ANCHORS,
    ))
}

/// 计算当前暗色亮度对应的 18px 标尺底色 `0x00RRGGBB`（`surface.panel`）。
pub fn dark_ruler_bg_rgb(brightness: f64) -> u32 {
    gray_to_rgb(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_PANEL_ANCHORS,
    ))
}

/// 根据偏好设置生成 Bern `WindowSet(palette:)` 绑定字符串：
/// - `use_system_dynamic_color == true`：返回 `""`，清空运行时色板覆写，交由 Bern `[theme].dynamic_color = true` 与 `WindowSet(dynamic_color:)` 接管；
/// - `use_system_dynamic_color == false`（默认）：返回与 `dark_brightness` 对应的暗房中性色板 JSON。
pub fn resolve_runtime_palette_json(
    use_system_dynamic_color: bool,
    dark_brightness: f64,
) -> String {
    if use_system_dynamic_color {
        String::new()
    } else {
        build_runtime_palette_json(dark_brightness)
    }
}

/// 生成 Bern `WindowSet(palette:)` 实时语义色板 JSON。
///
/// 深色一侧全部为 100% 纯中性无彩色（`R=G=B`，零蓝偏）：
/// - `brightness = 0.25` -> 方案 A（深石墨，`#1E1E1E` / `#272727` / `#2E2E2E` …）
/// - `brightness = 0.50` -> 方案 B（护眼中深灰，默认，`#282828` / `#323232` / `#3A3A3A` …）
/// - `brightness = 0.80` -> 方案 C（柔光中性灰，`#343434` / `#3F3F3F` / `#474747` …）
pub fn build_runtime_palette_json(brightness: f64) -> String {
    let dark_canvas = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_CANVAS_ANCHORS,
    ));
    let dark_panel = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_PANEL_ANCHORS,
    ));
    let dark_raised = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SURFACE_RAISED_ANCHORS,
    ));
    let dark_fill_subtle = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_FILL_SUBTLE_ANCHORS,
    ));
    let dark_fill_strong = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_FILL_STRONG_ANCHORS,
    ));
    let dark_border = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_CONTROL_BORDER_ANCHORS,
    ));
    let dark_control_thumb = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_CONTROL_THUMB_ANCHORS,
    ));
    let dark_text_primary = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_TEXT_PRIMARY_ANCHORS,
    ));
    let dark_text_secondary = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_TEXT_SECONDARY_ANCHORS,
    ));
    let dark_disabled_fg = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_DISABLED_FG_ANCHORS,
    ));
    let dark_disabled_surface = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_DISABLED_SURFACE_ANCHORS,
    ));
    let dark_accent = gray_to_hex(interpolate_neutral_gray(brightness, DARK_ACCENT_ANCHORS));
    let dark_on_accent = gray_to_hex(interpolate_neutral_gray(brightness, DARK_ON_ACCENT_ANCHORS));
    let dark_sel_bg = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SELECTION_BG_ANCHORS,
    ));
    let dark_sel_fg = gray_to_hex(interpolate_neutral_gray(
        brightness,
        DARK_SELECTION_FG_ANCHORS,
    ));

    json!({
        "surface.canvas":       { "light": "#ECECEF", "dark": dark_canvas },
        "surface.panel":        { "light": "#E5E5E9", "dark": dark_panel },
        "surface.raised":       { "light": "#F4F4F6", "dark": dark_raised },
        "fill.subtle":          { "light": "#E0E0E6", "dark": dark_fill_subtle },
        "fill.strong":          { "light": "#D4D4DC", "dark": dark_fill_strong },
        "control.border":       { "light": "#BCBCC6", "dark": dark_border },
        "control.track":        { "light": "#D8D8E0", "dark": dark_fill_subtle },
        "control.thumb":        { "light": "#FFFFFF", "dark": dark_control_thumb },
        "focus.indicator":      { "light": "#18181C", "dark": dark_accent },
        "text.primary":         { "light": "#141418", "dark": dark_text_primary },
        "text.secondary":       { "light": "#52525C", "dark": dark_text_secondary },
        "text.placeholder":     { "light": "#8A8A94", "dark": dark_disabled_fg },
        "icon.primary":         { "light": "#141418", "dark": dark_text_primary },
        "icon.secondary":       { "light": "#52525C", "dark": dark_text_secondary },
        "disabled.foreground":  { "light": "#9A9AA4", "dark": dark_disabled_fg },
        "disabled.surface":     { "light": "#EEEEF2", "dark": dark_disabled_surface },
        "accent":               { "light": "#18181C", "dark": dark_accent },
        "on_accent":            { "light": "#F8F8FA", "dark": dark_on_accent },
        "selection.background": { "light": "#D6D6DF", "dark": dark_sel_bg },
        "selection.foreground": { "light": "#101014", "dark": dark_sel_fg },
        "selection.container":  { "light": "#D6D6DF", "dark": dark_sel_bg },
        "selection.on_container": { "light": "#101014", "dark": dark_sel_fg },
    })
    .to_string()
}

/// Normalize a 24-bit RGB value (`0x00RRGGBB`, e.g. from Bern `ColorPicker`) or
/// 32-bit ARGB (`0xAARRGGBB`) into a valid ARGB with non-zero alpha.
pub fn normalize_opaque_color_argb(raw: i64) -> u32 {
    let v = (raw as u64 & 0xFFFF_FFFF) as u32;
    if (v >> 24) == 0 {
        0xFF00_0000 | (v & 0x00FF_FFFF)
    } else {
        v
    }
}

pub fn argb_to_hex(argb: u32) -> String {
    PaletteColor::from_argb32(argb).to_hex()
}

pub fn parse_hex_argb(hex: &str) -> Option<u32> {
    let clean = hex.trim().trim_start_matches('#');
    match clean.len() {
        6 => {
            let rgb = u32::from_str_radix(clean, 16).ok()?;
            Some(0xFF00_0000 | rgb)
        }
        8 => u32::from_str_radix(clean, 16).ok(),
        _ => None,
    }
}

pub fn rgb_to_hsv_f64(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let h = if delta == 0.0 {
        0.0
    } else if (max - rf).abs() < 1e-9 {
        60.0 * (((gf - bf) / delta) % 6.0)
    } else if (max - gf).abs() < 1e-9 {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max == 0.0 { 0.0 } else { delta / max };
    (h, s, max)
}

pub fn hsv_to_argb(h: f64, s: f64, v: f64, alpha: u8) -> u32 {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let r = ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    let g = ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    let b = ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    ((alpha as u32) << 24) | (r << 16) | (g << 8) | b
}
