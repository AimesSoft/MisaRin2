use super::*;

/// 辅助画线：在直通 ARGB8888 画布上画抗锯齿或硬边圆帽线段。
fn draw_line(
    buf: &mut [u32],
    w: u32,
    h: u32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    radius: f32,
    color_rgb: u32,
    aa: bool,
) {
    let min_x = (ax.min(bx) - radius - 2.0).floor().max(0.0) as u32;
    let min_y = (ay.min(by) - radius - 2.0).floor().max(0.0) as u32;
    let max_x = (ax.max(bx) + radius + 2.0).ceil().min(w as f32) as u32;
    let max_y = (ay.max(by) + radius + 2.0).ceil().min(h as f32) as u32;
    let abx = bx - ax;
    let aby = by - ay;
    let len2 = abx * abx + aby * aby;
    for y in min_y..max_y {
        let py = y as f32 + 0.5;
        for x in min_x..max_x {
            let px = x as f32 + 0.5;
            let t = if len2 > 1e-6 {
                (((px - ax) * abx + (py - ay) * aby) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (px - (ax + abx * t)).hypot(py - (ay + aby * t)) - radius;
            let cov = if aa {
                let u = ((0.65 - d) / 1.3).clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            } else if d <= 0.05 {
                1.0
            } else {
                0.0
            };
            if cov <= 0.0 {
                continue;
            }
            let src_a = (cov * 255.0).round().clamp(0.0, 255.0) as u32;
            let idx = (y * w + x) as usize;
            let dst_a = buf[idx] >> 24;
            let out_a = (dst_a + src_a - (dst_a * src_a) / 255).min(255);
            if out_a > 0 {
                buf[idx] = (out_a << 24) | (color_rgb & 0x00FF_FFFF);
            }
        }
    }
}

fn draw_circle_ring(
    buf: &mut [u32],
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    ring_r: f32,
    stroke_r: f32,
    aa: bool,
) {
    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let d = ((px - cx).hypot(py - cy) - ring_r).abs() - stroke_r;
            let cov = if aa {
                let u = ((0.65 - d) / 1.3).clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            } else if d <= 0.05 {
                1.0
            } else {
                0.0
            };
            if cov <= 0.0 {
                continue;
            }
            let src_a = (cov * 255.0).round().clamp(0.0, 255.0) as u32;
            let idx = (y * w + x) as usize;
            let dst_a = buf[idx] >> 24;
            let out_a = (dst_a + src_a - (dst_a * src_a) / 255).min(255);
            if out_a > 0 {
                buf[idx] = (out_a << 24) | 0x0018_1820;
            }
        }
    }
}

fn alpha_at(buf: &[u32], w: u32, x: u32, y: u32) -> u8 {
    (buf[(y * w + x) as usize] >> 24) as u8
}

#[test]
fn stair_steps_and_diagonals_form_one_unbranched_edge() {
    let w = 32;
    let mut skel = vec![0; w * w];
    for i in 3..=26 {
        skel[i * w + i] = 1;
        if i < 18 {
            skel[i * w + i + 1] = 1;
        }
    }
    let (nodes, edges) = build_skeleton_graph(&skel, w, w);
    assert_eq!(nodes.len(), 2);
    assert!(nodes.iter().all(|n| !n.is_junction));
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].pixels.len(), 37);
}

