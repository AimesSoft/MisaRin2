//! 画布人头和骨骼人偶共用的视角形变。局部坐标以头半径为单位，+Z 朝前，+Y 朝上。

use std::collections::HashMap;
use glam::{Mat3, Vec3};

use crate::anime_pose::smoothstep;

/// 6×7 视角网格坐标（与 `algorithms.js` 及 `anime_female_6head.glb` 完全一致）
const GRID_PITCHES: [f32; 6] = [38.0, 22.0, 0.0, -18.0, -36.0, -52.0];
const GRID_YAWS: [f32; 7] = [90.0, 60.0, 30.0, 0.0, -30.0, -60.0, -90.0];

const CLASSIC_RBF_ANCHORS: &[(&str, f32, f32)] = &[
    ("vd_yaw_45_l", -45.0, 0.0),
    ("vd_yaw_45_r", 45.0, 0.0),
    ("vd_yaw_90_l", -90.0, 0.0),
    ("vd_yaw_90_r", 90.0, 0.0),
    ("vd_pitch_up_45", 0.0, 45.0),
    ("vd_pitch_down_45", 0.0, -45.0),
    ("vd_diag_up_l", -45.0, 38.0),
    ("vd_diag_up_r", 45.0, 38.0),
    ("vd_diag_down_l", -45.0, -38.0),
    ("vd_diag_down_r", 45.0, -38.0),
];

fn evaluate_classic_rbf_weights(
    yaw_deg: f32,
    pitch_deg: f32,
    sigma_deg: f32,
    strength: f32,
    out: &mut HashMap<String, f32>,
) {
    let back_fade = 1.0 - smoothstep(105.0, 145.0, yaw_deg.abs());
    if back_fade <= 1e-5 {
        return;
    }
    let eval_yaw = yaw_deg.clamp(-90.0, 90.0);
    let support_r = (sigma_deg * 1.65).max(46.0);
    let wendland = |dist: f32| -> f32 {
        let u = dist / support_r;
        let core = if u < 1.0 {
            (1.0 - u).powi(4) * (4.0 * u + 1.0)
        } else {
            0.0
        };
        core + 1e-4 * (-(dist * dist) / (2.0 * 48.0 * 48.0)).exp()
    };

    let d0 = (eval_yaw * eval_yaw + (pitch_deg * 1.15).powi(2)).sqrt();
    let mut sum = wendland(d0);
    let mut raws = Vec::with_capacity(CLASSIC_RBF_ANCHORS.len());
    for &(name, ay, ap) in CLASSIC_RBF_ANCHORS {
        let dy = eval_yaw - ay;
        let dp = (pitch_deg - ap) * 1.15;
        let w = wendland((dy * dy + dp * dp).sqrt());
        raws.push((name, w));
        sum += w;
    }
    let scale = (strength * back_fade) / sum.max(1e-6);
    for (name, w) in raws {
        if w * scale > 1e-4 {
            out.insert(name.to_string(), w * scale);
        }
    }
}

fn evaluate_anime_feature_weights(
    yaw_deg: f32,
    strength: f32,
    eye_counter_persp: f32,
    mouth_shift: f32,
    out: &mut HashMap<String, f32>,
) {
    let abs_yaw = yaw_deg.abs();
    let back_fade = 1.0 - smoothstep(105.0, 145.0, abs_yaw);
    if back_fade <= 1e-5 {
        return;
    }
    let eff = strength * back_fade;
    let eye_bell =
        (smoothstep(14.0, 44.0, abs_yaw) * (1.0 - smoothstep(66.0, 90.0, abs_yaw))).clamp(0.0, 1.0);
    let mouth_bell = (smoothstep(24.0, 62.0, abs_yaw) * (1.0 - smoothstep(82.0, 108.0, abs_yaw)))
        .clamp(0.0, 1.0);
    if yaw_deg > 0.0 {
        out.insert("vd_eye_far_r".into(), eye_bell * eye_counter_persp * eff);
        out.insert("vd_mouth_shift_r".into(), mouth_bell * mouth_shift * eff);
    } else if yaw_deg < 0.0 {
        out.insert("vd_eye_far_l".into(), eye_bell * eye_counter_persp * eff);
        out.insert("vd_mouth_shift_l".into(), mouth_bell * mouth_shift * eff);
    }
}

