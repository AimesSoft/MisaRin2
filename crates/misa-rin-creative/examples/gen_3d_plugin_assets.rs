//! Asset generator for MisaRin2 3D plugins:
//! 1. High-precision 2048x2048 UV-baked facial structure lines + CSP-style planar color guides
//!    for `anime-head-3d`.
//! 2. High-res supersampled & beautified 256x256 PNG icons for `anime-pose-3d` and `anime-head-3d`.

use std::fs;
use std::path::PathBuf;

use glam::{Vec2, Vec3};
use image::{ImageBuffer, Rgba};
use misa_rin_creative::anime_pose::{
    AnimeLightingPreset, AnimePoseAsset, AnimePoseRenderParams, AnimeRenderMode,
    render_anime_pose_rgba,
};
use misa_rin_creative::scene3d::{
    Scene3dAsset, Scene3dCamera, Scene3dGuideMode, Scene3dRenderParams, Scene3dShadingMode,
    render_scene3d_frame,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

/// Minimal glTF geometry extractor for UV baking of anime_female_head.glb
fn load_head_mesh_for_uv_bake(glb: &[u8]) -> (Vec<Vec3>, Vec<Vec3>, Vec<Vec2>, Vec<u32>) {
    assert!(&glb[0..4] == b"glTF");
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let gltf: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
    let bin_off = 20 + json_len + 8;
    let bin = &glb[bin_off..];

    let read_f32s = |acc_idx: usize, comps: usize| -> Vec<f32> {
        let acc = &gltf["accessors"][acc_idx];
        let bv = &gltf["bufferViews"][acc["bufferView"].as_u64().unwrap() as usize];
        let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize
            + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let count = acc["count"].as_u64().unwrap() as usize;
        let stride = bv["byteStride"].as_u64().unwrap_or((comps * 4) as u64) as usize;
        let mut out = Vec::with_capacity(count * comps);
        for i in 0..count {
            let base = off + i * stride;
            for c in 0..comps {
                let b = base + c * 4;
                out.push(f32::from_le_bytes(bin[b..b + 4].try_into().unwrap()));
            }
        }
        out
    };

    let read_indices = |acc_idx: usize| -> Vec<u32> {
        let acc = &gltf["accessors"][acc_idx];
        let bv = &gltf["bufferViews"][acc["bufferView"].as_u64().unwrap() as usize];
        let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize
            + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let count = acc["count"].as_u64().unwrap() as usize;
        let ctype = acc["componentType"].as_u64().unwrap();
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let v = match ctype {
                5123 => {
                    u16::from_le_bytes(bin[off + i * 2..off + i * 2 + 2].try_into().unwrap()) as u32
                }
                5125 => u32::from_le_bytes(bin[off + i * 4..off + i * 4 + 4].try_into().unwrap()),
                _ => panic!("unsupported index component type"),
            };
            out.push(v);
        }
        out
    };

    let prim = &gltf["meshes"][0]["primitives"][0];
    let pos_raw = read_f32s(prim["attributes"]["POSITION"].as_u64().unwrap() as usize, 3);
    let nrm_raw = read_f32s(prim["attributes"]["NORMAL"].as_u64().unwrap() as usize, 3);
    let uv_raw = read_f32s(
        prim["attributes"]["TEXCOORD_0"].as_u64().unwrap() as usize,
        2,
    );
    let indices = read_indices(prim["indices"].as_u64().unwrap() as usize);

    let positions = pos_raw
        .chunks_exact(3)
        .map(|c| Vec3::new(c[0], c[1], c[2]))
        .collect();
    let normals = nrm_raw
        .chunks_exact(3)
        .map(|c| Vec3::new(c[0], c[1], c[2]).normalize_or_zero())
        .collect();
    let uvs = uv_raw
        .chunks_exact(2)
        .map(|c| Vec2::new(c[0], c[1]))
        .collect();
    (positions, normals, uvs, indices)
}

