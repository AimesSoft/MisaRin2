use super::*;

fn params() -> CompositeParams {
    CompositeParams {
        paint_w: 100.0,
        paint_h: 100.0,
        scale_factor: 1.0,
        canvas_w: 100,
        canvas_h: 100,
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
        rotation_deg: 0.0,
        show_pixel_grid: false,
        filter_mode: 1,
        is_dark: false,
        backdrop_rgb: 0xECECEF,
        paper_border_rgb: 0xBCBCC6,
    }
}

#[test]
fn dirty_output_rect_expands_and_clamps_at_identity() {
    let p = params();
    // Canvas 0..100 centered in 100x100 output; dirty rect + 1.5px canvas
    // margin (floor/ceil -> 8..32) + 4px screen margin -> 4..36.
    assert_eq!(
        dirty_output_rect(&p, 100, 100, 10, 10, 20, 20),
        Some((4, 4, 36, 36))
    );
    assert_eq!(
        dirty_output_rect(&p, 100, 100, 0, 0, 8, 8),
        Some((0, 0, 14, 14))
    );
    assert_eq!(dirty_output_rect(&p, 100, 100, 10, 10, 0, 20), None);
}

#[test]
fn dirty_output_rect_follows_zoom_pan_and_rotation() {
    let mut p = params();
    p.zoom = 0.5;
    // Canvas covers 50x50 at the viewport center (25..75).
    assert_eq!(
        dirty_output_rect(&p, 100, 100, 0, 0, 100, 100),
        Some((21, 21, 79, 79))
    );

    p.zoom = 1.0;
    p.pan_x = 10.0;
    p.pan_y = -5.0;
    assert_eq!(
        dirty_output_rect(&p, 100, 100, 10, 10, 20, 20),
        Some((14, 0, 46, 31))
    );

    let unrotated =
        dirty_output_rect(&params(), 100, 100, 10, 40, 60, 10).expect("unrotated rect");
    let rotated_p = CompositeParams {
        rotation_deg: 90.0,
        ..params()
    };
    let rotated =
        dirty_output_rect(&rotated_p, 100, 100, 10, 40, 60, 10).expect("rotated rect");
    assert!(rotated.0 < rotated.2 && rotated.1 < rotated.3);
    assert!(rotated.2 <= 100 && rotated.3 <= 100);
    let (unrotated_w, unrotated_h) = (unrotated.2 - unrotated.0, unrotated.3 - unrotated.1);
    let (rotated_w, rotated_h) = (rotated.2 - rotated.0, rotated.3 - rotated.1);
    // A 90-degree rotation swaps the dirty area's axis-aligned extents.
    assert!(unrotated_w > unrotated_h);
    assert!(rotated_w < rotated_h);
    assert!(rotated_w.abs_diff(unrotated_h) <= 1);
    assert!(rotated_h.abs_diff(unrotated_w) <= 1);
}

#[test]
fn dirty_output_rect_respects_dpr_and_output_bounds() {
    let p = CompositeParams {
        paint_w: 50.0,
        paint_h: 50.0,
        ..params()
    };
    // 2x output backs a 50x50 paint area; canvas overflow is clamped.
    let rect = dirty_output_rect(&p, 100, 100, 0, 0, 100, 100).expect("dpr rect");
    assert_eq!(rect, (0, 0, 100, 100));
}

#[test]
fn capped_high_dpi_output_maps_last_tile_to_full_logical_paint_area() {
    assert_eq!(composite_output_dimensions(800.0, 600.0, 1.0), (800, 600));
    assert_eq!(composite_output_dimensions(800.0, 600.0, 2.0), (1600, 1200));

    // 2560x1440 at 2x would be 5120x2880; the composite is uniformly
    // capped to 2048x1152. Tile coordinates are output pixels, so they
    // must map back with the effective output scale (1.25x), not the
    // window scale factor (2x), or the right/bottom of the viewport is cut.
    let (paint_w, paint_h) = (2560.0, 1440.0);
    let (out_w, out_h) = composite_output_dimensions(paint_w, paint_h, 2.0);
    assert_eq!((out_w, out_h), (2048, 1152));
    let last_x = ((out_w - 1) / TILE_SIZE) * TILE_SIZE;
    let last_y = ((out_h - 1) / TILE_SIZE) * TILE_SIZE;
    let last_w = (out_w - last_x).min(TILE_SIZE);
    let last_h = (out_h - last_y).min(TILE_SIZE);
    let (tx, ty, tw, th) = logical_rect_for_output_rect(
        last_x, last_y, last_w, last_h, paint_w, paint_h, out_w, out_h,
    );
    assert!((tx + tw - paint_w as f32).abs() < 0.01);
    assert!((ty + th - paint_h as f32).abs() < 0.01);

    // Adjacent tiles under fractional HiDPI (1.5x) must share exact f32 edges
    // so no 1px seam opens between neighboring tiles.
    let (frac_w, frac_h) = (1001.0, 667.0);
    let (fout_w, fout_h) = composite_output_dimensions(frac_w, frac_h, 1.5);
    let cols = fout_w.div_ceil(TILE_SIZE);
    for col in 0..cols.saturating_sub(1) {
        let x0 = col * TILE_SIZE;
        let w0 = (fout_w - x0).min(TILE_SIZE);
        let x1 = (col + 1) * TILE_SIZE;
        let w1 = (fout_w - x1).min(TILE_SIZE);
        let (lx0, _, ltw0, _) =
            logical_rect_for_output_rect(x0, 0, w0, TILE_SIZE, frac_w, frac_h, fout_w, fout_h);
        let (lx1, _, _, _) =
            logical_rect_for_output_rect(x1, 0, w1, TILE_SIZE, frac_w, frac_h, fout_w, fout_h);
        assert_eq!(lx0 + ltw0, lx1);
    }
}

