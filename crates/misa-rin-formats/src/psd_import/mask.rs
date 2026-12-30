use super::decode::sample_alpha_u8;

/// 将 Photoshop `vmsk`/`vsms` 矢量蒙版（三次贝塞尔子路径 + 布尔运算）栅格化为抗锯齿 8-bit 全画布蒙版。
pub(super) fn rasterize_vector_mask(
    vmsk: &psd::VectorMaskData,
    width: usize,
    height: usize,
) -> Vec<u8> {
    let pixel_count = width * height;
    if width == 0 || height == 0 || vmsk.subpaths.is_empty() {
        let init_val: u8 = if vmsk.initial_fill_rule != 0 { 255 } else { 0 };
        let mut acc = vec![init_val; pixel_count];
        if vmsk.invert {
            for v in &mut acc {
                *v = 255 - *v;
            }
        }
        return acc;
    }

    // Photoshop 矢量蒙版语义：即使 `initial_fill_rule == 1`（现代 PS 默认写入），
    // 当首条子路径为 Combine (1) / Intersect (3) / Xor (0) 时，蒙版以该路径形状本身为起点（非全白底）；
    // 仅当首条子路径为 Subtract (2) 时，才等价于从全白背景减去该路径！
    let mut acc = vec![0u8; pixel_count];
    let mut has_started = false;
    for sp in &vmsk.subpaths {
        if sp.knots.len() < 2 {
            continue;
        }
        let sp_mask = rasterize_single_subpath(sp, width, height);
        if !has_started {
            if sp.operation == 2 {
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    *dst = 255 - s;
                }
            } else {
                acc.copy_from_slice(&sp_mask);
            }
            has_started = true;
            continue;
        }
        match sp.operation {
            0 => {
                // Exclude overlapping (Xor)
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    let a = *dst as f32 / 255.0;
                    let b = s as f32 / 255.0;
                    let out = (a + b - 2.0 * a * b).clamp(0.0, 1.0);
                    *dst = (out * 255.0).round() as u8;
                }
            }
            2 => {
                // Subtract front shape
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    *dst = (*dst).min(255 - s);
                }
            }
            3 => {
                // Intersect shape areas
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    *dst = (*dst).min(s);
                }
            }
            _ => {
                // Combine (1 or -1)
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    *dst = (*dst).max(s);
                }
            }
        }
    }

    if vmsk.invert {
        for v in &mut acc {
            *v = 255 - *v;
        }
    }
    acc
}

fn flatten_cubic_bezier(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    depth: u32,
    out: &mut Vec<(f64, f64)>,
) {
    // 计算控制点到弦的近似偏差（像素单位）
    let dx = p3.0 - p0.0;
    let dy = p3.1 - p0.1;
    let d1 = ((p1.0 - p3.0) * dy - (p1.1 - p3.1) * dx).abs();
    let d2 = ((p2.0 - p3.0) * dy - (p2.1 - p3.1) * dx).abs();
    let len_sq = dx * dx + dy * dy;
    let tol_sq = 0.04; // ~0.2px 精度
    if depth >= 6 || (d1 + d2) * (d1 + d2) <= tol_sq * len_sq.max(1e-6) {
        out.push(p3);
        return;
    }
    let m01 = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
    let m12 = ((p1.0 + p2.0) * 0.5, (p1.1 + p2.1) * 0.5);
    let m23 = ((p2.0 + p3.0) * 0.5, (p2.1 + p3.1) * 0.5);
    let m012 = ((m01.0 + m12.0) * 0.5, (m01.1 + m12.1) * 0.5);
    let m123 = ((m12.0 + m23.0) * 0.5, (m12.1 + m23.1) * 0.5);
    let mid = ((m012.0 + m123.0) * 0.5, (m012.1 + m123.1) * 0.5);
    flatten_cubic_bezier(p0, m01, m012, mid, depth + 1, out);
    flatten_cubic_bezier(mid, m123, m23, p3, depth + 1, out);
}

