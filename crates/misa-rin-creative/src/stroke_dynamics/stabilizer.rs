//! 经典 SAI2 风格实时笔迹防抖器（滑动窗口 + 双级因果 EMA，位置与压感同相位平滑并带减压防拖尾）。
//!
//! 强度映射在旧版 `0.15 * u + 0.85 * u^2` 的基础上将标尺缩放 1.5 倍（`u = 1.5 * raw`）：
//! - 新版 `40%` 精确等价于旧版 `60%`（`u = 0.60`, `mapped = 0.396`）
//! - 新版 `66.7%` 精确等价于旧版 `100%`（`u = 1.00`, `mapped = 1.000`）
//! - 新版 `66.7%..=100%` 平滑扩展防抖上限（`u` 延拓至 `1.50`，窗口扩展至 110 样本、跟随系数渐近衰减至约 `0.063`）

use super::Point2;
use std::collections::VecDeque;

/// 原始防抖强度标尺倍率：`40% * 1.5 = 60%`，使新版 40% 精确等于旧版 60%，同时向上扩展上限。
pub const STABILIZER_STRENGTH_SCALE: f64 = 1.5;

/// `raw = 1.0` 经过 `u = 1.5` 映射后的最大有效强度（`0.15 * 1.5 + 0.85 * 1.5^2 = 2.1375`）。
const MAX_MAPPED_STRENGTH: f64 =
    0.15 * STABILIZER_STRENGTH_SCALE + 0.85 * STABILIZER_STRENGTH_SCALE * STABILIZER_STRENGTH_SCALE;

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// 将旧版原始强度 `u` 映射为 SAI2 风格二次混合曲线值 `0.15 * u + 0.85 * u^2`。
#[inline]
fn legacy_curve(u: f64) -> f64 {
    if !u.is_finite() || u <= 0.0001 {
        return 0.0;
    }
    let clamped = u.clamp(0.0, STABILIZER_STRENGTH_SCALE);
    (0.15 * clamped + 0.85 * clamped * clamped).clamp(0.0, MAX_MAPPED_STRENGTH)
}

/// SAI2 风格手抖修正强度映射曲线（带 1.5x 上限扩展：40% 对应旧版 60%，66.7% 对应旧版 100%）。
pub fn map_stroke_stabilizer_strength(raw: f64) -> f64 {
    if !raw.is_finite() {
        return 0.0;
    }
    let s = raw.clamp(0.0, 1.0);
    if s <= 0.0001 {
        return 0.0;
    }
    legacy_curve(s * STABILIZER_STRENGTH_SCALE)
}

/// 实时笔迹防抖器（同步平滑位置与压感，并引入减压防拖尾机制）。
#[derive(Debug, Clone, Default)]
pub struct StrokeStabilizer {
    filtered: Option<Point2>,
    filtered_pressure: Option<f64>,
    recent_samples: VecDeque<(Point2, f64)>,
}

impl StrokeStabilizer {
    const MIN_SAMPLE_WINDOW: usize = 1;
    const LEGACY_MAX_SAMPLE_WINDOW: usize = 64;
    const MAX_SAMPLE_WINDOW: usize = 128;

    /// 动作录制中保存的防抖曲线版本（与旧版本兼容反序列化）。
    pub const CURVE_VERSION: u8 = 2;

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

    /// 使用原始强度（`0.0..=1.0`，自动经过扩展后的 SAI2 曲线映射）进行位置过滤。
    pub fn filter_with_raw_strength(&mut self, position: Point2, raw_strength: f64) -> Point2 {
        let p = self.filtered_pressure.unwrap_or(1.0);
        self.filter_with_pressure_and_raw_strength(position, p, raw_strength)
            .0
    }

    /// 同步过滤位置与压感（位置与压感同相位加权平滑 + 减压防拖尾）。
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

    /// 使用已映射的防抖强度（`0.0..=1.0` 为旧版范围，`1.0..=2.1375` 为扩展上限区间）进行实时位置滤波。
    pub fn filter(&mut self, position: Point2, strength: f64) -> Point2 {
        let p = self.filtered_pressure.unwrap_or(1.0);
        self.filter_with_pressure(position, p, strength).0
    }