#[test]
fn large_eraser_on_slanted_tip_preserves_neighboring_hairline() {
    // 画布旋转后看到的横线在像素网格中呈长阶梯。68px 的橡皮只碰到斜线末端。
    let w = 192u32;
    let mut buf = vec![0; (w * w) as usize];
    draw_line(
        &mut buf, w, w, 56.0, 156.0, 136.0, 36.0, 0.7, 0x132431, true,
    );
    draw_line(
        &mut buf, w, w, 84.0, 21.0, 108.0, 171.0, 1.1, 0x132431, true,
    );
    let before = buf.clone();
    let hit = IntersectErasePoint {
        x: 70.91,
        y: 39.3,
        radius: 34.0,
    };
    let res = erase_intersecting_lines_in_place(&mut buf, w, w, &[hit], None, false);

    assert_eq!(res.erased_edges, 1);
    for y in 0..w {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if y <= 90 && x < 96 {
                assert_eq!(buf[i], 0, "目标分支 ({x},{y}) 残留");
            }
            if x >= 98 || y >= 99 {
                assert_eq!(buf[i], before[i], "保留分支 ({x},{y}) 被修改");
            }
        }
    }
}

#[test]
fn oblique_crossings_only_modify_the_hit_arm_and_its_overlap() {
    let w = 116u32;
    let (cx, cy) = (58.2, 58.15);
    // 包含细线穿过粗线、粗线穿过细线、硬边像素线和极细抗锯齿线。
    for (r, arm_r, aa) in [
        (1.0, 3.0, true),
        (3.5, 1.2, true),
        (0.6, 0.6, false),
        (0.55, 0.55, true),
    ] {
        for angle in [-176.0_f32, -92.0, -56.0, 12.0, 44.0, 52.0, 72.0, 124.0] {
            let (dy, dx) = angle.to_radians().sin_cos();
            let mut bar = vec![0; (w * w) as usize];
            draw_line(
                &mut bar,
                w,
                w,
                cx - dx * 48.0,
                cy - dy * 48.0,
                cx + dx * 48.0,
                cy + dy * 48.0,
                r,
                0x123456,
                aa,
            );
            for cross in [30.0_f32, 43.0, 90.0, 135.0] {
                let (ay, ax) = (angle - cross).to_radians().sin_cos();
                let mut buf = bar.clone();
                draw_line(
                    &mut buf,
                    w,
                    w,
                    cx - ax * 48.0,
                    cy - ay * 48.0,
                    cx + ax * 48.0,
                    cy + ay * 48.0,
                    arm_r,
                    0x123456,
                    aa,
                );
                let hit = IntersectErasePoint {
                    x: cx + ax * 35.0,
                    y: cy + ay * 35.0,
                    radius: 3.5,
                };
                let before = buf.clone();
                let res = erase_intersecting_lines_in_place(&mut buf, w, w, &[hit], None, false);
                assert_eq!(res.erased_edges, 1);
                // 两线半宽与两侧 AA 边缘沿交角投影，界外不应有任何混合像素。
                let overlap = (r + arm_r + 1.5) / cross.to_radians().sin();
                for (i, &px) in before.iter().enumerate() {
                    if px == 0 {
                        continue;
                    }
                    let x = (i as u32 % w) as f32 + 0.5 - cx;
                    let y = (i as u32 / w) as f32 + 0.5 - cy;
                    if x.hypot(y) > overlap {
                        let erased = bar[i] == 0 && x * ax + y * ay > 0.0;
                        assert_eq!(
                            buf[i],
                            if erased { 0 } else { px },
                            "r={r}/{arm_r}, {angle}° 交 {cross}°，相对位置 ({x},{y})"
                        );
                    }
                    // 即使在重叠区，保留线的实心部分也不能被切断。
                    if bar[i] >> 24 == 255 {
                        assert!(
                            buf[i] >> 24 >= 180,
                            "主干变淡 r={r}/{arm_r}, {angle}° 交 {cross}°，相对位置 ({x},{y})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn erase_includes_faint_tip_at_canvas_boundary_but_keeps_unconnected_ink() {
    let w = 32u32;
    let mut buf = vec![0; (w * w) as usize];
    for y in 1..30 {
        buf[(y * w + 16) as usize] = 0xff00_0000;
    }
    buf[16] = 0x0300_0000;
    buf[19] = 0x0300_0000;
    let hit = IntersectErasePoint {
        x: 16.5,
        y: 10.5,
        radius: 2.0,
    };
    let res = erase_intersecting_lines_in_place(&mut buf, w, w, &[hit], None, false);
    assert_eq!(buf[16], 0);
    assert_eq!(buf[19], 0x0300_0000);
    assert_eq!(res.dirty_rect, Some((16, 0, 17, 30)));
}

#[test]
fn neighboring_t_junctions_keep_an_independent_middle_segment() {
    let w = 80u32;
    let mut buf = vec![0; (w * w) as usize];
    draw_line(&mut buf, w, w, 8.0, 40.0, 72.0, 40.0, 1.5, 0, true);
    draw_line(&mut buf, w, w, 35.0, 8.0, 35.0, 40.0, 1.5, 0, true);
    draw_line(&mut buf, w, w, 45.0, 40.0, 45.0, 72.0, 1.5, 0, true);
    let hit = IntersectErasePoint {
        x: 40.0,
        y: 40.0,
        radius: 1.0,
    };
    let res = erase_intersecting_lines_in_place(&mut buf, w, w, &[hit], None, false);
    assert_eq!(res.erased_edges, 1);
    assert_eq!(alpha_at(&buf, w, 40, 40), 0);
    for (x, y) in [(35, 20), (45, 60), (25, 40), (55, 40)] {
        assert_eq!(alpha_at(&buf, w, x, y), 255);
    }
}

#[test]
fn hard_1px_cross_erases_only_touched_arm_without_aa_bleed() {
    let (w, h) = (41u32, 41u32);
    let mut buf = vec![0u32; (w * h) as usize];
    // 1px 硬边十字交叉于 (20, 20)
    for x in 4..=36 {
        buf[(20 * w + x) as usize] = 0xFF00_0000;
    }
    for y in 4..=36 {
        buf[(y * w + 20) as usize] = 0xFF00_0000;
    }

    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 20.5,
            y: 10.5,
            radius: 2.0,
        }],
        None,
        false,
    );
    assert!(!res.detected_antialias, "硬边像素线不应误判为抗锯齿");
    assert_eq!(res.erased_edges, 1);

    // 上方支线 (y = 4..=19) 应彻底清零
    for y in 4..=19 {
        assert_eq!(alpha_at(&buf, w, 20, y), 0, "上支线 y={y} 应被彻底擦除");
    }
    // 交点及横线、下方支线应 100% 硬边完整保留
    for x in 4..=36 {
        assert_eq!(alpha_at(&buf, w, x, 20), 255, "横线 x={x} 应完整保留");
    }
    for y in 20..=36 {
        assert_eq!(alpha_at(&buf, w, 20, y), 255, "下支线 y={y} 应完整保留");
    }
    // 不允许引入任何半透明杂点
    for &px in &buf {
        let a = (px >> 24) as u8;
        assert!(a == 0 || a == 255, "硬边模式不得引入半透明像素 alpha={a}");
    }
}

#[test]
fn antialiased_cross_erases_arm_cleanly_and_restores_aa_junction() {
    let (w, h) = (120u32, 120u32);
    let mut expected_kept = vec![0u32; (w * h) as usize];
    // 完整横线 + 下半竖线（作为理想参考）
    draw_line(
        &mut expected_kept,
        w,
        h,
        15.0,
        60.0,
        105.0,
        60.0,
        3.0,
        0x0010_1010,
        true,
    );
    draw_line(
        &mut expected_kept,
        w,
        h,
        60.0,
        60.0,
        60.0,
        105.0,
        2.5,
        0x0010_1010,
        true,
    );

    let mut buf = vec![0u32; (w * h) as usize];
    draw_line(
        &mut buf,
        w,
        h,
        15.0,
        60.0,
        105.0,
        60.0,
        3.0,
        0x0010_1010,
        true,
    );
    draw_line(
        &mut buf,
        w,
        h,
        60.0,
        15.0,
        60.0,
        105.0,
        2.5,
        0x0010_1010,
        true,
    );

    // 划过上方竖线出头
    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[
            IntersectErasePoint {
                x: 52.0,
                y: 32.0,
                radius: 4.0,
            },
            IntersectErasePoint {
                x: 68.0,
                y: 32.0,
                radius: 4.0,
            },
        ],
        None,
        false,
    );
    assert!(res.detected_antialias, "应自动检测到抗锯齿线稿");
    assert_eq!(res.erased_edges, 1);

    // 上方出头区域 (y = 10..52) 含所有 AA 光晕必须彻底归零（零灰边残留）
    for y in 10..52 {
        for x in 50..70 {
            assert_eq!(
                alpha_at(&buf, w, x, y),
                0,
                "上方被擦除线条 ({x},{y}) 不得残留任何 AA 灰边"
            );
        }
    }
    // 横线中心线应 100% 完整，无任何缺口
    for x in 18..=102 {
        assert_eq!(
            alpha_at(&buf, w, x, 60),
            255,
            "横线中心 x={x} 不得被啃出缺口"
        );
    }
    // 下方支线完整保留
    for y in 62..=100 {
        assert_eq!(alpha_at(&buf, w, 60, y), 255, "下支线 y={y} 应完整保留");
    }
    // 交点上缘（横线上边缘 y=56..=58, x=57..=63）应具有平滑抗锯齿过渡，且贴近参考图
    let mut junction_mae = 0u64;
    let mut junction_cnt = 0u64;
    for y in 54..66 {
        for x in 52..68 {
            let da =
                (alpha_at(&buf, w, x, y) as i32 - alpha_at(&expected_kept, w, x, y) as i32).abs();
            junction_mae += da as u64;
            junction_cnt += 1;
        }
    }
    let avg_err = junction_mae as f32 / junction_cnt as f32;
    assert!(
        avg_err < 14.0,
        "交点区域抗锯齿重建平均误差应很小，实际 avg_err={avg_err:.2}"
    );
}

#[test]
fn acute_30_deg_thick_cross_merges_junction_and_erases_single_arm() {
    let (w, h) = (180u32, 180u32);
    let mut buf = vec![0u32; (w * h) as usize];
    // 水平粗线 (r=4) 与 30° 斜交粗线 (r=3.5) 交于 (90, 90)
    draw_line(
        &mut buf,
        w,
        h,
        20.0,
        90.0,
        160.0,
        90.0,
        4.0,
        0x0010_1010,
        true,
    );
    let rad = 30.0f32.to_radians();
    let dx = 70.0 * rad.cos();
    let dy = 70.0 * rad.sin();
    draw_line(
        &mut buf,
        w,
        h,
        90.0 - dx,
        90.0 - dy,
        90.0 + dx,
        90.0 + dy,
        3.5,
        0x0010_1010,
        true,
    );

    // 仅擦除右上斜腿（从交点向右下/左上之一：这里擦左上腿 (90-dx*0.6, 90-dy*0.6)）
    let hit_x = 90.0 - dx * 0.65;
    let hit_y = 90.0 - dy * 0.65;
    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: hit_x,
            y: hit_y,
            radius: 5.0,
        }],
        None,
        false,
    );
    assert_eq!(
        res.erased_edges, 1,
        "30° 粗线斜交应精确只擦除被碰到的 1 条腿"
    );

    // 左上被擦除腿应彻底清空
    assert_eq!(alpha_at(&buf, w, hit_x as u32, hit_y as u32), 0);
    // 其余三条腿（左水平、右水平、右下斜腿）保持完整
    assert_eq!(alpha_at(&buf, w, 40, 90), 255);
    assert_eq!(alpha_at(&buf, w, 140, 90), 255);
    assert_eq!(
        alpha_at(
            &buf,
            w,
            (90.0 + dx * 0.65) as u32,
            (90.0 + dy * 0.65) as u32
        ),
        255
    );
    // 交点中心水平主干保持完整
    assert_eq!(alpha_at(&buf, w, 90, 90), 255);
}