#[test]
fn low_zoom_selects_trilinear_mip_blend() {
    // 0.4x minification sits between mip 1 and mip 2.
    let (lo, hi, frac) = mip_lod_levels(0.4);
    assert_eq!((lo, hi), (1, 2));
    assert!((frac - ((1.0 / 0.4f64).log2() - 1.0)).abs() < 1e-12);

    // 0.28x was previously clamped to a single mip level; it must keep a
    // nonzero secondary weight so low-zoom curves do not alias.
    let (lo, hi, frac) = mip_lod_levels(0.28);
    assert_eq!((lo, hi), (1, 2));
    assert!(frac > 0.75 && frac < 1.0);

    // Exact power-of-two minification uses the matching mip only.
    assert_eq!(mip_lod_levels(1.0), (0, 0, 0.0));
    assert_eq!(mip_lod_levels(0.5), (1, 1, 0.0));
    assert_eq!(mip_lod_levels(0.25), (2, 2, 0.0));
    assert_eq!(mip_lod_levels(0.125), (3, 3, 0.0));

    // Very small scales clamp to the deepest mip.
    let (lo, hi, frac) = mip_lod_levels(1.0 / 64.0);
    assert_eq!(lo, MAX_MIP_LEVEL);
    assert_eq!(hi, MAX_MIP_LEVEL);
    assert_eq!(frac, 0.0);
    assert_eq!(mip_lod_levels(0.0), (0, 0, 0.0));
}

fn make_source(w: u32, h: u32, pixels: Vec<u8>) -> SourceCanvasCache {
    let mut src = SourceCanvasCache::new();
    src.width = w;
    src.height = h;
    src.bgra_premul = pixels;
    src.has_pixels = true;
    src
}

fn set_px(buf: &mut [u8], w: u32, x: u32, y: u32, bgra: [u8; 4]) {
    let i = (y as usize * w as usize + x as usize) * 4;
    buf[i..i + 4].copy_from_slice(&bgra);
}