fn rasterize_single_subpath(sp: &psd::VectorSubpath, width: usize, height: usize) -> Vec<u8> {
    let w_f = width as f64;
    let h_f = height as f64;
    let n = sp.knots.len();
    let mut poly: Vec<(f64, f64)> = Vec::with_capacity(n * 4);

    let first = sp.knots[0].anchor;
    poly.push((first.0 * w_f, first.1 * h_f));

    let seg_count = if sp.closed { n } else { n.saturating_sub(1) };
    for i in 0..seg_count {
        let k0 = &sp.knots[i];
        let k1 = &sp.knots[(i + 1) % n];
        let p0 = (k0.anchor.0 * w_f, k0.anchor.1 * h_f);
        let p1 = (k0.ctrl_out.0 * w_f, k0.ctrl_out.1 * h_f);
        let p2 = (k1.ctrl_in.0 * w_f, k1.ctrl_in.1 * h_f);
        let p3 = (k1.anchor.0 * w_f, k1.anchor.1 * h_f);
        flatten_cubic_bezier(p0, p1, p2, p3, 0, &mut poly);
    }

    if poly.len() < 3 {
        return vec![0u8; width * height];
    }

    // 4x4 超采样扫描线多边形填充（Even-Odd 规则，抗锯齿）
    let mut out = vec![0u8; width * height];
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &(_, y) in &poly {
        if y < min_y {
            min_y = y;
        }
        if y > max_y {
            max_y = y;
        }
    }
    let y_start = (min_y.floor() as isize).clamp(0, height as isize) as usize;
    let y_end = (max_y.ceil() as isize).clamp(0, height as isize) as usize;
    if y_start >= y_end {
        return out;
    }

    // 预构建边表 (x0, y0, x1, y1)
    let mut edges: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(poly.len());
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        if (a.1 - b.1).abs() > 1e-9 {
            if a.1 < b.1 {
                edges.push((a.0, a.1, b.0, b.1));
            } else {
                edges.push((b.0, b.1, a.0, a.1));
            }
        }
    }

    let mut xs: Vec<f64> = Vec::with_capacity(32);
    let mut row_cov = vec![0u16; width];
    const SS: usize = 4;
    const SUB_OFFSETS: [f64; SS] = [0.125, 0.375, 0.625, 0.875];

    for y in y_start..y_end {
        row_cov.fill(0);
        for &oy in &SUB_OFFSETS {
            let sy = y as f64 + oy;
            xs.clear();
            for &(x0, y0, x1, y1) in &edges {
                if sy >= y0 && sy < y1 {
                    let t = (sy - y0) / (y1 - y0);
                    xs.push(x0 + t * (x1 - x0));
                }
            }
            if xs.len() < 2 {
                continue;
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks_exact(2) {
                let x_lo = pair[0].clamp(0.0, w_f);
                let x_hi = pair[1].clamp(0.0, w_f);
                if x_hi <= x_lo {
                    continue;
                }
                let px_start = (x_lo.floor() as usize).min(width);
                let px_end = (x_hi.ceil() as usize).min(width);
                for x in px_start..px_end {
                    let xf = x as f64;
                    let mut hits = 0u16;
                    for &ox in &SUB_OFFSETS {
                        let sx = xf + ox;
                        if sx >= x_lo && sx < x_hi {
                            hits += 1;
                        }
                    }
                    row_cov[x] += hits;
                }
            }
        }
        let dst_row = y * width;
        for x in 0..width {
            if row_cov[x] > 0 {
                // row_cov[x] in 0..=16 -> 0..=255
                out[dst_row + x] = ((row_cov[x] as u32 * 255 + 8) / 16).min(255) as u8;
            }
        }
    }

    out
}

pub(super) fn combine_optional_masks(a: Option<Vec<u8>>, b: Option<Vec<u8>>) -> Option<Vec<u8>> {
    match (a, b) {
        (Some(mut ma), Some(mb)) => {
            for (dst, &v) in ma.iter_mut().zip(mb.iter()) {
                *dst = ((*dst as u32 * v as u32 + 127) / 255) as u8;
            }
            Some(ma)
        }
        (Some(ma), None) => Some(ma),
        (None, Some(mb)) => Some(mb),
        (None, None) => None,
    }
}