/// 非等距 Hermite 插值。相邻两段共用同一条割线作为切线，扫过手雕格点时
/// 形变速度连续，避免逐格缓入缓出造成的停顿。边界切线为零，与钳位区衔接。
fn axis_weights<const N: usize>(axis: &[f32; N], value: f32) -> [f32; N] {
    let mut w = [0.; N];
    let i = axis.partition_point(|&a| a > value).clamp(1, N - 1) - 1;
    let span = axis[i] - axis[i + 1];
    let t = ((axis[i] - value) / span).clamp(0., 1.);
    w[i + 1] = t * t * (3. - 2. * t);
    w[i] = 1. - w[i + 1];
    // 略收紧切线，限制高反差相邻格（眼睑、唇线附近）的过冲。
    let slope = 0.8 * span * t * (1. - t);
    if i > 0 {
        let d = slope * (1. - t) / (axis[i - 1] - axis[i + 1]);
        w[i - 1] -= d;
        w[i + 1] += d;
    }
    if i + 2 < N {
        let d = slope * t / (axis[i] - axis[i + 2]);
        w[i] += d;
        w[i + 2] -= d;
    }
    w
}

fn grid_weights(yaw: f32, pitch: f32, strength: f32, out: &mut HashMap<String, f32>) {
    let rows = axis_weights(&GRID_PITCHES, pitch);
    let cols = axis_weights(&GRID_YAWS, yaw);
    for (r, wr) in rows.into_iter().enumerate() {
        for (c, wc) in cols.into_iter().enumerate() {
            let w = strength * wr * wc;
            // 正脸 r3_c4 是 Basis，其他格是相对于它的增量，不能重新归一化。
            if (r, c) != (2, 3) && w.abs() > 1e-5 {
                out.insert(format!("vd_g_r{}_c{}", r + 1, c + 1), w);
            }
        }
    }
}

/// 每帧每个头只求一次角度和造型系数。正偏航时相机在 +X，正俯仰表示仰视。
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FaceWarp {
    pub active: bool,
    side: f32,
    gain: f32,
    turn: f32,
    three_quarter: f32,
    profile: f32,
    pitch: f32,
    high: f32,
    low: f32,
    eye_x: f32,
    eye_y: f32,
    nose_y: f32,
    mouth_y: f32,
}

impl FaceWarp {
    pub fn build(
        camera: Vec3,
        guides: [f32; 4],
        strength: f32,
        use_grid: bool,
        weights: &mut HashMap<String, f32>,
    ) -> Self {
        if strength <= 1e-5 || !camera.is_finite() || camera.length_squared() < 1e-8 {
            return Self::default();
        }
        let yaw = camera.x.atan2(camera.z).to_degrees();
        let pitch = (-camera.y).atan2(camera.x.hypot(camera.z)).to_degrees();
        let angle = yaw.abs();
        // 正上/下方偏航角无定义。逐渐退出视角键，避免穿过头顶时左右突换。
        let fade = (1. - smoothstep(54., 88., pitch.abs())) * (1. - smoothstep(98., 136., angle));
        let gain = strength * fade;
        if gain <= 1e-5 {
            return Self::default();
        }
        if !use_grid {
            evaluate_classic_rbf_weights(yaw, pitch, 32., gain, weights);
            evaluate_anime_feature_weights(yaw, gain, 0.25, 0.85, weights);
            return Self::default();
        }
        // 手雕格点包含眼窝、口腔和面部轮廓，高强度主要交给连续的局部修形。
        grid_weights(yaw, pitch, fade * (strength.min(1.) + 0.2 * (strength - 1.).max(0.)), weights);
        let [_, eye, nose_y, mouth_y] = guides;
        let turn = smoothstep(0., 78., angle);
        let high = smoothstep(0., 50., -pitch);
        let low = smoothstep(0., 40., pitch);
        Self {
            active: turn + high + low > 1e-5,
            side: yaw.signum(),
            gain,
            turn,
            three_quarter: smoothstep(4., 46., angle) * (1. - smoothstep(48., 78., angle)),
            profile: smoothstep(42., 86., angle),
            pitch: low - high,
            high, low, eye_x: 0.39, eye_y: eye + 0.04, nose_y, mouth_y,
        }
    }