fn alpha_over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let sa = src[3] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 1e-6 {
        return [0, 0, 0, 0];
    }
    let blend = |sc: u8, dc: u8| -> u8 {
        let v = (sc as f32 * sa + dc as f32 * da * (1.0 - sa)) / oa;
        v.clamp(0.0, 255.0).round() as u8
    };
    [
        blend(src[0], dst[0]),
        blend(src[1], dst[1]),
        blend(src[2], dst[2]),
        (oa * 255.0).clamp(0.0, 255.0).round() as u8,
    ]
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn line_alpha(dist: f32, half_width: f32, aa: f32) -> f32 {
    1.0 - smoothstep(half_width, half_width + aa, dist.abs())
}

/// Classify a normalized 3D head point & normal into CSP 5.2 / Asaro-style planar face regions.
fn classify_face_plane(p: Vec3, n: Vec3, guide_ys: [f32; 4]) -> (u8, [u8; 4]) {
    let [y_brow, y_eye, y_nose, y_mouth] = guide_ys;
    let ax = p.x.abs();
    let is_front = p.z > 0.08 && n.z > 0.12;

    // Neck region
    if p.y < -0.96 || (p.y < -0.82 && p.z < 0.15) {
        return (1, [142, 166, 198, 120]);
    }
    // Back of cranium
    if p.z < -0.18 {
        return (2, [132, 152, 188, 92]);
    }
    // Ears (lateral protrusions)
    if ax > 0.68 && p.y > y_mouth - 0.05 && p.y < y_brow + 0.12 && p.z.abs() < 0.30 {
        return (3, [238, 178, 134, 155]);
    }
    // Top of cranium / hairline dome
    if p.y > 0.42 || n.y > 0.68 {
        return (4, [158, 196, 232, 118]);
    }
    // Chin underside / jawline underplane
    if n.y < -0.45 && p.y < y_mouth {
        return (5, [104, 136, 178, 165]);
    }
    // Front face planes
    if is_front {
        // Forehead center vs temple side
        if p.y > y_brow + 0.02 {
            if ax < 0.36 && n.z > 0.58 {
                return (6, [130, 206, 235, 142]); // Forehead front plane
            }
            return (7, [104, 166, 224, 142]); // Temple / lateral forehead
        }
        // Nose bridge & tip
        if ax < 0.115 && p.y <= y_brow + 0.02 && p.y >= y_nose - 0.05 && p.z > 0.56 {
            if ax < 0.052 && n.z > 0.65 {
                return (8, [252, 222, 132, 172]); // Nose bridge top
            }
            return (9, [246, 168, 118, 168]); // Nose side / alar
        }
        // Eye socket (orbital concavity)
        let eye_dx = (ax - 0.285) / 0.185;
        let eye_dy = (p.y - (y_eye + 0.015)) / 0.135;
        if eye_dx * eye_dx + eye_dy * eye_dy < 1.0 && p.z > 0.38 {
            return (10, [172, 150, 235, 162]); // Orbital socket
        }
        // Cheekbone / zygomatic highlight plane vs side cheek (masseter)
        if p.y >= y_nose - 0.08 && p.y <= y_eye - 0.02 {
            if ax > 0.44 || n.x.abs() > 0.56 {
                return (11, [118, 158, 212, 155]); // Lateral cheek / side plane
            }
            return (12, [248, 186, 156, 152]); // Front cheek / zygoma
        }
        // Mouth / philtrum cylinder
        if p.y < y_nose - 0.05 && p.y > y_mouth - 0.14 && ax < 0.28 && p.z > 0.42 {
            return (13, [248, 208, 146, 158]); // Muzzle / mouth cylinder
        }
        // Chin front
        if p.y <= y_mouth - 0.14 && ax < 0.24 && p.z > 0.35 {
            return (14, [142, 214, 186, 160]); // Chin plane
        }
        // Lower cheek / jaw
        if n.x.abs() > 0.52 || ax > 0.42 {
            return (11, [118, 158, 212, 155]); // Side jaw plane
        }
        return (15, [242, 176, 174, 140]); // Mid-lower front cheek
    }

    // Side cranium / lateral plane
    (16, [120, 154, 204, 128])
}