#[test]
fn odd_dimension_downsampling_preserves_trailing_edges_and_alignment() {
    // 5x3 canvas with bright pixels ONLY on the trailing right column (x=4)
    // and trailing bottom row (y=2), which naive 2x2 box filtering drops.
    let (w, h) = (5u32, 3u32);
    let mut base = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        set_px(&mut base, w, w - 1, y, [0, 0, 200, 200]);
    }
    for x in 0..w {
        set_px(&mut base, w, x, h - 1, [0, 180, 0, 180]);
    }
    set_px(&mut base, w, w - 1, h - 1, [200, 200, 200, 240]);

    let mut src = make_source(w, h, base);
    let (m1_w, m1_h, m1) = src.ensure_mip_level(1).expect("mip 1");
    assert_eq!((m1_w, m1_h), (2, 1));
    // Both mip 1 pixels must see the trailing bottom row; pixel (1,0) must
    // also capture the trailing right column (x=4).
    assert!(m1[1] > 0 && m1[3] > 0, "left mip pixel lost bottom row");
    assert!(m1[6] > 0 && m1[7] > 0, "right mip pixel lost right column");
    for px in m1.chunks_exact(4) {
        assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
    }

    let (m2_w, m2_h, m2) = src.ensure_mip_level(2).expect("mip 2");
    assert_eq!((m2_w, m2_h), (1, 1));
    assert!(m2[3] > 0);
    assert!(m2[0] <= m2[3] && m2[1] <= m2[3] && m2[2] <= m2[3]);

    // 19x11 multi-level odd chain: 19x11 -> 9x5 -> 4x2 -> 2x1 -> 1x1.
    let (w19, h11) = (19u32, 11u32);
    let mut edge_only = vec![0u8; (w19 * h11 * 4) as usize];
    set_px(&mut edge_only, w19, w19 - 1, h11 - 1, [255, 128, 64, 255]);
    let mut src19 = make_source(w19, h11, edge_only);
    for level in 1..=4 {
        let (mw, mh, data) = src19.ensure_mip_level(level).expect("mip level");
        let last = ((mh as usize - 1) * mw as usize + (mw as usize - 1)) * 4;
        assert!(
            data[last + 3] > 0,
            "bottom-right corner vanished at mip level {level}"
        );
        for px in data.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }

    // 1000x1000 canvas hits odd halving at level 3 -> 4 (125x125 -> 62x62)
    // and level 4 -> 5 (62x62 -> 31x31). Verify spatial alignment across
    // mip 3 and mip 4 for a bright bar near the right edge.
    let (w1k, h1k) = (1000u32, 1000u32);
    let mut canvas = vec![0u8; (w1k * h1k * 4) as usize];
    for y in 400..600 {
        for x in 960..1000 {
            set_px(&mut canvas, w1k, x, y, [240, 240, 240, 240]);
        }
    }
    let mut src1k = make_source(w1k, h1k, canvas);
    let (m3w, m3h, _) = src1k.ensure_mip_level(3).expect("mip 3");
    assert_eq!((m3w, m3h), (125, 125));
    let (m4w, m4h, _) = src1k.ensure_mip_level(4).expect("mip 4");
    assert_eq!((m4w, m4h), (62, 62));
    let (m5w, m5h, _) = src1k.ensure_mip_level(5).expect("mip 5");
    assert_eq!((m5w, m5h), (31, 31));

    let v3 = mip_view_for(&src1k, 3, w1k as f64, h1k as f64).expect("view 3");
    let v4 = mip_view_for(&src1k, 4, w1k as f64, h1k as f64).expect("view 4");
    // Rightmost canvas edge (cx=999.5, cy=500.0) must remain bright in both
    // mip 3 and mip 4 without right-edge dropout or coordinate drift.
    let (_, _, _, a3_edge) = v3.sample_bilinear(999.5, 500.0);
    let (_, _, _, a4_edge) = v4.sample_bilinear(999.5, 500.0);
    assert_eq!(a3_edge, 240);
    assert_eq!(a4_edge, 240);
    // Far left of the bar (cx=940.0, cy=500.0) must stay transparent in both.
    let (_, _, _, a3_out) = v3.sample_bilinear(940.0, 500.0);
    let (_, _, _, a4_out) = v4.sample_bilinear(940.0, 500.0);
    assert_eq!(a3_out, 0);
    assert_eq!(a4_out, 0);
}

#[test]
fn dirty_rect_mip_updates_match_full_rebuild_on_odd_sizes() {
    for &(w, h) in &[(5u32, 3u32), (19u32, 11u32), (17u32, 17u32)] {
        let mut initial = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let a = (((x * 37 + y * 53) % 200) + 55) as u8;
                let r = ((x * 29) % (a as u32 + 1)) as u8;
                let g = ((y * 41) % (a as u32 + 1)) as u8;
                let b = (((x + y) * 19) % (a as u32 + 1)) as u8;
                set_px(&mut initial, w, x, y, [b, g, r, a]);
            }
        }
        let mut incremental = make_source(w, h, initial.clone());
        // Materialize all mip levels up front.
        assert!(incremental.ensure_mip_level(MAX_MIP_LEVEL).is_some());

        // Test single-pixel updates at corners, odd/even junctions, and
        // trailing edges, plus a multi-rect stroke before rebuilding.
        let rects = [
            (0, 0, 1, 1),
            (2, 1, 1, 1),
            (w - 1, h - 1, 1, 1),
            (w - 2, 0, 2, 1),
            (w / 2, h / 2, 2.min(w - w / 2), 2.min(h - h / 2)),
        ];
        let mut updated = initial;
        for (step, &(rx, ry, rw, rh)) in rects.iter().enumerate() {
            for dy in 0..rh {
                for dx in 0..rw {
                    let px = [
                        ((step as u8).wrapping_mul(43)).min(220),
                        ((step as u8).wrapping_mul(71)).min(220),
                        ((step as u8).wrapping_mul(97)).min(220),
                        220,
                    ];
                    set_px(&mut updated, w, rx + dx, ry + dy, px);
                    set_px(&mut incremental.bgra_premul, w, rx + dx, ry + dy, px);
                }
            }
            incremental.mark_mips_dirty_rect(rx, ry, rw, rh);

            let mut fresh = make_source(w, h, updated.clone());
            assert!(fresh.ensure_mip_level(MAX_MIP_LEVEL).is_some());
            assert!(incremental.ensure_mip_level(MAX_MIP_LEVEL).is_some());
            for level in 1..=MAX_MIP_LEVEL {
                let (fw, fh, fdata) = fresh.ensure_mip_level(level).expect("fresh mip");
                let (iw, ih, idata) = incremental
                    .ensure_mip_level(level)
                    .expect("incremental mip");
                assert_eq!((iw, ih), (fw, fh));
                assert_eq!(
                    idata, fdata,
                    "mip {level} mismatch on {w}x{h} after dirty rect ({rx},{ry},{rw},{rh})"
                );
            }
        }
    }
}

