//! 1:1 布料约束拓扑与机织单元构建器（对齐 `clothTopology.ts`）。

use super::{
    BUTTON_MASS, BUTTON_THICKNESS, COMPRESSION_COMPLIANCE, DEFAULT_SLOT_CLEARANCE,
    DEFAULT_SLOT_HALF, FOLD_STIFFNESS, FOLD_YIELD, MESH_SHARE, NO_VERTEX, SEAM_STIFFNESS,
    SHANK_LENGTH, SUBSTEP_DT,
};
use crate::handref::garment::pattern::{
    ButtonClosure, ClothPattern, ConstraintGroup, HingeConstraint,
};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

// ============================================================================
// 2. 1:1 布料拓扑与机织单元构建器（clothTopology.ts）
// ============================================================================

/// 机织面料的纬向、经向抗拉刚度与剪切模量（牛/米，对应 `garments.ts` `Weave`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaveSpec {
    pub weft: f32,
    pub warp: f32,
    pub shear: f32,
}

/// 1:1 面料物理参数定义（支持机织正交各向异性 `weave` 与针织/沿边拉伸 `stretch_compliance`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothFabricSpec {
    pub density: f32,
    /// 沿边拉伸柔度（米/牛）；当 `weave` 为 `Some` 时忽略沿边拉伸，改用机织三角形单元求解。
    pub stretch_compliance: Option<f32>,
    /// 机织经纬与剪切刚度（存在时启用 `solveWeave`）。
    pub weave: Option<WeaveSpec>,
    /// 经向相对纬向的受压柔度倍率（如西裤精纺羊毛为 `12.5`，普通面料为 `1.0`）。
    pub warp_compression: f32,
    /// 基础受压柔度（默认 `COMPRESSION_COMPLIANCE = 0.40`）。
    pub compression_compliance: f32,
    pub rigidity: f32,
    pub sharpness: f32,
    pub thickness: f32,
    pub friction: f32,
    pub damping: f32,
}

impl Default for ClothFabricSpec {
    fn default() -> Self {
        Self {
            density: 0.13,
            stretch_compliance: None,
            weave: Some(WeaveSpec {
                weft: 900.0,
                warp: 1400.0,
                shear: 85.0,
            }),
            warp_compression: 1.0,
            compression_compliance: COMPRESSION_COMPLIANCE,
            rigidity: 4.5e-5,
            sharpness: 0.72,
            thickness: 0.0012,
            friction: 0.30,
            damping: 1.2,
        }
    }
}

/// 1:1 门襟纽扣扣合与解扣拨开几何对（对应 `placket.ts` `Fastener`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothFastener {
    pub button: u32,
    pub center: u32,
    pub minus: u32,
    pub plus: u32,
    pub below: u32,
    pub above: u32,
    pub button_edge: u32,
    pub eye_edge: u32,
    pub slot_half: f32,
    pub slot_radius: f32,
}

impl ClothFastener {
    #[allow(clippy::too_many_arguments)]
    pub fn standard(
        button: u32,
        center: u32,
        minus: u32,
        plus: u32,
        below: u32,
        above: u32,
        button_edge: u32,
        eye_edge: u32,
    ) -> Self {
        Self {
            button,
            center,
            minus,
            plus,
            below,
            above,
            button_edge,
            eye_edge,
            slot_half: DEFAULT_SLOT_HALF,
            slot_radius: DEFAULT_SLOT_CLEARANCE,
        }
    }

    pub fn to_button_closure(&self, button_index: usize) -> ButtonClosure {
        ButtonClosure {
            button_v: self.button,
            eye_v: self.center,
            left_v: self.minus,
            right_v: self.plus,
            down_v: self.below,
            up_v: self.above,
            slot_half: self.slot_half,
            slot_radius: self.slot_radius,
            button_index,
        }
    }
}

/// 含两侧对角顶点的完整边拓扑（同时服务于沿边拉伸、内阻尼、拖拽张力传递与 Volino 解纠缠）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopologyEdge {
    pub v0: u32,
    pub v1: u32,
    pub opp0: u32,
    pub opp1: u32,
    pub rest_len: f32,
    pub inv_mass0: f32,
    pub inv_mass1: f32,
    pub stiffness: f32,
}

