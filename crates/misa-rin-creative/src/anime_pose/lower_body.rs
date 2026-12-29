//! 为没有原生下身体型键的人偶在加载时补齐双向形态键。
//! 预览、烘焙和 3D 图层共用同一套绑定空间位移，在骨骼蒙皮前应用。
use super::{AnimeBodyMorphSpec, AnimePrimitive, MorphTargetData, SkeletonNode, smoothstep};
use glam::Vec3;

/// 绑定空间中以骨盆为原点。沿大腿向下逐渐减弱，避免最窄档时大腿外侧宽于髋部。
/// 内侧按左右髋关节间距衰减，保持腿间隙，向上在腰线前归零。
fn lateral_offset(p: Vec3, span: f32, thigh: f32, torso: f32) -> f32 {
    let t = smoothstep(-thigh, 0.0, p.y);
    let leg = t * (1.6 - 0.6 * t);
    let waist = smoothstep(0.8 * torso, 0.1 * torso, p.y);
    p.x * smoothstep(0.0, span, p.x.abs()) * leg * waist
}

/// 两条腿分别绕各自的横截面中心收放。中线附近衰减横向位移，避免内侧穿过对侧。
fn radial_offset(p: Vec3, center: Vec3, span: f32) -> Vec3 {
    let x = (p.x.abs() - center.x.abs()) * p.x.signum();
    Vec3::new(
        x * smoothstep(0., span * 0.28, p.x.abs()),
        0.,
        p.z - center.z,
    )
}

fn thigh_offset(p: Vec3, knee: Vec3, hip: Vec3, span: f32) -> Vec3 {
    let t = (p.y - knee.y) / (hip.y - knee.y);
    // 六头身人偶的大腿截面中心在股骨外侧、偏前，靠近膝盖时收回。
    let center = Vec3::new(
        knee.x.abs() + 0.10 * span * smoothstep(0.17, 0.76, t),
        p.y,
        knee.z + 0.18 * span * smoothstep(0., 0.38, t),
    );
    let weight = smoothstep(0., 0.93, t) * smoothstep(1.2, 0.58, t);
    radial_offset(p, center, span) * weight
}

fn calf_offset(p: Vec3, ankle: Vec3, knee: Vec3, span: f32) -> Vec3 {
    let t = ((p.y - ankle.y) / (knee.y - ankle.y)).clamp(0., 1.);
    // 小腿肚偏后，中心线到膝下才明显前移，保留脚踝和膝盖的原始轮廓。
    let mut center = ankle.lerp(knee, t);
    center.z = ankle.z + (knee.z - ankle.z) * t.powi(4);
    let weight = smoothstep(0.06, 0.74, t) * smoothstep(1., 0.63, t);
    radial_offset(p, center, span) * weight
}