#[test]
fn mip_view_validation_and_sampling_boundaries() {
    let empty = SourceCanvasCache::new();
    assert!(mip_view_for(&empty, 0, 10.0, 10.0).is_none());

    // Guard must reject `!has_pixels` even when backing buffers are populated.
    let mut stale = make_source(2, 2, vec![255u8; 16]);
    stale.has_pixels = false;
    assert!(mip_view_for(&stale, 0, 2.0, 2.0).is_none());

    // MipView::new rejects invalid dimensions, non-finite canvas extents, and short buffers.
    let one_px = [10u8, 20, 30, 200];
    assert!(MipView::new(&one_px, 0, 1, 1.0, 1.0).is_none());
    assert!(MipView::new(&one_px, 1, 0, 1.0, 1.0).is_none());
    assert!(MipView::new(&one_px, 1, 1, f64::NAN, 1.0).is_none());
    assert!(MipView::new(&one_px, 1, 1, 1.0, f64::INFINITY).is_none());
    assert!(MipView::new(&one_px, 1, 1, -1.0, 1.0).is_none());
    assert!(MipView::new(&one_px, 1, 1, 0.0, 1.0).is_none());
    assert!(MipView::new(&one_px[..3], 1, 1, 1.0, 1.0).is_none());

    // 1x1 boundary sampling returns the sole pixel everywhere without panic.
    let v1 = MipView::new(&one_px, 1, 1, 10.0, 10.0).expect("1x1 view");
    assert_eq!(v1.sample_nearest(-5.0, -5.0), (10, 20, 30, 200));
    assert_eq!(v1.sample_nearest(5.0, 5.0), (10, 20, 30, 200));
    assert_eq!(v1.sample_nearest(999.0, 999.0), (10, 20, 30, 200));
    assert_eq!(v1.sample_bilinear(-5.0, -5.0), (10, 20, 30, 200));
    assert_eq!(v1.sample_bilinear(5.0, 5.0), (10, 20, 30, 200));
    assert_eq!(v1.sample_bilinear(999.0, 999.0), (10, 20, 30, 200));

    // 2x2 view bilinear midpoint equals exact average of all four texels.
    let two_by_two = [
        0, 0, 0, 0, // (0,0)
        100, 0, 0, 100, // (1,0)
        0, 200, 0, 200, // (0,1)
        100, 200, 200, 200, // (1,1)
    ];
    let v2 = MipView::new(&two_by_two, 2, 2, 2.0, 2.0).expect("2x2 view");
    assert_eq!(v2.sample_nearest(0.25, 0.25), (0, 0, 0, 0));
    assert_eq!(v2.sample_nearest(1.75, 1.75), (100, 200, 200, 200));
    assert_eq!(v2.sample_bilinear(0.5, 0.5), (0, 0, 0, 0));
    assert_eq!(v2.sample_bilinear(1.5, 1.5), (100, 200, 200, 200));
    assert_eq!(v2.sample_bilinear(1.0, 1.0), (50, 100, 50, 125));
}