fn eval_structure_line_pixel(p: Vec3, _n: Vec3, guide_ys: [f32; 4]) -> [u8; 4] {
    let [y_brow, y_eye, y_nose, y_mouth] = guide_ys;
    let ax = p.x.abs();
    let mut out = [0u8; 4];

    // 1. Soft cranial latitude/longitude grid on upper & back head
    if p.y > -0.78 {
        let theta = p.x.atan2(p.z); // -pi..pi
        let phi = (p.y / p.length().max(1e-4)).clamp(-1.0, 1.0).asin();
        let lon_step = std::f32::consts::FRAC_PI_6; // every 30 deg
        let lon_dist = ((theta / lon_step).fract().abs() - 0.5).abs() * 2.0;
        let lon_d = (1.0 - lon_dist) * (lon_step * 0.5) * (p.x * p.x + p.z * p.z).sqrt();
        let lat_step = std::f32::consts::FRAC_PI_6;
        let lat_dist = ((phi / lat_step).fract().abs() - 0.5).abs() * 2.0;
        let lat_d = (1.0 - lat_dist) * (lat_step * 0.5);
        let grid_a = line_alpha(lon_d, 0.0038, 0.004).max(line_alpha(lat_d, 0.0038, 0.004)) * 0.24;
        if grid_a > 0.01 {
            out = alpha_over(out, [115, 165, 220, (grid_a * 255.0) as u8]);
        }
    }

    // 2. Main center meridian (bright cyan-blue, full front & back cranium)
    if p.y > -0.95 {
        let a = line_alpha(p.x, 0.0055, 0.0055);
        if a > 0.01 {
            let alpha = if p.z > 0.0 { 235.0 } else { 155.0 } * a;
            out = alpha_over(out, [42, 168, 245, alpha as u8]);
        }
    }

    // 3. Horizontal facial proportion lines (brow, eye, nose, mouth, hairline, chin)
    if p.z > -0.25 {
        let h_lines: [(f32, [u8; 3], f32, f32); 5] = [
            (0.38, [120, 195, 245], 0.0048, 0.72),    // Hairline arc
            (y_brow, [70, 185, 235], 0.0055, 0.88),   // Brow line
            (y_eye, [242, 98, 138], 0.0062, 0.96),    // Eye line (key accent)
            (y_nose, [245, 168, 72], 0.0052, 0.86),   // Nose base
            (y_mouth, [238, 128, 102], 0.0050, 0.84), // Mouth line
        ];
        for (ly, rgb, hw, strength) in h_lines {
            let fade = smoothstep(-0.22, 0.15, p.z);
            let a = line_alpha(p.y - ly, hw, 0.005) * fade * strength;
            if a > 0.01 {
                out = alpha_over(out, [rgb[0], rgb[1], rgb[2], (a * 255.0) as u8]);
            }
        }
    }

    // 4. Front-to-side face plane divider (clean geometric temple-to-jaw curve, no normal wobble)
    if p.z > -0.02 && p.y > -0.86 && p.y < 0.44 {
        // Taper gracefully from temple (0.56) through cheekbone (0.54) toward jaw (0.40)
        let jaw_t = smoothstep(y_eye, -0.84, p.y);
        let plane_x = 0.54 - jaw_t * 0.16;
        let a = line_alpha(ax - plane_x, 0.0048, 0.005) * 0.72;
        if a > 0.01 {
            out = alpha_over(out, [68, 128, 238, (a * 255.0) as u8]);
        }
    }

    // 5. Pupil vertical guides & orbital ellipse rings
    if p.z > 0.30 {
        if p.y > y_mouth - 0.08 && p.y < y_brow + 0.18 {
            let pupil_a = line_alpha(ax - 0.285, 0.0042, 0.0045) * 0.58;
            if pupil_a > 0.01 {
                out = alpha_over(out, [92, 198, 224, (pupil_a * 255.0) as u8]);
            }
        }
        // Orbital ring
        let ex = (ax - 0.285) / 0.175;
        let ey = (p.y - (y_eye + 0.01)) / 0.115;
        let er = (ex * ex + ey * ey).sqrt();
        let orb_a = line_alpha(er - 1.0, 0.032, 0.035) * 0.72;
        if orb_a > 0.01 {
            out = alpha_over(out, [145, 118, 238, (orb_a * 255.0) as u8]);
        }
        // Nose keystone lines
        if p.y <= y_brow + 0.02 && p.y >= y_nose - 0.02 {
            let t = ((y_brow - p.y) / (y_brow - y_nose).max(0.05)).clamp(0.0, 1.0);
            let target_x = 0.042 + t * 0.055;
            let nose_a = line_alpha(ax - target_x, 0.0040, 0.0045) * 0.72;
            if nose_a > 0.01 {
                out = alpha_over(out, [242, 168, 78, (nose_a * 255.0) as u8]);
            }
        }
    }

    // 6. Jawline / underside turn accent
    if p.y < y_mouth - 0.06 && p.y > -0.94 && p.z > 0.05 {
        let chin_y = -0.82 + ax * ax * 0.45;
        let jaw_a = line_alpha(p.y - chin_y, 0.0046, 0.005) * 0.62;
        if jaw_a > 0.01 {
            out = alpha_over(out, [58, 132, 212, (jaw_a * 255.0) as u8]);
        }
    }

    out
}

