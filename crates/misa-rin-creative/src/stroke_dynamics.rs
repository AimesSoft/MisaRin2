//! 笔触动力学、真实压感响应曲线、速度模拟压感、防抖器与 Krita 喷枪引擎。
//!
//! 1:1 移植自原 Flutter 项目：
//! - `lib/bitmap_canvas/stroke_dynamics.dart`
//! - `lib/bitmap_canvas/stroke_pressure_simulator.dart`
//! - `lib/bitmap_canvas/stroke_sample.dart`
//! - `lib/bitmap_canvas/velocity_smoother.dart`
//! - `lib/painting/stroke_stabilizer_curve.dart`
//! - `lib/app/widgets/painting_board_interactions_stabilizers.dart`
//! - `lib/painting/krita_spray_engine.dart`

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f64::consts::PI;

/// 手写笔压感曲线下限。
pub const STYLUS_PRESSURE_CURVE_MIN: f64 = 0.25;
/// 手写笔压感曲线上限。
pub const STYLUS_PRESSURE_CURVE_MAX: f64 = 3.2;
/// 手写笔压感曲线默认值。
pub const DEFAULT_STYLUS_PRESSURE_CURVE: f64 = 1.85;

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

/// 模拟压感曲线类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum StrokePressureProfile {
    /// 两端渐细 / 两头尖（起笔与收笔沿弧长收尖，中段保持慢画饱满、快划变细）。
    #[default]
    TaperEnds,
    /// 中段渐细 / 中间细（慢画与起收笔停顿变粗，快画中段变细）。
    TaperCenter,
    /// 自动模式：结合停顿时间、行程进度、速度与骤加速甩笔动态估算笔压。
    Auto,
}

/// 单个指针采样点记录。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokeSample {
    pub position: Point2,
    pub timestamp: f64,
    pub delta_time: f64,
    pub distance: f64,
    pub speed: f64,
    pub stationary_duration: f64,
}

impl StrokeSample {
    #[inline]
    pub fn has_motion(&self) -> bool {
        self.distance > 0.0001
    }

    #[inline]
    pub fn is_stationary(&self) -> bool {
        !self.has_motion()
    }
}

/// 维护当前笔触采样序列及其衍生指标（总距离、总耗时、停顿时长）。
#[derive(Debug, Clone)]
pub struct StrokeSampleSeries {
    samples: Vec<StrokeSample>,
    stationary_distance_threshold: f64,
    last_position: Option<Point2>,
    last_timestamp: Option<f64>,
    total_distance: f64,
    total_time: f64,
}

impl Default for StrokeSampleSeries {
    fn default() -> Self {
        Self::new(0.35)
    }
}

impl StrokeSampleSeries {
    pub fn new(stationary_distance_threshold: f64) -> Self {
        Self {
            samples: Vec::new(),
            stationary_distance_threshold,
            last_position: None,
            last_timestamp: None,
            total_distance: 0.0,
            total_time: 0.0,
        }
    }

    pub fn samples(&self) -> &[StrokeSample] {
        &self.samples
    }

    pub fn latest(&self) -> Option<&StrokeSample> {
        self.samples.last()
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn total_distance(&self) -> f64 {
        self.total_distance
    }

    pub fn total_time(&self) -> f64 {
        self.total_time
    }

    pub fn latest_stationary_duration(&self) -> f64 {
        self.latest().map(|s| s.stationary_duration).unwrap_or(0.0)
    }

    pub fn clear(&mut self) {
        self.samples.clear();
        self.last_position = None;
        self.last_timestamp = None;
        self.total_distance = 0.0;
        self.total_time = 0.0;
    }

    pub fn add(&mut self, position: Point2, timestamp_millis: f64) -> StrokeSample {
        let delta_time = match self.last_timestamp {
            None => 0.0,
            Some(last_ts) => {
                let d = timestamp_millis - last_ts;
                if d.is_finite() { d.max(0.0) } else { 0.0 }
            }
        };
        let distance = match self.last_position {
            None => 0.0,
            Some(last_pos) => position.distance(last_pos),
        };
        let speed = if delta_time <= 0.0001 {
            0.0
        } else {
            distance / delta_time
        };
        let stationary_duration = if distance <= self.stationary_distance_threshold {
            self.latest_stationary_duration() + delta_time
        } else {
            0.0
        };

        let sample = StrokeSample {
            position,
            timestamp: timestamp_millis,
            delta_time,
            distance,
            speed,
            stationary_duration,
        };
        self.samples.push(sample);
        self.total_distance += distance;
        self.total_time += delta_time;
        self.last_position = Some(position);
        self.last_timestamp = Some(timestamp_millis);
        sample
    }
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

/// 自动模式下用于估算笔压的历史上下文指标。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokeSampleMetrics {
    pub sample_index: usize,
    pub normalized_speed: f64,
    pub stationary_duration: f64,
    pub total_distance: f64,
    pub total_time: f64,
}

/// 速度/压感驱动的笔触半径动力学计算器（对应 `stroke_dynamics.dart`）。
#[derive(Debug, Clone)]
pub struct StrokeDynamics {
    pub profile: StrokePressureProfile,
    pub min_radius_factor: f64,
    pub max_radius_factor: f64,
    pub min_speed: f64,
    pub max_speed: f64,
    pub smoothing_factor: f64,
    pub high_speed_bias: f64,