    /// 同一连续空间变形作用于皮肤、眉睫、眼球和口腔。按位置混合而非按网格分件，
    /// 既保留 UV 接缝，也避免旧版独立侧嘴键与手雕嘴唇叠加产生折面。
    #[inline]
    pub fn point(&self, p: Vec3) -> Vec3 {
        if !self.active || p.z < 0.04 || p.y < -1.24 || p.y > 0.72 {
            return p;
        }
        // 将镜头一侧统一放在正半轴，左右复用完全相同的笔触。
        let x = self.side * p.x;
        let ax = x.abs();
        let front = smoothstep(0.04, 0.50, p.z)
            * smoothstep(-1.24, -0.94, p.y) * smoothstep(0.72, 0.36, p.y);
        let mut d = Vec3::ZERO;
        let dy = p.y - self.eye_y;
        let dx = ax - self.eye_x;
        let eye = smoothstep(0.42, 0.13, dx.abs()) * smoothstep(0.34, 0.115, dy.abs())
            * smoothstep(0.025, 0.18, ax);
        if eye > 0. {
            // 用眼眶整体的剪切补偿投影缩短。侧到一定角度后远眼自然消失，近眼仍留出眼裂。
            let far = smoothstep(0., -0.16, x);
            let near = 1. - far;
            let open = self.three_quarter * far;
            let wrap = self.profile * near;
            let rotation = open * 0.21 + wrap * 0.14;
            d.x += eye * (0.027 * open + 0.014 * wrap
                + dx * (near * self.three_quarter * 0.09 + x.signum() * self.high * 0.08));
            d.z += eye * (rotation * (self.eye_x - ax) * (near - far)
                + 0.09 * self.pitch * dy);
            d.y += eye * (dy * (0.12 * self.pitch.abs() + 0.075 * self.three_quarter)
                - self.pitch * 0.022);
        }

        // 3/4 将唇弓移向可见侧；正侧以口角为轴转出口线，同时留出鼻尖和下巴的剪影。
        let lip = smoothstep(0.40, 0.10, ax) * smoothstep(0.23, 0.075, (p.y - self.mouth_y).abs());
        let swing = self.profile + self.three_quarter * 0.58;
        d.x += lip * swing * 0.048;
        d.z -= lip * swing * (0.14 * x + 0.009);
        let nose = smoothstep(0.25, 0., ax) * smoothstep(0.26, 0.025, (p.y - self.nose_y).abs());
        d.z -= nose * (0.034 * self.three_quarter + 0.041 * self.low + 0.018 * self.high);

        // 俯视收窄下颌、展开颧弓；仰视压住鼻底，给唇线和下巴留空间。
        let jaw = smoothstep(self.nose_y + 0.07, self.mouth_y - 0.18, p.y);
        let cheek = smoothstep(0.31, 0., (p.y - self.nose_y).abs()) * smoothstep(0.12, 0.6, ax);
        d.x += x * (cheek * (0.045 * self.three_quarter + 0.052 * self.high)
            - jaw * (0.14 * self.high + 0.055 * self.three_quarter + 0.035 * self.low));
        d.y += jaw * (0.046 * self.high - 0.053 * self.low);
        d.z += jaw * (0.025 * self.turn + 0.022 * self.low);
        d.x *= self.side;
        p + d * (front * self.gain)
    }
}

/// 在头部局部坐标中同步变换着色法线与平滑描边法线。
#[inline]
pub(crate) fn normal_matrix(p: Vec3, warped: Vec3, warp: impl Fn(Vec3) -> Vec3) -> Mat3 {
    const EPS: f32 = 0.003;
    let jac = Mat3::from_cols(
        (warp(p + Vec3::X * EPS) - warped) / EPS,
        (warp(p + Vec3::Y * EPS) - warped) / EPS,
        (warp(p + Vec3::Z * EPS) - warped) / EPS,
    );
    if jac.determinant().abs() > 1e-4 { jac.inverse().transpose() } else { Mat3::IDENTITY }
}
