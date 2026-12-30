use glam::{Vec2, Vec3};
use std::f32::consts::{PI as PI_F32, TAU as TAU_F32};

// ============================================================================
// 2. 快速确定性 PRNG 与 BRDF 数学工具
// ============================================================================

#[derive(Clone, Copy)]
pub(super) struct RngState(u32);

impl RngState {
    #[inline]
    pub(super) fn from_pixel(x: u32, y: u32, sample: u32, seed: u32) -> Self {
        let mut s = x
            .wrapping_mul(1_973_593_129)
            .wrapping_add(y.wrapping_mul(927_700_009))
            .wrapping_add(sample.wrapping_mul(266_991_397))
            .wrapping_add(seed.wrapping_mul(747_796_405));
        s = pcg_hash(s);
        Self(s)
    }

    #[inline]
    pub(super) fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let word =
            ((self.0 >> ((self.0 >> 28).wrapping_add(4))) ^ self.0).wrapping_mul(277_803_737);
        (word >> 22) ^ word
    }

    #[inline]
    pub(super) fn next_f32(&mut self) -> f32 {
        // [0, 1) 24-bit uniform float
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
}

#[inline]
pub(super) fn pcg_hash(input: u32) -> u32 {
    let state = input.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28).wrapping_add(4))) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

#[inline]
pub(super) fn build_orthonormal_basis(n: Vec3) -> (Vec3, Vec3) {
    let sign = if n.z >= 0.0 { 1.0 } else { -1.0 };
    let a = -1.0 / (sign + n.z);
    let b = n.x * n.y * a;
    let t = Vec3::new(1.0 + sign * n.x * n.x * a, sign * b, -sign * n.x);
    let bitangent = Vec3::new(b, sign + n.y * n.y * a, -n.y);
    (t, bitangent)
}

#[inline]
pub(super) fn sample_cosine_hemisphere(n: Vec3, u1: f32, u2: f32) -> Vec3 {
    let r = u1.clamp(0.0, 0.999999).sqrt();
    let phi = TAU_F32 * u2;
    let x = r * phi.cos();
    let y = r * phi.sin();
    let z = (1.0 - r * r).max(0.0).sqrt();
    let (t, b) = build_orthonormal_basis(n);
    (t * x + b * y + n * z).normalize_or_zero()
}

#[inline]
pub(super) fn sample_concentric_disk(u1: f32, u2: f32) -> Vec2 {
    let sx = 2.0 * u1 - 1.0;
    let sy = 2.0 * u2 - 1.0;
    if sx == 0.0 && sy == 0.0 {
        return Vec2::ZERO;
    }
    let (r, theta) = if sx.abs() > sy.abs() {
        (sx, (PI_F32 * 0.25) * (sy / sx))
    } else {
        (sy, (PI_F32 * 0.5) - (PI_F32 * 0.25) * (sx / sy))
    };
    Vec2::new(r * theta.cos(), r * theta.sin())
}

#[inline]
pub(super) fn sample_cone_direction(axis: Vec3, angular_radius: f32, u1: f32, u2: f32) -> Vec3 {
    if angular_radius <= 1e-5 {
        return axis;
    }
    let cos_max = angular_radius.cos();
    let cos_theta = 1.0 - u1 * (1.0 - cos_max);
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    let phi = TAU_F32 * u2;
    let (t, b) = build_orthonormal_basis(axis);
    (t * (phi.cos() * sin_theta) + b * (phi.sin() * sin_theta) + axis * cos_theta)
        .normalize_or_zero()
}

#[inline]
pub(super) fn fresnel_schlick(cos_theta: f32, f0: Vec3) -> Vec3 {
    let m = (1.0 - cos_theta.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let m2 = m * m;
    let m5 = m2 * m2 * m;
    f0 + (Vec3::ONE - f0) * m5
}

#[inline]
pub(super) fn fresnel_schlick_scalar(cos_theta: f32, f0: f32) -> f32 {
    let m = (1.0 - cos_theta.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let m2 = m * m;
    f0 + (1.0 - f0) * (m2 * m2 * m)
}

#[inline]
pub(super) fn ggx_d(ndoth: f32, alpha: f32) -> f32 {
    let a2 = (alpha * alpha).max(1e-6);
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    a2 / (PI_F32 * d * d).max(1e-7)
}

#[inline]
pub(super) fn smith_g1_ggx(ndotx: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let ndotx2 = ndotx * ndotx;
    2.0 * ndotx / (ndotx + (a2 + (1.0 - a2) * ndotx2).max(1e-7).sqrt()).max(1e-7)
}

#[inline]
pub(super) fn smith_g_ggx(ndotv: f32, ndotl: f32, alpha: f32) -> f32 {
    smith_g1_ggx(ndotv, alpha) * smith_g1_ggx(ndotl, alpha)
}

/// GGX 微表面法线重要性采样，返回半程向量 `h`。
#[inline]
pub(super) fn sample_ggx_half_vector(n: Vec3, alpha: f32, u1: f32, u2: f32) -> Vec3 {
    let a2 = (alpha * alpha).max(1e-6);
    let u = u1.clamp(1e-6, 0.999999);
    let cos_theta = ((1.0 - u) / (1.0 + (a2 - 1.0) * u)).max(0.0).sqrt();
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    let phi = TAU_F32 * u2;
    let (t, b) = build_orthonormal_basis(n);
    (t * (phi.cos() * sin_theta) + b * (phi.sin() * sin_theta) + n * cos_theta).normalize_or_zero()
}

#[inline]
pub(super) fn clamp_radiance(v: Vec3, max_luma: f32) -> Vec3 {
    if !v.is_finite() {
        return Vec3::ZERO;
    }
    let v = v.max(Vec3::ZERO);
    let peak = v.max_element();
    if peak > max_luma && peak > 0.0 {
        v * (max_luma / peak)
    } else {
        v
    }
}

#[inline]
pub(super) fn luminance(c: Vec3) -> f32 {
    c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722
}

#[inline]
pub(super) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub(super) fn aces_filmic(x: Vec3) -> Vec3 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(Vec3::ZERO, Vec3::ONE)
}