#[test]
fn trilinear_weight_quantization_boundaries_avoid_redundant_mips() {
    // Exact power-of-two scales snap to single level with hi_weight = 0.
    assert_eq!(
        resolve_mip_sample_plan(0.5),
        MipSamplePlan {
            primary_level: 1,
            secondary_level: None,
            hi_weight: 0,
        }
    );
    assert_eq!(
        resolve_mip_sample_plan(0.25),
        MipSamplePlan {
            primary_level: 2,
            secondary_level: None,
            hi_weight: 0,
        }
    );

    // Just below 1.0: hi_weight quantizes to 0 -> stay on mip 0 only.
    assert_eq!(
        resolve_mip_sample_plan(0.9999),
        MipSamplePlan {
            primary_level: 0,
            secondary_level: None,
            hi_weight: 0,
        }
    );
    // Just below 0.5: hi_weight quantizes to 0 -> stay on mip 1 only.
    assert_eq!(
        resolve_mip_sample_plan(0.4999),
        MipSamplePlan {
            primary_level: 1,
            secondary_level: None,
            hi_weight: 0,
        }
    );

    // Just above 0.5: hi_weight quantizes to 256 -> promote to single mip 1.
    assert_eq!(
        resolve_mip_sample_plan(0.5001),
        MipSamplePlan {
            primary_level: 1,
            secondary_level: None,
            hi_weight: 0,
        }
    );
    // Just above 0.25: hi_weight quantizes to 256 -> promote to single mip 2.
    assert_eq!(
        resolve_mip_sample_plan(0.25005),
        MipSamplePlan {
            primary_level: 2,
            secondary_level: None,
            hi_weight: 0,
        }
    );

    // Intermediate scale blends lo and hi with weight strictly inside 1..=255.
    let mid = resolve_mip_sample_plan(0.4);
    assert_eq!(mid.primary_level, 1);
    assert_eq!(mid.secondary_level, Some(2));
    assert!((1..=255).contains(&mid.hi_weight));

    // Verify render_tile_region respects quantized boundaries when allocating mips:
    // at 0.9999x (hi_weight == 0, lo == 0), zero mip levels are allocated.
    let mut src = make_source(16, 16, vec![200u8; 16 * 16 * 4]);
    let mut tile = vec![0u8; 32 * 32 * 4];
    let mut p = CompositeParams {
        paint_w: 32.0,
        paint_h: 32.0,
        scale_factor: 1.0,
        canvas_w: 16,
        canvas_h: 16,
        zoom: 0.9999,
        pan_x: 0.0,
        pan_y: 0.0,
        rotation_deg: 0.0,
        show_pixel_grid: false,
        filter_mode: 1,
        is_dark: false,
        backdrop_rgb: 0xECECEF,
        paper_border_rgb: 0xBCBCC6,
    };
    ViewportCompositor::render_tile_region(
        &mut src,
        &p,
        32,
        32,
        0,
        0,
        32,
        32,
        &mut tile,
        (0, 0, 32, 32),
        true,
    );
    assert_eq!(src.mips.len(), 0);

    // At 0.5x (exact power of two), only mip 1 is allocated.
    p.zoom = 0.5;
    ViewportCompositor::render_tile_region(
        &mut src,
        &p,
        32,
        32,
        0,
        0,
        32,
        32,
        &mut tile,
        (0, 0, 32, 32),
        true,
    );
    assert_eq!(src.mips.len(), 1);

    // At 0.5001x (hi_weight == 256), mip 1 is allocated and used as primary.
    let mut src_hi = make_source(16, 16, vec![200u8; 16 * 16 * 4]);
    p.zoom = 0.5001;
    ViewportCompositor::render_tile_region(
        &mut src_hi,
        &p,
        32,
        32,
        0,
        0,
        32,
        32,
        &mut tile,
        (0, 0, 32, 32),
        true,
    );
    assert_eq!(src_hi.mips.len(), 1);

    // At 0.4x (1..=255), both mip 1 and mip 2 are materialized.
    p.zoom = 0.4;
    ViewportCompositor::render_tile_region(
        &mut src,
        &p,
        32,
        32,
        0,
        0,
        32,
        32,
        &mut tile,
        (0, 0, 32, 32),
        true,
    );
    assert_eq!(src.mips.len(), 2);
}

#[test]
fn local_tile_range_tracks_pan_without_rescaling_tiles() {
    let mut p = CompositeParams {
        paint_w: 1024.0,
        paint_h: 768.0,
        scale_factor: 1.0,
        canvas_w: 2048,
        canvas_h: 1536,
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
        rotation_deg: 0.0,
        show_pixel_grid: false,
        filter_mode: 1,
        is_dark: false,
        backdrop_rgb: 0xECECEF,
        paper_border_rgb: 0xBCBCC6,
    };
    let cols = (1024u32 / TILE_SIZE) as i64;
    let rows = (768u32 / TILE_SIZE) as i64;
    assert_eq!(
        visible_local_tile_range(&p, 1024, 768),
        Some((0, 0, cols - 1, rows - 1))
    );

    // Panning shifts which local tiles are visible, including negative
    // local coordinates, without changing the local TILE_SIZE grid.
    let tile = TILE_SIZE as i64;
    p.pan_x = 300.0;
    p.pan_y = -100.0;
    assert_eq!(
        visible_local_tile_range(&p, 1024, 768),
        Some((
            (-300i64).div_euclid(tile),
            (100i64).div_euclid(tile),
            (1024i64 - 300 - 1).div_euclid(tile),
            (768i64 + 100 - 1).div_euclid(tile),
        ))
    );

    p.pan_x = 512.0;
    p.pan_y = 256.0;
    assert_eq!(
        visible_local_tile_range(&p, 1024, 768),
        Some((
            (-512i64).div_euclid(tile),
            (-256i64).div_euclid(tile),
            (1024i64 - 512 - 1).div_euclid(tile),
            (768i64 - 256 - 1).div_euclid(tile),
        ))
    );
}

