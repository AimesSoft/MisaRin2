use std::collections::HashMap;

use glam::{EulerRot, Mat4, Quat, Vec3, Vec4};

use super::lighting::smoothstep;
use super::presets::{AnimeBodyMorphSpec, AnimeBodyShapeParams, AnimeHandPose, find_bone_dof_spec};
use super::{AnimePoseAsset, AnimePrimitive, MorphTargetData, TransformedVert};

pub(super) fn is_body_morph(name: &str) -> bool {
    name.starts_with("body_") || name.starts_with("morph_body_")
}

/// 以原大体型为基准生成第二段形变。直接外推原始位移会让内侧顶点穿过中线。
/// 从原形态键的有效区域估算缩放中心，向胸壁平滑衰减，保留原来的重力校正键。
pub(super) fn add_extended_bust(prim: &mut AnimePrimitive) {
    if prim.morphs.contains_key("body_bust_extended") {
        return;
    }
    let Some(large) = prim.morphs.get("body_bust_large") else {
        return;
    };
    let peak = large
        .positions
        .iter()
        .map(|d| d.length_squared())
        .fold(0., f32::max)
        .sqrt();
    if peak < 1e-5 || large.positions.len() != prim.positions.len() {
        return;
    }
    let samples = prim
        .positions
        .iter()
        .zip(&large.positions)
        .map(|(&p, &d)| (p + d, d.length() / peak));
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for (p, weight) in samples.clone() {
        if weight > 0.12 {
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    // 横向以胸骨为中心，限制前伸幅度，避免侧面被拉长。
    let pivot = lo + (hi - lo) * Vec3::new(0.5, 0.52, 0.16);
    let height = (hi.y - lo.y).max(1e-5);
    let depth = (hi.z - pivot.z).max(1e-5);
    let positions = samples
        .map(|(p, weight)| {
            let rel = p - pivot;
            let mut delta = rel * Vec3::new(0.45, 0.43, 0.29);
            // 上半部逐渐收回到胸廓，前缘只少量下移，保留下缘圆弧。
            let upper = smoothstep(-0.10, 0.48, rel.y / height);
            delta.y -= 0.10 * rel.z.max(0.).powi(2) / depth;
            delta * (1.0 - 0.40 * upper) * smoothstep(0.025, 0.62, weight)
        })
        .collect();
    prim.morphs.insert(
        "body_bust_extended".into(),
        MorphTargetData {
            positions,
            normals: vec![Vec3::ZERO; prim.positions.len()],
        },
    );
}

/// 只缓存体型键覆盖的三角形。UV 拆点在同一位置累加，保持光照连续。
#[derive(Debug, Clone, Default)]
pub(super) struct BodySurface {
    pub(super) triangles: Vec<[usize; 3]>,
    pub(super) vertices: Vec<(usize, usize, f32)>,
}

impl BodySurface {
    pub(super) fn new(
        positions: &[Vec3],
        indices: &[u32],
        morphs: &HashMap<String, MorphTargetData>,
    ) -> Self {
        let mut active = vec![false; positions.len()];
        let mut bust_extent = vec![0.0_f32; positions.len()];
        for (name, morph) in morphs.iter().filter(|(name, _)| is_body_morph(name)) {
            let bust = name.starts_with("body_bust_");
            for (i, delta) in morph.positions.iter().take(positions.len()).enumerate() {
                let r = delta.length_squared();
                active[i] |= r > 1e-12;
                if bust {
                    bust_extent[i] = bust_extent[i].max(r);
                }
            }
        }
        if !active.contains(&true) {
            return Self::default();
        }
        let faces = indices
            .chunks_exact(3)
            .map(|t| [t[0] as usize, t[1] as usize, t[2] as usize])
            .filter(|t| t.iter().all(|&i| i < positions.len()));
        // 多取两环，让细分区边界和原网格共享平滑法线。
        for _ in 0..2 {
            let before = active.clone();
            for face in faces.clone() {
                if face.iter().any(|&i| before[i]) {
                    for i in face {
                        active[i] = true;
                    }
                }
            }
        }
        let mut welded = HashMap::new();
        let mut vertices = Vec::new();
        for (i, p) in positions.iter().enumerate() {
            if active[i] {
                let key = p.to_array().map(f32::to_bits);
                // 腰腹和胸根平滑法线，只按胸部位移保留冠部曲率。
                let blend = 0.8 * (1.0 - smoothstep(0.005, 0.025, bust_extent[i].sqrt()));
                vertices.push((i, *welded.entry(key).or_insert(i), blend));
            }
        }
        let triangles = faces.filter(|t| t.iter().any(|&i| active[i])).collect();
        Self {
            triangles,
            vertices,
        }
    }

    pub(super) fn update(&self, verts: &mut [TransformedVert], outline: &mut [Vec3]) {
        if self.vertices.is_empty() {
            return;
        }
        // 校正键是相对大体型的位移，GLB 法线增量却相对 Basis。
        // 用变形并蒙皮后的三角面重算法线，用 Max 权重减小不规则环线的曲率误差。
        let mut normals = vec![Vec3::ZERO; verts.len()];
        let edge = |a: usize, b: usize| {
            let e = verts[b].world_pos - verts[a].world_pos;
            e / e.length_squared().max(1e-12)
        };
        for &[a, b, c] in &self.triangles {
            let ab = edge(a, b);
            let bc = edge(b, c);
            let ca = edge(c, a);
            normals[a] += ca.cross(ab);
            normals[b] += ab.cross(bc);
            normals[c] += bc.cross(ca);
        }
        // 对每个 UV 岛的拆点汇总，再用相邻顶点平滑四次，减少色阶边界的碎折。
        for pass in 0..=4 {
            if pass > 0 {
                normals.fill(Vec3::ZERO);
                for &[a, b, c] in &self.triangles {
                    normals[a] += verts[b].world_normal + verts[c].world_normal;
                    normals[b] += verts[c].world_normal + verts[a].world_normal;
                    normals[c] += verts[a].world_normal + verts[b].world_normal;
                }
            }
            for &(i, root, _) in &self.vertices {
                if i != root {
                    let n = normals[i];
                    normals[root] += n;
                }
            }
            for &(i, root, blend) in &self.vertices {
                if let Some(n) = normals[root].try_normalize() {
                    let normal = &mut verts[i].world_normal;
                    *normal = if pass == 0 {
                        n
                    } else {
                        normal.lerp(n, blend).normalize_or_zero()
                    };
                }
            }
        }
        if !outline.is_empty() {
            for &(i, _, _) in &self.vertices {
                outline[i] = verts[i].world_normal;
            }
        }
    }

    pub(super) fn update_positions_and_normals(
        &self,
        world_positions: &[Vec3],
        world_normals: &mut [Vec3],
        outline: &mut [Vec3],
    ) {
        if self.vertices.is_empty() {
            return;
        }
        let mut normals = vec![Vec3::ZERO; world_positions.len()];
        let edge = |a: usize, b: usize| {
            let e = world_positions[b] - world_positions[a];
            e / e.length_squared().max(1e-12)
        };
        for &[a, b, c] in &self.triangles {
            let ab = edge(a, b);
            let bc = edge(b, c);
            let ca = edge(c, a);
            normals[a] += ca.cross(ab);
            normals[b] += ab.cross(bc);
            normals[c] += bc.cross(ca);
        }
        for pass in 0..=4 {
            if pass > 0 {
                normals.fill(Vec3::ZERO);
                for &[a, b, c] in &self.triangles {
                    normals[a] += world_normals[b] + world_normals[c];
                    normals[b] += world_normals[c] + world_normals[a];
                    normals[c] += world_normals[a] + world_normals[b];
                }
            }
            for &(i, root, _) in &self.vertices {
                if i != root {
                    let n = normals[i];
                    normals[root] += n;
                }
            }
            for &(i, root, blend) in &self.vertices {
                if let Some(n) = normals[root].try_normalize() {
                    let normal = &mut world_normals[i];
                    *normal = if pass == 0 {
                        n
                    } else {
                        normal.lerp(n, blend).normalize_or_zero()
                    };
                }
            }
        }
        if !outline.is_empty() {
            for &(i, _, _) in &self.vertices {
                outline[i] = world_normals[i];
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DualQuat {
    pub(crate) real: Quat,
    pub(crate) dual: Quat,
}

impl DualQuat {
    #[inline]
    pub(crate) fn from_rigid_mat4(m: Mat4) -> Self {
        let r = Quat::from_mat4(&m).normalize();
        let t = m.w_axis.truncate();
        let qt = Quat::from_xyzw(t.x, t.y, t.z, 0.0);
        let d = (qt * r) * 0.5;
        Self { real: r, dual: d }
    }

    #[inline]
    pub(crate) fn transform_point_and_normal(self, p: Vec3, n: Vec3) -> (Vec3, Vec3) {
        let tq = self.dual * self.real.conjugate();
        let t = Vec3::new(tq.x, tq.y, tq.z) * 2.0;
        let wp = self.real.mul_vec3(p) + t;
        let wn = self.real.mul_vec3(n).normalize_or_zero();
        (wp, wn)
    }
}

#[inline]
pub(crate) fn is_rigid_mat4(m: &Mat4) -> bool {
    let c0 = m.x_axis.truncate();
    let c1 = m.y_axis.truncate();
    let c2 = m.z_axis.truncate();
    let len_ok = (c0.length_squared() - 1.0).abs() < 2e-2
        && (c1.length_squared() - 1.0).abs() < 2e-2
        && (c2.length_squared() - 1.0).abs() < 2e-2;
    let ortho_ok = c0.dot(c1).abs() < 2e-2 && c0.dot(c2).abs() < 2e-2 && c1.dot(c2).abs() < 2e-2;
    let det_ok = c0.cross(c1).dot(c2) > 0.95;
    len_ok && ortho_ok && det_ok
}

#[inline]
pub(crate) fn blend_dual_quats(dqs: &[DualQuat], joints: [u16; 4], weights: [f32; 4]) -> DualQuat {
    let len = dqs.len();
    let mut ref_idx = 0usize;
    let mut max_w = -1.0f32;
    for k in 0..4 {
        let ji = joints[k] as usize;
        if ji < len && weights[k] > max_w {
            max_w = weights[k];
            ref_idx = ji;
        }
    }
    let q_ref = dqs[ref_idx].real;
    let mut r_sum = Vec4::ZERO;
    let mut d_sum = Vec4::ZERO;
    for k in 0..4 {
        let w = weights[k];
        if w <= 1e-6 {
            continue;
        }
        let ji = joints[k] as usize;
        if ji >= len {
            continue;
        }
        let dq = dqs[ji];
        let sign = if dq.real.dot(q_ref) < 0.0 { -1.0 } else { 1.0 };
        let sw = w * sign;
        r_sum += Vec4::from_array(dq.real.to_array()) * sw;
        d_sum += Vec4::from_array(dq.dual.to_array()) * sw;
    }
    let r_len = r_sum.length();
    if r_len < 1e-8 {
        return DualQuat {
            real: Quat::IDENTITY,
            dual: Quat::from_xyzw(0.0, 0.0, 0.0, 0.0),
        };
    }
    let inv = 1.0 / r_len;
    let r_v = r_sum * inv;
    let mut d_v = d_sum * inv;
    // 严格正交化：保证单位对偶四元数性质 real · dual == 0，避免大位移下平移漂移
    d_v -= r_v * r_v.dot(d_v);
    DualQuat {
        real: Quat::from_array(r_v.to_array()),
        dual: Quat::from_array(d_v.to_array()),
    }
}

/// 按骨骼解剖学自由度规格裁剪欧拉角（单位：度），被禁用的轴强制归零
#[inline]
pub fn clamp_anatomical_bone_degs(bone_name: &str, degs: [f32; 3]) -> [f32; 3] {
    if let Some(spec) = find_bone_dof_spec(bone_name) {
        [
            if spec.active_axes[0] {
                degs[0].clamp(spec.min_deg[0], spec.max_deg[0])
            } else {
                0.0
            },
            if spec.active_axes[1] {
                degs[1].clamp(spec.min_deg[1], spec.max_deg[1])
            } else {
                0.0
            },
            if spec.active_axes[2] {
                degs[2].clamp(spec.min_deg[2], spec.max_deg[2])
            } else {
                0.0
            },
        ]
    } else if is_finger_bone(bone_name) {
        [
            degs[0].clamp(-45.0, 65.0),
            degs[1].clamp(-85.0, 85.0),
            degs[2].clamp(-115.0, 115.0),
        ]
    } else {
        degs
    }
}

/// 按人体解剖学关节自由度限制并构造中立系局部旋转：
/// - 肢体关节采用 `XZY`（先 Swing `(rx, rz)`，再绕骨段自身 `-Y` 轴做纯轴向 Twist `ry`）；
///   肘关节严格 1-DOF 屈伸 + 前臂旋前/旋后（禁止侧向折弯与反折），膝关节严格 1-DOF 向后弯曲；
/// - 躯干与头颈采用 `YXZ`（先左右转 Yaw，再俯仰 Pitch，再侧倾 Roll）。
#[inline]
pub fn anatomical_bone_quat(bone_name: &str, degs: [f32; 3]) -> Quat {
    let clamped = clamp_anatomical_bone_degs(bone_name, degs);
    let is_limb = find_bone_dof_spec(bone_name)
        .map(|s| s.is_limb)
        .unwrap_or_else(|| is_finger_bone(bone_name));
    let [rx, ry, rz] = clamped;
    if is_limb {
        Quat::from_euler(
            EulerRot::XZY,
            rx.to_radians(),
            rz.to_radians(),
            ry.to_radians(),
        )
    } else {
        Quat::from_euler(
            EulerRot::YXZ,
            ry.to_radians(),
            rx.to_radians(),
            rz.to_radians(),
        )
    }
}

#[inline]
fn wrap_deg_180(deg: f32) -> f32 {
    let mut d = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if d <= -180.0 {
        d += 360.0;
    }
    d
}

/// 将中立系局部四元数反解为解剖学欧拉角（度）并按关节合法自由度 clamp，与 `anatomical_bone_quat` 严格互逆。
///
/// 同时评估 Cardan 欧拉角的双等价分支（避免 `upperArmL/R` 外展超过 `±90°` 时因 `to_euler` 主值截断而翻折 180°），
/// 并针对肘/膝铰链关节做精确轴投影，兼顾精确往返与外部噪声旋转的最优合法投影。
pub fn quat_to_anatomical_bone_degs(bone_name: &str, q_neutral: Quat) -> [f32; 3] {
    let q = if q_neutral.length_squared() > 1e-10 {
        q_neutral.normalize()
    } else {
        return [0.0, 0.0, 0.0];
    };

    let trimmed = bone_name.trim();
    if matches!(trimmed, "lowerLegL" | "lowerLegR") {
        // 1-DOF X 轴纯屈膝铰链：直接由中立骨段方向 `-Y` 投影提取屈伸角
        let v = q.mul_vec3(Vec3::NEG_Y);
        let rx_deg = (-v.z).atan2(-v.y).to_degrees();
        return clamp_anatomical_bone_degs(trimmed, [rx_deg, 0.0, 0.0]);
    }
    if matches!(trimmed, "lowerArmL" | "lowerArmR") {
        // 2-DOF (X 轴屈肘 + Y 轴旋前/旋后, rz == 0)：先由 `-Y` 投影提取 X 轴屈伸，再分解残余 Y 轴纯扭转
        let v = q.mul_vec3(Vec3::NEG_Y);
        let rx_rad = (-v.z).atan2(-v.y);
        let q_swing_inv = Quat::from_rotation_x(-rx_rad);
        let mut q_twist = (q_swing_inv * q).normalize();
        if q_twist.w < 0.0 {
            q_twist = -q_twist;
        }
        let ry_rad = 2.0 * q_twist.y.atan2(q_twist.w);
        return clamp_anatomical_bone_degs(
            trimmed,
            [rx_rad.to_degrees(), ry_rad.to_degrees(), 0.0],
        );
    }

    let is_limb = find_bone_dof_spec(trimmed)
        .map(|s| s.is_limb)
        .unwrap_or_else(|| is_finger_bone(trimmed));

    let (raw_a, raw_b) = if is_limb {
        // EulerRot::XZY 返回 (rx, rz, ry)
        let (rx, rz, ry) = q.to_euler(EulerRot::XZY);
        let rx_d = rx.to_degrees();
        let ry_d = ry.to_degrees();
        let rz_d = rz.to_degrees();
        let branch1 = [rx_d, ry_d, rz_d];
        let branch2 = [
            wrap_deg_180(rx_d + 180.0),
            wrap_deg_180(ry_d + 180.0),
            wrap_deg_180(180.0 - rz_d),
        ];
        (branch1, branch2)
    } else {
        // EulerRot::YXZ 返回 (ry, rx, rz)
        let (ry, rx, rz) = q.to_euler(EulerRot::YXZ);
        let rx_d = rx.to_degrees();
        let ry_d = ry.to_degrees();
        let rz_d = rz.to_degrees();
        let branch1 = [rx_d, ry_d, rz_d];
        let branch2 = [
            wrap_deg_180(180.0 - rx_d),
            wrap_deg_180(ry_d + 180.0),
            wrap_deg_180(rz_d + 180.0),
        ];
        (branch1, branch2)
    };

    let cand_a = clamp_anatomical_bone_degs(trimmed, raw_a);
    let cand_b = clamp_anatomical_bone_degs(trimmed, raw_b);
    let qa = anatomical_bone_quat(trimmed, cand_a);
    let qb = anatomical_bone_quat(trimmed, cand_b);
    let err_a = q.angle_between(qa);
    let err_b = q.angle_between(qb);
    let clamp_dist = |raw: [f32; 3], cl: [f32; 3]| -> f32 {
        (raw[0] - cl[0]).powi(2) + (raw[1] - cl[1]).powi(2) + (raw[2] - cl[2]).powi(2)
    };
    if err_b + 1e-4 < err_a
        || ((err_b - err_a).abs() <= 1e-4
            && clamp_dist(raw_b, cand_b) + 1e-3 < clamp_dist(raw_a, cand_a))
    {
        cand_b
    } else {
        cand_a
    }
}

#[inline]
pub(super) fn anatomical_joint_quat(bone_name: &str, degs: [f32; 3]) -> Quat {
    anatomical_bone_quat(bone_name, degs)
}

#[inline]
pub(super) fn is_finger_bone(name: &str) -> bool {
    name.starts_with("thumb")
        || name.starts_with("index")
        || name.starts_with("middle")
        || name.starts_with("ring")
        || name.starts_with("pinky")
}

/// 将单手五指参数展开为 15 根指骨的中立解剖系欧拉角（单位：度）
/// 中立系约定（左手掌心朝 -X、右手掌心朝 +X、拇指朝 +Z、四指沿 -Y）：
/// - 四指弯曲：左手绕 -Z（rz < 0），右手绕 +Z（rz > 0）；张开：绕 ±X（-X 朝拇指，+X 朝小指）
/// - 拇指对掌：左手绕 -Y（ry < 0）+ +X + -Z 转向掌心对准食中指，右手镜像
pub(super) fn populate_hand_finger_rotations(
    is_left: bool,
    hand: AnimeHandPose,
    out: &mut HashMap<&'static str, [f32; 3]>,
) {
    let h = hand.clamped();
    let s = if is_left { 1.0f32 } else { -1.0f32 };

    // 1. 大拇指（CMC / MCP / IP）
    let th_curl = h.finger_curls[0];
    let th_opp = h.thumb_oppose;
    let th_spread_adj = (h.spread.max(0.0) * 18.0 + (1.0 - th_opp) * 6.0) * (1.0 - th_opp * 0.78);
    let th1_rx = th_opp * 24.0 - th_spread_adj;
    let th1_ry = -s * (th_opp * 58.0 + th_curl.max(0.0) * 14.0);
    let th1_rz = -s * (th_opp * 16.0 + th_curl * 24.0);
    let th2_rz = -s * (th_curl * 42.0 + th_opp * 10.0);
    let th2_ry = -s * (th_curl.max(0.0) * 14.0);
    let th3_rz = -s * (th_curl * 56.0);

    // 2. 四指（食/中/无名/小指）：MCP 含张开与主弯曲，PIP/DIP 为纯单轴屈伸
    let base_spread_weights = [-0.78f32, -0.15, 0.48, 1.05];
    let finger_names_l: [[&'static str; 3]; 4] = [
        ["index1L", "index2L", "index3L"],
        ["middle1L", "middle2L", "middle3L"],
        ["ring1L", "ring2L", "ring3L"],
        ["pinky1L", "pinky2L", "pinky3L"],
    ];
    let finger_names_r: [[&'static str; 3]; 4] = [
        ["index1R", "index2R", "index3R"],
        ["middle1R", "middle2R", "middle3R"],
        ["ring1R", "ring2R", "ring3R"],
        ["pinky1R", "pinky2R", "pinky3R"],
    ];
    let thumb_names = if is_left {
        ["thumb1L", "thumb2L", "thumb3L"]
    } else {
        ["thumb1R", "thumb2R", "thumb3R"]
    };
    out.insert(thumb_names[0], [th1_rx, th1_ry, th1_rz]);
    out.insert(thumb_names[1], [0.0, th2_ry, th2_rz]);
    out.insert(thumb_names[2], [0.0, 0.0, th3_rz]);

    let fnames = if is_left {
        &finger_names_l
    } else {
        &finger_names_r
    };
    let idx_curl = h.finger_curls[1];
    let mid_curl = h.finger_curls[2];
    let ring_curl = h.finger_curls[3];
    // 剪刀手 V 字自动分叉：食指与中指伸直而无名指弯曲时，中指自动向小指侧展开构成清晰 V 字
    let v_sign_bonus = if idx_curl < 0.2 && mid_curl < 0.2 && ring_curl > 0.55 {
        h.spread.max(0.0) * 12.0
    } else {
        0.0
    };

    for fi in 0..4 {
        let c = h.finger_curls[fi + 1];
        // 弯曲越深，MCP 自然向掌心收拢（减少指缝穿插）
        let spread_damp = 1.0 - c.clamp(0.0, 1.0) * 0.72;
        let mut mcp_rx = base_spread_weights[fi] * h.spread * 16.0 * spread_damp;
        if fi == 1 {
            mcp_rx += v_sign_bonus;
        }
        // 负弯曲仅作用于 MCP 轻微反翘，PIP/DIP 绝不反折
        let mcp_rz = -s * (c * 84.0);
        let pip_rz = -s * (c.max(0.0) * 98.0);
        let dip_rz = -s * (c.max(0.0) * 66.0);
        out.insert(fnames[fi][0], [mcp_rx, 0.0, mcp_rz]);
        out.insert(fnames[fi][1], [0.0, 0.0, pip_rz]);
        out.insert(fnames[fi][2], [0.0, 0.0, dip_rz]);
    }
}

/// 计算双臂相对胸腔的抬举系数（0.0=自然下垂/水平，1.0=高举过头伸懒腰），用于模拟抬臂时胸大肌对乳房的轻微提拉
pub(super) fn compute_upper_arm_lift_factor(
    asset: &AnimePoseAsset,
    world_mats: &[Mat4],
    chest_rotation: Quat,
) -> f32 {
    let mut sum = 0.0f32;
    let mut count = 0u32;
    let pairs = [
        (asset.upper_arm_l_node_index, asset.lower_arm_l_node_index),
        (asset.upper_arm_r_node_index, asset.lower_arm_r_node_index),
    ];
    for (u_opt, l_opt) in pairs {
        if let (Some(ui), Some(li)) = (u_opt, l_opt) {
            let p_sh = world_mats[ui].w_axis.truncate();
            let p_el = world_mats[li].w_axis.truncate();
            let dir = (p_el - p_sh).normalize_or_zero();
            let lift = smoothstep(0.05, 0.85, (chest_rotation.inverse() * dir).y);
            sum += lift;
            count += 1;
        }
    }
    if count > 0 { sum / (count as f32) } else { 0.0 }
}

/// 根据胸围三滑块、胸腔实时世界重力方向与通用体型扩展表，计算各体型 Morph 权重
///
/// 重力物理直觉（水球准静态平衡）：
/// - 将世界重力 `(0, -1, 0)` 变换到胸腔局部坐标系 `g_local = chest_world_quat^-1 * (0, -1, 0)`；
/// - `mass` 按胸围非线性增长（平胸趋近 0，夸张巨乳达到 1.0）；
/// - `down = (-g_local.y)+` 驱动水滴垂直下坠（抬臂时适度提拉减弱）；
/// - `forward = g_local.z+` 驱动俯身前倾悬垂下挂；
/// - `back = (-g_local.z)+` 驱动后仰/仰躺压平与向两侧自然摊开；
/// - `side_l / side_r = ±g_local.x+` 驱动左右侧倾非对称滑移。
pub(crate) fn populate_body_shape_morph_weights(
    shape: &AnimeBodyShapeParams,
    extra_specs: &[AnimeBodyMorphSpec],
    chest_world_quat: Quat,
    arm_lift: f32,
    out: &mut HashMap<String, f32>,
) {
    let s = shape.clamped();
    let lift = arm_lift.clamp(0.0, 1.0);

    // 1. 旧档位仍使用原形态键，超过 1 时在原最大档上连续叠加扩展键。
    if s.bust_size < -1e-4 {
        out.insert(
            "body_bust_small".to_string(),
            (-s.bust_size).clamp(0.0, 1.0),
        );
    } else if s.bust_size > 1e-4 {
        out.insert("body_bust_large".to_string(), s.bust_size.min(1.0));
        if s.bust_size > 1.0 {
            out.insert("body_bust_extended".to_string(), s.bust_size - 1.0);
        }
    }

    // 2. 水球重力响应（体积质量非线性因子 × 用户重力/柔软度滑块）
    //    平胸 (-1.0) -> mass ≈ 0.0；标准 (0.0) -> ~0.27；丰满 (0.5) -> ~0.60；夸张巨乳 (1.0) -> 1.0
    let mass = ((s.bust_size + 0.90) / 1.90).clamp(0.0, 1.0).powf(1.80);
    let grav_strength = mass * s.bust_gravity;

    if grav_strength > 1e-4 {
        let g_local = chest_world_quat
            .inverse()
            .mul_vec3(Vec3::NEG_Y)
            .normalize_or_zero();

        // 方向校正键共享同一个大体型基准，归一化后总权重不超过 grav_strength。
        let raw_down = (-g_local.y).clamp(0.0, 1.0) * (1.0 - lift * 0.40);
        let raw_forward = g_local.z.clamp(0.0, 1.0);
        let raw_back = (-g_local.z).clamp(0.0, 1.0) * (1.0 + lift * 0.65);
        let raw_side_l = g_local.x.clamp(0.0, 1.0);
        let raw_side_r = (-g_local.x).clamp(0.0, 1.0);

        let sum_raw = raw_down + raw_forward + raw_back + raw_side_l + raw_side_r;
        let norm = if sum_raw > 1.0 { 1.0 / sum_raw } else { 1.0 };

        let w_down = raw_down * norm * grav_strength;
        let w_forward = raw_forward * norm * grav_strength;
        let w_back = raw_back * norm * grav_strength;
        let w_side_l = raw_side_l * norm * grav_strength;
        let w_side_r = raw_side_r * norm * grav_strength;

        if w_down > 1e-4 {
            out.insert("body_bust_gravity_down".to_string(), w_down);
        }
        if w_forward > 1e-4 {
            out.insert("body_bust_gravity_forward".to_string(), w_forward);
        }
        if w_back > 1e-4 {
            out.insert("body_bust_gravity_back".to_string(), w_back);
        }
        if w_side_l > 1e-4 {
            out.insert("body_bust_gravity_side_l".to_string(), w_side_l);
        }
        if w_side_r > 1e-4 {
            out.insert("body_bust_gravity_side_r".to_string(), w_side_r);
        }
    }

    // 3. 聚拢 / 外扩调节（按胸围体量自适应缩放避免平胸出现无意义拉扯）
    let shape_scale = ((s.bust_size + 0.85) / 1.85).clamp(0.0, 1.0).powf(0.85);
    let eff_cleavage = s.bust_cleavage * shape_scale;
    if eff_cleavage > 1e-4 {
        out.insert("body_bust_gather".to_string(), eff_cleavage);
    } else if eff_cleavage < -1e-4 {
        out.insert("body_bust_spread".to_string(), -eff_cleavage);
    }

    // 4. 通用扩展体型 Morph 覆盖表（支持 meta.json 声明的双向规格或直接指定 GLB morph 键名）
    for (id, &val) in &s.morph_overrides {
        if val.abs() <= 1e-4 {
            continue;
        }
        if let Some(spec) = extra_specs.iter().find(|sp| &sp.id == id) {
            let clamped = val.clamp(spec.min, spec.max);
            if clamped < 0.0 {
                if let Some(ref nk) = spec.negative_morph {
                    *out.entry(nk.clone()).or_insert(0.0) += -clamped;
                }
            } else if clamped > 0.0 {
                if let Some(ref pk) = spec.positive_morph {
                    *out.entry(pk.clone()).or_insert(0.0) += clamped;
                }
            }
        } else {
            *out.entry(id.clone()).or_insert(0.0) += val;
        }
    }
}