#[test]
fn hash_grid_middle_segment_erases_between_two_intersections() {
    let (w, h) = (160u32, 160u32);
    let mut buf = vec![0u32; (w * h) as usize];
    // 井字格：两条竖线 x=50, x=110，两条横线 y=50, y=110
    draw_line(
        &mut buf,
        w,
        h,
        50.0,
        20.0,
        50.0,
        140.0,
        2.5,
        0x0000_0000,
        true,
    );
    draw_line(
        &mut buf,
        w,
        h,
        110.0,
        20.0,
        110.0,
        140.0,
        2.5,
        0x0000_0000,
        true,
    );
    draw_line(
        &mut buf,
        w,
        h,
        20.0,
        50.0,
        140.0,
        50.0,
        2.5,
        0x0000_0000,
        true,
    );
    draw_line(
        &mut buf,
        w,
        h,
        20.0,
        110.0,
        140.0,
        110.0,
        2.5,
        0x0000_0000,
        true,
    );

    // 擦除上横线中间段 (x=50..110, y=50)
    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 80.0,
            y: 50.0,
            radius: 4.0,
        }],
        None,
        false,
    );
    assert_eq!(res.erased_edges, 1);
    // 中间段彻底清空
    for x in 56..=104 {
        assert_eq!(alpha_at(&buf, w, x, 50), 0, "中间段 x={x} 应清空");
    }
    // 两侧外伸段与两条竖线完好无损
    assert_eq!(alpha_at(&buf, w, 30, 50), 255);
    assert_eq!(alpha_at(&buf, w, 130, 50), 255);
    assert_eq!(alpha_at(&buf, w, 50, 50), 255);
    assert_eq!(alpha_at(&buf, w, 110, 50), 255);
    assert_eq!(alpha_at(&buf, w, 80, 110), 255);
}