#[test]
fn dirty_local_output_rect_keeps_signed_coordinates_for_cache_updates() {
    let p = CompositeParams {
        paint_w: 512.0,
        paint_h: 512.0,
        scale_factor: 1.0,
        canvas_w: 1024,
        canvas_h: 1024,
        zoom: 1.0,
        pan_x: 900.0,
        pan_y: 900.0,
        rotation_deg: 0.0,
        show_pixel_grid: false,
        filter_mode: 1,
        is_dark: false,
        backdrop_rgb: 0xECECEF,
        paper_border_rgb: 0xBCBCC6,
    };
    let local = CompositeParams {
        pan_x: 0.0,
        pan_y: 0.0,
        ..p
    };
    let full = dirty_local_output_rect(&local, 512, 512, 0, 0, 1024, 1024).unwrap();
    let shifted = dirty_local_output_rect(&p, 512, 512, 0, 0, 1024, 1024).unwrap();
    // The dirty canvas rectangle maps through pan in output space, while
    // local rasterization itself stays anchored at pan == 0.
    assert_ne!(full, shifted);
    assert!(full.0 <= -4 && full.2 >= 516);
    assert!(shifted.0 > 300 && shifted.2 > 1400);
    assert_eq!(dirty_local_output_rect(&p, 512, 512, 0, 0, 0, 10), None);
    assert!(logical_rect_for_output_rect(0, 0, 256, 256, 512.0, 512.0, 512, 512).0 == 0.0);
    assert_eq!(
        logical_rect_for_local_output_rect(
            -256, -256, 256, 256, 512.0, 512.0, 512, 512, 0.0, 0.0
        ),
        (-256.0, -256.0, 256.0, 256.0)
    );
}

#[test]
fn render_tile_region_renders_negative_and_zero_crossing_local_tiles() {
    // Canvas (1024x1024) is larger than the 512x512 viewport at zoom=1.0,
    // so its pan-independent local output bounds span [-256, 768) on both
    // axes. Both all-negative tiles (col=-1, row=-1) and zero-crossing
    // regions must rasterize actual canvas content rather than backdrop.
    let canvas_bgra = [24u8, 64, 220, 255];
    let backdrop_bgra = [239u8, 236, 236, 255];
    let mut pixels = vec![0u8; 1024 * 1024 * 4];
    for px in pixels.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&canvas_bgra);
    }
    let mut src = make_source(1024, 1024, pixels);
    let p = CompositeParams {
        paint_w: 512.0,
        paint_h: 512.0,
        scale_factor: 1.0,
        canvas_w: 1024,
        canvas_h: 1024,
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
        rotation_deg: 0.0,
        show_pixel_grid: false,
        filter_mode: 1,
        is_dark: false,
        backdrop_rgb: 0xECECEF,
        paper_border_rgb: 0xBCBCC6,
    };

    // 1. All-negative tile (first cached tile at tx = -TILE_SIZE).
    let ts = TILE_SIZE as usize;
    let mut neg_tile = vec![0u8; (TILE_SIZE * TILE_SIZE * 4) as usize];
    ViewportCompositor::render_tile_region(
        &mut src,
        &p,
        512,
        512,
        -(TILE_SIZE as i64),
        -(TILE_SIZE as i64),
        TILE_SIZE,
        TILE_SIZE,
        &mut neg_tile,
        (0, 0, TILE_SIZE, TILE_SIZE),
        true,
    );
    let half = ts / 2;
    let center_idx = (half * ts + half) * 4;
    assert_eq!(&neg_tile[center_idx..center_idx + 4], &canvas_bgra);
    assert_ne!(&neg_tile[center_idx..center_idx + 4], &backdrop_bgra);

    // 2. Zero-crossing region centered on the local output origin.
    let mut cross_tile = vec![0u8; (TILE_SIZE * TILE_SIZE * 4) as usize];
    let half_tile = (TILE_SIZE / 2) as i64;
    ViewportCompositor::render_tile_region(
        &mut src,
        &p,
        512,
        512,
        -half_tile,
        -half_tile,
        TILE_SIZE,
        TILE_SIZE,
        &mut cross_tile,
        (0, 0, TILE_SIZE, TILE_SIZE),
        true,
    );
    let quarter = ts / 4;
    let three_quarters = (3 * ts) / 4;
    let neg_quadrant = (quarter * ts + quarter) * 4;
    let pos_quadrant = (three_quarters * ts + three_quarters) * 4;
    assert_eq!(&cross_tile[neg_quadrant..neg_quadrant + 4], &canvas_bgra);
    assert_eq!(&cross_tile[pos_quadrant..pos_quadrant + 4], &canvas_bgra);

    // 3. Partial dirty-region update inside an all-negative tile.
    let updated_bgra = [210u8, 180, 30, 255];
    let src_start = 256 - (3 * TILE_SIZE) / 4;
    for y in src_start..src_start + TILE_SIZE / 2 {
        for x in src_start..src_start + TILE_SIZE / 2 {
            set_px(&mut src.bgra_premul, 1024, x, y, updated_bgra);
        }
    }
    ViewportCompositor::render_tile_region(
        &mut src,
        &p,
        512,
        512,
        -(TILE_SIZE as i64),
        -(TILE_SIZE as i64),
        TILE_SIZE,
        TILE_SIZE,
        &mut neg_tile,
        (TILE_SIZE / 4, TILE_SIZE / 4, TILE_SIZE / 2, TILE_SIZE / 2),
        false,
    );
    assert_eq!(&neg_tile[center_idx..center_idx + 4], &updated_bgra);
    let eighth = ts / 8;
    let untouched_idx = (eighth * ts + eighth) * 4;
    assert_eq!(&neg_tile[untouched_idx..untouched_idx + 4], &canvas_bgra);
}

