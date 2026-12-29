//! 笔压响应曲线、速度平滑、防抖器和粒子喷枪。

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f64::consts::PI;

/// 手写笔压感曲线下限。
pub const STYLUS_PRESSURE_CURVE_MIN: f64 = 0.25;
/// 手写笔压感曲线上限。
pub const STYLUS_PRESSURE_CURVE_MAX: f64 = 3.2;
/// 手写笔压感曲线默认值。
pub const DEFAULT_STYLUS_PRESSURE_CURVE: f64 = 1.0;

/// 2D 浮点坐标点（画布逻辑像素空间）。
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point2 {
    pub x: f64,
    pub y: f64,
}

impl Point2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn distance(self, other: Self) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }

    #[inline]
    pub fn distance_squared(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        dx * dx + dy * dy
    }

    #[inline]
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    #[inline]
    pub fn length_squared(self) -> f64 {
        self.x * self.x + self.y * self.y
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f64) -> Self {
        Self {
            x: self.x + (other.x - self.x) * t,
            y: self.y + (other.y - self.y) * t,
        }
    }

    #[inline]
    pub fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
        }
    }

    #[inline]
    pub fn sub(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
        }
    }

    #[inline]
    pub fn scale(self, s: f64) -> Self {
        Self {
            x: self.x * s,
            y: self.y * s,
        }
    }

    #[inline]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// 限制手写笔压感曲线参数到有效范围 `[0.25, 3.2]`。
#[inline]
pub fn clamp_stylus_pressure_curve(curve: f64) -> f64 {
    if !curve.is_finite() {
        return DEFAULT_STYLUS_PRESSURE_CURVE;
    }
    curve.clamp(STYLUS_PRESSURE_CURVE_MIN, STYLUS_PRESSURE_CURVE_MAX)
}

/// 应用真实手写笔压感响应曲线，将原始压力映射到归一化 `[0.0, 1.0]`。
///
/// 对应 `painting_board_base.dart`:
/// `normalized = (pressure - lower) / (upper - lower)`，再执行 `pow(normalized.clamp(0, 1), curve)`。
pub fn apply_stylus_pressure_curve(
    raw_pressure: f64,
    pressure_min: f64,
    pressure_max: f64,
    stylus_pressure_curve: f64,
) -> Option<f64> {
    if !raw_pressure.is_finite() {
        return None;
    }
    let lower = if pressure_min.is_finite() {
        pressure_min
    } else {
        0.0
    };
    let upper = if pressure_max.is_finite() && pressure_max > lower {
        pressure_max
    } else {
        lower + 1.0
    };
    let normalized = (raw_pressure - lower) / (upper - lower);
    if !normalized.is_finite() {
        return None;
    }
    let curve = clamp_stylus_pressure_curve(stylus_pressure_curve);
    let curved = normalized.clamp(0.0, 1.0).powf(curve);
    Some(curved.clamp(0.0, 1.0))
}

/// 滚动窗口速度平滑器（对应 `velocity_smoother.dart`）。
#[derive(Debug, Clone)]
pub struct VelocitySmoother {
    pub min_tracking_distance: f64,
    pub max_sample_history: usize,
    pub smoothing_samples: usize,
    pub max_speed: f64,
    pub avg_delta_smoothing: f64,

    history: VecDeque<f64>,
    last_position: Option<Point2>,
    last_timestamp: Option<f64>,
    avg_delta_time: Option<f64>,
    last_speed: f64,
    last_normalized: f64,
}

impl Default for VelocitySmoother {
    fn default() -> Self {
        Self::new(1.4, 64, 3, 2.5, 0.85)
    }
}

impl VelocitySmoother {
    pub fn new(
        min_tracking_distance: f64,
        max_sample_history: usize,
        smoothing_samples: usize,
        max_speed: f64,
        avg_delta_smoothing: f64,
    ) -> Self {
        assert!(min_tracking_distance > 0.0);
        assert!(max_sample_history > 1);
        assert!(smoothing_samples > 0);
        assert!(max_speed > 0.0);
        assert!(avg_delta_smoothing > 0.0 && avg_delta_smoothing < 1.0);
        Self {
            min_tracking_distance,
            max_sample_history,
            smoothing_samples,
            max_speed,
            avg_delta_smoothing,
            history: VecDeque::with_capacity(max_sample_history),
            last_position: None,
            last_timestamp: None,
            avg_delta_time: None,
            last_speed: 0.0,
            last_normalized: 0.0,
        }
    }