#[test]
fn single_stroke_sweeps_multiple_overhangs() {
    let (w, h) = (180u32, 120u32);
    let mut buf = vec![0u32; (w * h) as usize];
    // 一条水平基线 + 3 条竖直交叉线
    draw_line(
        &mut buf,
        w,
        h,
        15.0,
        60.0,
        165.0,
        60.0,
        2.5,
        0x0000_0000,
        true,
    );
    for &vx in &[45.0, 90.0, 135.0] {
        draw_line(&mut buf, w, h, vx, 20.0, vx, 100.0, 2.0, 0x0000_0000, true);
    }

    // 一笔横向划过全部 3 根上方出头
    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[
            IntersectErasePoint {
                x: 30.0,
                y: 35.0,
                radius: 4.0,
            },
            IntersectErasePoint {
                x: 150.0,
                y: 35.0,
                radius: 4.0,
            },
        ],
        None,
        false,
    );
    assert_eq!(res.erased_edges, 3);
    for &vx in &[45u32, 90, 135] {
        assert_eq!(alpha_at(&buf, w, vx, 30), 0, "上方出头 vx={vx} 应清空");
        assert_eq!(alpha_at(&buf, w, vx, 60), 255, "交点 vx={vx} 应保留");
        assert_eq!(alpha_at(&buf, w, vx, 85), 255, "下方线段 vx={vx} 应保留");
    }
}