/// 机织正交各向异性三角形单元（对应 `weave.wgsl` `Element`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaveElement {
    pub ids: [u32; 3],
    pub du: [f32; 3],
    pub dv: [f32; 3],
    /// `[alpha_weft, alpha_warp, alpha_shear, alpha_compression]`（基于 `SUBSTEP_DT` 预缩放）。
    pub alpha: [f32; 4],
}

/// 1:1 布料约束拓扑构建输入（对齐 `clothTopology.ts` `ClothPattern` + `ClothSolver.ts` `ClothInput`）。
pub struct ClothTopologyInput<'a> {
    pub index: &'a [u32],
    pub cut_index: &'a [u32],
    pub cut_uv: &'a [[f32; 2]],
    /// 腰头横向收拢倍率（按 `cut_uv` 顶点下标，`1.0` 为不收拢；无需收拢时直接传 `&[]`）。
    pub gather: &'a [f32],
    pub tri_stiffness: &'a [f32],
    pub folds: &'a [(u32, u32, f32)],
    pub cuff: &'a [bool],
    pub pinned: &'a [bool],
    pub fasteners: &'a [ClothFastener],
    pub open_buttons: &'a [u32],
    pub overlap: &'a [u32],
    pub positions: &'a [[f32; 3]],
    pub collar_start: usize,
    pub leash: &'a [f32],
    pub backstop: &'a [f32],
    pub grounded: bool,
    pub fabric: ClothFabricSpec,
}

/// 类型别名，便于外部模块按 `ClothTopologySpec` 引用。
pub type ClothTopologySpec<'a> = ClothTopologyInput<'a>;

/// 1:1 构建完成的布料约束拓扑（可直接初始化 `CpuClothSolver` 与 `UnifiedClothSolver`）。
#[derive(Debug, Clone)]
pub struct BuiltClothTopology {
    pub positions: Vec<[f32; 3]>,
    pub faces: Vec<[u32; 3]>,
    pub inv_mass: Vec<f32>,
    pub pinned: Vec<bool>,
    pub cuff: Vec<bool>,
    pub leash: Vec<f32>,
    pub backstop: Vec<f32>,
    pub collar_start: usize,
    pub grounded: bool,
    pub fabric: ClothFabricSpec,
    pub self_distance: f32,
    pub edges: Vec<TopologyEdge>,
    pub edge_groups: Vec<ConstraintGroup>,
    pub hinges: Vec<HingeConstraint>,
    pub hinge_groups: Vec<ConstraintGroup>,
    pub weave_elements: Vec<WeaveElement>,
    pub weave_groups: Vec<ConstraintGroup>,
    pub fasteners: Vec<ClothFastener>,
    pub open_buttons: Vec<u32>,
    pub overlap: Vec<u32>,
    /// `xyz` 为版型初始三维坐标，`w` 为松弛比（`>= 1`）、叠层门襟标记（`0`）或未扣合纽扣负厚度（`-(BUTTON_THICKNESS + SHANK_LENGTH)`）。
    pub rest_pos: Vec<[f32; 4]>,
}

#[derive(Clone, Copy)]
struct FirstEdgeSeen {
    a: u32,
    b: u32,
    opposite: u32,
    cut_a: u32,
    triangle: usize,
    edge: usize,
}

#[inline]
fn edge_key(a: u32, b: u32) -> u64 {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    ((lo as u64) << 32) | (hi as u64)
}

/// 三角形（首个角下标 `t`）在二维裁片上的面积（对齐 `clothTopology.ts:cutArea`）。
#[inline]
fn cut_area(cut_index: &[u32], cut_uv: &[[f32; 2]], t: usize) -> f32 {
    let a = cut_uv[cut_index[t] as usize];
    let b = cut_uv[cut_index[t + 1] as usize];
    let c = cut_uv[cut_index[t + 2] as usize];
    0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs()
}

/// 与 `bend.wgsl` 100% 同号的有向初始二面角（对齐 `clothTopology.ts:foldAngle`）。
#[inline]
pub fn fold_angle(positions: &[[f32; 3]], a: u32, b: u32, p: u32, r: u32) -> f32 {
    let pa = Vec3::from_array(positions[a as usize]);
    let pb = Vec3::from_array(positions[b as usize]);
    let pp = Vec3::from_array(positions[p as usize]);
    let pr = Vec3::from_array(positions[r as usize]);
    let edge = (pb - pa).normalize_or_zero();
    let first = edge.cross(pp - pa).normalize_or_zero();
    let second = (pr - pa).cross(edge).normalize_or_zero();
    second
        .cross(first)
        .dot(edge)
        .atan2(first.dot(second).clamp(-1.0, 1.0))
}

