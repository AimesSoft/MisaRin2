use crate::bedrock_model::BedrockMesh;
use crate::bedrock_renderer::{TextureView, color_luts};
use glam::{DVec3, Vec2, Vec3};
use std::collections::HashMap;

use super::ALPHA_CUTOUT_THRESHOLD;

// ============================================================================
// 3. 拥有纹理数据与严格最近邻采样
// ============================================================================

#[derive(Clone)]
pub(crate) struct OwnedTexture {
    pub(crate) rgba: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) u_scale: f32,
    pub(crate) v_scale: f32,
}

impl OwnedTexture {
    pub(super) fn from_view(tex: TextureView<'_>, model_tex_w: u32, model_tex_h: u32) -> Self {
        let u_scale = if model_tex_w > 0 {
            tex.width as f32 / model_tex_w as f32
        } else {
            1.0
        };
        let v_scale = if model_tex_h > 0 {
            tex.height as f32 / model_tex_h as f32
        } else {
            1.0
        };
        Self {
            rgba: tex.rgba.to_vec(),
            width: tex.width,
            height: tex.height,
            u_scale,
            v_scale,
        }
    }

    /// 严格最近邻采样（`floor` 索引，严禁双线性插值），返回线性 RGB 与原始 Alpha。
    #[inline]
    fn sample_nearest(&self, u: f32, v: f32) -> (Vec3, u8) {
        let tu = ((u * self.u_scale).floor() as i32).clamp(0, self.width as i32 - 1) as usize;
        let tv = ((v * self.v_scale).floor() as i32).clamp(0, self.height as i32 - 1) as usize;
        let idx = (tv * self.width as usize + tu) * 4;
        let a = self.rgba[idx + 3];
        if a < ALPHA_CUTOUT_THRESHOLD {
            return (Vec3::ZERO, a);
        }
        let s2l = &color_luts().srgb_to_linear;
        let rgb = Vec3::new(
            s2l[self.rgba[idx] as usize],
            s2l[self.rgba[idx + 1] as usize],
            s2l[self.rgba[idx + 2] as usize],
        );
        (rgb, a)
    }
}

// ============================================================================
// 4. 紧凑扁平 SAH BVH + 程序化方块外棱边微倒角
// ============================================================================

#[derive(Clone, Copy)]
pub(crate) struct PtTriangle {
    pub(crate) p0: Vec3,
    pub(crate) e1: Vec3,
    pub(crate) e2: Vec3,
    pub(crate) uv0: Vec2,
    pub(crate) uv1: Vec2,
    pub(crate) uv2: Vec2,
    pub(crate) geo_normal: Vec3,
    /// 对应三条边 (p1-p2 对角 p0, p2-p0 对角 p1, p0-p1 对角 p2) 的外部切向单位向量。
    pub(crate) edge_out: [Vec3; 3],
    /// 对角顶点到对应边的垂直高度（点到边距离 = w_opp * edge_height[k]）。
    pub(crate) edge_height: [f32; 3],
    /// 位掩码：bit0=边(p1,p2)是外棱边，bit1=边(p2,p0)是外棱边，bit2=边(p0,p1)是外棱边。
    pub(crate) bevel_mask: u8,
}

impl PtTriangle {
    #[inline]
    fn bounds(&self) -> (Vec3, Vec3) {
        let p1 = self.p0 + self.e1;
        let p2 = self.p0 + self.e2;
        let bmin = self.p0.min(p1).min(p2);
        let bmax = self.p0.max(p1).max(p2);
        (bmin, bmax)
    }

    #[inline]
    fn centroid(&self) -> Vec3 {
        self.p0 + (self.e1 + self.e2) * (1.0 / 3.0)
    }