#[test]
fn circle_bisected_by_diameter_erases_one_semicircle_only() {
    let (w, h) = (140u32, 140u32);
    let mut buf = vec![0u32; (w * h) as usize];
    draw_circle_ring(&mut buf, w, h, 70.0, 70.0, 40.0, 2.5, true);
    draw_line(
        &mut buf,
        w,
        h,
        20.0,
        70.0,
        120.0,
        70.0,
        2.5,
        0x0018_1820,
        true,
    );

    // 擦除上半圆弧 (70, 30)
    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 70.0,
            y: 30.0,
            radius: 4.0,
        }],
        None,
        false,
    );
    assert_eq!(res.erased_edges, 1);
    assert_eq!(alpha_at(&buf, w, 70, 30), 0, "上半圆弧应被擦除");
    assert_eq!(alpha_at(&buf, w, 70, 110), 255, "下半圆弧应完整保留");
    assert_eq!(alpha_at(&buf, w, 70, 70), 255, "直径横线应完整保留");
}

#[test]
fn isolated_line_without_intersection_is_erased_completely() {
    let (w, h) = (100u32, 100u32);
    let mut buf = vec![0u32; (w * h) as usize];
    draw_line(
        &mut buf,
        w,
        h,
        15.0,
        50.0,
        85.0,
        50.0,
        2.5,
        0x0000_0000,
        true,
    );
    // 另一条不连通的独立线，绝对不能被误伤
    draw_line(
        &mut buf,
        w,
        h,
        15.0,
        80.0,
        85.0,
        80.0,
        2.5,
        0x0000_0000,
        true,
    );

    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 50.0,
            y: 50.0,
            radius: 4.0,
        }],
        None,
        false,
    );
    assert!(res.modified_pixels > 0);
    for x in 10..90 {
        assert_eq!(alpha_at(&buf, w, x, 50), 0, "孤立线应整条清空");
    }
    assert_eq!(alpha_at(&buf, w, 50, 80), 255, "不连通的另一条线不得受影响");
}