    pub fn last_raw_speed(&self) -> f64 {
        self.last_speed
    }

    pub fn last_normalized_speed(&self) -> f64 {
        self.last_normalized
    }

    pub fn has_samples(&self) -> bool {
        self.last_timestamp.is_some()
    }

    pub fn reset(&mut self) {
        self.history.clear();
        self.last_position = None;
        self.last_timestamp = None;
        self.avg_delta_time = None;
        self.last_speed = 0.0;
        self.last_normalized = 0.0;
    }

    /// 注册新的指针采样并返回归一化速度 `[0.0, 1.0]`。
    pub fn add_sample(&mut self, position: Point2, timestamp_millis: f64) -> f64 {
        let (Some(last_pos), Some(last_ts)) = (self.last_position, self.last_timestamp) else {
            self.last_position = Some(position);
            self.last_timestamp = Some(timestamp_millis);
            self.history.clear();
            self.avg_delta_time = None;
            self.last_speed = 0.0;
            self.last_normalized = 0.0;
            return self.last_normalized;
        };

        let delta_time = (timestamp_millis - last_ts).max(0.0);
        let distance = position.distance(last_pos);
        if !delta_time.is_finite() || !distance.is_finite() {
            return self.last_normalized;
        }

        self.history.push_back(distance);
        while self.history.len() > self.max_sample_history {
            self.history.pop_front();
        }

        let avg_dt = if delta_time <= 0.05 {
            // Same-timestamp batched event: keep previous avg_delta_time intact
            // so rapid 0ms batches never decay avg_dt toward 0 and explode velocity.
            self.avg_delta_time.unwrap_or(0.0)
        } else {
            let updated = match self.avg_delta_time {
                None => delta_time,
                Some(prev) if prev <= 0.05 => delta_time,
                Some(prev) => prev + (delta_time - prev) * (1.0 - self.avg_delta_smoothing),
            };
            self.avg_delta_time = Some(updated);
            updated
        };
        self.last_position = Some(position);
        if delta_time > 0.05 {
            self.last_timestamp = Some(timestamp_millis);
        }

        if self.history.is_empty() || avg_dt <= 0.0 {
            return self.last_normalized;
        }

        let mut total_distance = 0.0;
        let mut total_time = 0.0;
        let mut searched_samples = 0usize;

        for &sample_dist in self.history.iter().rev() {
            searched_samples += 1;
            total_distance += sample_dist;
            total_time += avg_dt;
            if searched_samples >= self.smoothing_samples
                && total_distance >= self.min_tracking_distance
            {
                break;
            }
        }

        if total_time <= 0.0 || total_distance < self.min_tracking_distance {
            self.last_speed = 0.0;
            self.last_normalized = 0.0;
            return 0.0;
        }

        self.last_speed = total_distance / total_time;
        self.last_normalized = (self.last_speed / self.max_speed).clamp(0.0, 1.0);
        self.last_normalized
    }
}

mod stabilizer;
pub use stabilizer::{StrokeStabilizer, map_stroke_stabilizer_strength};

/// 喷枪径向分布类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SprayRadialDistribution {
    Uniform,
    #[default]
    Gaussian,
    Cluster,
}

/// 喷枪粒子基础笔刷形状。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SprayBrushShape {
    #[default]
    Circle,
    Triangle,
    Square,
    Star,
}

/// 喷枪配置参数（`SplatterSpraySettings`）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplatterSpraySettings {
    pub diameter: f64,
    pub scale: f64,
    pub aspect_ratio: f64,
    pub rotation: f64,
    pub jitter_movement: bool,
    pub jitter_amount: f64,
    pub radial_distribution: SprayRadialDistribution,
    pub radial_center_biased: bool,
    pub gaussian_sigma: f64,
    pub particle_multiplier: f64,
    pub random_size: bool,
    pub min_particle_scale: f64,
    pub max_particle_scale: f64,
    pub base_particle_scale: f64,
    pub min_particle_radius: f64,
    pub min_particle_opacity: f64,
    pub max_particle_opacity: f64,
    pub shape: SprayBrushShape,
    pub min_antialias_level: u32,
}

