use glam::Vec2;

use crate::anime_pose::AnimeHandPose;
use crate::anime_pose_detector::DetectedBodyPose;
use crate::handref::photo_pose::PhotoPoseEngine;
use crate::handref::photo_pose::fitter::{FittedHand, FitterRig};
use crate::handref::types::{HAND_ANGLE_COUNT, HandSide};
use super::*;

// ============================================================================
// 4. 阶段 3：全身 + 双手五指联合精细拟合（裁剪 ROI + 整图回退 + 23-DOF 映射）
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct HandCropSpec {
    x0: f32,
    y0: f32,
    src_size: f32,
    out_size: u32,
    wrist_px: [f32; 2],
}

fn compute_hand_crop_spec(
    detected: &DetectedBodyPose,
    vis: &[f32; 33],
    img_w: u32,
    img_h: u32,
    lm_elbow: usize,
    lm_wrist: usize,
    lm_pinky: usize,
    lm_index: usize,
    lm_thumb: usize,
) -> Option<HandCropSpec> {
    if vis[lm_wrist] < HAND_MIN_WRIST_VIS {
        return None;
    }
    let w_px = Vec2::new(
        detected.landmarks_px[lm_wrist][0],
        detected.landmarks_px[lm_wrist][1],
    );
    if !w_px.is_finite() {
        return None;
    }

    let img_wf = img_w as f32;
    let img_hf = img_h as f32;
    // 若腕部严重超出画面外，不裁剪
    if w_px.x < -img_wf * 0.15
        || w_px.x > img_wf * 1.15
        || w_px.y < -img_hf * 0.15
        || w_px.y > img_hf * 1.15
    {
        return None;
    }

    let mut pts = Vec::with_capacity(4);
    pts.push(w_px);
    for &lm in &[lm_pinky, lm_index, lm_thumb] {
        if vis[lm] >= 0.20 {
            let p = Vec2::new(detected.landmarks_px[lm][0], detected.landmarks_px[lm][1]);
            if p.is_finite() {
                pts.push(p);
            }
        }
    }

    let center = if vis[lm_index] >= 0.25 && vis[lm_pinky] >= 0.25 {
        let pi = Vec2::new(
            detected.landmarks_px[lm_index][0],
            detected.landmarks_px[lm_index][1],
        );
        let pp = Vec2::new(
            detected.landmarks_px[lm_pinky][0],
            detected.landmarks_px[lm_pinky][1],
        );
        let pt = if vis[lm_thumb] >= 0.25 {
            Vec2::new(
                detected.landmarks_px[lm_thumb][0],
                detected.landmarks_px[lm_thumb][1],
            )
        } else {
            w_px
        };
        w_px * 0.35 + pi * 0.35 + pp * 0.20 + pt * 0.10
    } else if vis[lm_elbow] >= 0.25 {
        let e_px = Vec2::new(
            detected.landmarks_px[lm_elbow][0],
            detected.landmarks_px[lm_elbow][1],
        );
        if e_px.is_finite() {
            w_px + (w_px - e_px) * 0.28
        } else {
            w_px
        }
    } else {
        w_px
    };

    let mut max_rad = 0.0f32;
    for &p in &pts {
        max_rad = max_rad.max(p.distance(center));
    }
    let mut hand_span = max_rad * 2.0;

    // 结合前臂像素长度提供下限（防指尖重叠在腕部时裁剪框塌陷过小）
    if vis[lm_elbow] >= 0.25 {
        let e_px = Vec2::new(
            detected.landmarks_px[lm_elbow][0],
            detected.landmarks_px[lm_elbow][1],
        );
        if e_px.is_finite() {
            hand_span = hand_span.max(w_px.distance(e_px) * 0.65);
        }
    }

    let max_dim = img_wf.max(img_hf);
    let src_size = (hand_span * HAND_CROP_MARGIN_SCALE)
        .max(HAND_CROP_MIN_PX as f32)
        .min(max_dim * 1.15);
    let out_size = (src_size.round() as u32).clamp(HAND_CROP_MIN_PX, HAND_CROP_MAX_OUT_PX);

    Some(HandCropSpec {
        x0: center.x - src_size * 0.5,
        y0: center.y - src_size * 0.5,
        src_size,
        out_size,
        wrist_px: [w_px.x, w_px.y],
    })
}