#[test]
fn respects_selection_mask_and_alpha_lock() {
    let (w, h) = (100u32, 100u32);
    let mut buf = vec![0u32; (w * h) as usize];
    draw_line(
        &mut buf,
        w,
        h,
        10.0,
        50.0,
        90.0,
        50.0,
        2.5,
        0x0000_0000,
        true,
    );

    // 1. alpha_lock 必须完全保护
    let locked = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 50.0,
            y: 50.0,
            radius: 5.0,
        }],
        None,
        true,
    );
    assert_eq!(locked.modified_pixels, 0);
    assert_eq!(alpha_at(&buf, w, 50, 50), 255);

    // 2. 选区仅包含左半边 (x < 50)
    let mut mask = vec![0u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..50 {
            mask[(y * w + x) as usize] = 255;
        }
    }
    let masked = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 30.0,
            y: 50.0,
            radius: 5.0,
        }],
        Some(&mask),
        false,
    );
    assert!(masked.modified_pixels > 0);
    assert_eq!(alpha_at(&buf, w, 25, 50), 0, "选区内应被擦除");
    assert_eq!(alpha_at(&buf, w, 70, 50), 255, "选区外必须保留");
}

#[test]
fn solid_filled_background_triggers_safe_stroke_fallback() {
    let (w, h) = (120u32, 120u32);
    let mut buf = vec![0xFFFF_FFFFu32; (w * h) as usize];
    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 60.0,
            y: 60.0,
            radius: 6.0,
        }],
        None,
        false,
    );
    assert!(res.fell_back_to_stroke_erase, "纯白满屏背景应触发安全回退");
    assert_eq!(alpha_at(&buf, w, 60, 60), 0, "笔刷中心应被擦除");
    assert_eq!(
        alpha_at(&buf, w, 10, 10),
        255,
        "远离笔刷的背景绝不能被误清空"
    );
}