#[test]
fn lru_eviction_never_drops_active_visible_tiles_past_cache_cap() {
    let mut tiles: BTreeMap<(i64, i64), u64> = BTreeMap::new();
    let current_gen = 10;

    // Seed 30 stale tiles from older frames.
    for i in 0..30i64 {
        tiles.insert((-100 - i, 0), 1 + (i as u64 % 5));
    }
    let side = (MAX_CACHED_TILES as f64).sqrt().ceil() as i64 + 1;
    let active_count = side * side;
    // Populate more active visible tiles than MAX_CACHED_TILES.
    for row in 0..side {
        for col in 0..side {
            tiles.insert((col, row), current_gen);
        }
    }

    let mut evicted = Vec::new();
    evict_lru_entries(
        &mut tiles,
        active_count as usize,
        current_gen,
        |&g| g,
        |g| evicted.push(g),
    );

    // Cache cap rises to active_count + 16, evicting 14 stale tiles only.
    let cap = (active_count as usize + 16).max(MAX_CACHED_TILES);
    assert_eq!(tiles.len(), cap);
    assert_eq!(evicted.len(), 14);
    assert!(evicted.iter().all(|&g| g < current_gen));
    for row in 0..side {
        for col in 0..side {
            assert_eq!(
                tiles.get(&(col, row)),
                Some(&current_gen),
                "active visible tile ({col}, {row}) must never be evicted"
            );
        }
    }

    // Even if every cached tile is active in the current frame and exceeds
    // MAX_CACHED_TILES (e.g. conservative visible_count), active tiles stay pinned.
    let mut active_only: BTreeMap<(i64, i64), u64> = BTreeMap::new();
    let pinned_count = MAX_CACHED_TILES as i64 + 26;
    for i in 0..pinned_count {
        active_only.insert((i, 0), current_gen);
    }
    let mut dropped = 0usize;
    evict_lru_entries(&mut active_only, 0, current_gen, |&g| g, |_| dropped += 1);
    assert_eq!(dropped, 0);
    assert_eq!(active_only.len(), pinned_count as usize);
}

#[test]
fn visible_local_tile_range_rejects_non_finite_and_overflowing_pan() {
    let mut p = params();
    p.pan_x = f64::NAN;
    assert_eq!(visible_local_tile_range(&p, 512, 512), None);
    p.pan_x = f64::INFINITY;
    assert_eq!(visible_local_tile_range(&p, 512, 512), None);
    p.pan_x = 0.0;
    p.pan_y = f64::NEG_INFINITY;
    assert_eq!(visible_local_tile_range(&p, 512, 512), None);
    p.pan_y = 1e30;
    assert_eq!(visible_local_tile_range(&p, 512, 512), None);
}