/// 从源 RGBA8 图像双线性裁剪正方形局部区域（越界像素按边缘钳制填充，避免黑边干扰手掌检测器）
fn crop_square_rgba_bilinear(rgba: &[u8], img_w: u32, img_h: u32, spec: &HandCropSpec) -> Vec<u8> {
    let out_s = spec.out_size as usize;
    let mut buf = vec![0u8; out_s * out_s * 4];
    let wf = img_w as f32;
    let hf = img_h as f32;
    let wu = img_w as usize;
    let max_x = img_w.saturating_sub(1) as usize;
    let max_y = img_h.saturating_sub(1) as usize;
    let scale = spec.src_size / spec.out_size as f32;

    for dy in 0..out_s {
        let sy = (spec.y0 + (dy as f32 + 0.5) * scale - 0.5).clamp(0.0, (hf - 1.0).max(0.0));
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(max_y);
        let fy = sy - y0 as f32;
        let row_dst = dy * out_s * 4;

        for dx in 0..out_s {
            let sx = (spec.x0 + (dx as f32 + 0.5) * scale - 0.5).clamp(0.0, (wf - 1.0).max(0.0));
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(max_x);
            let fx = sx - x0 as f32;

            let w00 = (1.0 - fx) * (1.0 - fy);
            let w01 = fx * (1.0 - fy);
            let w10 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let i00 = (y0 * wu + x0) * 4;
            let i01 = (y0 * wu + x1) * 4;
            let i10 = (y1 * wu + x0) * 4;
            let i11 = (y1 * wu + x1) * 4;
            let dst = row_dst + dx * 4;

            for c in 0..4 {
                let v = rgba[i00 + c] as f32 * w00
                    + rgba[i01 + c] as f32 * w01
                    + rgba[i10 + c] as f32 * w10
                    + rgba[i11 + c] as f32 * w11;
                buf[dst + c] = v.clamp(0.0, 255.0).round() as u8;
            }
        }
    }
    buf
}

fn select_hand_from_crop<'a>(
    hands: &'a [FittedHand],
    expected_side: HandSide,
    spec: &HandCropSpec,
) -> Option<&'a FittedHand> {
    let wrist_target = Vec2::from_array(spec.wrist_px);
    let max_dist = spec.src_size * 0.55;

    let hand_wrist_dist = |h: &FittedHand| -> f32 {
        let hx = spec.x0 + h.landmarks_2d_norm[0][0] * spec.src_size;
        let hy = spec.y0 + h.landmarks_2d_norm[0][1] * spec.src_size;
        Vec2::new(hx, hy).distance(wrist_target)
    };

    // 1. 优先匹配侧别完全一致且距目标腕部最近的手
    let side_match = hands
        .iter()
        .filter(|h| h.score >= HAND_MIN_DET_SCORE && h.side == expected_side)
        .min_by(|a, b| hand_wrist_dist(a).total_cmp(&hand_wrist_dist(b)));
    if let Some(h) = side_match {
        if hand_wrist_dist(h) <= max_dist {
            return Some(h);
        }
    }

    // 2. 局部裁剪仅检出一只手时，若腕部位置准确落在目标手腕附近则接纳（兼容手背/特殊角度左右翻判）
    if hands.len() == 1
        && hands[0].score >= HAND_MIN_DET_SCORE
        && hand_wrist_dist(&hands[0]) <= max_dist
    {
        return Some(&hands[0]);
    }

    None
}