fn dilate_rgba(buf: &mut [u8], mask: &[u8], w: usize, h: usize, iters: usize) {
    let mut cur_mask = mask.to_vec();
    for _ in 0..iters {
        let prev = buf.to_vec();
        let prev_mask = cur_mask.clone();
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                if prev_mask[idx] != 0 {
                    continue;
                }
                let mut r = 0u32;
                let mut g = 0u32;
                let mut b = 0u32;
                let mut a = 0u32;
                let mut cnt = 0u32;
                for dy in -1i32..=1 {
                    let ny = y as i32 + dy;
                    if ny < 0 || ny >= h as i32 {
                        continue;
                    }
                    for dx in -1i32..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = x as i32 + dx;
                        if nx < 0 || nx >= w as i32 {
                            continue;
                        }
                        let nidx = ny as usize * w + nx as usize;
                        if prev_mask[nidx] != 0 {
                            let p = nidx * 4;
                            r += prev[p] as u32;
                            g += prev[p + 1] as u32;
                            b += prev[p + 2] as u32;
                            a += prev[p + 3] as u32;
                            cnt += 1;
                        }
                    }
                }
                if cnt > 0 {
                    let p = idx * 4;
                    buf[p] = (r / cnt) as u8;
                    buf[p + 1] = (g / cnt) as u8;
                    buf[p + 2] = (b / cnt) as u8;
                    buf[p + 3] = (a / cnt) as u8;
                    cur_mask[idx] = 1;
                }
            }
        }
    }
}