impl Default for SplatterSpraySettings {
    fn default() -> Self {
        Self {
            diameter: 120.0,
            scale: 1.0,
            aspect_ratio: 1.0,
            rotation: 0.0,
            jitter_movement: true,
            jitter_amount: 0.15,
            radial_distribution: SprayRadialDistribution::Gaussian,
            radial_center_biased: true,
            gaussian_sigma: 0.35,
            particle_multiplier: 1.0,
            random_size: true,
            min_particle_scale: 0.012,
            max_particle_scale: 0.08,
            base_particle_scale: 0.04,
            min_particle_radius: 0.25,
            min_particle_opacity: 1.0,
            max_particle_opacity: 1.0,
            shape: SprayBrushShape::Circle,
            min_antialias_level: 1,
        }
    }
}

impl SplatterSpraySettings {
    #[inline]
    pub fn radius_for_pressure(&self, pressure: f64) -> f64 {
        let clamped = pressure.clamp(0.0, 1.0);
        ((self.diameter / 2.0) * self.scale * (0.25 + clamped * 0.75)).max(0.5)
    }
}

/// 喷枪生成的单个粒子（可直接喂给画布引擎绘制）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplatterSprayParticle {
    pub position: Point2,
    pub radius: f64,
    pub opacity_scale: f64,
    pub base_color: [u8; 4],
}

/// 画布裁剪范围。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CanvasBounds {
    pub width: f64,
    pub height: f64,
}

impl CanvasBounds {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }

    #[inline]
    pub fn clamp(self, point: Point2) -> Point2 {
        Point2::new(
            point.x.clamp(0.0, self.width.max(0.0)),
            point.y.clamp(0.0, self.height.max(0.0)),
        )
    }
}

/// 轻量高质量确定性 PRNG (SplitMix64)。
#[derive(Debug, Clone)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// 返回 `[0.0, 1.0)` 均匀分布的 `f64`。
    #[inline]
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }
}

/// 粒子喷枪分布引擎。
#[derive(Debug, Clone)]
pub struct SplatterSprayEngine {
    settings: SplatterSpraySettings,
    rng: SplitMix64,
    cached_gaussian: Option<f64>,
}

impl Default for SplatterSprayEngine {
    fn default() -> Self {
        Self::new(SplatterSpraySettings::default(), 0x517C_C1B7_2722_0A95)
    }
}

impl SplatterSprayEngine {
    pub fn new(settings: SplatterSpraySettings, seed: u64) -> Self {
        Self {
            settings,
            rng: SplitMix64::new(seed),
            cached_gaussian: None,
        }
    }

    pub fn settings(&self) -> &SplatterSpraySettings {
        &self.settings
    }

    pub fn update_settings(&mut self, settings: SplatterSpraySettings) {
        self.settings = settings;
    }

    /// Sample the engine's deterministic PRNG in `[0.0, 1.0)` for auxiliary per-particle
    /// jitter (rotation, color dynamics, stamp variant selection).
    #[inline]
    pub fn next_random_f64(&mut self) -> f64 {
        self.rng.next_f64()
    }

    /// 生成喷溅粒子列表，供画布光栅化器直接绘制。
    pub fn generate_particles(
        &mut self,
        center: Point2,
        particle_budget: usize,
        pressure: f64,
        base_color: [u8; 4],
        canvas_bounds: Option<CanvasBounds>,
    ) -> Vec<SplatterSprayParticle> {
        let mut out = Vec::new();
        self.for_each_particle(
            center,
            particle_budget,
            pressure,
            base_color,
            canvas_bounds,
            |p| out.push(p),
        );
        out
    }