pub(super) fn fit_hands_for_body_pose(
    hand_engine: &PhotoPoseEngine,
    rgba: &[u8],
    img_w: u32,
    img_h: u32,
    detected: &DetectedBodyPose,
    vis: &[f32; 33],
    pose: &mut AnimeCustomPose,
) -> usize {
    let expected_bytes = (img_w as usize)
        .saturating_mul(img_h as usize)
        .saturating_mul(4);
    if img_w == 0 || img_h == 0 || rgba.len() < expected_bytes {
        return 0;
    }

    let rig = FitterRig::default_anatomical();
    let specs: [(HandSide, Option<HandCropSpec>); 2] = [
        (
            HandSide::Left,
            compute_hand_crop_spec(
                detected,
                vis,
                img_w,
                img_h,
                LM_LEFT_ELBOW,
                LM_LEFT_WRIST,
                LM_LEFT_PINKY,
                LM_LEFT_INDEX,
                LM_LEFT_THUMB,
            ),
        ),
        (
            HandSide::Right,
            compute_hand_crop_spec(
                detected,
                vis,
                img_w,
                img_h,
                LM_RIGHT_ELBOW,
                LM_RIGHT_WRIST,
                LM_RIGHT_PINKY,
                LM_RIGHT_INDEX,
                LM_RIGHT_THUMB,
            ),
        ),
    ];

    let mut fitted: [Option<AnimeHandPose>; 2] = [None, None];
    let mut need_full_fallback = false;

    // 1. 优先在左右手腕局部高清裁剪区域检测并拟合五指
    for (slot, &(side, spec_opt)) in specs.iter().enumerate() {
        let Some(spec) = spec_opt else {
            continue;
        };
        let crop_rgba = crop_square_rgba_bilinear(rgba, img_w, img_h, &spec);
        if let Ok(res) =
            hand_engine.detect_and_fit_rgba(&crop_rgba, spec.out_size, spec.out_size, &rig)
        {
            if let Some(hand) = select_hand_from_crop(&res.hands, side, &spec) {
                fitted[slot] = Some(fitted_hand_angles_to_anime_hand_pose(&hand.angles));
                continue;
            }
        }
        need_full_fallback = true;
    }

    // 2. 若任一可见手腕的局部裁剪未命中，回退整图检测一次，按侧别与腕部像素距离精准匹配
    if need_full_fallback {
        if let Ok(full_res) = hand_engine.detect_and_fit_rgba(rgba, img_w, img_h, &rig) {
            let wf = img_w as f32;
            let hf = img_h as f32;
            let img_diag = wf.hypot(hf).max(1.0);
            let mut used = vec![false; full_res.hands.len()];

            for (slot, &(side, spec_opt)) in specs.iter().enumerate() {
                if fitted[slot].is_some() {
                    continue;
                }
                let Some(spec) = spec_opt else {
                    continue;
                };
                let target_w = Vec2::from_array(spec.wrist_px);
                let other_w = specs[1 - slot].1.map(|s| Vec2::from_array(s.wrist_px));

                let mut best_idx: Option<usize> = None;
                let mut best_cost = f32::INFINITY;
                for (hi, h) in full_res.hands.iter().enumerate() {
                    if used[hi] || h.score < HAND_MIN_DET_SCORE {
                        continue;
                    }
                    let hw = Vec2::new(
                        h.landmarks_2d_norm[0][0] * wf,
                        h.landmarks_2d_norm[0][1] * hf,
                    );
                    let dist = hw.distance(target_w);
                    let max_accept = img_diag * 0.28;
                    if dist > max_accept {
                        continue;
                    }
                    // 若未匹配侧别，必须明显更靠近目标手腕才允许接纳
                    if h.side != side {
                        if let Some(ow) = other_w {
                            if dist >= hw.distance(ow) * 0.85 {
                                continue;
                            }
                        }
                    }
                    let side_penalty = if h.side == side { 0.0 } else { img_diag * 0.08 };
                    let cost = dist + side_penalty;
                    if cost < best_cost {
                        best_cost = cost;
                        best_idx = Some(hi);
                    }
                }

                if let Some(hi) = best_idx {
                    used[hi] = true;
                    fitted[slot] = Some(fitted_hand_angles_to_anime_hand_pose(
                        &full_res.hands[hi].angles,
                    ));
                }
            }
        }
    }

    let mut count = 0usize;
    if let Some(lh) = fitted[0] {
        pose.left_hand = lh.clamped();
        count += 1;
    }
    if let Some(rh) = fitted[1] {
        pose.right_hand = rh.clamped();
        count += 1;
    }
    count
}