fn bake_head_guide_textures(
    head_glb: &[u8],
    head_radius: f32,
    guide_ys: [f32; 4],
    out_dir: &PathBuf,
) {
    let (positions, normals, uvs, indices) = load_head_mesh_for_uv_bake(head_glb);
    let size = 2048usize;
    let mut lines_rgba = vec![0u8; size * size * 4];
    let mut planes_rgba = vec![0u8; size * size * 4];
    let mut region_ids = vec![0u8; size * size];
    let mut uv_mask = vec![0u8; size * size];

    let inv_r = 1.0 / head_radius.max(1e-4);

    for tri in indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;

        let uv0 = uvs[i0] * size as f32;
        let uv1 = uvs[i1] * size as f32;
        let uv2 = uvs[i2] * size as f32;

        let min_x = uv0.x.min(uv1.x).min(uv2.x).floor().max(0.0) as usize;
        let max_x = uv0.x.max(uv1.x).max(uv2.x).ceil().min((size - 1) as f32) as usize;
        let min_y = uv0.y.min(uv1.y).min(uv2.y).floor().max(0.0) as usize;
        let max_y = uv0.y.max(uv1.y).max(uv2.y).ceil().min((size - 1) as f32) as usize;

        let edge =
            |a: Vec2, b: Vec2, c: Vec2| (c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x);
        let area = edge(uv0, uv1, uv2);
        if area.abs() < 1e-6 {
            continue;
        }
        let inv_area = 1.0 / area;

        let p0 = positions[i0] * inv_r;
        let p1 = positions[i1] * inv_r;
        let p2 = positions[i2] * inv_r;
        let n0 = normals[i0];
        let n1 = normals[i1];
        let n2 = normals[i2];

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = edge(uv1, uv2, q) * inv_area;
                let w1 = edge(uv2, uv0, q) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let p = p0 * w0 + p1 * w1 + p2 * w2;
                let n = (n0 * w0 + n1 * w1 + n2 * w2).normalize_or_zero();

                let idx = y * size + x;
                uv_mask[idx] = 1;

                let lcol = eval_structure_line_pixel(p, n, guide_ys);
                let o = idx * 4;
                lines_rgba[o..o + 4].copy_from_slice(&lcol);

                let (rid, pcol) = classify_face_plane(p, n, guide_ys);
                region_ids[idx] = rid;
                planes_rgba[o..o + 4].copy_from_slice(&pcol);
            }
        }
    }

    // Crisp anti-aliased border accent between adjacent planar color regions
    let orig_regions = region_ids.clone();
    for y in 1..size - 1 {
        for x in 1..size - 1 {
            let idx = y * size + x;
            let r = orig_regions[idx];
            if r == 0 {
                continue;
            }
            let diff = (orig_regions[idx - 1] != 0 && orig_regions[idx - 1] != r)
                || (orig_regions[idx + 1] != 0 && orig_regions[idx + 1] != r)
                || (orig_regions[idx - size] != 0 && orig_regions[idx - size] != r)
                || (orig_regions[idx + size] != 0 && orig_regions[idx + size] != r);
            if diff {
                let o = idx * 4;
                let cur = [
                    planes_rgba[o],
                    planes_rgba[o + 1],
                    planes_rgba[o + 2],
                    planes_rgba[o + 3],
                ];
                let edged = alpha_over(cur, [255, 255, 255, 165]);
                planes_rgba[o..o + 4].copy_from_slice(&edged);
            }
        }
    }

    dilate_rgba(&mut lines_rgba, &uv_mask, size, size, 3);
    dilate_rgba(&mut planes_rgba, &uv_mask, size, size, 3);

    fs::create_dir_all(out_dir).unwrap();
    let lines_img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_raw(size as u32, size as u32, lines_rgba).unwrap();
    lines_img
        .save(out_dir.join("face_structure_lines.png"))
        .unwrap();

    let planes_img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_raw(size as u32, size as u32, planes_rgba).unwrap();
    planes_img
        .save(out_dir.join("face_planes_color.png"))
        .unwrap();
    println!(
        "Baked 2048x2048 face guide textures into {}",
        out_dir.display()
    );
}

fn rounded_rect_sdf(x: f32, y: f32, half: f32, r: f32) -> f32 {
    let qx = x.abs() - (half - r);
    let qy = y.abs() - (half - r);
    let out = Vec2::new(qx.max(0.0), qy.max(0.0)).length();
    let inside = qx.max(qy).min(0.0);
    out + inside - r
}

fn sample_rgba_bilinear(src: &[u8], w: usize, h: usize, u: f32, v: f32) -> [f32; 4] {
    if u < 0.0 || v < 0.0 || u >= (w - 1) as f32 || v >= (h - 1) as f32 {
        return [0.0; 4];
    }
    let x0 = u.floor() as usize;
    let y0 = v.floor() as usize;
    let fx = u - x0 as f32;
    let fy = v - y0 as f32;
    let get = |x: usize, y: usize| -> [f32; 4] {
        let i = (y * w + x) * 4;
        [
            src[i] as f32,
            src[i + 1] as f32,
            src[i + 2] as f32,
            src[i + 3] as f32,
        ]
    };
    let c00 = get(x0, y0);
    let c10 = get(x0 + 1, y0);
    let c01 = get(x0, y0 + 1);
    let c11 = get(x0 + 1, y0 + 1);
    let mut out = [0.0; 4];
    for k in 0..4 {
        let a = c00[k] * (1.0 - fx) + c10[k] * fx;
        let b = c01[k] * (1.0 - fx) + c11[k] * fx;
        out[k] = a * (1.0 - fy) + b * fy;
    }
    out
}