    /// 逐粒子回调接口，与原 Dart `forEachParticle` 保持一致。
    pub fn for_each_particle<F>(
        &mut self,
        center: Point2,
        particle_budget: usize,
        pressure: f64,
        base_color: [u8; 4],
        canvas_bounds: Option<CanvasBounds>,
        mut on_particle: F,
    ) -> usize
    where
        F: FnMut(SplatterSprayParticle),
    {
        if particle_budget == 0 {
            return 0;
        }
        let radius = self.settings.radius_for_pressure(pressure);
        let particle_count = ((particle_budget as f64 * self.settings.particle_multiplier).round()
            as isize)
            .max(1) as usize;
        let jitter = self.settings.jitter_movement && self.settings.jitter_amount > 0.0;
        let jitter_radius = if jitter {
            radius * self.settings.jitter_amount
        } else {
            0.0
        };

        let base_alpha = base_color[3] as f64 / 255.0;
        let mut emitted = 0usize;

        for _ in 0..particle_count {
            let angle = self.rng.next_f64() * PI * 2.0;
            let radial = self.sample_radial();
            let offset = self.transform_offset(angle, radial, radius);
            let jitter_offset = if jitter {
                Point2::new(
                    self.random_range(-jitter_radius, jitter_radius),
                    self.random_range(-jitter_radius, jitter_radius),
                )
            } else {
                Point2::ZERO
            };
            let raw_pos = center.add(offset).add(jitter_offset);
            let position = match canvas_bounds {
                Some(bounds) => bounds.clamp(raw_pos),
                None => raw_pos,
            };

            let particle_scale = self.resolve_particle_scale();
            let particle_radius = self
                .settings
                .min_particle_radius
                .max(radius * particle_scale);
            let opacity_scale = self.resolve_particle_opacity();
            if base_alpha * opacity_scale <= 0.0 {
                continue;
            }

            on_particle(SplatterSprayParticle {
                position,
                radius: particle_radius,
                opacity_scale,
                base_color,
            });
            emitted += 1;
        }

        emitted
    }

    fn transform_offset(&self, angle: f64, radial: f64, radius: f64) -> Point2 {
        let distance = radial * radius;
        let mut dx = distance * angle.cos();
        let mut dy = distance * angle.sin();
        dy *= self.settings.aspect_ratio;
        if self.settings.rotation != 0.0 {
            let (sin_r, cos_r) = self.settings.rotation.sin_cos();
            let rx = dx * cos_r - dy * sin_r;
            let ry = dx * sin_r + dy * cos_r;
            dx = rx;
            dy = ry;
        }
        Point2::new(dx, dy)
    }

    fn sample_radial(&mut self) -> f64 {
        let uniform = self.rng.next_f64().clamp(1e-6, 1.0);
        match self.settings.radial_distribution {
            SprayRadialDistribution::Gaussian => {
                let gaussian = self.gaussian_sample(self.settings.gaussian_sigma) * 0.5 + 0.5;
                let clamped = gaussian.clamp(0.0, 1.0);
                if self.settings.radial_center_biased {
                    clamped
                } else {
                    clamped.powf(0.85)
                }
            }
            SprayRadialDistribution::Cluster => {
                let cluster = (uniform + self.rng.next_f64()) * 0.5;
                if self.settings.radial_center_biased {
                    cluster * 0.8
                } else {
                    cluster.powf(1.2)
                }
            }
            SprayRadialDistribution::Uniform => {
                let sqrt_sample = uniform.sqrt();
                if self.settings.radial_center_biased {
                    sqrt_sample * 0.85
                } else {
                    sqrt_sample
                }
            }
        }
    }

    fn gaussian_sample(&mut self, sigma: f64) -> f64 {
        if let Some(cached) = self.cached_gaussian.take() {
            return cached * sigma;
        }
        let u1 = self.rng.next_f64().clamp(1e-12, 1.0);
        let u2 = self.rng.next_f64();
        let mag = (-2.0 * u1.ln()).sqrt();
        let theta = 2.0 * PI * u2;
        let z0 = mag * theta.cos();
        let z1 = mag * theta.sin();
        self.cached_gaussian = Some(z1);
        z0 * sigma
    }

    fn random_range(&mut self, min: f64, max: f64) -> f64 {
        self.rng.next_f64() * (max - min) + min
    }