/// 构造图层的 `(pre_fx_mask, post_fx_mask)` 对：
/// - 分别解析用户光栅蒙版（`-3` 或非渲染来源的 `-2`）与矢量蒙版（`vmsk`/`vsms` 或渲染来源 `-2`），
///   确保双蒙版各自独立施加自己的羽化与密度后再相乘！
/// - 当存在图层样式且 `lmgm`/`vmgm` 为真时，把对应蒙版放入 `post_fx_mask`（特效渲染后再裁切）。
pub(super) fn build_layer_masks_for_fx(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    canvas_w: usize,
    canvas_h: usize,
    is_generated_fill: bool,
    has_fx: bool,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let ch_m2 = layer.channel_bytes(psd::PsdChannelKind::UserSuppliedLayerMask);
    let ch_m3 = layer.channel_bytes(psd::PsdChannelKind::RealUserSuppliedLayerMask);
    // 预栅格化的形状/填充层（含 cached 像素通道且带 SoCo/GdFl/PtFl 或 CS6+ vstk/vscg）已将矢量轮廓
    // 与矢量描边烘焙进 -1 透明通道，无需在无 -2 蒙版时重复叠加 vmsk（避免裁掉外描边或双次抗锯齿）；
    // 普通像素层、动态生成填充层与组则必须独立栅格化 vmsk。
    let vmsk_baked_in_alpha = !is_generated_fill
        && (layer.solid_color().is_some()
            || layer.gradient_fill().is_some()
            || layer.pattern_fill().is_some()
            || layer.has_vector_shape_content());
    build_masks_split_for_fx(
        layer.mask_data(),
        ch_m2.as_deref(),
        ch_m3.as_deref(),
        layer.vector_mask(),
        layer.has_vector_mask(),
        layer.is_vector_mask_disabled(),
        vmsk_baked_in_alpha,
        has_fx && layer.layer_mask_hides_effects(),
        has_fx && layer.vector_mask_hides_effects(),
        psd.depth(),
        canvas_w,
        canvas_h,
    )
}