/// 贪心图着色独立分组（对齐 `clothTopology.ts:independentGroups`）。
/// 固定点不会移动，共用固定点不算冲突；全部顶点均固定的约束排在末尾且不归入任何执行组。
pub fn independent_groups(
    vertices: &[u32],
    arity: usize,
    pinned: &[bool],
) -> (Vec<usize>, Vec<ConstraintGroup>) {
    let mut used = vec![0u128; pinned.len()];
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut idle: Vec<usize> = Vec::new();
    let count = vertices.len() / arity;

    for c in 0..count {
        let slice = &vertices[c * arity..(c + 1) * arity];
        let mut free_buf = [0usize; 4];
        let mut free_len = 0usize;
        for &v in slice {
            let vi = v as usize;
            if vi < pinned.len() && !pinned[vi] {
                free_buf[free_len] = vi;
                free_len += 1;
            }
        }
        if free_len == 0 {
            idle.push(c);
            continue;
        }
        let mut taken = 0u128;
        for &vi in &free_buf[..free_len] {
            taken |= used[vi];
        }
        let group = if taken == u128::MAX {
            127usize
        } else {
            (!taken).trailing_zeros() as usize
        };
        let bit = 1u128 << group;
        for &vi in &free_buf[..free_len] {
            used[vi] |= bit;
        }
        if members.len() <= group {
            members.resize_with(group + 1, Vec::new);
        }
        members[group].push(c);
    }

    let mut start = 0usize;
    let mut groups = Vec::with_capacity(members.len());
    let mut order = Vec::with_capacity(count);
    for bucket in members {
        let len = bucket.len();
        groups.push(ConstraintGroup { start, count: len });
        start += len;
        order.extend(bucket);
    }
    order.extend(idle);
    (order, groups)
}