    fn resolve_particle_scale(&mut self) -> f64 {
        if !self.settings.random_size {
            return self.settings.base_particle_scale;
        }
        self.random_range(
            self.settings.min_particle_scale,
            self.settings.max_particle_scale,
        )
        .clamp(0.001, 1.0)
    }

    fn resolve_particle_opacity(&mut self) -> f64 {
        let min_opacity = self.settings.min_particle_opacity.clamp(0.0, 1.0);
        let max_opacity = self.settings.max_particle_opacity.clamp(0.0, 1.0);
        if (max_opacity - min_opacity).abs() < 1e-4 {
            return max_opacity;
        }
        self.random_range(min_opacity, max_opacity).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stylus_pressure_curve_bounds_and_response() {
        assert_eq!(clamp_stylus_pressure_curve(0.1), STYLUS_PRESSURE_CURVE_MIN);
        assert_eq!(clamp_stylus_pressure_curve(9.0), STYLUS_PRESSURE_CURVE_MAX);
        assert_eq!(
            clamp_stylus_pressure_curve(f64::NAN),
            DEFAULT_STYLUS_PRESSURE_CURVE
        );

        let soft = apply_stylus_pressure_curve(0.5, 0.0, 1.0, 0.5).unwrap();
        let linear = apply_stylus_pressure_curve(0.5, 0.0, 1.0, 1.0).unwrap();
        let firm = apply_stylus_pressure_curve(0.5, 0.0, 1.0, 2.0).unwrap();
        assert!(soft > linear && linear > firm);
        assert!((linear - 0.5).abs() < 1e-9);
        assert!((firm - 0.25).abs() < 1e-9);
    }

    #[test]
    fn test_velocity_smoother_and_stabilizer() {
        let mut smoother = VelocitySmoother::default();
        assert_eq!(smoother.add_sample(Point2::new(0.0, 0.0), 0.0), 0.0);
        let mut speed = 0.0;
        for i in 1..=5 {
            speed = smoother.add_sample(Point2::new(i as f64 * 10.0, 0.0), i as f64 * 16.0);
        }
        assert!(speed > 0.0 && speed <= 1.0);

        let mut stab = StrokeStabilizer::new();
        stab.start(Point2::new(0.0, 0.0));
        let jittery = [
            Point2::new(10.0, 8.0),
            Point2::new(20.0, -8.0),
            Point2::new(30.0, 8.0),
            Point2::new(40.0, -8.0),
        ];
        let mut max_abs_y = 0.0_f64;
        for pt in jittery {
            let filtered = stab.filter_with_raw_strength(pt, 0.85);
            max_abs_y = max_abs_y.max(filtered.y.abs());
        }
        assert!(
            max_abs_y < 6.0,
            "stabilizer should dampen high-frequency tremor, got {max_abs_y}"
        );
    }

    #[test]
    fn test_splatter_spray_engine_all_three_distributions() {
        let bounds = CanvasBounds::new(500.0, 500.0);
        let center = Point2::new(250.0, 250.0);

        for dist in [
            SprayRadialDistribution::Uniform,
            SprayRadialDistribution::Gaussian,
            SprayRadialDistribution::Cluster,
        ] {
            let settings = SplatterSpraySettings {
                diameter: 100.0,
                aspect_ratio: 0.6,
                rotation: 0.4,
                radial_distribution: dist,
                radial_center_biased: true,
                particle_multiplier: 1.5,
                min_particle_opacity: 0.4,
                max_particle_opacity: 0.9,
                ..Default::default()
            };
            let mut engine = SplatterSprayEngine::new(settings, 42);
            let particles =
                engine.generate_particles(center, 40, 0.8, [255, 100, 50, 255], Some(bounds));
            assert_eq!(particles.len(), 60);
            for p in &particles {
                assert!(p.position.x >= 0.0 && p.position.x <= 500.0);
                assert!(p.position.y >= 0.0 && p.position.y <= 500.0);
                assert!(p.radius >= settings.min_particle_radius);
                assert!(p.opacity_scale >= 0.4 && p.opacity_scale <= 0.9);
            }
        }
    }
}
