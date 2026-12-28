//! 四肢的漫画透视。只改变各骨轴周围的体积，保留 IK / FK 控件所在的关节中心。

use super::{AnimePoseAsset, Mat4, Vec3, smoothstep};

#[derive(Clone, Copy, Default)]
enum Warp {
    #[default]
    None,
    // 沿上、下两段骨轴分别过渡，避免屈肘或屈膝时向另一段的轴线拉扯。
    Segment {
        start: Vec3,
        axis: Vec3,
        project: Vec3,
        gain_start: f32,
        gain_end: f32,
    },
    // 手指共用腕部缩放，握拳时各指之间的相对位置保持不变。
    Extremity {
        pivot: Vec3,
        gain: f32,
    },
}

impl Warp {
    fn segment(start: Vec3, end: Vec3, gain_start: f32, gain_end: f32) -> Self {
        let axis = end - start;
        Self::Segment {
            start,
            axis,
            project: axis / axis.length_squared().max(1e-8),
            gain_start,
            gain_end,
        }
    }

    fn chain(
        [a, b, c]: [Vec3; 3],
        cam_pos: Vec3,
        cam_dir: Vec3,
        fov_deg: f32,
        strength: f32,
    ) -> [Self; 3] {
        let amount = strength * (0.18 + 0.18 * smoothstep(24.0, 72.0, fov_deg));
        let depth = (cam_pos - a).dot(cam_dir);
        // 相对肩或髋的前伸量决定近大远小，骨段朝向镜头时再强调缩短感。
        // 远端只轻收，靠近裁剪平面时淡出，避免极近手指穿透相机。
        let gain = |point: Vec3, segment: Vec3| {
            let reach = (point - a).dot(cam_dir);
            let facing = segment.normalize_or_zero().dot(cam_dir) * reach.signum();
            let relative = reach.abs() / depth.max(0.35);
            let signed = if reach >= 0.0 { 1.0 } else { -0.35 };
            amount
                * signed
                * smoothstep(0.02, 0.34, relative)
                * (0.42 + 0.58 * smoothstep(0.06, 0.86, facing))
                * smoothstep(0.20, 0.48, depth - reach)
        };
        let mid = 0.32 * gain(b, b - a);
        let tip = gain(c, c - b);
        [
            Self::segment(a, b, 0.0, mid),
            Self::segment(b, c, mid, tip * 0.75),
            Self::Extremity {
                pivot: c,
                gain: tip,
            },
        ]
    }

    #[inline]
    fn displacement(self, pos: Vec3) -> Vec3 {
        match self {
            Self::None => Vec3::ZERO,
            Self::Extremity { pivot, gain } => (pos - pivot) * gain,
            Self::Segment {
                start,
                axis,
                project,
                gain_start,
                gain_end,
            } => {
                let offset = pos - start;
                let t = offset.dot(project).clamp(0.0, 1.0);
                let radial = offset - axis * t;
                radial * (gain_start + (gain_end - gain_start) * smoothstep(0.0, 1.0, t))
            }
        }
    }
}

pub(super) struct LimbPerspective {
    // GLB 的 JOINTS_0 索引的是皮肤关节表，和节点数组的顺序无关。
    joints: Vec<Warp>,
}

impl LimbPerspective {
    pub(super) fn new(
        asset: &AnimePoseAsset,
        world_mats: &[Mat4],
        cam_pos: Vec3,
        cam_dir: Vec3,
        fov_deg: f32,
        strength: f32,
    ) -> Self {
        if strength <= 0.0 || asset.skin_joints.is_empty() {
            return Self { joints: Vec::new() };
        }
        let mut nodes = vec![Warp::None; asset.nodes.len()];
        for (chain, emphasis) in [
            (["upperArmL", "lowerArmL", "handL"], 1.0),
            (["upperArmR", "lowerArmR", "handR"], 1.0),
            (["upperLegL", "lowerLegL", "footL"], 0.75),
            (["upperLegR", "lowerLegR", "footR"], 0.75),
        ] {
            let [Some(root), Some(bend), Some(end)] = chain.map(|name| asset.find_node_index(name))
            else {
                continue;
            };
            let points = [root, bend, end].map(|i| world_mats[i].w_axis.truncate());
            [nodes[root], nodes[bend], nodes[end]] = Warp::chain(
                points,
                cam_pos,
                cam_dir,
                fov_deg,
                strength.clamp(0.0, 1.5) * emphasis,
            );
        }
        for &i in &asset.node_order {
            if let Some(p) = asset.nodes[i].parent
                && matches!(nodes[p], Warp::Extremity { .. })
            {
                nodes[i] = nodes[p];
            }
        }
        Self {
            joints: asset.skin_joints.iter().map(|&i| nodes[i]).collect(),
        }
    }

    #[inline]
    pub(super) fn deform(&self, pos: Vec3, joints: [u16; 4], weights: [f32; 4]) -> Vec3 {
        if self.joints.is_empty() {
            return pos;
        }
        let mut delta = Vec3::ZERO;
        for (j, weight) in joints.into_iter().zip(weights) {
            if weight > 0.0
                && let Some(warp) = self.joints.get(j as usize)
            {
                delta += warp.displacement(pos) * weight;
            }
        }
        pos + delta
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARM: [Vec3; 3] = [
        Vec3::ZERO,
        Vec3::new(0.05, 0., 0.22),
        Vec3::new(0., 0., 0.44),
    ];

    #[test]
    fn near_hand_grows_far_hand_recedes_and_lens_is_continuous() {
        let finger = ARM[2] + Vec3::X * 0.10;
        let gain = |distance: f32, fov: f32| {
            let cam = Vec3::Z * distance;
            let hand = Warp::chain(ARM, cam, cam.normalize(), fov, 1.0)[2];
            hand.displacement(finger).x / finger.x
        };
        assert!(gain(1.5, 58.) > 0.20);
        assert!((-0.15..-0.02).contains(&gain(-1.5, 58.)));
        assert!(gain(1.5, 58.) > gain(1.5, 32.));
        assert!((gain(1.5, 46.01) - gain(1.5, 45.99)).abs() < 0.001);
        assert_eq!(gain(0.6, 85.), 0.0);
    }

    #[test]
    fn skin_blending_preserves_joint_centers_and_tapers_the_forearm() {
        let [upper, lower, hand] = Warp::chain(ARM, Vec3::Z * 1.5, Vec3::Z, 60., 1.5);
        let limbs = LimbPerspective {
            joints: vec![upper, lower, hand, Warp::None],
        };
        let mix = |p, i, j| limbs.deform(p, [i, j, 0, 0], [0.4, 0.6, 0., 0.]);
        assert!(mix(ARM[1], 0, 1).distance(ARM[1]) < 1e-6);
        assert!(mix(ARM[2], 1, 2).distance(ARM[2]) < 1e-6);
        let point = |t| ARM[1].lerp(ARM[2], t) + Vec3::Y * 0.03;
        assert_eq!(mix(point(1.), 3, 3), point(1.));
        assert!(mix(point(0.), 0, 1).y < mix(point(0.5), 1, 1).y);
        assert!(mix(point(0.5), 1, 1).y < mix(point(1.), 1, 2).y);
        assert!(mix(point(1.), 1, 2).y < mix(point(1.), 2, 2).y);
    }
}