/// 1:1 构建布料边、铰链、机织三角形单元、逆质量与自碰撞静止参考数据（对齐 `clothTopology.ts` & `ClothSolver.ts`）。
pub fn build_cloth_topology(input: &ClothTopologyInput<'_>) -> BuiltClothTopology {
    assert_eq!(input.index.len() % 3, 0, "三角形 index 长度必须为 3 的倍数");
    assert_eq!(
        input.index.len(),
        input.cut_index.len(),
        "index 与 cut_index 长度必须一致"
    );
    let n = input.positions.len();
    assert_eq!(input.pinned.len(), n, "pinned 长度必须等于顶点数");

    let woven = input.fabric.weave.is_some();
    let warp_compression = if input.fabric.warp_compression > 0.0 {
        input.fabric.warp_compression
    } else {
        1.0
    };

    // 1. 顶点逆质量（翻领双层面料质量加倍，纽扣钉扣点叠加 BUTTON_MASS）
    let mut mass = vec![0.0f32; n];
    let face_count = input.index.len() / 3;
    let mut faces = Vec::with_capacity(face_count);
    for face in 0..face_count {
        let t = face * 3;
        let i0 = input.index[t];
        let i1 = input.index[t + 1];
        let i2 = input.index[t + 2];
        faces.push([i0, i1, i2]);
        let layers = if (i0.max(i1).max(i2) as usize) >= input.collar_start {
            2.0
        } else {
            1.0
        };
        let share =
            (cut_area(input.cut_index, input.cut_uv, t) * input.fabric.density * layers) / 3.0;
        mass[i0 as usize] += share;
        mass[i1 as usize] += share;
        mass[i2 as usize] += share;
    }
    for f in input.fasteners {
        if (f.button as usize) < n {
            mass[f.button as usize] += BUTTON_MASS;
        }
    }
    let inv_mass: Vec<f32> = mass
        .iter()
        .enumerate()
        .map(|(i, &m)| {
            if input.pinned[i] || m <= 1e-12 {
                0.0
            } else {
                1.0 / m
            }
        })
        .collect();

    // 2. 边与内部铰链提取
    let mut pressed: HashMap<u64, f32> = HashMap::with_capacity(input.folds.len());
    for &(a, b, angle) in input.folds {
        pressed.insert(edge_key(a, b), angle);
    }

    let mut first: HashMap<u64, FirstEdgeSeen> = HashMap::with_capacity(face_count * 2);
    let mut raw_pairs: Vec<u32> = Vec::with_capacity(face_count * 4);
    let mut raw_lengths: Vec<f32> = Vec::with_capacity(face_count * 2);
    let mut raw_resistances: Vec<f32> = Vec::with_capacity(face_count * 2);
    let mut raw_opposites: Vec<[u32; 2]> = Vec::with_capacity(face_count * 2);

    let mut raw_hinge_verts: Vec<u32> = Vec::with_capacity(face_count * 6);
    let mut raw_hinges: Vec<HingeConstraint> = Vec::with_capacity(face_count * 2);

    for face in 0..face_count {
        let t = face * 3;
        let tri_stiff = input
            .tri_stiffness
            .get(face)
            .copied()
            .unwrap_or(1.0)
            .max(1e-6);
        for k in 0..3 {
            let i = t + k;
            let j = t + ((k + 1) % 3);
            let a = input.index[i];
            let b = input.index[j];
            let opposite = input.index[t + ((k + 2) % 3)];
            let cut_a = input.cut_index[i] as usize;
            let cut_b = input.cut_index[j] as usize;
            let ga = input.gather.get(cut_a).copied().unwrap_or(1.0);
            let gb = input.gather.get(cut_b).copied().unwrap_or(1.0);
            let du = (input.cut_uv[cut_a][0] - input.cut_uv[cut_b][0]) * ((ga + gb) * 0.5);
            let dv = input.cut_uv[cut_a][1] - input.cut_uv[cut_b][1];
            let length = du.hypot(dv);
            let compression = if (warp_compression - 1.0).abs() <= 1e-6 || length <= 1e-12 {
                1.0
            } else {
                let r = dv / length;
                1.0 + (warp_compression - 1.0) * r * r
            };
            let resistance = tri_stiff / compression;
            let key = edge_key(a, b);
            let Some(seen) = first.get(&key).copied() else {
                let edge_idx = raw_lengths.len();
                first.insert(
                    key,
                    FirstEdgeSeen {
                        a,
                        b,
                        opposite,
                        cut_a: cut_a as u32,
                        triangle: t,
                        edge: edge_idx,
                    },
                );
                raw_pairs.push(a);
                raw_pairs.push(b);
                raw_lengths.push(length);
                raw_resistances.push(resistance);
                raw_opposites.push([opposite, NO_VERTEX]);
                continue;
            };

            let seam = seen.cut_a != cut_b as u32;
            let rest = (raw_lengths[seen.edge] + length) * 0.5;
            raw_lengths[seen.edge] = rest;
            raw_opposites[seen.edge][1] = opposite;
            raw_resistances[seen.edge] = (raw_resistances[seen.edge] + resistance) * 0.5;

            let left = input
                .tri_stiffness
                .get(seen.triangle / 3)
                .copied()
                .unwrap_or(1.0)
                .max(1e-6);
            let right = tri_stiff;
            let area_l = cut_area(input.cut_index, input.cut_uv, seen.triangle);
            let area_r = cut_area(input.cut_index, input.cut_uv, t);
            let lined = if woven {
                let denom = area_l / left + area_r / right;
                if denom > 1e-12 {
                    (area_l + area_r) / denom
                } else {
                    (left + right) * 0.5
                }
            } else {
                (left + right) * 0.5
            };

            let shaped = (seen.a.max(seen.b).max(seen.opposite).max(opposite) as usize)
                >= input.collar_start;
            let fold = pressed.get(&key).copied();
            // JS `fold ? FOLD_STIFFNESS : ...` 中 `fold === 0` 为假值且 `fold !== undefined` 使 `sewn = false`
            let fold_nonzero = matches!(fold, Some(ang) if ang != 0.0);
            let sewn =
                seam && (!woven || (left - right).abs() <= 1e-6) && !shaped && fold.is_none();
            let factor = lined
                * if fold_nonzero {
                    FOLD_STIFFNESS
                } else if sewn {
                    SEAM_STIFFNESS
                } else {
                    1.0
                };
            let compliance_ratio =
                (area_l + area_r) / (3.0 * (rest * rest).max(1e-12) * factor.max(1e-6));
            let yield_mult = lined * if fold_nonzero { FOLD_YIELD } else { 1.0 };
            let rest_angle = if shaped {
                fold_angle(input.positions, seen.a, seen.b, seen.opposite, opposite)
            } else {
                -fold.unwrap_or(0.0)
            };

            raw_hinge_verts.extend_from_slice(&[seen.a, seen.b, seen.opposite, opposite]);
            raw_hinges.push(HingeConstraint {
                e0: seen.a,
                e1: seen.b,
                w0: seen.opposite,
                w1: opposite,
                compliance_ratio,
                yield_mult,
                rest_angle,
            });
        }
    }

    let (edge_order, edge_groups) = independent_groups(&raw_pairs, 2, input.pinned);
    let edges: Vec<TopologyEdge> = edge_order
        .iter()
        .map(|&idx| {
            let v0 = raw_pairs[idx * 2];
            let v1 = raw_pairs[idx * 2 + 1];
            let opp = raw_opposites[idx];
            TopologyEdge {
                v0,
                v1,
                opp0: opp[0],
                opp1: opp[1],
                rest_len: raw_lengths[idx],
                inv_mass0: inv_mass[v0 as usize],
                inv_mass1: inv_mass[v1 as usize],
                stiffness: raw_resistances[idx],
            }
        })
        .collect();

    let (hinge_order, hinge_groups) = independent_groups(&raw_hinge_verts, 4, input.pinned);
    let hinges: Vec<HingeConstraint> = hinge_order.iter().map(|&idx| raw_hinges[idx]).collect();

    // 3. 机织正交各向异性三角形单元（clothTopology.ts:216-235 & ClothSolver.ts:648）
    let (weave_elements, weave_groups) = if let Some(weave) = input.fabric.weave {
        let comp_weave = input.fabric.compression_compliance / (2.0 * 3.0f32.sqrt());
        let (w_order, w_groups) = independent_groups(input.index, 3, input.pinned);
        let mut elems = Vec::with_capacity(w_order.len());
        for &face in &w_order {
            let t = face * 3;
            let ca = input.cut_index[t] as usize;
            let cb = input.cut_index[t + 1] as usize;
            let cc = input.cut_index[t + 2] as usize;
            let ua = input.cut_uv[ca];
            let ub = input.cut_uv[cb];
            let uc = input.cut_uv[cc];
            let u1 = ub[0] - ua[0];
            let v1 = ub[1] - ua[1];
            let u2 = uc[0] - ua[0];
            let v2 = uc[1] - ua[1];
            let det = u1 * v2 - u2 * v1;
            let safe_det = if det.abs() < 1e-12 {
                if det >= 0.0 { 1e-12 } else { -1e-12 }
            } else {
                det
            };
            let scale = 2.0 / (safe_det.abs() * SUBSTEP_DT * SUBSTEP_DT);
            let stiff = input
                .tri_stiffness
                .get(face)
                .copied()
                .unwrap_or(1.0)
                .max(1e-6);
            elems.push(WeaveElement {
                ids: [input.index[t], input.index[t + 1], input.index[t + 2]],
                du: [(v1 - v2) / safe_det, v2 / safe_det, -v1 / safe_det],
                dv: [(u2 - u1) / safe_det, -u2 / safe_det, u1 / safe_det],
                alpha: [
                    scale / weave.weft.max(1e-6),
                    scale / weave.warp.max(1e-6),
                    scale / weave.shear.max(1e-6),
                    scale * comp_weave / stiff,
                ],
            });
        }
        (elems, w_groups)
    } else {
        (Vec::new(), Vec::new())
    };

    // 4. 自碰撞保持间距与版型静止松弛比/叠层标记（ClothSolver.ts:192-193, 571-579）
    let mean_edge = if edges.is_empty() {
        0.01
    } else {
        edges.iter().map(|e| e.rest_len).sum::<f32>() / edges.len() as f32
    };
    let self_distance = (2.0 * input.fabric.thickness).min(MESH_SHARE * mean_edge);

    let rest_pos = build_rest_pos_array(input.positions, &edges, input.overlap, input.open_buttons);

    let leash = if input.leash.len() == n {
        input.leash.to_vec()
    } else {
        vec![0.0; n]
    };
    let backstop = if input.backstop.len() == n {
        input.backstop.to_vec()
    } else {
        vec![100.0; n]
    };
    let cuff = if input.cuff.len() == n {
        input.cuff.to_vec()
    } else {
        vec![false; n]
    };

    BuiltClothTopology {
        positions: input.positions.to_vec(),
        faces,
        inv_mass,
        pinned: input.pinned.to_vec(),
        cuff,
        leash,
        backstop,
        collar_start: input.collar_start,
        grounded: input.grounded,
        fabric: input.fabric,
        self_distance,
        edges,
        edge_groups,
        hinges,
        hinge_groups,
        weave_elements,
        weave_groups,
        fasteners: input.fasteners.to_vec(),
        open_buttons: input.open_buttons.to_vec(),
        overlap: input.overlap.to_vec(),
        rest_pos,
    }
}