    base_radius: f64,
    smoothed_intensity: Option<f64>,
    latest_intensity: f64,
    sample_count: usize,
}

impl Default for StrokeDynamics {
    fn default() -> Self {
        Self {
            profile: StrokePressureProfile::TaperEnds,
            min_radius_factor: 0.09,
            max_radius_factor: 1.85,
            min_speed: 0.018,
            max_speed: 0.72,
            smoothing_factor: 0.32,
            high_speed_bias: 0.18,
            base_radius: 1.0,
            smoothed_intensity: None,
            latest_intensity: 0.0,
            sample_count: 0,
        }
    }
}

impl StrokeDynamics {
    const MIN_DELTA_MS: f64 = 3.5;
    const MAX_DELTA_MS: f64 = 140.0;
    const DEFAULT_DELTA_MS: f64 = 16.0;
    const AUTO_HOLD_THRESHOLD_MS: f64 = 110.0;
    const AUTO_HOLD_RANGE_MS: f64 = 260.0;
    const AUTO_PROGRESS_DISTANCE: f64 = 120.0;
    const AUTO_RAMP_SAMPLES: usize = 4;

    pub fn new(profile: StrokePressureProfile) -> Self {
        Self {
            profile,
            ..Self::default()
        }
    }

    pub fn start(&mut self, base_radius: f64, profile: Option<StrokePressureProfile>) {
        self.base_radius = base_radius.max(0.1);
        if let Some(p) = profile {
            self.profile = p;
        }
        self.smoothed_intensity = None;
        self.latest_intensity = 0.0;
        self.sample_count = 0;
    }

    pub fn configure(&mut self, profile: StrokePressureProfile) {
        self.profile = profile;
    }

    #[inline]
    pub fn min_radius(&self) -> f64 {
        (self.base_radius * self.min_radius_factor).max(0.08)
    }

    #[inline]
    pub fn max_radius(&self) -> f64 {
        (self.base_radius * self.max_radius_factor).max(self.min_radius())
    }

    #[inline]
    pub fn initial_radius(&self) -> f64 {
        self.min_radius() * 0.85
    }

    #[inline]
    pub fn tip_radius(&self) -> f64 {
        self.min_radius() * 0.6
    }

    pub fn latest_intensity(&self) -> f64 {
        self.latest_intensity
    }

    /// 根据移动距离、耗时、历史上下文与可选真实压感信号计算下一采样点半径。
    pub fn sample(
        &mut self,
        distance: f64,
        delta_time_millis: Option<f64>,
        metrics: Option<StrokeSampleMetrics>,
        intensity_override: Option<f64>,
        speed_signal: Option<f64>,
        intensity_blend: f64,
    ) -> f64 {
        let clamped_delta = self.clamp_delta(delta_time_millis);
        let base_speed = speed_signal
            .unwrap_or_else(|| self.normalize_speed(self.compute_speed(distance, clamped_delta)))
            .clamp(0.0, 1.0);
        let blend = if intensity_override.is_some() {
            intensity_blend.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let override_val = intensity_override.map(|v| v.clamp(0.0, 1.0)).unwrap_or(0.0);
        let target_intensity = if blend > 0.0 {
            (override_val * blend) + (base_speed * (1.0 - blend))
        } else {
            intensity_override.unwrap_or(base_speed)
        };

        let previous = self.smoothed_intensity.unwrap_or(target_intensity);
        let smoothed = previous + (target_intensity - previous) * self.smoothing_factor;
        self.smoothed_intensity = Some(smoothed);

        let biased = (smoothed * (1.0 - self.high_speed_bias))
            + (target_intensity * self.high_speed_bias);
        self.latest_intensity = biased.clamp(0.0, 1.0);

        let eased_speed = self.latest_intensity.powf(0.6);
        let stylus_dominates = intensity_override.is_some() && blend >= 0.999;
        let factor = if stylus_dominates {
            lerp(self.max_radius_factor, self.min_radius_factor, eased_speed)
        } else {
            match self.profile {
                StrokePressureProfile::TaperEnds => {
                    let body_factor = lerp(1.25, 0.45, eased_speed);
                    let entry_len = (self.base_radius * 3.2).clamp(14.0, 72.0);
                    let entry_t = match metrics {
                        Some(m) => (m.total_distance.max(0.0) / entry_len).clamp(0.0, 1.0),
                        None => ((self.sample_count + 1) as f64 / 4.0).clamp(0.0, 1.0),
                    };
                    let entry_ease = entry_t * entry_t * (3.0 - 2.0 * entry_t);
                    lerp(self.min_radius_factor, body_factor, entry_ease)
                }
                StrokePressureProfile::TaperCenter => {
                    lerp(self.max_radius_factor, self.min_radius_factor, eased_speed)
                }
                StrokePressureProfile::Auto => {
                    let normalized_speed = metrics
                        .map(|m| m.normalized_speed)
                        .unwrap_or(base_speed);
                    self.auto_factor(eased_speed, normalized_speed, metrics)
                }
            }
        };

        let radius = self.base_radius * factor;
        let ceiling = if self.profile == StrokePressureProfile::Auto {
            self.max_radius() * 1.05
        } else {
            self.max_radius()
        };
        let floor = self.min_radius() * 0.55;
        self.sample_count += 1;
        radius.clamp(floor, ceiling)
    }

    fn clamp_delta(&self, delta_time_millis: Option<f64>) -> f64 {
        let candidate = delta_time_millis.unwrap_or(Self::DEFAULT_DELTA_MS);
        if candidate.is_finite() {
            candidate.clamp(Self::MIN_DELTA_MS, Self::MAX_DELTA_MS)
        } else {
            Self::DEFAULT_DELTA_MS
        }
    }

    fn compute_speed(&self, distance: f64, delta_ms: f64) -> f64 {
        if delta_ms <= 0.0001 {
            return self.max_speed;
        }
        distance / delta_ms
    }

    fn normalize_speed(&self, speed: f64) -> f64 {
        if !speed.is_finite() {
            return 1.0;
        }
        let clamped = speed.clamp(self.min_speed, self.max_speed);
        let span = self.max_speed - self.min_speed;
        if span <= 0.0001 {
            return 0.0;
        }
        (clamped - self.min_speed) / span
    }

    fn auto_factor(
        &self,
        smoothed_speed: f64,
        normalized_speed: f64,
        metrics: Option<StrokeSampleMetrics>,
    ) -> f64 {
        let clamped_speed = normalized_speed.clamp(0.0, 1.0);
        let eased_inverse = (1.0 - clamped_speed).powf(0.9);

        let mut factor = lerp(
            self.min_radius_factor * 0.92,
            self.max_radius_factor * 1.04,
            eased_inverse,
        );

        let sample_index = metrics.map(|m| m.sample_index).unwrap_or(self.sample_count);
        let ramp = ((sample_index + 1) as f64 / Self::AUTO_RAMP_SAMPLES as f64).clamp(0.0, 1.0);
        factor = lerp(self.min_radius_factor * 0.82, factor, ramp);

        if let Some(m) = metrics {
            let hold_ratio = ((m.stationary_duration - Self::AUTO_HOLD_THRESHOLD_MS)
                / Self::AUTO_HOLD_RANGE_MS)
                .clamp(0.0, 1.0);
            if hold_ratio > 0.0 {
                factor = lerp(factor, self.max_radius_factor * 1.05, hold_ratio);
            }

            let travel = m.total_distance.max(0.0);
            let progress = travel / (travel + Self::AUTO_PROGRESS_DISTANCE);
            factor = lerp(
                factor,
                self.max_radius_factor * 0.98,
                (progress * 0.65).clamp(0.0, 1.0),
            );
        }

        let flick = smoothed_speed.clamp(0.0, 1.0).powf(1.3);
        let flick_blend = (flick * 0.55).clamp(0.0, 1.0);
        factor = lerp(factor, self.min_radius_factor * 0.88, flick_blend);
        factor
    }
}

/// 收笔渐细几何指令。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SimulatedTailInstruction {
    Line {
        start: Point2,
        end: Point2,
        start_radius: f64,
        end_radius: f64,
    },
    Point {
        point: Point2,
        point_radius: f64,
    },
}

/// 完整笔压模拟器（对应 `stroke_pressure_simulator.dart`）。
#[derive(Debug, Clone)]
pub struct StrokePressureSimulator {
    stroke_dynamics: StrokeDynamics,
    stroke_samples: StrokeSampleSeries,
    velocity_smoother: VelocitySmoother,