pub(super) fn build_group_masks_for_fx(
    psd: &psd::Psd,
    group: &psd::PsdGroup,
    canvas_w: usize,
    canvas_h: usize,
    has_fx: bool,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let ch_m2 = group.channel_bytes(psd::PsdChannelKind::UserSuppliedLayerMask);
    let ch_m3 = group.channel_bytes(psd::PsdChannelKind::RealUserSuppliedLayerMask);
    build_masks_split_for_fx(
        group.mask_data(),
        ch_m2.as_deref(),
        ch_m3.as_deref(),
        group.vector_mask(),
        group.has_vector_mask(),
        group.is_vector_mask_disabled(),
        false,
        has_fx && group.layer_mask_hides_effects(),
        has_fx && group.vector_mask_hides_effects(),
        psd.depth(),
        canvas_w,
        canvas_h,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_masks_split_for_fx(
    mask_opt: Option<&psd::LayerMaskData>,
    ch_m2: Option<&[u8]>,
    ch_m3: Option<&[u8]>,
    vector_mask: Option<&psd::VectorMaskData>,
    has_vector_mask: bool,
    vector_mask_disabled: bool,
    vmsk_baked_in_alpha: bool,
    layer_mask_hides_fx: bool,
    vector_mask_hides_fx: bool,
    depth: psd::PsdDepth,
    canvas_w: usize,
    canvas_h: usize,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let mut user_plane: Option<Vec<u8>> = None;
    let mut vec_plane: Option<Vec<u8>> = None;

    let vmsk_has_paths = vector_mask.map_or(false, |v| {
        !v.disabled && (!v.subpaths.is_empty() || v.initial_fill_rule != 0)
    });

    if let Some(mask) = mask_opt {
        let has_m3 = ch_m3.is_some() && mask.real_rect.is_some();
        let u_feather = mask.user_mask_feather.unwrap_or(0.0);
        let u_density = mask.user_mask_density.unwrap_or(255);
        let v_feather = mask.vector_mask_feather.unwrap_or(0.0);
        let v_density = mask.vector_mask_density.unwrap_or(255);

        if has_m3 {
            let user_disabled = mask.is_real_disabled();
            let vec_disabled = vector_mask_disabled;
            if !(user_disabled && vec_disabled) {
                let need_split = u_feather > 0.05
                    || u_density < 255
                    || v_feather > 0.05
                    || v_density < 255
                    || user_disabled
                    || vec_disabled
                    || layer_mask_hides_fx
                    || vector_mask_hides_fx;

                if need_split && vmsk_has_paths {
                    if !user_disabled {
                        if let Some((rt, rl, rb, rr)) = mask.real_rect {
                            let rdef = mask.real_default_color.unwrap_or(255);
                            let mut m3 = rasterize_mask_channel(
                                ch_m3,
                                (rt, rl, rb, rr),
                                rdef,
                                mask.is_real_inverted(),
                                depth,
                                canvas_w,
                                canvas_h,
                            );
                            apply_feather_and_density(
                                &mut m3, canvas_w, canvas_h, u_feather, u_density,
                            );
                            user_plane = Some(m3);
                        }
                    }
                    if !vec_disabled {
                        if let Some(vmsk) = vector_mask {
                            let mut vp = rasterize_vector_mask(vmsk, canvas_w, canvas_h);
                            apply_feather_and_density(
                                &mut vp, canvas_w, canvas_h, v_feather, v_density,
                            );
                            vec_plane = Some(vp);
                        }
                    }
                } else {
                    // 回落到原始组合通道逻辑
                    let combined = build_mask_plane(
                        mask,
                        ch_m2,
                        ch_m3,
                        has_vector_mask,
                        vector_mask_disabled,
                        depth,
                        canvas_w,
                        canvas_h,
                    );
                    user_plane = combined;
                }
            }
        } else {
            // 无 -3 通道：判断 -2 是矢量渲染蒙版 (`fl & 0x08`) 还是用户光栅蒙版
            if mask.is_from_rendering_other_data() {
                if !mask.is_disabled() && !(has_vector_mask && vector_mask_disabled) {
                    let mut plane = rasterize_mask_channel(
                        ch_m2,
                        (mask.top, mask.left, mask.bottom, mask.right),
                        mask.default_color,
                        mask.is_inverted(),
                        depth,
                        canvas_w,
                        canvas_h,
                    );
                    let f = mask
                        .vector_mask_feather
                        .or(mask.user_mask_feather)
                        .unwrap_or(0.0);
                    let d = mask
                        .vector_mask_density
                        .or(mask.user_mask_density)
                        .unwrap_or(255);
                    apply_feather_and_density(&mut plane, canvas_w, canvas_h, f, d);
                    vec_plane = Some(plane);
                }
            } else {
                // -2 是纯用户光栅蒙版
                if !mask.is_disabled() {
                    let mut plane = rasterize_mask_channel(
                        ch_m2,
                        (mask.top, mask.left, mask.bottom, mask.right),
                        mask.default_color,
                        mask.is_inverted(),
                        depth,
                        canvas_w,
                        canvas_h,
                    );
                    apply_feather_and_density(&mut plane, canvas_w, canvas_h, u_feather, u_density);
                    user_plane = Some(plane);
                }
                // 若同时携带独立矢量蒙版（-2 为纯用户蒙版且无 -3 时，-2 不包含矢量蒙版），单独栅格化矢量蒙版！
                if vmsk_has_paths
                    && !vector_mask_disabled
                    && (!vmsk_baked_in_alpha
                        || v_feather > 0.05
                        || v_density < 255
                        || vector_mask_hides_fx)
                {
                    if let Some(vmsk) = vector_mask {
                        let mut vp = rasterize_vector_mask(vmsk, canvas_w, canvas_h);
                        apply_feather_and_density(
                            &mut vp, canvas_w, canvas_h, v_feather, v_density,
                        );
                        vec_plane = Some(vp);
                    }
                }
            }
        }
    } else if vmsk_has_paths && !vector_mask_disabled && !vmsk_baked_in_alpha {
        if let Some(vmsk) = vector_mask {
            vec_plane = Some(rasterize_vector_mask(vmsk, canvas_w, canvas_h));
        }
    }

    let mut pre: Option<Vec<u8>> = None;
    let mut post: Option<Vec<u8>> = None;
    if let Some(u) = user_plane {
        if layer_mask_hides_fx {
            post = combine_optional_masks(post, Some(u));
        } else {
            pre = combine_optional_masks(pre, Some(u));
        }
    }
    if let Some(v) = vec_plane {
        if vector_mask_hides_fx {
            post = combine_optional_masks(post, Some(v));
        } else {
            pre = combine_optional_masks(pre, Some(v));
        }
    }
    (pre, post)
}

pub(super) fn build_layer_mask_plane(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    canvas_w: usize,
    canvas_h: usize,
) -> Option<Vec<u8>> {
    let (pre, post) = build_layer_masks_for_fx(psd, layer, canvas_w, canvas_h, false, false);
    combine_optional_masks(pre, post)
}

pub(super) fn build_group_mask_plane(
    psd: &psd::Psd,
    group: &psd::PsdGroup,
    canvas_w: usize,
    canvas_h: usize,
) -> Option<Vec<u8>> {
    let (pre, post) = build_group_masks_for_fx(psd, group, canvas_w, canvas_h, false);
    combine_optional_masks(pre, post)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_mask_plane(
    mask: &psd::LayerMaskData,
    ch_m2: Option<&[u8]>,
    ch_m3: Option<&[u8]>,
    has_vector_mask: bool,
    vector_mask_disabled: bool,
    depth: psd::PsdDepth,
    canvas_w: usize,
    canvas_h: usize,
) -> Option<Vec<u8>> {
    let has_m3 = ch_m3.is_some() && mask.real_rect.is_some();

    if has_m3 {
        let user_disabled = mask.is_real_disabled();
        let vec_disabled = vector_mask_disabled;
        if user_disabled && vec_disabled {
            return None;
        }

        let u_feather = mask.user_mask_feather.unwrap_or(0.0);
        let u_density = mask.user_mask_density.unwrap_or(255);
        let v_feather = mask.vector_mask_feather.unwrap_or(0.0);
        let v_density = mask.vector_mask_density.unwrap_or(255);

        if vec_disabled {
            let (rt, rl, rb, rr) = mask.real_rect?;
            let rdef = mask.real_default_color.unwrap_or(255);
            let mut m3 = rasterize_mask_channel(
                ch_m3,
                (rt, rl, rb, rr),
                rdef,
                mask.is_real_inverted(),
                depth,
                canvas_w,
                canvas_h,
            );
            apply_feather_and_density(&mut m3, canvas_w, canvas_h, u_feather, u_density);
            return Some(m3);
        }

        if user_disabled {
            let mut m2 = rasterize_mask_channel(
                ch_m2,
                (mask.top, mask.left, mask.bottom, mask.right),
                mask.default_color,
                mask.is_inverted(),
                depth,
                canvas_w,
                canvas_h,
            );
            apply_feather_and_density(&mut m2, canvas_w, canvas_h, v_feather, v_density);
            return Some(m2);
        }

        // 同时启用用户蒙版 (-3) 与矢量蒙版 (已合并到 -2)：
        let mut m2 = rasterize_mask_channel(
            ch_m2,
            (mask.top, mask.left, mask.bottom, mask.right),
            mask.default_color,
            mask.is_inverted(),
            depth,
            canvas_w,
            canvas_h,
        );
        apply_feather_and_density(&mut m2, canvas_w, canvas_h, v_feather, v_density);

        if u_feather > 0.0 || u_density < 255 {
            let (rt, rl, rb, rr) = mask.real_rect?;
            let rdef = mask.real_default_color.unwrap_or(255);
            let mut m3 = rasterize_mask_channel(
                ch_m3,
                (rt, rl, rb, rr),
                rdef,
                mask.is_real_inverted(),
                depth,
                canvas_w,
                canvas_h,
            );
            apply_feather_and_density(&mut m3, canvas_w, canvas_h, u_feather, u_density);
            for (dst, &u) in m2.iter_mut().zip(m3.iter()) {
                *dst = ((*dst as u32 * u as u32 + 127) / 255) as u8;
            }
        }
        return Some(m2);
    }

    // 单蒙版路径（只有 -2 或纯 default_color）
    if mask.is_disabled() {
        return None;
    }
    if has_vector_mask && mask.is_from_rendering_other_data() && vector_mask_disabled {
        return None;
    }

    let mut plane = rasterize_mask_channel(
        ch_m2,
        (mask.top, mask.left, mask.bottom, mask.right),
        mask.default_color,
        mask.is_inverted(),
        depth,
        canvas_w,
        canvas_h,
    );

    let (feather, density) = if mask.is_from_rendering_other_data() {
        (
            mask.vector_mask_feather
                .or(mask.user_mask_feather)
                .unwrap_or(0.0),
            mask.vector_mask_density
                .or(mask.user_mask_density)
                .unwrap_or(255),
        )
    } else {
        (
            mask.user_mask_feather.unwrap_or(0.0),
            mask.user_mask_density.unwrap_or(255),
        )
    };

    apply_feather_and_density(&mut plane, canvas_w, canvas_h, feather, density);
    Some(plane)
}

fn rasterize_mask_channel(
    ch: Option<&[u8]>,
    rect: (i32, i32, i32, i32),
    default_color: u8,
    invert: bool,
    depth: psd::PsdDepth,
    canvas_w: usize,
    canvas_h: usize,
) -> Vec<u8> {
    let mut plane = vec![default_color; canvas_w * canvas_h];
    let (mt, ml, mb, mr) = rect;
    let mw = (mr as i64 - ml as i64).max(0) as usize;
    let mh = (mb as i64 - mt as i64).max(0) as usize;

    if let Some(buf) = ch {
        if mw > 0 && mh > 0 && !buf.is_empty() {
            let row_bytes = depth.row_bytes(mw as u32);
            let cw_i = canvas_w as i32;
            let ch_i = canvas_h as i32;
            let clip_l = ml.clamp(0, cw_i);
            let clip_t = mt.clamp(0, ch_i);
            let clip_r = mr.clamp(0, cw_i);
            let clip_b = mb.clamp(0, ch_i);
            if clip_r > clip_l && clip_b > clip_t {
                let src_ox = (clip_l - ml) as usize;
                let src_oy = (clip_t - mt) as usize;
                let out_w = (clip_r - clip_l) as usize;
                let out_h = (clip_b - clip_t) as usize;
                if depth == psd::PsdDepth::Eight && buf.len() >= mw.saturating_mul(mh) {
                    for y in 0..out_h {
                        let sy = src_oy + y;
                        let cy = clip_t as usize + y;
                        let s_start = sy * mw + src_ox;
                        let d_start = cy * canvas_w + clip_l as usize;
                        plane[d_start..d_start + out_w]
                            .copy_from_slice(&buf[s_start..s_start + out_w]);
                    }
                } else {
                    for y in 0..out_h {
                        let sy = src_oy + y;
                        let cy = clip_t as usize + y;
                        let dst_row = cy * canvas_w + clip_l as usize;
                        for x in 0..out_w {
                            let sx = src_ox + x;
                            plane[dst_row + x] = sample_alpha_u8(buf, sx, sy, mw, row_bytes, depth);
                        }
                    }
                }
            }
        }
    }

    if invert {
        for v in &mut plane {
            *v = 255 - *v;
        }
    }
    plane
}

pub(super) fn apply_feather_and_density(
    plane: &mut [u8],
    width: usize,
    height: usize,
    feather: f64,
    density: u8,
) {
    if feather > 0.05 && width > 0 && height > 0 {
        gaussian_blur_mask_in_place(plane, width, height, feather);
    }
    if density < 255 {
        let d = density as u32;
        let inv_d = 255 - d;
        for m in plane.iter_mut() {
            *m = ((*m as u32 * d + 255 * inv_d + 127) / 255) as u8;
        }
    }
}

pub(super) fn apply_mask_plane_to_argb(argb: &mut [u32], mask_plane: &[u8]) {
    for (px, &m) in argb.iter_mut().zip(mask_plane.iter()) {
        let a = (*px >> 24) & 0xff;
        if a == 0 {
            continue;
        }
        let na = (a * m as u32 + 127) / 255;
        *px = (na << 24) | (*px & 0x00FF_FFFF);
    }
}

/// 对单通道 8-bit 蒙版执行 Photoshop 语义的高斯羽化（`sigma = feather_radius`）。
fn gaussian_blur_mask_in_place(plane: &mut [u8], width: usize, height: usize, sigma: f64) {
    let radius = (3.0 * sigma).ceil().max(1.0) as usize;
    let work_est = width.saturating_mul(height).saturating_mul(radius);
    if work_est > 80_000_000 {
        box_blur_3pass_in_place(plane, width, height, sigma);
        return;
    }

    let klen = radius * 2 + 1;
    let mut kernel = vec![0.0f32; klen];
    let inv_2s2 = 1.0 / (2.0 * sigma * sigma);
    let mut sum = 0.0f64;
    for i in 0..klen {
        let d = i as isize - radius as isize;
        let w = (-(d * d) as f64 * inv_2s2).exp();
        kernel[i] = w as f32;
        sum += w;
    }
    let inv_sum = (1.0 / sum) as f32;
    for k in &mut kernel {
        *k *= inv_sum;
    }

    let mut temp = vec![0.0f32; width * height];
    let w_isize = width as isize;
    let h_isize = height as isize;
    let r_isize = radius as isize;

    // Horizontal pass
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let mut acc = 0.0f32;
            let xi = x as isize;
            for k in -r_isize..=r_isize {
                let sx = (xi + k).clamp(0, w_isize - 1) as usize;
                acc += plane[row + sx] as f32 * kernel[(k + r_isize) as usize];
            }
            temp[row + x] = acc;
        }
    }

    // Vertical pass
    for y in 0..height {
        let yi = y as isize;
        let dst_row = y * width;
        for x in 0..width {
            let mut acc = 0.0f32;
            for k in -r_isize..=r_isize {
                let sy = (yi + k).clamp(0, h_isize - 1) as usize;
                acc += temp[sy * width + x] * kernel[(k + r_isize) as usize];
            }
            plane[dst_row + x] = acc.round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// 大尺寸/极大半径兜底：Peter Kovesi 3-pass Box Blur 近似高斯模糊，复杂度 O(W*H)。
fn box_blur_3pass_in_place(plane: &mut [u8], width: usize, height: usize, sigma: f64) {
    let w_ideal = ((12.0 * sigma * sigma / 3.0) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as usize;
    if wl % 2 == 0 && wl > 1 {
        wl -= 1;
    }
    let wl = wl.max(1);
    let wu = wl + 2;
    let m_ideal = (12.0 * sigma * sigma - 3.0 * (wl * wl) as f64 - 12.0 * wl as f64 - 9.0)
        / (-4.0 * wl as f64 - 4.0);
    let m = m_ideal.round().clamp(0.0, 3.0) as usize;

    let mut cur: Vec<f32> = plane.iter().map(|&v| v as f32).collect();
    let mut tmp = vec![0.0f32; width * height];

    for pass in 0..3 {
        let box_w = if pass < m { wl } else { wu };
        let r = box_w / 2;
        if r == 0 {
            continue;
        }
        let inv = 1.0 / (2 * r + 1) as f32;
        // Horizontal
        for y in 0..height {
            let row = y * width;
            let first = cur[row];
            let last = cur[row + width - 1];
            let mut acc = first * (r + 1) as f32;
            for i in 1..=r {
                acc += cur[row + i.min(width - 1)];
            }
            for x in 0..width {
                tmp[row + x] = acc * inv;
                let add_x = x + r + 1;
                let sub_x = x as isize - r as isize;
                let add_v = if add_x < width {
                    cur[row + add_x]
                } else {
                    last
                };
                let sub_v = if sub_x >= 0 {
                    cur[row + sub_x as usize]
                } else {
                    first
                };
                acc += add_v - sub_v;
            }
        }
        // Vertical
        for x in 0..width {
            let first = tmp[x];
            let last = tmp[(height - 1) * width + x];
            let mut acc = first * (r + 1) as f32;
            for i in 1..=r {
                acc += tmp[i.min(height - 1) * width + x];
            }
            for y in 0..height {
                cur[y * width + x] = acc * inv;
                let add_y = y + r + 1;
                let sub_y = y as isize - r as isize;
                let add_v = if add_y < height {
                    tmp[add_y * width + x]
                } else {
                    last
                };
                let sub_v = if sub_y >= 0 {
                    tmp[sub_y as usize * width + x]
                } else {
                    first
                };
                acc += add_v - sub_v;
            }
        }
    }

    for (dst, &v) in plane.iter_mut().zip(cur.iter()) {
        *dst = v.round().clamp(0.0, 255.0) as u8;
    }
}