fn compose_beautified_icon(
    fg_rgba: &[u8],
    fg_w: usize,
    fg_h: usize,
    bg_top: [f32; 3],
    bg_bottom: [f32; 3],
    glow1: ([f32; 2], f32, [f32; 3], f32),
    glow2: ([f32; 2], f32, [f32; 3], f32),
    ring_color: [f32; 3],
    fg_scale: f32,
    fg_offset_x: f32,
    fg_offset_y: f32,
    add_badge_brush: bool,
) -> ImageBuffer<Rgba<u8>, Vec<u8>> {
    let size = 256usize;
    let half = size as f32 * 0.5;
    let radius = 56.0f32;
    let mut out = vec![0u8; size * size * 4];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let nx = fx / size as f32;
            let ny = fy / size as f32;
            let sdf = rounded_rect_sdf(fx - half, fy - half, half - 2.0, radius);
            let card_alpha = (1.0 - smoothstep(-0.75, 0.75, sdf)).clamp(0.0, 1.0);
            if card_alpha <= 1e-4 {
                continue;
            }

            // Diagonal gradient base
            let grad_t = (ny * 0.78 + nx * 0.22).clamp(0.0, 1.0);
            let mut r = bg_top[0] * (1.0 - grad_t) + bg_bottom[0] * grad_t;
            let mut g = bg_top[1] * (1.0 - grad_t) + bg_bottom[1] * grad_t;
            let mut b = bg_top[2] * (1.0 - grad_t) + bg_bottom[2] * grad_t;

            // Studio bokeh glow 1 & 2
            for (center, rad, col, strength) in [glow1, glow2] {
                let d = ((nx - center[0]).powi(2) + (ny - center[1]).powi(2)).sqrt() / rad;
                let w = (1.0 - smoothstep(0.0, 1.0, d)).powf(1.6) * strength;
                r += col[0] * w;
                g += col[1] * w;
                b += col[2] * w;
            }

            // Subtle decorative studio halo ring behind figure
            let ring_d = (((nx - 0.50).powi(2) + (ny - 0.48).powi(2)).sqrt() - 0.34).abs();
            let ring_w = (1.0 - smoothstep(0.004, 0.012, ring_d)) * 0.24;
            r = r * (1.0 - ring_w) + ring_color[0] * ring_w;
            g = g * (1.0 - ring_w) + ring_color[1] * ring_w;
            b = b * (1.0 - ring_w) + ring_color[2] * ring_w;

            // Soft drop shadow behind figure
            let map_uv = |px: f32, py: f32| -> (f32, f32) {
                let u = ((px - half) / fg_scale + fg_w as f32 * 0.5) - fg_offset_x;
                let v = ((py - half) / fg_scale + fg_h as f32 * 0.5) - fg_offset_y;
                (u, v)
            };
            let (su, sv) = map_uv(fx - 4.0, fy - 7.0);
            let sh = sample_rgba_bilinear(fg_rgba, fg_w, fg_h, su, sv);
            let sh_a = (sh[3] / 255.0) * 0.28;
            r *= 1.0 - sh_a;
            g *= 1.0 - sh_a;
            b *= 1.0 - sh_a;

            // Main supersampled 3D figure foreground
            let (fu, fv) = map_uv(fx, fy);
            let fg = sample_rgba_bilinear(fg_rgba, fg_w, fg_h, fu, fv);
            // Soft bottom mist fade for torso-cropped portraits so edges blend seamlessly
            let bottom_fade = if !add_badge_brush {
                1.0 - smoothstep(0.76, 0.98, ny) * 0.85
            } else {
                1.0 - smoothstep(0.84, 1.00, ny) * 0.45
            };
            let fa = (fg[3] / 255.0).clamp(0.0, 1.0) * bottom_fade;
            if fa > 1e-4 {
                // Slight vibrancy boost for small-size icon readability
                let fr = (fg[0] * 1.04).min(255.0);
                let fg_c = (fg[1] * 1.03).min(255.0);
                let fb = (fg[2] * 1.04).min(255.0);
                r = r * (1.0 - fa) + fr * fa;
                g = g * (1.0 - fa) + fg_c * fa;
                b = b * (1.0 - fa) + fb * fa;
            }

            // Bottom subtle vignette for clean depth
            let vig = smoothstep(0.68, 1.02, ny) * 0.18;
            r *= 1.0 - vig;
            g *= 1.0 - vig;
            b *= 1.0 - vig;

            // Optional crisp paint-stroke badge in bottom-right corner for 3D Head Paint icon
            if add_badge_brush {
                let bx = nx - 0.78;
                let by = ny - 0.78;
                let bd = (bx * bx + by * by).sqrt();
                let pill_a = 1.0 - smoothstep(0.135, 0.148, bd);
                if pill_a > 0.01 {
                    let br = 36.0 + (1.0 - ny) * 35.0;
                    let bg = 165.0 + nx * 50.0;
                    let bb = 248.0;
                    r = r * (1.0 - pill_a) + br * pill_a;
                    g = g * (1.0 - pill_a) + bg * pill_a;
                    b = b * (1.0 - pill_a) + bb * pill_a;
                    // Draw crisp white stylus nib diagonal inside circle
                    let rot_x = bx * 0.707 - by * 0.707;
                    let rot_y = bx * 0.707 + by * 0.707;
                    let stem = rot_x.abs() < 0.022 && rot_y > -0.055 && rot_y < 0.042;
                    let tip =
                        rot_y >= 0.042 && rot_y < 0.075 && rot_x.abs() < (0.075 - rot_y) * 0.68;
                    if stem || tip {
                        r = 255.0;
                        g = 255.0;
                        b = 255.0;
                    }
                }
            }

            // Crisp glass top/inner border highlight
            let border =
                (1.0 - smoothstep(0.0, 2.2, (sdf + 2.2).abs())) * (0.28 + (1.0 - ny) * 0.28);
            r = r * (1.0 - border) + 255.0 * border;
            g = g * (1.0 - border) + 255.0 * border;
            b = b * (1.0 - border) + 255.0 * border;

            let o = (y * size + x) * 4;
            out[o] = r.clamp(0.0, 255.0) as u8;
            out[o + 1] = g.clamp(0.0, 255.0) as u8;
            out[o + 2] = b.clamp(0.0, 255.0) as u8;
            out[o + 3] = (card_alpha * 255.0).clamp(0.0, 255.0) as u8;
        }
    }
    ImageBuffer::from_raw(size as u32, size as u32, out).unwrap()
}