    /// 使用已映射的防抖强度同步过滤位置与压感。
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
            strength.clamp(0.0, MAX_MAPPED_STRENGTH)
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
        let smoothing_bias = Self::smoothing_bias_for_strength(clamped_strength);
        let target_pos = position.lerp(averaged_pos, smoothing_bias);
        let follow_mix = Self::follow_mix_for_strength(clamped_strength);
        let filtered_pos = previous.add(target_pos.sub(previous).scale(follow_mix));

        // Adaptive lift-off tail aggressiveness: when pressure is falling toward lift-off,
        // release historical pressure weight faster so tails taper sharply instead of dragging thick.
        let pressure_drop = (prev_p - p).max(0.0);
        let tail_boost = if pressure_drop > 0.002 {
            (pressure_drop * 3.0 * (1.0 - p)).clamp(0.0, 0.65)
        } else {
            0.0
        };
        let target_p = lerp(
            p,
            averaged_p,
            (smoothing_bias * (1.0 - tail_boost)).clamp(0.0, 1.0),
        );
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
            Self::LEGACY_MAX_SAMPLE_WINDOW as f64,
            eased,
        );
        let rounded = lerped.round() as usize;
        rounded.clamp(Self::MIN_SAMPLE_WINDOW, Self::MAX_SAMPLE_WINDOW)
    }

    fn smoothing_bias_for_strength(strength: f64) -> f64 {
        if strength <= 1.0 {
            lerp(0.0, 0.95, strength.powf(0.9))
        } else {
            // Smoothly approach 0.99 in the extended upper range while staying C0-continuous at 1.0.
            (0.95 + 0.04 * (1.0 - (-1.6 * (strength - 1.0)).exp())).clamp(0.0, 0.99)
        }
    }

    fn follow_mix_for_strength(strength: f64) -> f64 {
        if strength <= 1.0 {
            lerp(1.0, 0.18, strength.powf(0.85)).clamp(0.0, 1.0)
        } else {
            // Exponentially deepen damping from 0.18 toward a usable 0.05 floor (~0.063 at 100%)
            // without ever hitting 0 and stalling the cursor.
            (0.05 + 0.13 * (-2.0 * (strength - 1.0)).exp()).clamp(0.05, 0.18)
        }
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
        // Hold exponent at the legacy 100% ceiling (2.4) above strength 1.0 so the
        // expanded sample window (64 -> 110) delivers deeper smoothing rather than
        // cancelling itself out by over-weighting the newest sample.
        let exponent = lerp(0.35, 2.4, strength.min(1.0).powf(0.58));
        let mut acc_x = 0.0;
        let mut acc_y = 0.0;
        let mut acc_p = 0.0;
        let mut total_weight = 0.0;
        let newest_p = self.recent_samples.back().map(|s| s.1).unwrap_or(1.0);
        for (i, &(sample, sp)) in self.recent_samples.iter().enumerate() {
            let progress = ((i + 1) as f64 / length as f64).clamp(0.0, 1.0);
            let mut weight = progress.powf(exponent);
            // Attenuate older higher-pressure samples when releasing pressure (lift-off tail taper).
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
            return *self.recent_samples.back().unwrap_or(&(Point2::ZERO, 1.0));
        }
        (
            Point2::new(acc_x / total_weight, acc_y / total_weight),
            (acc_p / total_weight).clamp(0.0, 1.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legacy_map(raw: f64) -> f64 {
        let s = raw.clamp(0.0, 1.0);
        if s <= 0.0001 {
            0.0
        } else {
            (0.15 * s + 0.85 * s * s).clamp(0.0, 1.0)
        }
    }

    #[test]
    fn forty_percent_matches_legacy_sixty_percent_exactly() {
        let new_40 = map_stroke_stabilizer_strength(0.40);
        let old_60 = legacy_map(0.60);
        assert!((new_40 - old_60).abs() < 1e-12, "{new_40} vs {old_60}");

        let new_two_thirds = map_stroke_stabilizer_strength(2.0 / 3.0);
        let old_100 = legacy_map(1.0);
        assert!(
            (new_two_thirds - old_100).abs() < 1e-12,
            "{new_two_thirds} vs {old_100}"
        );

        let mut new_stab = StrokeStabilizer::new();
        let mut legacy_stab = StrokeStabilizer::new();
        new_stab.start_with_pressure(Point2::new(0.0, 0.0), 0.7);
        legacy_stab.start_with_pressure(Point2::new(0.0, 0.0), 0.7);

        for i in 1..=80 {
            let t = i as f64;
            let pos = Point2::new(t * 2.5, (t * 0.7).sin() * 6.0);
            let p = (0.7 - (t / 120.0)).clamp(0.05, 1.0);
            let (new_pos, new_p) = new_stab.filter_with_pressure_and_raw_strength(pos, p, 0.40);
            let (old_pos, old_p) = legacy_stab.filter_with_pressure(pos, p, old_60);
            assert!(new_pos.distance(old_pos) < 1e-12);
            assert!((new_p - old_p).abs() < 1e-12);
        }
    }

    #[test]
    fn extended_ceiling_is_monotonic_stronger_and_never_stalls() {
        let mut prev_mapped = 0.0;
        let mut prev_window = 0;
        let mut prev_bias = -1.0;
        let mut prev_follow = 2.0;

        for pct in 0..=100 {
            let raw = pct as f64 / 100.0;
            let mapped = map_stroke_stabilizer_strength(raw);
            assert!(mapped >= prev_mapped);
            prev_mapped = mapped;

            let window = StrokeStabilizer::sample_window_for_strength(mapped);
            let bias = StrokeStabilizer::smoothing_bias_for_strength(mapped);
            let follow = StrokeStabilizer::follow_mix_for_strength(mapped);
            assert!(window >= prev_window);
            assert!(bias >= prev_bias);
            assert!(follow <= prev_follow);
            assert!(follow >= 0.05, "follow_mix must never stall at {pct}%");
            prev_window = window;
            prev_bias = bias;
            prev_follow = follow;
        }

        assert_eq!(StrokeStabilizer::sample_window_for_strength(1.0), 64);
        assert!(
            StrokeStabilizer::sample_window_for_strength(map_stroke_stabilizer_strength(1.0)) > 100
        );

        // Verify 100% dampens high-frequency jitter significantly more than old 100% (new 66.7%)
        // while still advancing smoothly toward the target.
        let measure = |raw: f64| {
            let mut stab = StrokeStabilizer::new();
            stab.start_with_pressure(Point2::new(0.0, 0.0), 0.75);
            let mut sum_sq = 0.0;
            let mut final_x = 0.0;
            for i in 1..=200 {
                let x = i as f64 * 2.0;
                let y = if i % 2 == 0 { 6.0 } else { -6.0 };
                let (pt, _) =
                    stab.filter_with_pressure_and_raw_strength(Point2::new(x, y), 0.75, raw);
                if i > 100 {
                    sum_sq += pt.y * pt.y;
                }
                final_x = pt.x;
            }
            ((sum_sq / 100.0).sqrt(), final_x)
        };

        let (rms_40, x_40) = measure(0.40);
        let (rms_67, x_67) = measure(2.0 / 3.0);
        let (rms_100, x_100) = measure(1.0);
        assert!(
            rms_100 < rms_67 && rms_67 < rms_40,
            "{rms_40} > {rms_67} > {rms_100}"
        );
        assert!(x_100 > 250.0 && x_67 > x_100 && x_40 > x_67);
    }

    #[test]
    fn lift_off_pressure_taper_releases_history_even_at_max_strength() {
        let mut stab = StrokeStabilizer::new();
        stab.start_with_pressure(Point2::new(0.0, 0.0), 0.9);
        for i in 1..=40 {
            stab.filter_with_pressure_and_raw_strength(Point2::new(i as f64 * 2.0, 0.0), 0.9, 1.0);
        }
        let mut last_p = 0.9;
        for i in 41..=50 {
            let (_, p) = stab.filter_with_pressure_and_raw_strength(
                Point2::new(i as f64 * 2.0, 0.0),
                0.05,
                1.0,
            );
            assert!(p <= last_p);
            last_p = p;
        }
        assert!(
            last_p < 0.25,
            "lift-off taper should release pressure promptly even at 100%, got {last_p}"
        );
    }
}