struct Shape {
    id: &'static str,
    label_zh: &'static str,
    label_en: &'static str,
    category: &'static str,
    default_value: f32,
    targets: [(&'static str, f32); 2],
}

impl Shape {
    fn spec(&self) -> AnimeBodyMorphSpec {
        AnimeBodyMorphSpec {
            id: self.id.into(),
            label_zh: self.label_zh.into(),
            label_en: self.label_en.into(),
            category: self.category.into(),
            min: -1.0,
            max: 1.0,
            default_value: self.default_value,
            negative_morph: Some(self.targets[0].0.into()),
            positive_morph: Some(self.targets[1].0.into()),
        }
    }

    fn insert_targets(
        &self,
        prim: &mut AnimePrimitive,
        hips: Vec3,
        affected: &[bool],
        offset: &dyn Fn(Vec3) -> Vec3,
    ) -> bool {
        // 排除与腿部等高的手和其他网格，关节附近按蒙皮权重过渡。
        let mut offsets = vec![Vec3::ZERO; prim.positions.len()];
        for (i, (joints, weights)) in prim
            .joints
            .iter()
            .zip(&prim.weights)
            .take(offsets.len())
            .enumerate()
        {
            let influence: f32 = joints
                .iter()
                .zip(weights)
                .filter(|(j, _)| affected.get(**j as usize) == Some(&true))
                .map(|(_, w)| w)
                .sum();
            if influence > 0.0 {
                offsets[i] = influence * offset(prim.positions[i] - hips);
            }
        }
        if offsets.iter().all(|d| d.length_squared() < 1e-12) {
            return false;
        }
        for (key, scale) in self.targets {
            prim.morphs.insert(
                key.into(),
                MorphTargetData {
                    positions: offsets.iter().map(|d| *d * scale).collect(),
                    // BodySurface 会按变形、蒙皮后的三角面统一重算法线和描边。
                    normals: vec![Vec3::ZERO; offsets.len()],
                },
            );
        }
        true
    }
}

pub(super) fn add_morphs(
    primitives: &mut [AnimePrimitive],
    nodes: &[SkeletonNode],
    skin_joints: &[usize],
    specs: &mut Vec<AnimeBodyMorphSpec>,
) {
    let joint = |name: &str| {
        nodes
            .iter()
            .find(|n| n.name == name)
            .map(|n| n.neutral_world_pos)
    };
    let (Some(hips), Some(left), Some(right), Some(knee)) = (
        joint("hips"),
        joint("upperLegL"),
        joint("upperLegR"),
        joint("lowerLegL"),
    ) else {
        return;
    };
    let span = (left.x - right.x).abs();
    if span < 1e-4 || knee.y >= left.y || knee.y >= hips.y {
        return;
    }
    let mut add = |shape: Shape, bones: &[&str], offset: &dyn Fn(Vec3) -> Vec3| {
        if specs.iter().any(|s| s.id == shape.id)
            || primitives.iter().any(|p| {
                shape
                    .targets
                    .iter()
                    .any(|(key, _)| p.morphs.contains_key(*key))
            })
        {
            return;
        }
        let affected: Vec<_> = skin_joints
            .iter()
            .map(|&i| {
                nodes
                    .get(i)
                    .is_some_and(|n| bones.contains(&n.name.as_str()))
            })
            .collect();
        let mut added = false;
        for prim in primitives.iter_mut().filter(|p| !p.is_head) {
            added |= shape.insert_targets(prim, hips, &affected, offset);
        }
        if added {
            specs.push(shape.spec());
        }
    };
    if let Some(chest) = joint("chest").filter(|p| p.y > hips.y) {
        add(
            Shape {
                id: "hip_width",
                label_zh: "臀宽",
                label_en: "Hip Width",
                category: "hips",
                default_value: -0.60,
                targets: [("body_hip_narrow", -0.20), ("body_hip_wide", 0.12)],
            },
            &["hips", "spine", "upperLegL", "upperLegR"],
            &|p| Vec3::X * lateral_offset(p, span, hips.y - knee.y, chest.y - hips.y),
        );
    }
    add(
        Shape {
            id: "thigh_thickness",
            label_zh: "大腿粗细",
            label_en: "Thigh Thickness",
            category: "legs",
            default_value: 0.,
            targets: [("body_thigh_slim", -0.28), ("body_thigh_full", 0.42)],
        },
        &["hips", "upperLegL", "upperLegR", "lowerLegL", "lowerLegR"],
        &|p| thigh_offset(p, knee - hips, left - hips, span),
    );
    if let Some(ankle) = joint("footL").filter(|p| p.y < knee.y) {
        add(
            Shape {
                id: "calf_thickness",
                label_zh: "小腿粗细",
                label_en: "Calf Thickness",
                category: "legs",
                default_value: 0.,
                targets: [("body_calf_slim", -0.20), ("body_calf_full", 0.26)],
            },
            &["upperLegL", "upperLegR", "lowerLegL", "lowerLegR"],
            &|p| calf_offset(p, ankle - hips, knee - hips, span),
        );
    }
}

#[test]
fn width_falls_off_symmetrically_toward_the_waist_knees_and_inner_thighs() {
    let offset = |x, y| lateral_offset(Vec3::new(x, y, 0.0), 0.14, 0.37, 0.28);
    let outer = offset(0.17, 0.0);
    assert_eq!(outer, 0.17);
    assert_eq!(offset(-0.17, 0.0), -outer);
    assert_eq!(offset(0.0, 0.0), 0.0);
    assert_eq!(offset(0.12, 0.23), 0.0);
    assert_eq!(offset(0.12, -0.37), 0.0);
    assert!(offset(0.02, -0.1) < 0.002);
    assert!((0.0..outer).contains(&offset(0.17, -0.2)));
    assert!((0.0..outer).contains(&offset(0.17, 0.12)));
}

#[test]
fn leg_offsets_mirror_each_other_and_leave_joints_in_place() {
    let hip = Vec3::new(0.07, -0.02, 0.0);
    let knee = Vec3::new(0.08, -0.37, -0.02);
    let ankle = Vec3::new(0.06, -0.74, -0.05);
    let thigh = |p| thigh_offset(p, knee, hip, 0.14);
    let calf = |p| calf_offset(p, ankle, knee, 0.14);
    let mirror = Vec3::new(-1., 1., 1.);
    for p in [Vec3::new(0.14, -0.13, 0.05), Vec3::new(0.11, -0.5, 0.02)] {
        let delta = thigh(p) + calf(p);
        assert!(delta.x > 0. && delta.z > 0.);
        assert_eq!(delta.y, 0.);
        assert_eq!(thigh(p * mirror) + calf(p * mirror), delta * mirror);
    }
    for y in [0.1, knee.y, ankle.y] {
        let p = Vec3::new(0.1, y, 0.03);
        assert_eq!(thigh(p), Vec3::ZERO);
        assert_eq!(calf(p), Vec3::ZERO);
    }
}