/// 将 HandRef 23-DOF 关节角（弧度）映射为二次元人偶的 `AnimeHandPose`。
///
/// 23-DOF 索引约定（与 `handref::hand::HAND_DOF_SPECS` 严格一致）：
/// - 拇指：`0=CMC lift, 1=CMC across, 2=CMC twist, 3=MCP flex, 4=IP flex`
/// - 食指：`5=MCP flex, 6=MCP spread (+外展), 7=PIP flex, 8=DIP flex`
/// - 中指：`9=MCP flex, 10=MCP spread (+偏向食指), 11=PIP flex, 12=DIP flex`
/// - 无名指：`13=CMC cup, 14=MCP flex, 15=MCP spread (-外展), 16=PIP flex, 17=DIP flex`
/// - 小指：`18=CMC cup, 19=MCP flex, 20=MCP spread (-外展), 21=PIP flex, 22=DIP flex`
pub(crate) fn fitted_hand_angles_to_anime_hand_pose(
    angles: &[f32; HAND_ANGLE_COUNT],
) -> AnimeHandPose {
    let deg = |idx: usize| -> f32 {
        let v = angles[idx];
        if v.is_finite() { v.to_degrees() } else { 0.0 }
    };

    // 1. 大拇指弯曲度（MCP 3 + IP 4）
    let thumb_lift = deg(0);
    let thumb_across = deg(1);
    let thumb_mcp = deg(3);
    let thumb_ip = deg(4);
    let thumb_curl = (0.45 * (thumb_mcp / 58.0) + 0.55 * (thumb_ip / 92.0)).clamp(-0.25, 1.0);

    // 2. 四长指弯曲度（MCP / PIP / DIP 加权综合）
    let long_curl = |mcp_i: usize, pip_i: usize, dip_i: usize| -> f32 {
        let c =
            0.42 * (deg(mcp_i) / 88.0) + 0.42 * (deg(pip_i) / 100.0) + 0.16 * (deg(dip_i) / 70.0);
        c.clamp(-0.25, 1.0)
    };
    let index_curl = long_curl(5, 7, 8);
    let middle_curl = long_curl(9, 11, 12);
    let ring_curl = long_curl(14, 16, 17);
    let pinky_curl = long_curl(19, 21, 22);

    // 3. 拇指对掌内收度（综合 CMC across / lift，握拳时随指弯适度贴合掌心）
    let raw_oppose = ((thumb_across + 12.0) / 52.0) * 0.65 + ((thumb_lift + 6.0) / 52.0) * 0.45;
    let fist_assist = if thumb_curl > 0.55 && thumb_across >= -2.0 {
        (thumb_curl - 0.55) * 0.85
    } else {
        0.0
    };
    let thumb_oppose = (raw_oppose + fist_assist).clamp(0.0, 1.0);

    // 4. 五指张开/并拢度（仅对伸展手指加权统计，避免握拳指缝干扰；兼顾剪刀手 V 字分叉）
    let ext_w = |c: f32| -> f32 { (1.0 - c.clamp(0.0, 1.0) * 0.85).max(0.08) };
    let s_idx = deg(6);
    let s_mid = deg(10);
    let s_ring = -deg(15);
    let s_pinky = -deg(20);

    let w_idx = 1.0 * ext_w(index_curl);
    let w_mid = 0.35 * ext_w(middle_curl);
    let w_ring = 1.0 * ext_w(ring_curl);
    let w_pinky = 1.0 * ext_w(pinky_curl);
    let w_sum = (w_idx + w_mid + w_ring + w_pinky).max(1e-4);

    let mut spread_deg =
        (s_idx * w_idx + (s_mid * 1.5) * w_mid + s_ring * w_ring + s_pinky * w_pinky) / w_sum;
    // 剪刀手特化：食指与中指伸展而无名指弯曲时，额外捕捉食/中指相对夹角
    if index_curl < 0.25 && middle_curl < 0.25 && ring_curl > 0.55 {
        let v_gap = (s_idx - s_mid).max(0.0);
        spread_deg = spread_deg.max(v_gap * 1.15);
    }
    let spread = (spread_deg / 16.0).clamp(-0.5, 1.0);

    AnimeHandPose::new(
        [thumb_curl, index_curl, middle_curl, ring_curl, pinky_curl],
        spread,
        thumb_oppose,
    )
    .clamped()
}

