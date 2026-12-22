//! 可修正的笔迹末端。时间窗围绕待修正的点对称展开，只使用已到达的包。
//! 新输入在当帧就是曲线端点，后续采样可以修改这段笔迹的内部，但不拖动端点。
//! 轨迹按事件时间线性插值。拟合利用斜率变化量，避免按包数加权。

use super::Point2;
use std::collections::VecDeque;

const MAX_RADIUS_MS: f64 = 240.0;
const NOMINAL_DT_MS: f64 = 1000.0 / 120.0;

fn unit(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

/// 将百分比映射到修正半径的比例。低档增加可用范围，高档保留细调空间。
pub fn map_stroke_stabilizer_strength(raw: f64) -> f64 {
    // 20% 对 10 Hz、振幅 3 px 的抖动压到约 0.64 px RMS，
    // 同时保留 2 Hz 慢曲线至少 95% 的幅度。最高档半径不变。
    map_radius(raw, 11.0)
}

fn map_radius(raw: f64, rate: f64) -> f64 {
    let s = unit(raw, 0.0);
    if s <= 0.0001 {
        0.0
    } else {
        s + 0.26 * (1.0 - s) * -(-rate * s).exp_m1()
    }
}

#[derive(Clone, Copy, Debug)]
struct Knot {
    ms: f64,
    pos: Point2,
    bend: Point2,
}

// Evaluate the two compact polynomial kernels against a sliding set of
// bends. Each bend moves at most once between the two halves. All
// powers use a local origin, with |x| <= 1 even on a long stroke.
#[derive(Default)]
struct Moments([Point2; 10]);

impl Moments {
    #[inline]
    fn accumulate(&mut self, x: f64, mut bend: Point2) {
        for v in &mut self.0 {
            *v = v.add(bend);
            bend = bend.scale(x);
        }
    }

    #[inline]
    fn value(&self, offset: f64) -> (Point2, Point2) {
        // S_n = sum bend * (offset + x)^n. S_7/3 - 3*S_8/8 + S_9/9
        // is the integrated C4 kernel. The turn kernel is y^4 (2-y)^4.
        let mut powers = [1.0; 10];
        for i in 1..10 {
            powers[i] = powers[i - 1] * offset;
        }
        #[inline(always)]
        fn eval<const N: usize>(m: &[Point2; 10], p: &[f64; 10], row: [f64; N]) -> Point2 {
            let mut sum = Point2::ZERO;
            for i in 0..N {
                sum = sum.add(m[i].scale(p[N - 1 - i] * row[i]));
            }
            sum
        }
        let a = eval(&self.0, &powers, [1.0, 4.0, 6.0, 4.0, 1.0]);
        let b = eval(&self.0, &powers, [1.0, 5.0, 10.0, 10.0, 5.0, 1.0]);
        let c = eval(&self.0, &powers, [1.0, 6.0, 15.0, 20.0, 15.0, 6.0, 1.0]);
        let d = eval(
            &self.0,
            &powers,
            [1.0, 7.0, 21.0, 35.0, 35.0, 21.0, 7.0, 1.0],
        );
        let e = eval(
            &self.0,
            &powers,
            [1.0, 8.0, 28.0, 56.0, 70.0, 56.0, 28.0, 8.0, 1.0],
        );
        let f = eval(
            &self.0,
            &powers,
            [1.0, 9.0, 36.0, 84.0, 126.0, 126.0, 84.0, 36.0, 9.0, 1.0],
        );
        (
            d.scale(1.0 / 3.0)
                .sub(e.scale(3.0 / 8.0))
                .add(f.scale(1.0 / 9.0)),
            a.scale(16.0)
                .sub(b.scale(32.0))
                .add(c.scale(24.0))
                .sub(d.scale(8.0))
                .add(e),
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct StrokeStabilizer {
    output: Option<(Point2, f64)>,
    knots: VecDeque<Knot>,
}

impl StrokeStabilizer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.output = None;
        self.knots.clear();
    }

    pub fn current(&self) -> Option<Point2> {
        self.output.map(|s| s.0)
    }

    pub fn current_pressure(&self) -> Option<f64> {
        self.output.map(|s| s.1)
    }

    pub fn start(&mut self, position: Point2) {
        self.start_with_pressure(position, 1.0);
    }

    pub fn start_with_pressure(&mut self, position: Point2, pressure: f64) {
        self.reset();
        if position.is_finite() {
            self.output = Some((position, unit(pressure, 1.0)));
        }
    }

    /// 动作中与原始防抖百分比一起保存的响应曲线版本。
    pub const CURVE_VERSION: u8 = 1;

    /// 与流线共用一个拟合窗口。流线单独启用时仍使用其原本的回归曲线。
    pub fn radius_ms(raw_strength: f64) -> f64 {
        MAX_RADIUS_MS * map_stroke_stabilizer_strength(raw_strength)
    }

    /// 未记录曲线版本的旧动作使用最初的低档响应，保留原始百分比。
    pub fn radius_ms_for_curve(raw_strength: f64, version: u8) -> f64 {
        match version {
            0 => MAX_RADIUS_MS * map_radius(raw_strength, 8.0),
            _ => Self::radius_ms(raw_strength),
        }
    }

    /// 向实时轨迹追加一个可见点。时间使用相对毫秒，避免设备时间戳的精度损失。
    pub fn push_point(&mut self, position: Point2, pressure: f64, dt_ms: f64) {
        if !position.is_finite() {
            return;
        }
        let Some((previous, _)) = self.output else {
            self.start_with_pressure(position, pressure);
            return;
        };
        if self.knots.is_empty() {
            self.knots.push_back(Knot {
                ms: 0.0,
                pos: previous,
                bend: Point2::ZERO,
            });
        }
        let last = *self.knots.back().unwrap();
        let dt = if dt_ms.is_finite() && dt_ms > 0.0 {
            dt_ms.max(0.05)
        } else {
            NOMINAL_DT_MS
        };
        let incoming = if self.knots.len() > 1 {
            let prev = self.knots[self.knots.len() - 2];
            last.pos.sub(prev.pos).scale(1.0 / (last.ms - prev.ms))
        } else {
            Point2::ZERO
        };
        let outgoing = position.sub(last.pos).scale(1.0 / dt);
        self.knots.back_mut().unwrap().bend = outgoing.sub(incoming);
        self.knots.push_back(Knot {
            bend: Point2::ZERO,
            ms: last.ms + dt,
            pos: position,
        });
        self.output = Some((position, unit(pressure, 1.0)));
    }

    /// 与调用方的笔刷采样队列同步，丢弃不会再参与拟合的前缀。
    pub fn discard_prefix(&mut self, count: usize) {
        self.knots.drain(..count.min(self.knots.len()));
    }

    /// 二次积分后的 Wendland C4 核。对分段线性轨迹，卷积等于原点
    /// 加各个斜率变化的加权和。直线上的补点斜率不变，权重自然为零。
    #[inline]
    fn influence(x: f64) -> f64 {
        let y = (1.0 - x).max(0.0);
        y.powi(7) * (1.0 / 3.0 - y * (3.0 / 8.0 - y / 9.0))
    }

    // 以同一时间窗估计净转向。相邻的反向抖动会互相抵消，持续转向
    // 则平滑地降低整个拐角的修正幅度，避免逐点裁剪造成的二次折角。
    #[inline]
    fn weights(x: f64) -> (f64, f64) {
        (Self::influence(x), (1.0 - x * x).max(0.0).powi(4))
    }

    /// 在落笔和当前笔尖两侧作奇对称延拓。两端锚定输入，窗口内的
    /// 点可以随新输入修正。只使用已到达的事件，不延迟笔尖。
    pub fn fitted_point(&self, i: usize, radius_ms: f64, zoom: f64, streamline: bool) -> Point2 {
        if self.knots.is_empty() {
            return self.current().unwrap_or(Point2::ZERO);
        }
        let p = self.knots[i];
        let n = self.knots.len();
        if i == 0 || i + 1 == n || radius_ms <= 0.0 {
            return p.pos;
        }
        let start = self.knots[0].ms;
        let finish = self.knots[n - 1].ms;
        let radius = radius_ms.min(finish - start);
        let lo = self.knots.partition_point(|q| q.ms <= p.ms - radius).max(1);
        let hi = self
            .knots
            .partition_point(|q| q.ms < p.ms + radius)
            .min(n - 1);
        let mut change = Point2::ZERO;
        let mut turn = Point2::ZERO;
        let inv = 1.0 / radius;
        for j in lo..hi {
            let q = self.knots[j];
            let (mut w, mut a) = Self::weights((p.ms - q.ms).abs() * inv);
            let left = p.ms + q.ms - 2.0 * start;
            let right = 2.0 * finish - p.ms - q.ms;
            if left < radius {
                let (dw, da) = Self::weights(left * inv);
                w -= dw;
                a -= da;
            }
            if right < radius {
                let (dw, da) = Self::weights(right * inv);
                w -= dw;
                a -= da;
            }
            change = change.add(q.bend.scale(w));
            turn = turn.add(q.bend.scale(a));
        }
        Self::corrected_point(p.pos, change, turn, radius, radius_ms, zoom, streamline)
    }

    #[inline]
    fn corrected_point(
        position: Point2,
        change: Point2,
        turn: Point2,
        radius: f64,
        radius_ms: f64,
        zoom: f64,
        streamline: bool,
    ) -> Point2 {
        let delta = change.scale(radius * 1.5);
        // 孤立折角的偏移为转向量乘以 1.5 * influence(0) * radius。
        // 在屏幕空间控制折角半径，保留不同缩放比例下的手感。
        let limit_px = (0.8 + 0.025 * radius_ms) * if streamline { 1.35 } else { 1.0 };
        let zoom = if zoom.is_finite() {
            zoom.clamp(0.05, 64.0)
        } else {
            1.0
        };
        let d2 = turn.length_squared() * (radius * (5.0 / 48.0) * zoom / limit_px).powi(2);
        let weight = (1.0 + d2.powi(4)).sqrt().sqrt().sqrt().recip();
        position.add(delta.scale(weight))
    }

    /// Fit a provisional suffix in blocks no wider than the filter radius.
    /// This also handles a batch of virtual contacts spanning several windows.
    /// Leave committed ink and short previews on the scalar calculation.
    pub fn fitted_tail(
        &self,
        first: usize,
        radius_ms: f64,
        zoom: f64,
        streamline: bool,
    ) -> Vec<Point2> {
        let n = self.knots.len();
        if n.saturating_sub(first) < 32 || !radius_ms.is_finite() || radius_ms <= 0.0 {
            return Vec::new();
        }
        let start = self.knots[0].ms;
        let finish = self.knots[n - 1].ms;
        let r = radius_ms.min(finish - start);
        if r <= 0.0 {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(n - first);
        let mut low_index = first;
        let mut source = Vec::with_capacity(n + n / 2);
        while low_index < n {
            let origin = self.knots[low_index].ms;
            let high_index = self.knots.partition_point(|q| q.ms <= origin + r);
            // Treat the two reflected ends as negative bends, in time order.
            // Let t=(p.ms-origin)/r. On the left y=1-t+x, x=(q.ms-origin)/r.
            // On the right y=t+x, x=1-(q.ms-origin)/r.
            let inv = 1.0 / r;
            let begin = origin - r;
            let end = self.knots[high_index - 1].ms + r;
            source.clear();
            let mut add = |ms: f64, b: Point2| {
                if ms > begin && ms < end {
                    source.push(((ms - origin) * inv, b));
                }
            };
            if begin < start {
                for q in self.knots.range(1..n - 1).rev() {
                    add(2.0 * start - q.ms, q.bend.scale(-1.0));
                }
            }
            for q in self.knots.range(1..n - 1) {
                add(q.ms, q.bend);
            }
            if end > finish {
                for q in self.knots.range(1..n - 1).rev() {
                    add(2.0 * finish - q.ms, q.bend.scale(-1.0));
                }
            }
            let (mut low, mut mid, mut high) = (0, 0, 0);
            let (mut left, mut right) = (Moments::default(), Moments::default());
            for index in low_index..high_index {
                let p = self.knots[index];
                let t = (p.ms - origin) * inv;
                while low < mid && source[low].0 <= t - 1.0 {
                    let (x, b) = source[low];
                    left.accumulate(x, b.scale(-1.0));
                    low += 1;
                }
                while mid < source.len() && source[mid].0 <= t {
                    let (x, b) = source[mid];
                    if mid < high {
                        right.accumulate(1.0 - x, b.scale(-1.0));
                    }
                    left.accumulate(x, b);
                    mid += 1;
                }
                high = high.max(mid);
                while high < source.len() && source[high].0 < t + 1.0 {
                    let (x, b) = source[high];
                    right.accumulate(1.0 - x, b);
                    high += 1;
                }
                if index == 0 || index + 1 == n {
                    out.push(p.pos);
                    continue;
                }
                let (a, b) = left.value(1.0 - t);
                let (c, d) = right.value(t);
                let (change, turn) = (a.add(c), b.add(d));
                out.push(Self::corrected_point(
                    p.pos, change, turn, r, radius_ms, zoom, streamline,
                ));
            }
            low_index = high_index;
        }
        out
    }

    // 保持原有单点调用接口。只接收一个输出点的调用方没有可重绘的末端；
    // 用相同内核的单侧结果，绘画引擎使用上面的可修正接口。
    pub fn filter_with_raw_strength(&mut self, position: Point2, raw_strength: f64) -> Point2 {
        self.filter(position, map_stroke_stabilizer_strength(raw_strength))
    }

    pub fn filter_with_pressure_and_raw_strength(
        &mut self,
        position: Point2,
        pressure: f64,
        raw_strength: f64,
    ) -> (Point2, f64) {
        self.filter_with_pressure(
            position,
            pressure,
            map_stroke_stabilizer_strength(raw_strength),
        )
    }

    pub fn filter(&mut self, position: Point2, strength: f64) -> Point2 {
        self.filter_with_pressure(position, self.current_pressure().unwrap_or(1.0), strength)
            .0
    }

    pub fn filter_with_pressure(
        &mut self,
        position: Point2,
        pressure: f64,
        strength: f64,
    ) -> (Point2, f64) {
        if !position.is_finite() {
            return self.output.unwrap_or((Point2::ZERO, 1.0));
        }
        let s = unit(strength, 0.0);
        let p = unit(pressure, 1.0);
        let Some((_, prev_p)) = self.output.filter(|_| s > 0.0001) else {
            self.start_with_pressure(position, p);
            return (position, p);
        };
        self.push_point(position, p, NOMINAL_DT_MS);
        let last = *self.knots.back().unwrap();
        while self.knots.len() > 2 && last.ms - self.knots[1].ms >= MAX_RADIUS_MS {
            self.knots.pop_front();
        }
        let radius = MAX_RADIUS_MS * s;
        let previous = self.knots[self.knots.len() - 2];
        let velocity = last
            .pos
            .sub(previous.pos)
            .scale((last.ms - previous.ms).recip());
        let mut change = velocity.scale(-Self::influence(0.0));
        for knot in self.knots.iter().rev().skip(1) {
            let dt = last.ms - knot.ms;
            if dt >= radius {
                break;
            }
            change = change.add(knot.bend.scale(Self::influence(dt / radius)));
        }
        let q = position.add(change.scale(3.0 * radius));
        let p = p + (prev_p - p) * s * if p < prev_p { 0.15 } else { 0.4 };
        self.output = Some((q, p));
        (q, p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn tremor(hz: usize, zoom: f64, freq: f64, pressure: bool) -> StrokeStabilizer {
        let mut stroke = StrokeStabilizer::new();
        stroke.start(Point2::ZERO);
        for i in 1..=2 * hz {
            let t = i as f64 / hz as f64;
            let p = Point2::new(400.0 * t, 3.0 * (t * TAU * freq).sin()).scale(zoom.recip());
            let force = if pressure {
                (i % 101) as f64 * 0.01
            } else {
                1.0
            };
            stroke.push_point(p, force, 1000.0 / hz as f64);
            assert_eq!(stroke.fitted_point(i, 240.0, zoom, false), p);
        }
        stroke
    }

    fn rms(stroke: &StrokeStabilizer, hz: usize, zoom: f64, pct: usize) -> f64 {
        let radius = StrokeStabilizer::radius_ms(pct as f64 * 0.01);
        let sum = (hz / 2..hz * 3 / 2)
            .map(|i| {
                let q = stroke.fitted_point(i, radius, zoom, false).scale(zoom);
                assert!((q.x - 400.0 * i as f64 / hz as f64).abs() < 1e-7);
                q.y * q.y
            })
            .sum::<f64>();
        (sum / hz as f64).sqrt()
    }

    #[test]
    fn continuous_percent_scale_with_twenty_five_reference_steps() {
        let s = |pct: f64| StrokeStabilizer::radius_ms(pct / 100.0);
        assert_eq!(s(0.0), 0.0);
        assert_eq!(s(100.0), MAX_RADIUS_MS);
        for pct in 1..=100 {
            assert!(s(pct as f64) > s((pct - 1) as f64));
        }
        // No quantization of the slider. Each reference interval spans four percent.
        let stroke = tremor(240, 1.0, 10.0, true);
        let mut prev = rms(&stroke, 240, 1.0, 0);
        for level in 1..=25 {
            let v = rms(&stroke, 240, 1.0, level * 4);
            assert!(v <= prev + 1e-6, "level {level}: {prev} -> {v}");
            prev = v;
        }
    }

    #[test]
    fn suppresses_hand_tremor_without_report_rate_or_zoom_dependent_drag() {
        for hz in [60, 120, 240, 500, 1000] {
            for zoom in [0.25, 1.0, 4.0] {
                let stroke = tremor(hz, zoom, 10.0, true);
                assert!(rms(&stroke, hz, zoom, 20) < 0.65);
                assert!(rms(&stroke, hz, zoom, 52) < 0.1);
                assert!(rms(&stroke, hz, zoom, 100) < 0.01);
                for freq in [8.0, 12.0, 18.0, 24.0] {
                    let stroke = tremor(hz, zoom, freq, true);
                    assert!(rms(&stroke, hz, zoom, 52) < 0.27);
                }
            }
        }
    }

    #[test]
    fn low_levels_preserve_slow_curves_and_legacy_response() {
        for i in 0..=100 {
            let s = i as f64 / 100.0;
            let old = s + 0.26 * (1.0 - s) * -(-8.0 * s).exp_m1();
            assert_eq!(
                StrokeStabilizer::radius_ms_for_curve(s, 0),
                MAX_RADIUS_MS * old
            );
            assert_eq!(
                StrokeStabilizer::radius_ms_for_curve(s, StrokeStabilizer::CURVE_VERSION),
                StrokeStabilizer::radius_ms(s)
            );
            assert!(StrokeStabilizer::radius_ms(s) >= MAX_RADIUS_MS * old);
        }
        for hz in [60, 120, 200, 240, 500, 1000] {
            let line = tremor(hz, 1.0, 2.0, true);
            assert!(rms(&line, hz, 1.0, 20) > 0.95 * rms(&line, hz, 1.0, 0));
        }
    }

    #[test]
    fn pressure_and_linear_subdivision_do_not_change_the_centerline() {
        let mut a = StrokeStabilizer::new();
        let mut b = StrokeStabilizer::new();
        let mut start = Point2::ZERO;
        a.start_with_pressure(start, 0.0);
        b.start(start);
        for i in 1..=142 {
            let dt = (4 + i % 11) as f64;
            let end = Point2::new(i as f64 * 2.3, 20.0 * (i as f64 * 0.31).sin());
            a.push_point(end, 0.5, dt);
            b.push_point(start.lerp(end, 0.25), 0.0, dt * 0.25);
            b.push_point(end, 1.0, dt * 0.75);
            start = end;
        }
        for i in 0..=142 {
            for stream in [false, true] {
                assert!(
                    a.fitted_point(i, 154.0, 1.0, stream)
                        .distance(b.fitted_point(2 * i, 154.0, 1.0, stream))
                        < 1e-8
                );
            }
        }
    }

    #[test]
    fn sharp_turns_remain_monotone_and_limited() {
        for dt in [1.0, 4.0, 16.0] {
            let mut stroke = StrokeStabilizer::new();
            stroke.start(Point2::ZERO);
            for i in 1..=500 {
                let t = (i as f64) * dt;
                let corner = 250.0 * dt;
                stroke.push_point(Point2::new(t.min(corner), (t - corner).max(0.0)), 0.5, dt);
            }
            for pct in [4, 20, 52, 100] {
                let radius = StrokeStabilizer::radius_ms(pct as f64 / 100.0);
                let mut prev = Point2::ZERO;
                for i in 0..=500 {
                    let q = stroke.fitted_point(i, radius, 1.0, false);
                    assert!(q.x + 1e-8 >= prev.x && q.y + 1e-8 >= prev.y);
                    assert!(q.distance(stroke.knots[i].pos) <= 6.81);
                    prev = q;
                }
            }
        }
    }

    #[test]
    fn right_angle_has_no_extra_kinks_on_either_side() {
        for hz in [120, 240, 500, 1000] {
            let dt = 1000.0 / hz as f64;
            for speed in [100.0, 400.0, 1000.0] {
                let mut f = StrokeStabilizer::new();
                f.start(Point2::ZERO);
                for i in 1..=2 * hz {
                    let t = i as f64 / hz as f64;
                    let p = Point2::new(speed * t.min(1.0), speed * (t - 1.0).max(0.0));
                    f.push_point(p, 1.0, dt);
                }
                for strength in [0.2, 0.52, 1.0] {
                    let r = StrokeStabilizer::radius_ms(strength);
                    let mut last = Point2::ZERO;
                    let mut angle = 0.0;
                    for i in 1..=2 * hz {
                        let p = f.fitted_point(i, r, 1.0, false);
                        let v = p.sub(last);
                        let next = v.y.atan2(v.x).to_degrees();
                        assert!(
                            next + 0.1 >= angle,
                            "reverse turn at {hz} Hz, {speed} px/s, {strength}, {i}: {angle} -> {next}"
                        );
                        angle = next;
                        last = p;
                    }
                }
            }
        }
    }

    #[test]
    fn both_ends_stay_fixed_even_on_short_flicks_and_reversed_timestamps() {
        let mut f = StrokeStabilizer::new();
        f.start_with_pressure(Point2::ZERO, 0.0);
        assert_eq!(f.fitted_point(0, 240.0, 1.0, false), Point2::ZERO);
        for (i, dt) in [0.0, f64::NAN, -3.0, 0.01, 150.0].into_iter().enumerate() {
            let p = Point2::new(i as f64 * 3.0 + 1.0, i as f64);
            f.push_point(p, 0.72, dt);
            for j in 0..=i + 1 {
                assert!(f.fitted_point(j, 240.0, 1.0, true).is_finite());
            }
            assert_eq!(f.fitted_point(0, 240.0, 1.0, true), Point2::ZERO);
            assert_eq!(f.fitted_point(i + 1, 240.0, 1.0, true), p);
        }
        let mut copy = f.clone();
        f.reset();
        assert_eq!(f.current(), None);
        assert_eq!(copy.current_pressure(), Some(0.72));
        copy.filter(Point2::new(f64::NAN, 1.0), 0.8);
        assert_eq!(copy.current(), Some(Point2::new(13.0, 4.0)));
    }

    #[test]
    fn dense_preview_matches_scalar_fit_with_irregular_packets_and_discarded_prefixes() {
        let mut s = StrokeStabilizer::new();
        s.start(Point2::ZERO);
        for i in 1..=2400 {
            let ms = match i % 5 {
                0 => 0.05,
                1 => 1.0,
                2 => 1.4,
                3 => 0.75,
                _ => 2.0,
            };
            let t = i as f64;
            let point = Point2::new(
                300.0 + t * 0.6 + (t * 0.42).cos(),
                37.0 * (t * 0.015).sin() + 4.0 * (t * 0.34).cos(),
            );
            s.push_point(point, 0.8, ms);
            if i % 83 == 0 || i == 31 || i == 32 {
                for (pct, zoom, stream) in [
                    (0.01, 1.0, false),
                    (0.2, 0.25, false),
                    (0.52, 1.0, false),
                    (1.0, 4.0, true),
                ] {
                    let r = StrokeStabilizer::radius_ms(pct);
                    // Include samples that have fallen outside the last fit window
                    // but have not yet received their final virtual pressure.
                    let first = s.knots.len().saturating_sub(192 + r.ceil() as usize);
                    let tail = s.fitted_tail(first, r, zoom, stream);
                    assert_eq!(tail.len(), s.knots.len() - first);
                    assert!(!tail.is_empty());
                    assert_eq!(tail.last(), Some(&point));
                    for (j, p) in tail.iter().enumerate() {
                        let index = s.knots.len() - tail.len() + j;
                        let direct = s.fitted_point(index, r, zoom, stream);
                        assert!(
                            p.distance(direct) < 1e-7,
                            "{i}, {pct}, {index}: {p:?} vs {direct:?}"
                        );
                    }
                }
                if s.knots.len() > 560 {
                    s.discard_prefix(140);
                }
            }
        }
        assert!(s.fitted_tail(0, 0.0, 1.0, false).is_empty());
        s.reset();
        assert!(s.fitted_tail(0, 240.0, 1.0, true).is_empty());
    }

    #[test]
    fn single_output_api_recovers_after_reset_and_has_bounded_history() {
        let mut f = StrokeStabilizer::new();
        for i in 0..2000 {
            let p = Point2::new(i as f64, 1.0);
            let (q, pressure) = f.filter_with_pressure_and_raw_strength(p, 0.7, 1.0);
            assert!(q.is_finite() && pressure == 0.7);
            assert!(f.knots.len() < 32);
        }
        assert_eq!(f.filter_with_raw_strength(Point2::ZERO, 0.0), Point2::ZERO);
        assert!(f.knots.is_empty());
    }
}