#[test]
fn panned_adjacent_tiles_share_exact_f32_seams() {
    let (paint_w, paint_h) = (1001.0, 667.0);
    let (out_w, out_h) = composite_output_dimensions(paint_w, paint_h, 1.5);
    let (pan_x, pan_y) = (137.3, 89.7);
    // Same-sign positive range: x0 + w0 == x1 bit-for-bit with zero 1-ULP seam.
    for col in 0..5i64 {
        let (x0, _, w0, _) = logical_rect_for_local_output_rect(
            col * TILE_SIZE as i64,
            0,
            TILE_SIZE,
            TILE_SIZE,
            paint_w,
            paint_h,
            out_w,
            out_h,
            pan_x,
            pan_y,
        );
        let (x1, _, _, _) = logical_rect_for_local_output_rect(
            (col + 1) * TILE_SIZE as i64,
            0,
            TILE_SIZE,
            TILE_SIZE,
            paint_w,
            paint_h,
            out_w,
            out_h,
            pan_x,
            pan_y,
        );
        assert_eq!(x0 + w0, x1);
    }
    // Signed/zero-crossing pan range: boundaries stay within sub-1e-4 logical px.
    let (pan_x, pan_y) = (137.3, -89.7);
    for col in -3..4i64 {
        let (x0, _, w0, _) = logical_rect_for_local_output_rect(
            col * TILE_SIZE as i64,
            0,
            TILE_SIZE,
            TILE_SIZE,
            paint_w,
            paint_h,
            out_w,
            out_h,
            pan_x,
            pan_y,
        );
        let (x1, _, _, _) = logical_rect_for_local_output_rect(
            (col + 1) * TILE_SIZE as i64,
            0,
            TILE_SIZE,
            TILE_SIZE,
            paint_w,
            paint_h,
            out_w,
            out_h,
            pan_x,
            pan_y,
        );
        assert!(((x0 + w0) - x1).abs() <= 1e-4);
    }
    for row in -3..4i64 {
        let (_, y0, _, h0) = logical_rect_for_local_output_rect(
            0,
            row * TILE_SIZE as i64,
            TILE_SIZE,
            TILE_SIZE,
            paint_w,
            paint_h,
            out_w,
            out_h,
            pan_x,
            pan_y,
        );
        let (_, y1, _, _) = logical_rect_for_local_output_rect(
            0,
            (row + 1) * TILE_SIZE as i64,
            TILE_SIZE,
            TILE_SIZE,
            paint_w,
            paint_h,
            out_w,
            out_h,
            pan_x,
            pan_y,
        );
        assert!(((y0 + h0) - y1).abs() <= 1e-4);
    }
}

#[test]
fn dirty_tile_flags_cover_intersecting_tiles_only() {
    // 2x2 grid of TILE_SIZE px tiles.
    let mut flags = [false; 4];
    mark_dirty_tile_flags(&mut flags, 2, 2, 0, 0, 1, 1);
    assert_eq!(flags, [true, false, false, false]);

    let mut flags = [false; 4];
    mark_dirty_tile_flags(
        &mut flags,
        2,
        2,
        TILE_SIZE - 1,
        TILE_SIZE - 1,
        TILE_SIZE + 1,
        TILE_SIZE + 1,
    );
    assert_eq!(flags, [true, true, true, true]);

    let mut flags = [false; 4];
    mark_dirty_tile_flags(&mut flags, 2, 2, TILE_SIZE, 0, TILE_SIZE + 1, 10);
    assert_eq!(flags, [false, true, false, false]);

    let mut flags = [false; 4];
    mark_dirty_tile_flags(&mut flags, 2, 2, 400, 400, 500, 500);
    assert_eq!(flags, [false, false, false, true]);

    let mut flags = [false; 4];
    mark_dirty_tile_flags(&mut flags, 2, 2, 10, 10, 10, 20);
    assert_eq!(flags, [false; 4]);
}

#[test]
fn cpu_cache_is_preferred_only_while_dirty_updates_hit_warm_tiles() {
    // Warm CPU tiles matching the current view keep incremental updates
    // while a dirty region is pending.
    assert!(should_prefer_cpu(true, true, true));
    // Once pen-up clears dirty (`dirty_pending == false`), allow switching
    // back to GPU even if CPU tiles are still warm.
    assert!(!should_prefer_cpu(true, true, false));
    // Empty tile cache or mismatched viewport never blocks the GPU path.
    assert!(!should_prefer_cpu(true, false, true));
    assert!(!should_prefer_cpu(true, false, false));
    assert!(!should_prefer_cpu(false, true, true));
    assert!(!should_prefer_cpu(false, false, false));
}

#[test]
fn viewport_base_key_ignores_pan_and_tracks_view_changes() {
    let source = SourceCanvasCache::new();
    let p = params();
    let key = viewport_base_key(&source, &p);
    let panned = CompositeParams {
        pan_x: 37.5,
        pan_y: -12.25,
        ..p
    };
    assert_eq!(key, viewport_base_key(&source, &panned));

    let zoomed = CompositeParams { zoom: 2.0, ..p };
    assert_ne!(key, viewport_base_key(&source, &zoomed));

    let (out_w, out_h) = composite_output_dimensions(p.paint_w, p.paint_h, p.scale_factor);
    assert_eq!(key.out_w, out_w);
    assert_eq!(key.out_h, out_h);
}
