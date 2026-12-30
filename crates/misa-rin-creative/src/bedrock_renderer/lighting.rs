use glam::DVec3;
use std::f64::consts::{PI, TAU};

use super::Rgba8;

/// 24 小时昼夜光照参数（对应 `_ReferenceModelBakeLighting`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DayNightLighting {
    pub light_direction: DVec3,
    pub ambient: f64,
    pub diffuse: f64,
    pub sun_color: Rgba8,
    pub sky_color: Rgba8,
    pub ground_bounce_color: Rgba8,
    pub specular_strength: f64,
    pub roughness: f64,
    pub exposure: f64,
    pub background: Rgba8,
    pub shadow_strength: f64,
    pub shadow_blur_radius: usize,
}

/// 天空盒配色方案（对应 `_BakeSkyboxPalette`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyboxPalette {
    pub day_blend: f64,
    pub zenith: Rgba8,
    pub horizon: Rgba8,
    pub cloud_color: Rgba8,
    pub shadow_color: Rgba8,
    pub highlight_color: Rgba8,
    pub cloud_opacity: f64,
    pub shadow_opacity: f64,
    pub highlight_opacity: f64,
    pub shader_shadow_strength: f64,
}

#[inline]
pub fn default_light_direction() -> DVec3 {
    DVec3::new(0.35, 0.7, -1.0).normalize()
}

/// 1:1 移植 `_lightingForTime`。
pub fn compute_lighting_for_time(time_hours: f64, is_dark: bool) -> DayNightLighting {
    let normalized = if time_hours.is_finite() {
        time_hours.rem_euclid(24.0)
    } else {
        12.0
    };
    let azimuth = (normalized / 24.0) * TAU;
    let day_phase = ((normalized - 6.0) / 12.0) * PI;
    let sun_height = day_phase.sin().clamp(-1.0, 1.0);
    let daylight = sun_height.clamp(0.0, 1.0);
    let night = (-sun_height).clamp(0.0, 1.0);

    let day_blend = smoothstep_f64(-0.35, 0.15, sun_height);
    let sun_strength = pow01(daylight, 1.25);
    let sun_contrast = pow01(daylight, 2.0);
    let moon_strength = pow01(night, 1.10);
    let moon_contrast = pow01(night, 1.60);

    let sun_dir = DVec3::new(azimuth.cos(), 0.08 + 0.92 * daylight, -azimuth.sin()).normalize();
    let moon_az = azimuth + PI;
    let moon_dir = DVec3::new(moon_az.cos(), 0.10 + 0.90 * night, -moon_az.sin()).normalize();

    let mixed_light = moon_dir.lerp(sun_dir, day_blend);
    let light_direction = if mixed_light.length_squared() > 1e-9 {
        mixed_light.normalize()
    } else {
        sun_dir
    };

    let ambient_day = lerp_f64(
        if is_dark { 0.32 } else { 0.28 },
        if is_dark { 0.14 } else { 0.10 },
        sun_contrast,
    )
    .clamp(0.08, 0.36);
    let diffuse_day = lerp_f64(0.08, 0.95, sun_strength).clamp(0.0, 0.95);

    let ambient_night = lerp_f64(
        if is_dark { 0.18 } else { 0.16 },
        if is_dark { 0.26 } else { 0.20 },
        moon_contrast,
    )
    .clamp(0.08, 0.36);
    let diffuse_night = lerp_f64(0.03, 0.08, moon_strength).clamp(0.0, 0.25);

    let ambient = lerp_f64(ambient_night, ambient_day, day_blend).clamp(0.0, 1.0);
    let diffuse = lerp_f64(diffuse_night, diffuse_day, day_blend).clamp(0.0, 1.0);

    let sun_warm = Rgba8::from_hex(0xFFA36D);
    let sun_neutral = Rgba8::WHITE;
    let sun_color_day = sun_warm.lerp(sun_neutral, daylight.sqrt());
    let moon_color = Rgba8::from_hex(0xB8CFFF);
    let sun_color = moon_color.lerp(sun_color_day, day_blend);

    let day_sky = Rgba8::from_hex(if is_dark { 0x2D4461 } else { 0xBFD9FF });
    let star_sky = Rgba8::from_hex(if is_dark { 0x0A1222 } else { 0x121826 });
    let moon_sky = Rgba8::from_hex(if is_dark { 0x22344F } else { 0x324A6B });
    let night_sky = star_sky.lerp(moon_sky, moon_strength);
    let sky_color = night_sky.lerp(day_sky, day_blend);

    let day_bounce = Rgba8::from_hex(0xD8D8D8);
    let night_bounce_base = Rgba8::from_hex(if is_dark { 0x111A2A } else { 0x151C2A });
    let night_bounce_moon = Rgba8::from_hex(if is_dark { 0x263651 } else { 0x2E405E });
    let night_bounce = night_bounce_base.lerp(night_bounce_moon, moon_strength);
    let ground_bounce_color = night_bounce.lerp(day_bounce, day_blend);

    let spec_day = (0.12 + (0.58 - 0.12) * sun_strength).clamp(0.0, 0.7);
    let spec_night = (0.05 + (0.18 - 0.05) * moon_strength).clamp(0.0, 0.4);
    let specular_strength = lerp_f64(spec_night, spec_day, day_blend).clamp(0.0, 1.0);

    let roughness = lerp_f64(0.60, 0.55, day_blend).clamp(0.0, 1.0);

    let exposure_day = (1.05 + (0.95 - 1.05) * sun_strength).clamp(0.85, 1.25);
    let exposure_night = (1.18 + (1.12 - 1.18) * moon_strength).clamp(0.85, 1.40);
    let exposure = lerp_f64(exposure_night, exposure_day, day_blend).clamp(0.75, 1.70);

    let shadow_strength_day = (0.25 + (0.85 - 0.25) * sun_strength).clamp(0.0, 0.9);
    let shadow_strength_night = (0.08 + (0.32 - 0.08) * moon_strength).clamp(0.0, 0.6);
    let shadow_strength =
        lerp_f64(shadow_strength_night, shadow_strength_day, day_blend).clamp(0.0, 0.85);

    let shadow_blur_day = lerp_f64(6.0, 2.0, sun_strength).round().clamp(1.0, 6.0);
    let shadow_blur_night = lerp_f64(7.0, 3.0, moon_strength).round().clamp(1.0, 6.0);
    let shadow_blur_radius = lerp_f64(shadow_blur_night, shadow_blur_day, day_blend)
        .round()
        .clamp(1.0, 6.0) as usize;

    let day_bg = Rgba8::from_hex(if is_dark { 0x101010 } else { 0xF7F7F7 });
    let star_bg = Rgba8::from_hex(if is_dark { 0x050505 } else { 0xE7E7E7 });
    let moon_bg = Rgba8::from_hex(if is_dark { 0x070A12 } else { 0xE7E7E7 });
    let night_bg = star_bg.lerp(moon_bg, moon_strength);
    let background = night_bg.lerp(day_bg, day_blend);

    DayNightLighting {
        light_direction,
        ambient,
        diffuse,
        sun_color,
        sky_color,
        ground_bounce_color,
        specular_strength,
        roughness,
        exposure,
        background,
        shadow_strength,
        shadow_blur_radius,
    }
}