fn main() {
    let root = repo_root();
    let plugin_repo = std::env::var("MISARIN_PLUGIN_REPO")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("../misarin2_plugin"));
    let pose_dir = plugin_repo.join("plugins/anime-pose-3d");
    let head_dir = plugin_repo.join("plugins/anime-head-3d");

    // 1. Bake 2048x2048 high-precision UV facial guides for anime-head-3d
    let head_glb = fs::read(head_dir.join("assets/anime_female_head.glb")).unwrap();
    let head_meta_bytes = fs::read(head_dir.join("assets/anime_female_head_meta.json")).unwrap();
    let head_meta_json: serde_json::Value = serde_json::from_slice(&head_meta_bytes).unwrap();
    let head_radius = head_meta_json["head_radius"].as_f64().unwrap() as f32;
    let ys_arr = head_meta_json["face_guide_norm_ys"].as_array().unwrap();
    let guide_ys = [
        ys_arr[0].as_f64().unwrap() as f32,
        ys_arr[1].as_f64().unwrap() as f32,
        ys_arr[2].as_f64().unwrap() as f32,
        ys_arr[3].as_f64().unwrap() as f32,
    ];
    bake_head_guide_textures(
        &head_glb,
        head_radius,
        guide_ys,
        &head_dir.join("assets/guides"),
    );

    // 2. Render & beautify anime-pose-3d icon.png (full graceful 3/4 upper-body mannequin portrait)
    let pose_glb = fs::read(pose_dir.join("assets/anime_female_6head.glb")).unwrap();
    let pose_meta = fs::read(pose_dir.join("assets/anime_female_6head_meta.json")).unwrap();
    let pose_asset = AnimePoseAsset::from_glb_bytes(&pose_glb, Some(&pose_meta)).unwrap();
    let mut pose_params = AnimePoseRenderParams::default();
    pose_params.pose_id = "fashion_hip".to_string();
    pose_params.yaw_deg = 24.0;
    pose_params.pitch_deg = -4.0;
    pose_params.base_distance = 2.18;
    pose_params.target_y = 1.29;
    pose_params.zoom = 1.56;
    pose_params.fov_deg = 30.0;
    pose_params.render_mode = AnimeRenderMode::Cel;
    pose_params.lighting_preset = AnimeLightingPreset::Studio;
    pose_params.ambient_strength = 0.56;
    pose_params.rim_strength = 0.58;
    pose_params.show_outline = true;
    pose_params.outline_width = 1.8;
    pose_params.show_body_guides = true;
    pose_params.transparent_bg = true;
    pose_params.supersample_2x = true;

    let pose_rgba = render_anime_pose_rgba(&pose_asset, &pose_params, 512, 512);
    let pose_icon = compose_beautified_icon(
        &pose_rgba,
        512,
        512,
        [44.0, 50.0, 96.0],                                // deep twilight indigo
        [24.0, 28.0, 56.0],                                // rich midnight navy
        ([0.78, 0.22], 0.58, [255.0, 188.0, 134.0], 0.56), // warm studio key glow
        ([0.20, 0.80], 0.64, [132.0, 156.0, 255.0], 0.45), // cool rim glow
        [192.0, 210.0, 255.0],
        0.52,
        0.0,
        4.0,
        false,
    );
    pose_icon.save(pose_dir.join("icon.png")).unwrap();
    println!("Saved beautified {}", pose_dir.join("icon.png").display());

    // 3. Render & beautify anime-head-3d icon.png (3/4 head close-up with crisp UV guides + stylus badge)
    let mut head_asset = Scene3dAsset::from_glb_bytes(&head_glb, Some(&head_meta_bytes)).unwrap();
    head_asset
        .load_guide_textures_from_dir(&head_dir.join("assets"))
        .unwrap();
    assert!(
        head_asset.guide_structure_tex.is_some() && head_asset.guide_planes_tex.is_some(),
        "head guide textures must be loaded from anime_female_head_meta.json"
    );
    let mut head_params = Scene3dRenderParams::default();
    head_params.camera = Scene3dCamera {
        yaw_deg: 28.0,
        pitch_deg: -4.0,
        roll_deg: 0.0,
        fov_deg: 33.0,
        distance: 3.18,
        pan_x: -6.0,
        pan_y: 12.0,
        model_scale: 1.0,
        manga_perspective: 0.0,
    };
    head_params.shading_mode = Scene3dShadingMode::Cel;
    head_params.light_preset = 1;
    head_params.ambient_strength = 0.58;
    head_params.rim_strength = 0.52;
    head_params.show_outline = true;
    head_params.outline_width = 2.1;
    head_params.view_morph_enabled = true;
    head_params.guide_mode = Scene3dGuideMode::Both;
    head_params.guide_opacity = 0.52;

    let frame = render_scene3d_frame(&head_asset, None, 0, 0, &head_params, 512, 512);
    let mut head_rgba = vec![0u8; 512 * 512 * 4];
    for (i, &argb) in frame.canvas_argb.iter().enumerate() {
        head_rgba[i * 4] = ((argb >> 16) & 0xFF) as u8;
        head_rgba[i * 4 + 1] = ((argb >> 8) & 0xFF) as u8;
        head_rgba[i * 4 + 2] = (argb & 0xFF) as u8;
        head_rgba[i * 4 + 3] = ((argb >> 24) & 0xFF) as u8;
    }
    let head_icon = compose_beautified_icon(
        &head_rgba,
        512,
        512,
        [32.0, 62.0, 98.0],                                // studio cyan-indigo
        [22.0, 32.0, 58.0],                                // deep slate blue
        ([0.24, 0.24], 0.58, [92.0, 218.0, 255.0], 0.52),  // crisp cyan guide glow
        ([0.80, 0.72], 0.56, [255.0, 168.0, 198.0], 0.42), // soft rose accent glow
        [135.0, 226.0, 255.0],
        0.52,
        0.0,
        4.0,
        true,
    );
    head_icon.save(head_dir.join("icon.png")).unwrap();
    println!("Saved beautified {}", head_dir.join("icon.png").display());
}