#[test]
fn hard_1px_diagonal_45_cross_horizontal_clean() {
    let (w, h) = (41u32, 41u32);
    let mut buf = vec![0u32; (w * h) as usize];
    for x in 4..=36 {
        buf[(20 * w + x) as usize] = 0xFF00_0000;
    }
    for d in 4..=36 {
        buf[(d * w + d) as usize] = 0xFF00_0000;
    }
    // 擦除左上 45° 支线 (10, 10)
    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 10.5,
            y: 10.5,
            radius: 2.0,
        }],
        None,
        false,
    );
    assert!(!res.detected_antialias);
    assert_eq!(res.erased_edges, 1);
    for d in 4..=18 {
        assert_eq!(
            alpha_at(&buf, w, d, d),
            0,
            "左上 45° 支线 ({d},{d}) 应彻底擦除"
        );
    }
    for x in 4..=36 {
        assert_eq!(alpha_at(&buf, w, x, 20), 255, "水平线 x={x} 应完整保留");
    }
    for d in 21..=36 {
        assert_eq!(
            alpha_at(&buf, w, d, d),
            255,
            "右下 45° 支线 ({d},{d}) 应完整保留"
        );
    }
}

#[test]
fn thick_line_crossed_by_thin_line_preserves_thick_edge_and_erases_short_overhang() {
    let (w, h) = (160u32, 160u32);
    let mut buf = vec![0u32; (w * h) as usize];
    // 12px 粗水平线 (r=6) 于 y=80
    draw_line(
        &mut buf,
        w,
        h,
        20.0,
        80.0,
        140.0,
        80.0,
        6.0,
        0x0010_1010,
        true,
    );
    // 3px 细竖线 (r=1.5) 于 x=80，上方仅出头 6px（y=68 到粗线上缘 y=74）
    draw_line(
        &mut buf,
        w,
        h,
        80.0,
        68.0,
        80.0,
        130.0,
        1.5,
        0x0010_1010,
        true,
    );

    // 碰触上方短出头 (80, 69)
    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 80.0,
            y: 69.0,
            radius: 3.0,
        }],
        None,
        false,
    );
    assert_eq!(res.erased_edges, 1, "短出头不应被误剪枝，应成功识别并擦除");
    assert_eq!(alpha_at(&buf, w, 80, 69), 0, "上方短出头应被擦除");
    // 粗线主体 (y=76..=84) 在交点处必须 100% 完整，无任何缺口
    for y in 76..=84 {
        assert_eq!(alpha_at(&buf, w, 80, y), 255, "粗线交点 y={y} 不得被啃缺");
    }
    // 下方细线完整保留
    assert_eq!(alpha_at(&buf, w, 80, 115), 255);
}

#[test]
fn t_junction_erases_stem_leaving_bar_pristine() {
    let (w, h) = (140u32, 140u32);
    let mut ref_bar = vec![0u32; (w * h) as usize];
    draw_line(
        &mut ref_bar,
        w,
        h,
        20.0,
        70.0,
        120.0,
        70.0,
        3.5,
        0x0010_1010,
        true,
    );

    let mut buf = ref_bar.clone();
    // T 字竖支从横线中心 (70, 70) 向下延伸到 (70, 120)
    draw_line(
        &mut buf,
        w,
        h,
        70.0,
        70.0,
        70.0,
        120.0,
        3.0,
        0x0010_1010,
        true,
    );

    let res = erase_intersecting_lines_in_place(
        &mut buf,
        w,
        h,
        &[IntersectErasePoint {
            x: 70.0,
            y: 95.0,
            radius: 5.0,
        }],
        None,
        false,
    );
    assert_eq!(res.erased_edges, 1);
    // 竖支彻底清空
    for y in 78..=120 {
        assert_eq!(alpha_at(&buf, w, 70, y), 0, "T 字竖支 y={y} 应清空");
    }
    // 整个横线（含交点处下边缘 AA）与从未画过竖支的参考图高度一致
    let mut total_err = 0u64;
    let mut cnt = 0u64;
    for y in 62..78 {
        for x in 55..85 {
            total_err += (alpha_at(&buf, w, x, y) as i32 - alpha_at(&ref_bar, w, x, y) as i32)
                .unsigned_abs() as u64;
            cnt += 1;
        }
    }
    let mae = total_err as f32 / cnt as f32;
    assert!(mae < 10.0, "T 字横线还原误差应极低，实际 mae={mae:.2}");
}