pub(crate) fn build_rest_pos_array(
    positions: &[[f32; 3]],
    edges: &[TopologyEdge],
    overlap: &[u32],
    open_buttons: &[u32],
) -> Vec<[f32; 4]> {
    let n = positions.len();
    let mut rest_pos: Vec<[f32; 4]> = positions.iter().map(|&p| [p[0], p[1], p[2], 1.0]).collect();
    for e in edges {
        let a = e.v0 as usize;
        let b = e.v1 as usize;
        if a < n && b < n {
            let d = Vec3::from_array(positions[a]).distance(Vec3::from_array(positions[b]));
            if d > 1e-9 {
                let longer = e.rest_len / d;
                rest_pos[a][3] = rest_pos[a][3].max(longer);
                rest_pos[b][3] = rest_pos[b][3].max(longer);
            }
        }
    }
    for &v in overlap {
        let vi = v as usize;
        if vi < n {
            rest_pos[vi][3] = 0.0;
        }
    }
    let open_h = -(BUTTON_THICKNESS + SHANK_LENGTH);
    for &v in open_buttons {
        let vi = v as usize;
        if vi < n {
            rest_pos[vi][3] = open_h;
        }
    }
    rest_pos
}

/// 从旧版 `ClothPattern` 提取三角形对角顶点与门襟叠层顶点，使既有 `GarmentSession` 同样受益于连续自碰撞。
pub(crate) fn extract_legacy_edges_and_overlap(
    pattern: &ClothPattern,
) -> (Vec<[u32; 3]>, Vec<TopologyEdge>, Vec<u32>) {
    let face_count = pattern.indices.len() / 3;
    let mut faces = Vec::with_capacity(face_count);
    let mut opp_map: HashMap<u64, [u32; 2]> = HashMap::with_capacity(pattern.edges.len());
    for face in 0..face_count {
        let t = face * 3;
        let tri = [
            pattern.indices[t],
            pattern.indices[t + 1],
            pattern.indices[t + 2],
        ];
        faces.push(tri);
        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            let opp = tri[(k + 2) % 3];
            let key = edge_key(a, b);
            opp_map
                .entry(key)
                .and_modify(|slot| {
                    if slot[1] == NO_VERTEX {
                        slot[1] = opp;
                    }
                })
                .or_insert([opp, NO_VERTEX]);
        }
    }
    let edges: Vec<TopologyEdge> = pattern
        .edges
        .iter()
        .map(|e| {
            let opp = opp_map
                .get(&edge_key(e.v0, e.v1))
                .copied()
                .unwrap_or([NO_VERTEX, NO_VERTEX]);
            TopologyEdge {
                v0: e.v0,
                v1: e.v1,
                opp0: opp[0],
                opp1: opp[1],
                rest_len: e.rest_len,
                inv_mass0: e.inv_mass0,
                inv_mass1: e.inv_mass1,
                stiffness: e.stiffness,
            }
        })
        .collect();

    let mut overlap_set: HashSet<u32> = HashSet::new();
    for c in &pattern.all_closures {
        overlap_set.extend([c.button_v, c.eye_v, c.left_v, c.right_v, c.down_v, c.up_v]);
    }
    let mut overlap: Vec<u32> = overlap_set.into_iter().collect();
    overlap.sort_unstable();
    (faces, edges, overlap)
}