    #[inline]
    fn shading_normal(&self, b1: f32, b2: f32, bevel_width: f32, edge_bevel: f32) -> Vec3 {
        if self.bevel_mask == 0 || edge_bevel <= 1e-4 || bevel_width <= 1e-5 {
            return self.geo_normal;
        }
        let w = [1.0 - b1 - b2, b1, b2];
        let mut tilt = Vec3::ZERO;
        for (k, &wk) in w.iter().enumerate() {
            if (self.bevel_mask & (1 << k)) != 0 {
                let h = self.edge_height[k];
                if h > 1e-5 {
                    let effective_w = bevel_width.min(h * 0.28);
                    let dist = wk * h;
                    if dist < effective_w {
                        let t = 1.0 - dist / effective_w;
                        let smooth = t * t * (3.0 - 2.0 * t);
                        tilt += self.edge_out[k] * smooth;
                    }
                }
            }
        }
        if tilt.length_squared() <= 1e-8 {
            return self.geo_normal;
        }
        // 最大约 18° 倒角偏转（tan(18°) ≈ 0.325）
        let max_tilt = 0.325 * edge_bevel;
        let tilt_len = tilt.length();
        if tilt_len > 1.0 {
            tilt /= tilt_len;
        }
        (self.geo_normal + tilt * max_tilt).normalize_or_zero()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BvhNode {
    pub(crate) bmin: Vec3,
    /// 叶节点：三角形起始下标；内部节点：右孩子节点下标（左孩子紧跟当前节点 `idx + 1`）。
    pub(crate) right_or_start: u32,
    pub(crate) bmax: Vec3,
    /// `> 0` 表示叶节点包含的三角形数；`0` 表示内部节点。
    pub(crate) count: u32,
    /// 内部节点分割轴（0=X, 1=Y, 2=Z）。
    pub(crate) axis: u8,
}

pub(crate) struct BvhTree {
    pub(crate) nodes: Vec<BvhNode>,
    pub(crate) triangles: Vec<PtTriangle>,
}

#[derive(Clone, Copy)]
pub(super) struct SurfaceHit {
    pub(super) t: f32,
    pub(super) position: Vec3,
    pub(super) geo_normal: Vec3,
    pub(super) shading_normal: Vec3,
    pub(super) albedo: Vec3,
}

#[inline]
fn quantize_vertex(p: Vec3) -> [i32; 3] {
    [
        (p.x * 1000.0).round() as i32,
        (p.y * 1000.0).round() as i32,
        (p.z * 1000.0).round() as i32,
    ]
}

#[inline]
fn edge_key(a: [i32; 3], b: [i32; 3]) -> ([i32; 3], [i32; 3]) {
    if a <= b { (a, b) } else { (b, a) }
}

impl BvhTree {
    pub(super) fn build(mesh: &BedrockMesh, model_offset: DVec3) -> Self {
        let raw_count = mesh.triangles.len();
        if raw_count == 0 {
            return Self {
                nodes: Vec::new(),
                triangles: Vec::new(),
            };
        }

        // 1. 收集所有有效三角形并索引共享边（用于识别共面内部对角线，避免在方块面中间误加倒角）
        let mut verts: Vec<[Vec3; 3]> = Vec::with_capacity(raw_count);
        let mut normals: Vec<Vec3> = Vec::with_capacity(raw_count);
        let mut uvs: Vec<[Vec2; 3]> = Vec::with_capacity(raw_count);
        let mut edge_coplanar: HashMap<([i32; 3], [i32; 3]), Vec<Vec3>> =
            HashMap::with_capacity(raw_count * 2);

        for tri in &mesh.triangles {
            let p0 = (tri.p0 + model_offset).as_vec3();
            let p1 = (tri.p1 + model_offset).as_vec3();
            let p2 = (tri.p2 + model_offset).as_vec3();
            let e1 = p1 - p0;
            let e2 = p2 - p0;
            let cross = e1.cross(e2);
            if cross.length_squared() <= 1e-12 {
                continue;
            }
            let mut n = tri.normal.as_vec3().normalize_or_zero();
            if n.length_squared() <= 0.5 {
                n = cross.normalize();
            } else if n.dot(cross) < 0.0 {
                // 保持与模型指定法线一致
            }

            let q0 = quantize_vertex(p0);
            let q1 = quantize_vertex(p1);
            let q2 = quantize_vertex(p2);
            for (qa, qb) in [(q1, q2), (q2, q0), (q0, q1)] {
                edge_coplanar.entry(edge_key(qa, qb)).or_default().push(n);
            }

            verts.push([p0, p1, p2]);
            normals.push(n);
            uvs.push([tri.uv0.as_vec2(), tri.uv1.as_vec2(), tri.uv2.as_vec2()]);
        }

        // 2. 构建带外棱边微倒角信息的 PtTriangle
        let mut triangles = Vec::with_capacity(verts.len());
        for i in 0..verts.len() {
            let [p0, p1, p2] = verts[i];
            let n = normals[i];
            let [uv0, uv1, uv2] = uvs[i];
            let centroid = (p0 + p1 + p2) * (1.0 / 3.0);
            let q = [
                quantize_vertex(p0),
                quantize_vertex(p1),
                quantize_vertex(p2),
            ];
            // k=0 对应边 (p1, p2) 对角顶点 p0
            // k=1 对应边 (p2, p0) 对角顶点 p1
            // k=2 对应边 (p0, p1) 对角顶点 p2
            let edges = [
                (p1, p2, p0, q[1], q[2]),
                (p2, p0, p1, q[2], q[0]),
                (p0, p1, p2, q[0], q[1]),
            ];

            let mut edge_out = [Vec3::ZERO; 3];
            let mut edge_height = [0.0f32; 3];
            let mut bevel_mask = 0u8;

            for (k, &(ea, eb, opp, qa, qb)) in edges.iter().enumerate() {
                let ev = eb - ea;
                let elen = ev.length();
                if elen <= 1e-6 {
                    continue;
                }
                let area2 = ev.cross(opp - ea).length();
                edge_height[k] = area2 / elen;

                let mut out_dir = ev.cross(n).normalize_or_zero();
                let mid = (ea + eb) * 0.5;
                if out_dir.dot(mid - centroid) < 0.0 {
                    out_dir = -out_dir;
                }
                edge_out[k] = out_dir;

                // 若同边存在共面邻接三角形（dot > 0.99），则为内部对角线/共面缝，不倒角
                let key = edge_key(qa, qb);
                let coplanar_count = edge_coplanar
                    .get(&key)
                    .map(|ns| ns.iter().filter(|other| other.dot(n) > 0.99).count())
                    .unwrap_or(1);
                if coplanar_count <= 1 {
                    bevel_mask |= 1 << k;
                }
            }

            triangles.push(PtTriangle {
                p0,
                e1: p1 - p0,
                e2: p2 - p0,
                uv0,
                uv1,
                uv2,
                geo_normal: n,
                edge_out,
                edge_height,
                bevel_mask,
            });
        }

        if triangles.is_empty() {
            return Self {
                nodes: Vec::new(),
                triangles,
            };
        }

        let mut nodes = Vec::with_capacity(triangles.len() * 2);
        let total = triangles.len();
        build_bvh_recursive(&mut nodes, &mut triangles, 0, total);
        Self { nodes, triangles }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(super) fn intersect(
        &self,
        origin: Vec3,
        dir: Vec3,
        t_min: f32,
        t_max: f32,
        texture: Option<&OwnedTexture>,
        bevel_width: f32,
        edge_bevel: f32,
    ) -> Option<SurfaceHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = Vec3::new(
            if dir.x.abs() > 1e-12 {
                1.0 / dir.x
            } else {
                f32::copysign(1e12, dir.x)
            },
            if dir.y.abs() > 1e-12 {
                1.0 / dir.y
            } else {
                f32::copysign(1e12, dir.y)
            },
            if dir.z.abs() > 1e-12 {
                1.0 / dir.z
            } else {
                f32::copysign(1e12, dir.z)
            },
        );
        let dir_neg = [dir.x < 0.0, dir.y < 0.0, dir.z < 0.0];

        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;

        let mut best_t = t_max;
        let mut best_hit: Option<(usize, f32, f32, Vec3)> = None;

        while sp > 0 {
            sp -= 1;
            let node_idx = stack[sp] as usize;
            let node = self.nodes[node_idx];
            if !aabb_hit(node.bmin, node.bmax, origin, inv_dir, t_min, best_t) {
                continue;
            }
            if node.count > 0 {
                let start = node.right_or_start as usize;
                let end = start + node.count as usize;
                for tri_idx in start..end {
                    let tri = &self.triangles[tri_idx];
                    if let Some((t, b1, b2)) =
                        moller_trumbore(origin, dir, tri.p0, tri.e1, tri.e2, t_min, best_t)
                    {
                        let albedo = if let Some(tex) = texture {
                            let w0 = 1.0 - b1 - b2;
                            let u = w0 * tri.uv0.x + b1 * tri.uv1.x + b2 * tri.uv2.x;
                            let v = w0 * tri.uv0.y + b1 * tri.uv1.y + b2 * tri.uv2.y;
                            let (rgb, alpha) = tex.sample_nearest(u, v);
                            if alpha < ALPHA_CUTOUT_THRESHOLD {
                                // 外层透明像素：直接穿透继续搜索后面三角形
                                continue;
                            }
                            rgb
                        } else {
                            Vec3::new(0.58, 0.60, 0.64)
                        };
                        best_t = t;
                        best_hit = Some((tri_idx, b1, b2, albedo));
                    }
                }
            } else {
                let left = (node_idx + 1) as u32;
                let right = node.right_or_start;
                if dir_neg[node.axis as usize] {
                    if sp + 2 <= stack.len() {
                        stack[sp] = left;
                        stack[sp + 1] = right;
                        sp += 2;
                    }
                } else if sp + 2 <= stack.len() {
                    stack[sp] = right;
                    stack[sp + 1] = left;
                    sp += 2;
                }
            }
        }

        let (tri_idx, b1, b2, albedo) = best_hit?;
        let tri = &self.triangles[tri_idx];
        let mut geo_n = tri.geo_normal;
        let mut shade_n = tri.shading_normal(b1, b2, bevel_width, edge_bevel);
        if geo_n.dot(dir) > 0.0 {
            geo_n = -geo_n;
            shade_n = -shade_n;
        }
        if shade_n.dot(geo_n) < 0.05 {
            shade_n = geo_n;
        }
        Some(SurfaceHit {
            t: best_t,
            position: origin + dir * best_t,
            geo_normal: geo_n,
            shading_normal: shade_n,
            albedo,
        })
    }

    #[inline]
    pub(super) fn occluded(
        &self,
        origin: Vec3,
        dir: Vec3,
        t_min: f32,
        t_max: f32,
        texture: Option<&OwnedTexture>,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv_dir = Vec3::new(
            if dir.x.abs() > 1e-12 {
                1.0 / dir.x
            } else {
                f32::copysign(1e12, dir.x)
            },
            if dir.y.abs() > 1e-12 {
                1.0 / dir.y
            } else {
                f32::copysign(1e12, dir.y)
            },
            if dir.z.abs() > 1e-12 {
                1.0 / dir.z
            } else {
                f32::copysign(1e12, dir.z)
            },
        );

        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;

        while sp > 0 {
            sp -= 1;
            let node_idx = stack[sp] as usize;
            let node = self.nodes[node_idx];
            if !aabb_hit(node.bmin, node.bmax, origin, inv_dir, t_min, t_max) {
                continue;
            }
            if node.count > 0 {
                let start = node.right_or_start as usize;
                let end = start + node.count as usize;
                for tri in &self.triangles[start..end] {
                    if let Some((_t, b1, b2)) =
                        moller_trumbore(origin, dir, tri.p0, tri.e1, tri.e2, t_min, t_max)
                    {
                        if let Some(tex) = texture {
                            let w0 = 1.0 - b1 - b2;
                            let u = w0 * tri.uv0.x + b1 * tri.uv1.x + b2 * tri.uv2.x;
                            let v = w0 * tri.uv0.y + b1 * tri.uv1.y + b2 * tri.uv2.y;
                            let (_, alpha) = tex.sample_nearest(u, v);
                            if alpha < ALPHA_CUTOUT_THRESHOLD {
                                continue;
                            }
                        }
                        return true;
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.right_or_start;
                stack[sp + 1] = (node_idx + 1) as u32;
                sp += 2;
            }
        }
        false
    }
}

fn build_bvh_recursive(
    nodes: &mut Vec<BvhNode>,
    triangles: &mut [PtTriangle],
    start: usize,
    end: usize,
) -> usize {
    let node_idx = nodes.len();
    let (mut bmin, mut bmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let (mut cmin, mut cmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for tri in &triangles[start..end] {
        let (tmin, tmax) = tri.bounds();
        bmin = bmin.min(tmin);
        bmax = bmax.max(tmax);
        let c = tri.centroid();
        cmin = cmin.min(c);
        cmax = cmax.max(c);
    }

    let count = end - start;
    if count <= 4 {
        nodes.push(BvhNode {
            bmin,
            right_or_start: start as u32,
            bmax,
            count: count as u32,
            axis: 0,
        });
        return node_idx;
    }

    let c_extent = cmax - cmin;
    let axis = if c_extent.x >= c_extent.y && c_extent.x >= c_extent.z {
        0usize
    } else if c_extent.y >= c_extent.z {
        1usize
    } else {
        2usize
    };

    let span = c_extent[axis];
    if span <= 1e-6 {
        nodes.push(BvhNode {
            bmin,
            right_or_start: start as u32,
            bmax,
            count: count as u32,
            axis: axis as u8,
        });
        return node_idx;
    }

    // 8-bucket 简易 SAH 划分，兼顾构建速度与遍历效率
    const BUCKETS: usize = 8;
    let mut bucket_counts = [0usize; BUCKETS];
    let mut bucket_min = [Vec3::splat(f32::INFINITY); BUCKETS];
    let mut bucket_max = [Vec3::splat(f32::NEG_INFINITY); BUCKETS];

    let inv_span = BUCKETS as f32 / span;
    for tri in &triangles[start..end] {
        let c = tri.centroid()[axis];
        let b = (((c - cmin[axis]) * inv_span) as usize).min(BUCKETS - 1);
        bucket_counts[b] += 1;
        let (tmin, tmax) = tri.bounds();
        bucket_min[b] = bucket_min[b].min(tmin);
        bucket_max[b] = bucket_max[b].max(tmax);
    }

    let mut best_cost = f32::INFINITY;
    let mut best_split = BUCKETS / 2;
    for split in 1..BUCKETS {
        let mut l_cnt = 0usize;
        let mut l_min = Vec3::splat(f32::INFINITY);
        let mut l_max = Vec3::splat(f32::NEG_INFINITY);
        for b in 0..split {
            l_cnt += bucket_counts[b];
            l_min = l_min.min(bucket_min[b]);
            l_max = l_max.max(bucket_max[b]);
        }
        let mut r_cnt = 0usize;
        let mut r_min = Vec3::splat(f32::INFINITY);
        let mut r_max = Vec3::splat(f32::NEG_INFINITY);
        for b in split..BUCKETS {
            r_cnt += bucket_counts[b];
            r_min = r_min.min(bucket_min[b]);
            r_max = r_max.max(bucket_max[b]);
        }
        if l_cnt == 0 || r_cnt == 0 {
            continue;
        }
        let cost = l_cnt as f32 * aabb_area(l_min, l_max) + r_cnt as f32 * aabb_area(r_min, r_max);
        if cost < best_cost {
            best_cost = cost;
            best_split = split;
        }
    }

    let split_pos = cmin[axis] + span * (best_split as f32 / BUCKETS as f32);
    let mut mid = start;
    for i in start..end {
        if triangles[i].centroid()[axis] < split_pos {
            triangles.swap(i, mid);
            mid += 1;
        }
    }
    if mid == start || mid == end {
        mid = start + count / 2;
    }

    // 占位内部节点
    nodes.push(BvhNode {
        bmin,
        right_or_start: 0,
        bmax,
        count: 0,
        axis: axis as u8,
    });
    let _left_idx = build_bvh_recursive(nodes, triangles, start, mid);
    let right_idx = build_bvh_recursive(nodes, triangles, mid, end);
    nodes[node_idx].right_or_start = right_idx as u32;
    node_idx
}

#[inline]
fn aabb_area(bmin: Vec3, bmax: Vec3) -> f32 {
    let d = (bmax - bmin).max(Vec3::ZERO);
    2.0 * (d.x * d.y + d.y * d.z + d.z * d.x)
}

#[inline]
fn aabb_hit(bmin: Vec3, bmax: Vec3, origin: Vec3, inv_dir: Vec3, t_min: f32, t_max: f32) -> bool {
    let t0 = (bmin - origin) * inv_dir;
    let t1 = (bmax - origin) * inv_dir;
    let tsmaller = t0.min(t1);
    let tbigger = t0.max(t1);
    let t_enter = t_min.max(tsmaller.x.max(tsmaller.y.max(tsmaller.z)));
    let t_exit = t_max.min(tbigger.x.min(tbigger.y.min(tbigger.z)));
    t_enter <= t_exit
}

#[inline]
fn moller_trumbore(
    origin: Vec3,
    dir: Vec3,
    p0: Vec3,
    e1: Vec3,
    e2: Vec3,
    t_min: f32,
    t_max: f32,
) -> Option<(f32, f32, f32)> {
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - p0;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(qvec) * inv_det;
    if t > t_min && t < t_max {
        Some((t, u, v))
    } else {
        None
    }
}