    profile: StrokePressureProfile,
    simulating_stroke: bool,
    uses_device_pressure: bool,
    sharp_tips_enabled: bool,
    stylus_pressure_blend: f64,
    needle_tips_enabled: bool,
    dynamics_enabled: bool,
    base_radius: f64,
}

impl Default for StrokePressureSimulator {
    fn default() -> Self {
        Self::new()
    }
}

impl StrokePressureSimulator {
    pub fn new() -> Self {
        Self {
            stroke_dynamics: StrokeDynamics::new(StrokePressureProfile::Auto),
            stroke_samples: StrokeSampleSeries::default(),
            velocity_smoother: VelocitySmoother::default(),
            profile: StrokePressureProfile::Auto,
            simulating_stroke: false,
            uses_device_pressure: false,
            sharp_tips_enabled: true,
            stylus_pressure_blend: 1.0,
            needle_tips_enabled: false,
            dynamics_enabled: false,
            base_radius: 1.0,
        }
    }

    pub fn is_simulating_stroke(&self) -> bool {
        self.simulating_stroke
    }

    pub fn uses_device_pressure(&self) -> bool {
        self.uses_device_pressure
    }

    pub fn profile(&self) -> StrokePressureProfile {
        self.profile
    }

    pub fn set_profile(&mut self, profile: StrokePressureProfile) {
        if self.profile == profile {
            return;
        }
        self.profile = profile;
        self.stroke_dynamics.configure(profile);
    }

    pub fn set_sharp_tips_enabled(&mut self, enabled: bool) {
        self.sharp_tips_enabled = enabled;
    }

    /// 准备一次新笔触的笔压模拟，返回起笔半径。
    #[allow(clippy::too_many_arguments)]
    pub fn begin_stroke(
        &mut self,
        position: Point2,
        timestamp_millis: f64,
        base_radius: f64,
        simulate_pressure: bool,
        use_device_pressure: bool,
        stylus_pressure_blend: f64,
        needle_tips_enabled: bool,
    ) -> Option<f64> {
        self.stroke_samples.clear();
        self.velocity_smoother.reset();
        self.stroke_samples.add(position, timestamp_millis);
        self.velocity_smoother.add_sample(position, timestamp_millis);

        self.base_radius = base_radius;
        self.stylus_pressure_blend = stylus_pressure_blend.clamp(0.0, 1.0);
        self.uses_device_pressure = use_device_pressure;
        self.needle_tips_enabled = needle_tips_enabled && !use_device_pressure;
        self.dynamics_enabled = simulate_pressure || use_device_pressure;
        self.simulating_stroke = self.dynamics_enabled || self.sharp_tips_enabled;

        if !self.simulating_stroke {
            return None;
        }

        self.stroke_dynamics.start(base_radius, Some(self.profile));
        let initial_radius = if self.sharp_tips_enabled
            || (simulate_pressure
                && !use_device_pressure
                && matches!(
                    self.profile,
                    StrokePressureProfile::TaperEnds | StrokePressureProfile::Auto
                ))
        {
            self.stroke_dynamics.initial_radius()
        } else {
            base_radius
        };
        Some(initial_radius)
    }