/// 1:1 移植 `_computeBakeSkyboxPalette`。
pub fn compute_skybox_palette(
    time_hours: f64,
    is_dark: bool,
    sky_color: Rgba8,
    sun_color: Rgba8,
) -> SkyboxPalette {
    let normalized = if time_hours.is_finite() {
        time_hours.rem_euclid(24.0)
    } else {
        12.0
    };
    let day_phase = ((normalized - 6.0) / 12.0) * PI;
    let sun_height = day_phase.sin().clamp(-1.0, 1.0);
    let daylight = sun_height.clamp(0.0, 1.0);
    let day_blend = smoothstep_f64(-0.35, 0.15, sun_height);
    let twilight = (1.0 - smoothstep_f64(0.18, 0.70, sun_height.abs())).clamp(0.0, 1.0);

    let day_zenith_target = Rgba8::from_hex(0x2E6CFF);
    let day_horizon_target = Rgba8::from_hex(0xBDEBFF);
    let zenith_boost = ((if is_dark { 0.10 } else { 0.76 }) * daylight.powf(0.55)).clamp(0.0, 1.0);
    let mut zenith = sky_color.lerp(day_zenith_target, zenith_boost);
    let dusk_zenith_target = Rgba8::from_hex(0x3A2A66);
    let dusk_zenith_t = (twilight * if is_dark { 0.20 } else { 0.42 }).clamp(0.0, 1.0);
    zenith = zenith.lerp(dusk_zenith_target, dusk_zenith_t);

    let warm_sun_target = Rgba8::from_hex(0xFFA36D);
    let dusk_sun_color = sun_color.lerp(warm_sun_target, (twilight * 0.85).clamp(0.0, 0.85));
    let warm_t =
        (0.06 + 0.52 * twilight + 0.08 * day_blend).clamp(0.0, if is_dark { 0.50 } else { 0.80 });
    let horizon_warm = zenith.lerp(dusk_sun_color, warm_t);
    let haze_scale = (0.08 + 0.85 * daylight.powf(0.65)).clamp(0.0, 1.0);
    let haze_t = (haze_scale * day_blend).clamp(0.0, 1.0);
    let horizon = horizon_warm.lerp(day_horizon_target, haze_t);

    let cloud_base = zenith.lerp(Rgba8::WHITE, if is_dark { 0.30 } else { 0.82 });
    let cloud_color = cloud_base.lerp(sun_color, (0.04 + 0.12 * day_blend).clamp(0.0, 0.24));

    let highlight_tint = cloud_color.lerp(sun_color, 0.55 + 0.25 * day_blend);
    let highlight_color = highlight_tint.lerp(Rgba8::WHITE, 0.62);

    let shadow_tint = cloud_color.lerp(zenith, 0.62);
    let shadow_color = shadow_tint.lerp(Rgba8::BLACK, if is_dark { 0.45 } else { 0.28 });

    let cloud_opacity =
        ((0.12 + 0.50 * day_blend) * if is_dark { 0.55 } else { 0.85 }).clamp(0.0, 1.0);
    let shadow_opacity = (cloud_opacity * if is_dark { 0.55 } else { 0.60 }).clamp(0.0, 1.0);
    let highlight_opacity = (cloud_opacity * 0.55).clamp(0.0, 1.0);
    let shader_shadow_strength = if is_dark {
        0.48 + 0.12 * (1.0 - day_blend)
    } else {
        0.24 + 0.18 * (1.0 - day_blend)
    }
    .clamp(0.0, 1.0);

    SkyboxPalette {
        day_blend,
        zenith,
        horizon,
        cloud_color,
        shadow_color,
        highlight_color,
        cloud_opacity,
        shadow_opacity,
        highlight_opacity,
        shader_shadow_strength,
    }
}


#[inline]
pub(super) fn smoothstep_f64(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub(super) fn lerp_f64(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
pub(super) fn pow01(v: f64, p: f64) -> f64 {
    if v <= 0.0 {
        0.0
    } else if v >= 1.0 {
        1.0
    } else {
        v.powf(p)
    }
}