    /// 计算下一段笔触半径。
    pub fn sample_next_radius(
        &mut self,
        last_position: Point2,
        position: Point2,
        timestamp_millis: Option<f64>,
        delta_time_millis: Option<f64>,
        normalized_pressure: Option<f64>,
    ) -> Option<f64> {
        if !self.simulating_stroke {
            return None;
        }
        let delta = position.distance(last_position);
        let sample_ts = self.resolve_sample_timestamp(timestamp_millis, delta_time_millis);
        let sample = self.stroke_samples.add(position, sample_ts);
        let normalized_speed = self.velocity_smoother.add_sample(position, sample_ts);

        if !self.dynamics_enabled {
            if self.sharp_tips_enabled {
                const RAMP_SAMPLES: usize = 5;
                let index = self.stroke_samples.len().saturating_sub(1);
                if index < RAMP_SAMPLES {
                    let t = index as f64 / RAMP_SAMPLES as f64;
                    let start_radius = self.stroke_dynamics.initial_radius();
                    return Some(lerp(start_radius, self.base_radius, t));
                }
            }
            return Some(self.base_radius);
        }

        let intensity_override = if self.uses_device_pressure {
            Self::stylus_pressure_to_intensity(normalized_pressure)
        } else {
            None
        };
        let effective_blend = if intensity_override.is_some() {
            self.stylus_pressure_blend
        } else {
            0.0
        };
        let metrics = if matches!(
            self.profile,
            StrokePressureProfile::Auto | StrokePressureProfile::TaperEnds
        ) {
            Some(StrokeSampleMetrics {
                sample_index: self.stroke_samples.len().saturating_sub(1),
                normalized_speed,
                stationary_duration: sample.stationary_duration,
                total_distance: self.stroke_samples.total_distance(),
                total_time: self.stroke_samples.total_time(),
            })
        } else {
            None
        };

        Some(self.stroke_dynamics.sample(
            delta,
            delta_time_millis,
            metrics,
            intensity_override,
            Some(normalized_speed),
            effective_blend,
        ))
    }

    /// 真实压感模式下在移动前先喂入一帧压力，避免起点过细。
    pub fn seed_pressure_sample(&mut self, normalized_pressure: f64) -> Option<f64> {
        if !self.simulating_stroke || !self.uses_device_pressure {
            return None;
        }
        let signal = Self::stylus_pressure_to_intensity(Some(normalized_pressure)).unwrap_or(0.0);
        Some(self.stroke_dynamics.sample(
            0.0,
            None,
            None,
            Some(signal),
            Some(0.0),
            self.stylus_pressure_blend,
        ))
    }

    /// 计算收笔时的尾部渐细几何指令。
    pub fn build_tail(
        &self,
        has_path: bool,
        tip: Point2,
        previous_point: Option<Point2>,
        base_radius: f64,
        last_radius: f64,
    ) -> Option<SimulatedTailInstruction> {
        if !self.simulating_stroke || !self.sharp_tips_enabled {
            return None;
        }
        let base_tip_radius = self.stroke_dynamics.tip_radius();
        let tip_radius = if self.needle_tips_enabled {
            (base_tip_radius * 0.35).max(base_radius * 0.006)
        } else {
            base_tip_radius
        };
        let Some(prev) = previous_point.filter(|_| has_path) else {
            return Some(SimulatedTailInstruction::Point {
                point: tip,
                point_radius: tip_radius,
            });
        };
        let direction = tip.sub(prev);
        let length = direction.length();
        if length <= 0.001 {
            return Some(SimulatedTailInstruction::Point {
                point: tip,
                point_radius: tip_radius,
            });
        }
        let unit = direction.scale(1.0 / length);
        let base = base_radius.max(0.1);
        let taper_max = if self.needle_tips_enabled {
            base * 8.5
        } else {
            base * 6.5
        };
        let taper_dynamic = length * if self.needle_tips_enabled { 3.2 } else { 2.4 }
            + if self.needle_tips_enabled { 4.0 } else { 2.0 };
        let taper_length = taper_max.min(taper_dynamic);
        let extension = tip.add(unit.scale(taper_length));
        let start_radius = if last_radius > 0.0 {
            last_radius
        } else {
            base_radius
        };
        Some(SimulatedTailInstruction::Line {
            start: tip,
            end: extension,
            start_radius,
            end_radius: tip_radius,
        })
    }

    pub fn resolve_sample_timestamp(
        &self,
        timestamp_millis: Option<f64>,
        delta_time_millis: Option<f64>,
    ) -> f64 {
        if let Some(ts) = timestamp_millis {
            return ts;
        }
        let base = self.stroke_samples.latest().map(|s| s.timestamp).unwrap_or(0.0);
        if let Some(dt) = delta_time_millis {
            base + dt
        } else {
            base
        }
    }

    pub fn reset_tracking(&mut self) {
        self.stroke_samples.clear();
        self.velocity_smoother.reset();
        self.simulating_stroke = false;
        self.uses_device_pressure = false;
        self.stylus_pressure_blend = 1.0;
        self.needle_tips_enabled = false;
        self.dynamics_enabled = false;
    }

    fn stylus_pressure_to_intensity(pressure: Option<f64>) -> Option<f64> {
        let p = pressure?;
        if !p.is_finite() {
            return None;
        }
        Some((1.0 - p.clamp(0.0, 1.0)).clamp(0.0, 1.0))
    }
}

/// 为「两头尖 (`TaperEnds`)」笔画施加收笔出锋弧长衰减包络（原地修改扁平 `[x, y, r]` 序列）。
pub fn apply_taper_ends_exit_envelope(samples: &mut [f32], base_radius: f32) -> bool {
    let n = samples.len() / 3;
    if n < 3 || samples.len() % 3 != 0 {
        return false;
    }
    let mut cum = vec![0.0_f64; n];
    for i in 1..n {
        let dx = (samples[i * 3] - samples[(i - 1) * 3]) as f64;
        let dy = (samples[i * 3 + 1] - samples[(i - 1) * 3 + 1]) as f64;
        let seg = dx.hypot(dy);
        cum[i] = cum[i - 1] + if seg.is_finite() { seg } else { 0.0 };
    }
    let total_len = cum[n - 1];
    if !total_len.is_finite() || total_len < 2.0 {
        return false;
    }

    let base = (base_radius as f64).max(0.1);
    let tip_r = ((base * 0.09 * 0.75).max(0.35)) as f32;
    let max_exit_len = (base * 5.0).clamp(20.0, 110.0);
    let exit_len = (total_len * 0.35).min(max_exit_len).max(1.0);

    for i in 0..n {
        let dist_from_end = (total_len - cum[i]).max(0.0);
        let exit_t = (dist_from_end / exit_len).clamp(0.0, 1.0);
        let exit_ease = (exit_t * exit_t * (3.0 - 2.0 * exit_t)) as f32;
        let r_in = samples[i * 3 + 2].max(0.35);
        samples[i * 3 + 2] = (tip_r + (r_in - tip_r) * exit_ease).max(0.35);
    }
    samples[2] = samples[2].min(tip_r * 1.25).max(0.35);
    samples[(n - 1) * 3 + 2] = tip_r;
    true
}

/// SAI2 风格手抖修正强度映射曲线（对应 `stroke_stabilizer_curve.dart`）。
pub fn map_stroke_stabilizer_strength(raw: f64) -> f64 {
    if !raw.is_finite() {
        return 0.0;
    }
    let s = raw.clamp(0.0, 1.0);
    if s <= 0.0001 {
        return 0.0;
    }
    let eased = s * s;
    let mixed = (0.15 * s) + (0.85 * eased);
    mixed.clamp(0.0, 1.0)
}

/// 实时笔迹防抖器（对应 `_StrokeStabilizer`，同步平滑位置与压感并引入 Krita 减压防拖尾机制）。
#[derive(Debug, Clone, Default)]
pub struct StrokeStabilizer {
    filtered: Option<Point2>,
    filtered_pressure: Option<f64>,
    recent_samples: VecDeque<(Point2, f64)>,
}

impl StrokeStabilizer {
    const MIN_SAMPLE_WINDOW: usize = 1;
    const MAX_SAMPLE_WINDOW: usize = 64;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(&mut self, position: Point2) {
        self.start_with_pressure(position, 1.0);
    }

    pub fn start_with_pressure(&mut self, position: Point2, pressure: f64) {
        let p = if pressure.is_finite() {
            pressure.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.filtered = Some(position);
        self.filtered_pressure = Some(p);
        self.recent_samples.clear();
        self.recent_samples.push_back((position, p));
    }

    /// 使用原始强度（0..=1，自动经过 SAI2 曲线映射）进行位置过滤。
    pub fn filter_with_raw_strength(&mut self, position: Point2, raw_strength: f64) -> Point2 {
        let p = self.filtered_pressure.unwrap_or(1.0);
        self.filter_with_pressure_and_raw_strength(position, p, raw_strength)
            .0
    }

    /// 同步过滤位置与压感（对齐 Krita `Weighted` / `Stabilizer` 位置与压感同相位平滑 + 减压防拖尾）。
    pub fn filter_with_pressure_and_raw_strength(
        &mut self,
        position: Point2,
        pressure: f64,
        raw_strength: f64,
    ) -> (Point2, f64) {
        let p = if pressure.is_finite() {
            pressure.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let mapped = map_stroke_stabilizer_strength(raw_strength);
        if mapped <= 0.0001 {
            self.filtered = Some(position);
            self.filtered_pressure = Some(p);
            return (position, p);
        }
        self.filter_with_pressure(position, p, mapped)
    }

    /// 使用已映射的防抖强度 `[0.0, 1.0]` 进行实时位置滤波。
    pub fn filter(&mut self, position: Point2, strength: f64) -> Point2 {
        let p = self.filtered_pressure.unwrap_or(1.0);
        self.filter_with_pressure(position, p, strength).0
    }

    /// 使用已映射的防抖强度 `[0.0, 1.0]` 同步过滤位置与压感。
    pub fn filter_with_pressure(
        &mut self,
        position: Point2,
        pressure: f64,
        strength: f64,
    ) -> (Point2, f64) {
        let p = if pressure.is_finite() {
            pressure.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let clamped_strength = if strength.is_finite() {
            strength.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let Some(previous) = self.filtered else {
            self.start_with_pressure(position, p);
            return (position, p);
        };
        let prev_p = self.filtered_pressure.unwrap_or(p);

        let max_samples = Self::sample_window_for_strength(clamped_strength);
        self.recent_samples.push_back((position, p));
        while self.recent_samples.len() > max_samples {
            self.recent_samples.pop_front();
        }

        let (averaged_pos, averaged_p) = self.weighted_average_with_pressure(clamped_strength);
        let smoothing_bias = lerp(0.0, 0.95, clamped_strength.powf(0.9));
        let target_pos = position.lerp(averaged_pos, smoothing_bias);
        let follow_mix = lerp(1.0, 0.18, clamped_strength.powf(0.85)).clamp(0.0, 1.0);
        let filtered_pos = previous.add(target_pos.sub(previous).scale(follow_mix));

        // Krita-style tail aggressiveness: when pressure is falling toward lift-off,
        // release historical pressure weight faster so tails taper sharply instead of dragging thick.
        let pressure_drop = (prev_p - p).max(0.0);
        let tail_boost = if pressure_drop > 0.002 {
            (pressure_drop * 3.0 * (1.0 - p)).clamp(0.0, 0.65)
        } else {
            0.0
        };
        let target_p = lerp(p, averaged_p, (smoothing_bias * (1.0 - tail_boost)).clamp(0.0, 1.0));
        let p_follow_mix = (follow_mix + tail_boost * (1.0 - follow_mix)).clamp(0.0, 1.0);
        let filtered_p = (prev_p + (target_p - prev_p) * p_follow_mix).clamp(0.0, 1.0);

        self.filtered = Some(filtered_pos);
        self.filtered_pressure = Some(filtered_p);
        (filtered_pos, filtered_p)
    }

    pub fn reset(&mut self) {
        self.filtered = None;
        self.filtered_pressure = None;
        self.recent_samples.clear();
    }

    pub fn current(&self) -> Option<Point2> {
        self.filtered
    }

    pub fn current_pressure(&self) -> Option<f64> {
        self.filtered_pressure
    }

    fn sample_window_for_strength(strength: f64) -> usize {
        if strength <= 0.0 {
            return Self::MIN_SAMPLE_WINDOW;
        }
        let eased = strength.powf(0.72);
        let lerped = lerp(
            Self::MIN_SAMPLE_WINDOW as f64,
            Self::MAX_SAMPLE_WINDOW as f64,
            eased,
        );
        let rounded = lerped.round() as usize;
        rounded.clamp(Self::MIN_SAMPLE_WINDOW, Self::MAX_SAMPLE_WINDOW)
    }

    fn weighted_average_with_pressure(&self, strength: f64) -> (Point2, f64) {
        if self.recent_samples.is_empty() {
            return (
                self.filtered.unwrap_or(Point2::ZERO),
                self.filtered_pressure.unwrap_or(1.0),
            );
        }
        if self.recent_samples.len() == 1 {
            return self.recent_samples[0];
        }
        let length = self.recent_samples.len();
        let exponent = lerp(0.35, 2.4, strength.powf(0.58));
        let mut acc_x = 0.0;
        let mut acc_y = 0.0;
        let mut acc_p = 0.0;
        let mut total_weight = 0.0;
        let newest_p = self.recent_samples.back().map(|s| s.1).unwrap_or(1.0);
        for (i, &(sample, sp)) in self.recent_samples.iter().enumerate() {
            let progress = ((i + 1) as f64 / length as f64).clamp(0.0, 1.0);
            let mut weight = progress.powf(exponent);
            // Attenuate older higher-pressure samples when releasing pressure (Krita tailAggressiveness).
            if sp > newest_p {
                let drop = (sp - newest_p) * (1.0 - newest_p);
                weight *= (-drop * 4.5 * (1.0 - progress)).exp();
            }
            acc_x += sample.x * weight;
            acc_y += sample.y * weight;
            acc_p += sp * weight;
            total_weight += weight;
        }
        if total_weight <= 1e-5 {
            return *self
                .recent_samples
                .back()
                .unwrap_or(&(Point2::ZERO, 1.0));
        }
        (
            Point2::new(acc_x / total_weight, acc_y / total_weight),
            (acc_p / total_weight).clamp(0.0, 1.0),
        )
    }
}

/// Krita 喷枪径向分布类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum KritaRadialDistributionType {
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

/// Krita 喷枪配置参数（对应 `KritaSprayEngineSettings`）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KritaSprayEngineSettings {
    pub diameter: f64,
    pub scale: f64,
    pub aspect_ratio: f64,
    pub rotation: f64,
    pub jitter_movement: bool,
    pub jitter_amount: f64,
    pub radial_distribution: KritaRadialDistributionType,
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

impl Default for KritaSprayEngineSettings {
    fn default() -> Self {
        Self {
            diameter: 120.0,
            scale: 1.0,
            aspect_ratio: 1.0,
            rotation: 0.0,
            jitter_movement: true,
            jitter_amount: 0.15,
            radial_distribution: KritaRadialDistributionType::Gaussian,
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

impl KritaSprayEngineSettings {
    #[inline]
    pub fn radius_for_pressure(&self, pressure: f64) -> f64 {
        let clamped = pressure.clamp(0.05, 1.0);
        ((self.diameter / 2.0) * self.scale * (0.45 + clamped * 0.55)).max(0.5)
    }
}

/// 喷枪生成的单个粒子（可直接喂给画布引擎绘制）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KritaSprayParticle {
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

/// Krita 风格喷枪粒子分布引擎（对应 `krita_spray_engine.dart`）。
#[derive(Debug, Clone)]
pub struct KritaSprayEngine {
    settings: KritaSprayEngineSettings,
    rng: SplitMix64,
    cached_gaussian: Option<f64>,
}

impl Default for KritaSprayEngine {
    fn default() -> Self {
        Self::new(KritaSprayEngineSettings::default(), 0x517C_C1B7_2722_0A95)
    }
}

impl KritaSprayEngine {
    pub fn new(settings: KritaSprayEngineSettings, seed: u64) -> Self {
        Self {
            settings,
            rng: SplitMix64::new(seed),
            cached_gaussian: None,
        }
    }

    pub fn settings(&self) -> &KritaSprayEngineSettings {
        &self.settings
    }

    pub fn update_settings(&mut self, settings: KritaSprayEngineSettings) {
        self.settings = settings;
    }

    /// 生成喷溅粒子列表，供画布光栅化器直接绘制。
    pub fn generate_particles(
        &mut self,
        center: Point2,
        particle_budget: usize,
        pressure: f64,
        base_color: [u8; 4],
        canvas_bounds: Option<CanvasBounds>,
    ) -> Vec<KritaSprayParticle> {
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
        F: FnMut(KritaSprayParticle),
    {
        if particle_budget == 0 {
            return 0;
        }
        let radius = self.settings.radius_for_pressure(pressure);
        let particle_count = ((particle_budget as f64 * self.settings.particle_multiplier)
            .round() as isize)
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

            on_particle(KritaSprayParticle {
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
            KritaRadialDistributionType::Gaussian => {
                let gaussian = self.gaussian_sample(self.settings.gaussian_sigma) * 0.5 + 0.5;
                let clamped = gaussian.clamp(0.0, 1.0);
                if self.settings.radial_center_biased {
                    clamped
                } else {
                    clamped.powf(0.85)
                }
            }
            KritaRadialDistributionType::Cluster => {
                let cluster = (uniform + self.rng.next_f64()) * 0.5;
                if self.settings.radial_center_biased {
                    cluster * 0.8
                } else {
                    cluster.powf(1.2)
                }
            }
            KritaRadialDistributionType::Uniform => {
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

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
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
    fn test_stroke_dynamics_three_profiles() {
        let mid_metrics = |speed: f64| StrokeSampleMetrics {
            sample_index: 10,
            normalized_speed: speed,
            stationary_duration: 0.0,
            total_distance: 100.0,
            total_time: 200.0,
        };
        let entry_metrics = StrokeSampleMetrics {
            sample_index: 0,
            normalized_speed: 0.05,
            stationary_duration: 0.0,
            total_distance: 2.0,
            total_time: 20.0,
        };

        // TaperEnds (两头尖): entry is tapered, and post-entry body is thicker when slow, thinner when fast
        let mut taper_ends = StrokeDynamics::new(StrokePressureProfile::TaperEnds);
        taper_ends.start(10.0, None);
        let r_entry = taper_ends.sample(2.0, Some(20.0), Some(entry_metrics), None, Some(0.05), 1.0);
        let r_slow = taper_ends.sample(0.5, Some(16.0), Some(mid_metrics(0.05)), None, Some(0.05), 1.0);
        let mut taper_ends_fast = StrokeDynamics::new(StrokePressureProfile::TaperEnds);
        taper_ends_fast.start(10.0, None);
        let r_fast = taper_ends_fast.sample(40.0, Some(16.0), Some(mid_metrics(0.95)), None, Some(0.95), 1.0);
        assert!(r_entry < r_slow, "TaperEnds entry ({r_entry}) should taper below body ({r_slow})");
        assert!(r_slow > r_fast, "TaperEnds body should be thicker when slow ({r_slow}) and thinner when fast ({r_fast})");

        // TaperCenter (中间细): slow is thicker, fast is thinner
        let mut taper_center_slow = StrokeDynamics::new(StrokePressureProfile::TaperCenter);
        taper_center_slow.start(10.0, None);
        let c_slow = taper_center_slow.sample(0.5, Some(16.0), None, None, Some(0.05), 1.0);
        let mut taper_center_fast = StrokeDynamics::new(StrokePressureProfile::TaperCenter);
        taper_center_fast.start(10.0, None);
        let c_fast = taper_center_fast.sample(40.0, Some(16.0), None, None, Some(0.95), 1.0);
        assert!(c_slow > c_fast, "TaperCenter should be thicker when slow and thinner when fast");

        // Hardware stylus pressure must remain heavy->thick, light->thin across all profiles
        for profile in [
            StrokePressureProfile::TaperEnds,
            StrokePressureProfile::TaperCenter,
            StrokePressureProfile::Auto,
        ] {
            let mut dyn_light = StrokeDynamics::new(profile);
            dyn_light.start(10.0, None);
            let light_r = dyn_light.sample(4.0, Some(16.0), None, Some(1.0 - 0.15), Some(0.5), 1.0);

            let mut dyn_heavy = StrokeDynamics::new(profile);
            dyn_heavy.start(10.0, None);
            let heavy_r = dyn_heavy.sample(4.0, Some(16.0), None, Some(1.0 - 0.90), Some(0.5), 1.0);
            assert!(
                heavy_r > light_r,
                "stylus pressure should scale monotonically for {profile:?}: heavy={heavy_r}, light={light_r}"
            );
        }

        // TaperEnds full strokes (slow, fast, bell) with exit envelope:
        // all three must taper at both ends, and slow body must be thicker than fast body.
        let run_taper_ends_with_envelope = |steps: &[(f64, f64)]| -> Vec<f32> {
            let mut sim = StrokePressureSimulator::new();
            sim.set_profile(StrokePressureProfile::TaperEnds);
            sim.set_sharp_tips_enabled(false);
            let mut samples = Vec::new();
            let mut last = Point2::new(0.0, 0.0);
            let mut ts = 0.0;
            let init_r = sim
                .begin_stroke(last, ts, 10.0, true, false, 1.0, false)
                .unwrap() as f32;
            samples.extend_from_slice(&[last.x as f32, last.y as f32, init_r]);
            for &(dx, dt) in steps {
                ts += dt;
                let next = Point2::new(last.x + dx, 0.0);
                let r = sim
                    .sample_next_radius(last, next, Some(ts), Some(dt), None)
                    .unwrap() as f32;
                samples.extend_from_slice(&[next.x as f32, next.y as f32, r]);
                last = next;
            }
            assert!(apply_taper_ends_exit_envelope(&mut samples, 10.0));
            samples.chunks_exact(3).map(|c| c[2]).collect()
        };

        let slow_steps = vec![(2.0, 20.0); 80];
        let fast_steps = vec![(28.0, 10.0); 10];
        let mut bell_steps = Vec::new();
        bell_steps.extend(std::iter::repeat((2.0, 20.0)).take(12));
        bell_steps.extend(std::iter::repeat((28.0, 10.0)).take(6));
        bell_steps.extend(std::iter::repeat((2.0, 25.0)).take(16));

        let ends_slow_r = run_taper_ends_with_envelope(&slow_steps);
        let ends_fast_r = run_taper_ends_with_envelope(&fast_steps);
        let ends_bell_r = run_taper_ends_with_envelope(&bell_steps);
        let slow_mid = ends_slow_r[ends_slow_r.len() / 2];
        let fast_mid = ends_fast_r[ends_fast_r.len() / 2];
        let bell_mid = ends_bell_r[ends_bell_r.len() / 2];

        assert!(
            ends_slow_r[0] < slow_mid && *ends_slow_r.last().unwrap() < slow_mid,
            "TaperEnds slow stroke must taper at both ends: {ends_slow_r:?}"
        );
        assert!(
            ends_fast_r[0] < fast_mid && *ends_fast_r.last().unwrap() < fast_mid,
            "TaperEnds fast stroke must taper at both ends: {ends_fast_r:?}"
        );
        assert!(
            ends_bell_r[0] < bell_mid && *ends_bell_r.last().unwrap() < bell_mid,
            "TaperEnds bell stroke must taper at both ends: {ends_bell_r:?}"
        );
        assert!(
            slow_mid > fast_mid,
            "TaperEnds slow middle ({slow_mid}) must be thicker than fast middle ({fast_mid})"
        );

        // Bell-shaped speed curve (slow start -> fast middle -> slow end) for TaperCenter
        let run_bell_stroke = |profile: StrokePressureProfile| -> Vec<f64> {
            let mut sim = StrokePressureSimulator::new();
            sim.set_profile(profile);
            sim.set_sharp_tips_enabled(false);
            let mut radii = Vec::new();
            let mut last = Point2::new(0.0, 0.0);
            let mut ts = 0.0;
            radii.push(
                sim.begin_stroke(last, ts, 10.0, true, false, 1.0, false)
                    .unwrap(),
            );
            // Slow entry (4 steps of 2px)
            for _ in 0..4 {
                ts += 20.0;
                let next = Point2::new(last.x + 2.0, 0.0);
                radii.push(
                    sim.sample_next_radius(last, next, Some(ts), Some(20.0), None)
                        .unwrap(),
                );
                last = next;
            }
            // Fast middle (6 steps of 28px)
            for _ in 0..6 {
                ts += 10.0;
                let next = Point2::new(last.x + 28.0, 0.0);
                radii.push(
                    sim.sample_next_radius(last, next, Some(ts), Some(10.0), None)
                        .unwrap(),
                );
                last = next;
            }
            // Slow exit (6 steps of 2px)
            for _ in 0..6 {
                ts += 25.0;
                let next = Point2::new(last.x + 2.0, 0.0);
                radii.push(
                    sim.sample_next_radius(last, next, Some(ts), Some(25.0), None)
                        .unwrap(),
                );
                last = next;
            }
            radii
        };

        let center_radii = run_bell_stroke(StrokePressureProfile::TaperCenter);
        let center_mid_min = center_radii[5..11]
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
        assert!(
            center_radii[0] > center_mid_min && *center_radii.last().unwrap() > center_mid_min,
            "TaperCenter bell stroke must be thinner in center than ends: {center_radii:?}"
        );

        let run_constant_speed = |step_dx: f64, dt: f64| -> f64 {
            let mut sim = StrokePressureSimulator::new();
            sim.set_profile(StrokePressureProfile::TaperCenter);
            sim.set_sharp_tips_enabled(false);
            let mut last = Point2::new(0.0, 0.0);
            let mut ts = 0.0;
            let _ = sim.begin_stroke(last, ts, 10.0, true, false, 1.0, false);
            let mut sum = 0.0;
            for _ in 0..10 {
                ts += dt;
                let next = Point2::new(last.x + step_dx, 0.0);
                sum += sim
                    .sample_next_radius(last, next, Some(ts), Some(dt), None)
                    .unwrap();
                last = next;
            }
            sum / 10.0
        };
        let avg_slow = run_constant_speed(2.0, 20.0);
        let avg_fast = run_constant_speed(28.0, 10.0);
        assert!(
            avg_slow > avg_fast,
            "TaperCenter slow stroke ({avg_slow}) must be thicker than fast stroke ({avg_fast})"
        );

        // Auto profile with simulator & tail
        let mut sim = StrokePressureSimulator::new();
        sim.set_profile(StrokePressureProfile::Auto);
        let init_r = sim
            .begin_stroke(Point2::new(0.0, 0.0), 0.0, 10.0, true, false, 1.0, false)
            .unwrap();
        assert!(init_r > 0.0 && init_r < 10.0);
        let mut last = Point2::new(0.0, 0.0);
        let mut last_r = init_r;
        for i in 1..=8 {
            let p = Point2::new(i as f64 * 4.0, i as f64 * 1.5);
            last_r = sim
                .sample_next_radius(last, p, Some(i as f64 * 16.0), Some(16.0), None)
                .unwrap();
            assert!(last_r > 0.0);
            last = p;
        }
        let tail = sim
            .build_tail(true, last, Some(Point2::new(28.0, 10.5)), 10.0, last_r)
            .unwrap();
        match tail {
            SimulatedTailInstruction::Line {
                start_radius,
                end_radius,
                ..
            } => assert!(start_radius > end_radius),
            _ => panic!("expected Line tail"),
        }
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
    fn test_krita_spray_engine_all_three_distributions() {
        let bounds = CanvasBounds::new(500.0, 500.0);
        let center = Point2::new(250.0, 250.0);

        for dist in [
            KritaRadialDistributionType::Uniform,
            KritaRadialDistributionType::Gaussian,
            KritaRadialDistributionType::Cluster,
        ] {
            let settings = KritaSprayEngineSettings {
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
            let mut engine = KritaSprayEngine::new(settings, 42);
            let particles = engine.generate_particles(center, 40, 0.8, [255, 100, 50, 255], Some(bounds));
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
