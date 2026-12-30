use super::*;
use std::time::Instant;

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
#[test]
fn hover_copy_tracks_the_selected_shared_pixels_without_pinning_them() {
    // Queue the worker until all pointer and snapshot transitions are done.
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let discarded = pool.install(|| {
        let mut doc = LiveDocument::new("hover", 4096, 4096, 0);
        assert!(doc.hover_brush_copy().is_none());
        let original = Arc::clone(&doc.layers[1].pixels);
        let revision = doc.pixel_revision;
        let spare = doc.hover_brush_copy().unwrap();
        assert!(Arc::ptr_eq(&spare, &doc.hover_brush_copy().unwrap()));
        assert!(spare.ready.get().is_none());
        assert_eq!(Arc::strong_count(&original), 2);
        assert_eq!(doc.pixel_revision, revision);
        assert!(doc.shared_brush.is_none());

        doc.selected_layer_id = doc.layers[0].id.clone();
        // Sharing sparse tiles does not pin a contiguous copy. Hover must
        // leave them sparse until a consumer actually shares the flat image.
        let tiled_snapshot = doc.layers[0].pixels.clone();
        assert!(doc.hover_brush_copy().is_none());
        assert!(doc.layers[0].pixels.existing_flat().is_none());
        let background = Arc::clone(&doc.layers[0].pixels);
        let other = doc.hover_brush_copy().unwrap();
        assert!(tiled_snapshot.existing_flat().is_none());
        assert!(!Arc::ptr_eq(&spare, &other));
        assert!(Arc::ptr_eq(&background, &other.source.upgrade().unwrap()));
        drop(background);
        drop(other);
        doc.selected_layer_id = doc.layers[1].id.clone();
        drop(original);
        assert!(doc.hover_brush_copy().is_none());
        let data = doc.layers[1].pixels.as_ptr();
        doc.layers[1].pixels_mut_raw()[0] = 0xff66_7788;
        assert_eq!(data, doc.layers[1].pixels.as_ptr());
        assert!(spare.source.upgrade().is_none());
        spare
    });
    // Explicitly try the abandoned job too, even if it has not run yet.
    discarded.prepare();
    assert!(discarded.ready.get().is_none());
}

#[cfg(target_os = "windows")]
#[test]
fn shared_brush_copy_preserves_odd_tails_and_transparent_rgb_at_commit() {
    use std::sync::atomic::AtomicBool;

    // No full-sized chunk divides this layer evenly. Include nonzero
    // color under zero alpha, which must survive a later undo.
    let source: Vec<_> = (0..16_777_217u32)
        .map(|i| i.wrapping_mul(0x91f1_742d))
        .collect();
    assert!(source.iter().any(|&p| p != 0 && p >> 24 == 0));
    for finishing in [false, true] {
        let mut result = windows_brush_copy::copy(&source, &AtomicBool::new(finishing));
        assert!(result == source);
        result[16_777_216] ^= 1;
        assert_ne!(source[16_777_216], result[16_777_216]);
    }
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn a_prepared_brush_copy_is_reusable_only_for_the_same_snapshot() {
    let mut doc = LiveDocument::new("copy", 1024, 1024, 0);
    let id = doc.selected_layer_id.clone();
    let snapshot = doc.layers[1].pixels.clone();
    let copy = doc.brush_copy(&snapshot);
    copy.prepare();
    doc.prepare_shared_brush(&id);
    let shared = doc.shared_brush.as_mut().unwrap();
    assert!(Arc::ptr_eq(&copy, &shared.copy));
    shared.rows[100] = vec![0xff00_1234; 1024];
    shared.painted = true;
    doc.finish_shared_brush();
    assert_eq!(doc.layers[1].pixels[102400], 0xff00_1234);
    assert_eq!(snapshot[102400], 0);
    let next = doc.layers[1].pixels.clone();
    let fresh = doc.brush_copy(&next);
    assert!(!Arc::ptr_eq(&copy, &fresh));
    assert!(Arc::ptr_eq(&next, &fresh.source.upgrade().unwrap()));
    assert!(fresh.ready.get().is_none());
}

#[test]
fn top_normal_layer_matches_generic_cached_composition_in_both_formats() {
    let (w, h) = (257, 73);
    let mut doc = LiveDocument::new("normal", w, h, 0);
    for (i, pixel) in doc.layers[0].pixels_mut().iter_mut().enumerate() {
        *pixel = (i as u32).wrapping_mul(0x91f1_742d);
    }
    doc.invalidate_tier_cache();
    doc.mark_full_dirty();
    doc.ensure_composite_cache_rgba();
    assert!(doc.tier_cache.valid);
    for (x0, y0, x1, y1) in [(0, 0, w, h), (13, 9, 170, 37), (w - 1, h - 1, w, h)] {
        let pixels = doc.layers[1].pixels_mut_raw();
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * w + x) as usize;
                pixels[i] ^= ((i + 1) as u32).wrapping_mul(0xd94b_5ac1);
            }
        }
        doc.mark_dirty_rect(x0 as i32, y0 as i32, x1 as i32, y1 as i32);
        doc.ensure_composite_cache_rgba();
        let layer = LiveDocument::build_prepared_layer(&None, &None, w, h, &doc.layers[1], None);
        // The cached path preserves RGB hidden under a transparent base.
        for (i, &background) in doc.tier_cache.below_argb.iter().enumerate() {
            let (argb, _) = composite_single_layer(
                &layer,
                (i as u32 % w) as i32,
                (i as u32 / w) as i32,
                i,
                background,
                doc.tier_cache.below_clip_alpha[i],
            );
            let (mut rgba, mut bgra) = ([0; 4], [0; 4]);
            write_rgba_and_bgra_premul(&mut rgba, &mut bgra, argb);
            let at = i * 4..i * 4 + 4;
            assert_eq!(doc.composite_cache_rgba[at.clone()], rgba, "RGBA at {i}");
            assert_eq!(doc.composite_cache_bgra_premul[at], bgra, "BGRA at {i}");
        }
    }
}

#[test]
fn brush_sized_dirty_regions_stay_local_and_match_full_presentation() {
    assert!(!parallel_dirty_region(360, 100));
    assert!(!parallel_dirty_region(512, 256));
    assert!(parallel_dirty_region(512, 257));
    assert!(parallel_dirty_region(1920, 1080));

    let mut doc = LiveDocument::new("dirty-stripes", 640, 360, 0x0000_0000);
    doc.mirror_preview = true;
    doc.black_white_preview = true;
    let mut full = vec![0; 640 * 360 * 4];
    assert_eq!(
        doc.write_dirty_bgra_premul_into(Some(&mut full), false).0,
        2
    );
    for (w, h, color) in [(360, 100, 0x8060_A0FF), (512, 257, 0xD090_4030)] {
        for y in 12..12 + h {
            let row = y * 640 + 17;
            doc.layers[1].pixels_mut()[row..row + w].fill(color);
        }
        doc.mark_dirty_rect(17, 12, 17 + w as i32, 12 + h as i32);
        let mut patch = vec![0; w * h * 4];
        let (status, _, _, x, y, rw, rh) =
            doc.write_dirty_bgra_premul_into(Some(&mut patch), false);
        assert_eq!((status, rw as usize, rh as usize), (1, w, h));
        assert!(patch.iter().any(|&byte| byte != 0));
        doc.mark_full_dirty();
        assert_eq!(doc.write_dirty_bgra_premul_into(Some(&mut full), true).0, 2);
        for (i, row) in patch.chunks_exact(w * 4).enumerate() {
            let offset = ((y as usize + i) * 640 + x as usize) * 4;
            assert_eq!(row, &full[offset..offset + row.len()]);
        }
    }
}

#[test]
fn dirty_rect_partial_composite_matches_full_and_is_sub_2ms_at_1080p() {
    // 1. Pixel-exact equivalence with multi-layer blend modes, opacity, clipping mask,
    //    brush stamp, brush segment, eraser, spray, smudge, and liquify.
    let mut doc = LiveDocument::new("dirty-rect-parity", 256, 192, 0xFFFF_FBF5);
    let paint_layer_id = doc.layers[1].id.clone();

    // Add a clipped Multiply layer on top of layer 2.
    let mut clipped = LiveLayer::blank("正片叠底剪贴层", 256, 192);
    clipped.blend_mode = BlendMode::Multiply;
    clipped.opacity = 0.72;
    clipped.clipping_mask = true;
    for y in 40..140 {
        for x in 30..200 {
            clipped.pixels_mut()[y * 256 + x] = 0xE044_88CC;
        }
    }
    doc.layers.push(clipped);
    doc.mark_changed(false);
    doc.ensure_composite_cache_rgba();
    assert!(!doc.composite_dirty);
    assert!(doc.dirty_rect.is_none());

    let preset = BrushPreset::default();

    // Draw stamp -> segment -> eraser -> spray -> smudge -> liquify (all partial dirty rects)
    assert!(doc.draw_brush_stamp(
        &paint_layer_id,
        60.0,
        70.0,
        10.0,
        0xFFE8_3848,
        &preset,
        false,
        None,
        1,
    ));
    assert!(
        !doc.composite_dirty,
        "draw_brush_stamp must not trigger full composite_dirty"
    );
    assert!(doc.dirty_rect.is_some());
    doc.ensure_composite_cache_rgba();

    assert!(doc.draw_brush_segment(
        &paint_layer_id,
        60.0,
        70.0,
        165.0,
        110.0,
        10.0,
        14.0,
        0xFF22_66EE,
        &preset,
        false,
        false,
        None,
        2,
    ));
    assert!(
        !doc.composite_dirty,
        "draw_brush_segment must not trigger full composite_dirty"
    );
    doc.ensure_composite_cache_rgba();

    assert!(doc.draw_brush_segment(
        &paint_layer_id,
        90.0,
        80.0,
        120.0,
        95.0,
        6.0,
        6.0,
        0xFFFF_FFFF,
        &preset,
        true,
        true,
        None,
        3,
    ));
    assert!(
        !doc.composite_dirty,
        "eraser segment must not trigger full composite_dirty"
    );
    doc.ensure_composite_cache_rgba();

    assert!(doc.draw_spray_particles(
        &paint_layer_id,
        vec![
            180.0, 60.0, 5.0, 1.0, 190.0, 68.0, 7.0, 0.8, 175.0, 75.0, 4.0, 0.9
        ],
        0xFF10_AA55,
        0.5,
        false,
    ));
    assert!(!doc.composite_dirty);
    doc.ensure_composite_cache_rgba();

    assert!(doc.apply_smudge_dab(
        &paint_layer_id,
        Point2::new(70.0, 75.0),
        Point2::new(82.0, 82.0),
        12.0,
        0.5,
        0.6,
    ));
    assert!(!doc.composite_dirty);
    doc.ensure_composite_cache_rgba();

    assert!(doc.apply_liquify_dab(
        &paint_layer_id,
        Point2::new(140.0, 100.0),
        Point2::new(152.0, 104.0),
        14.0,
        0.45,
        0.6,
        0.25,
    ));
    assert!(!doc.composite_dirty);
    doc.ensure_composite_cache_rgba();

    let partial_rgba = doc.composite_cache_rgba.clone();
    let full_rgba = argb_to_rgba(&doc.composite_argb());
    assert_eq!(
        partial_rgba, full_rgba,
        "局部脏矩形合成结果必须与全图合成逐像素 100% 一致"
    );

    // 2. Performance benchmark on a full 1920x1080 canvas:
    //    single 10px brush stroke partial recomposition must be well under 2ms.
    let mut hd_doc = LiveDocument::new("1080p-perf", 1920, 1080, 0xFFFF_FFFF);
    let hd_layer_id = hd_doc.layers[1].id.clone();
    hd_doc.ensure_composite_cache_rgba();

    let mut total_us = 0u128;
    let iters = 20u32;
    for i in 0..iters {
        let x0 = 200.0 + (i as f32) * 12.0;
        let y0 = 300.0 + ((i as f32) * 0.3).sin() * 20.0;
        let x1 = x0 + 12.0;
        let y1 = 300.0 + (((i + 1) as f32) * 0.3).sin() * 20.0;
        assert!(hd_doc.draw_brush_segment(
            &hd_layer_id,
            x0,
            y0,
            x1,
            y1,
            5.0,
            5.0,
            0xFF11_1111,
            &preset,
            false,
            false,
            None,
            i + 10,
        ));
        assert!(!hd_doc.composite_dirty);
        let t0 = Instant::now();
        hd_doc.ensure_composite_cache_rgba();
        total_us += t0.elapsed().as_micros();
    }
    let avg_ms = (total_us as f64) / (iters as f64) / 1000.0;
    eprintln!("[dirty_rect_perf] 1920x1080 10px brush partial composite avg = {avg_ms:.4} ms");
    assert!(
        avg_ms < 2.0,
        "单次局部脏矩形合成耗时应 < 2ms，实际 = {avg_ms:.4} ms"
    );

    // Also verify pixel-exact parity on the 1920x1080 document after 20 partial strokes.
    let hd_full_rgba = argb_to_rgba(&hd_doc.composite_argb());
    assert_eq!(
        hd_doc.composite_cache_rgba, hd_full_rgba,
        "1920x1080 多次局部脏矩形合成后应与全图合成逐像素一致"
    );
}

#[test]
fn thumbnails_encode_white_navigator_and_framed_layer_previews() {
    let doc = LiveDocument::new("thumb-check", 1920, 1080, 0xFFFF_FFFF);

    // Navigator thumbnail: 512x288 PNG, crisp 1px darkroom border, pure white interior.
    let nav_bytes = bern::files::read_served(&doc.navigator_thumbnail_url.url)
        .expect("navigator thumbnail must be served");
    let nav_img = image::load_from_memory(&nav_bytes)
        .expect("valid navigator PNG")
        .to_rgba8();
    assert_eq!(nav_img.dimensions(), (512, 288));
    assert_eq!(
        nav_img.get_pixel(0, 0).0,
        [62, 62, 72, 255],
        "1px darkroom border"
    );
    assert_eq!(
        nav_img.get_pixel(256, 144).0,
        [255, 255, 255, 255],
        "opaque white canvas center"
    );

    // Background layer thumbnail: 128x72 PNG, crisp border + white interior.
    let bg_bytes = bern::files::read_served(&doc.layers[0].thumbnail_url.url)
        .expect("background layer thumbnail must be served");
    let bg_img = image::load_from_memory(&bg_bytes)
        .expect("valid bg layer PNG")
        .to_rgba8();
    assert_eq!(bg_img.dimensions(), (128, 72));
    assert_eq!(bg_img.get_pixel(0, 0).0, [62, 62, 72, 255]);
    assert_eq!(bg_img.get_pixel(64, 36).0, [255, 255, 255, 255]);

    // Blank transparent layer thumbnail: bright gray-white checkerboard + border (never dark/black).
    let top_bytes = bern::files::read_served(&doc.layers[1].thumbnail_url.url)
        .expect("top layer thumbnail must be served");
    let top_img = image::load_from_memory(&top_bytes)
        .expect("valid top layer PNG")
        .to_rgba8();
    assert_eq!(top_img.dimensions(), (128, 72));
    assert_eq!(top_img.get_pixel(0, 0).0, [62, 62, 72, 255]);
    let light_px = top_img.get_pixel(2, 2).0;
    let dark_px = top_img.get_pixel(2 + LAYER_THUMB_CHECKER_CELL, 2).0;
    assert_eq!(
        light_px[3], 255,
        "transparent layer thumbnail must be opaque checkerboard"
    );
    assert_eq!(
        dark_px[3], 255,
        "transparent layer thumbnail must be opaque checkerboard"
    );
    assert!(
        light_px[0] >= 240 && light_px[1] >= 240 && light_px[2] >= 240,
        "light checker cell must be bright white-gray, got {light_px:?}"
    );
    assert!(
        (180..=220).contains(&dark_px[0])
            && (180..=220).contains(&dark_px[1])
            && (180..=220).contains(&dark_px[2]),
        "dark checker cell must be crisp light-gray (180..=220), got {dark_px:?}"
    );
    assert!(
        light_px[0].saturating_sub(dark_px[0]) >= 35,
        "checker cells must have strong contrast (>= 35), got light={light_px:?}, dark={dark_px:?}"
    );

    // Small canvas (16x16) integer-upscales 8x -> 128x128 with crisp checkerboard cells & 1px border.
    let tiny_doc = LiveDocument::new("tiny-thumb", 16, 16, 0x0000_0000);
    let tiny_bytes = bern::files::read_served(&tiny_doc.layers[1].thumbnail_url.url)
        .expect("tiny layer thumbnail must be served");
    let tiny_img = image::load_from_memory(&tiny_bytes)
        .expect("valid tiny PNG")
        .to_rgba8();
    assert_eq!(tiny_img.dimensions(), (128, 128));
    assert_ne!(
        tiny_img.get_pixel(2, 2).0,
        tiny_img.get_pixel(2 + LAYER_THUMB_CHECKER_CELL, 2).0,
        "16x16 canvas upscaled to 128x128 must show crisp alternating checkerboard cells"
    );
}

#[test]
fn cow_snapshot_shares_unmodified_layers_and_exports_dirty_bgra_rect() {
    let mut doc = LiveDocument::new("cow-bgra-test", 256, 256, 0xFFFF_FFFF);
    let paint_id = doc.layers[1].id.clone();

    // First pull must export full frame (status == 2) in premultiplied BGRA8.
    let mut buf = vec![0u8; 256 * 256 * 4];
    let (st0, w, h, x, y, rw, rh) = doc.write_dirty_bgra_premul_into(Some(&mut buf), false);
    assert_eq!((st0, w, h, x, y, rw, rh), (2, 256, 256, 0, 0, 256, 256));
    // Second pull without pixel edits must return 0 (no change).
    let (st1, ..) = doc.write_dirty_bgra_premul_into(Some(&mut buf), false);
    assert_eq!(st1, 0);

    // Capture COW snapshot: both layers share Arc buffers with snapshot (zero copy!).
    let snap = doc.capture_snapshot();
    assert!(Arc::ptr_eq(&doc.layers[0].pixels, &snap.layers[0].pixels));
    assert!(Arc::ptr_eq(&doc.layers[1].pixels, &snap.layers[1].pixels));

    // Draw a small localized brush stamp on layer 1:
    // - Layer 0 (unmodified) remains shared with snapshot!
    // - Layer 1 detaches via Arc::make_mut.
    // - Dirty BGRA export returns status == 1 with localized sub-rect < full canvas.
    let preset = BrushPreset::default();
    let prev_pix_rev = doc.pixel_revision;
    assert!(doc.draw_brush_stamp(
        &paint_id,
        100.0,
        120.0,
        6.0,
        0xFF20_60E0,
        &preset,
        false,
        None,
        7,
    ));
    assert!(doc.pixel_revision > prev_pix_rev);
    assert!(Arc::ptr_eq(&doc.layers[0].pixels, &snap.layers[0].pixels));
    assert!(!Arc::ptr_eq(&doc.layers[1].pixels, &snap.layers[1].pixels));

    let (st2, _, _, dx, dy, drw, drh) = doc.write_dirty_bgra_premul_into(Some(&mut buf), false);
    assert_eq!(
        st2, 1,
        "localized brush stamp must export partial dirty rect"
    );
    assert!(
        drw < 64 && drh < 64,
        "dirty rect should stay localized ({drw}x{drh})"
    );
    assert!(dx <= 100 && dx + drw > 100 && dy <= 120 && dy + drh > 120);

    // Verify premultiplied BGRA channel ordering at the stamp center (B=0xE0, G=0x60, R=0x20, A=0xFF).
    let lx = (100 - dx) as usize;
    let ly = (120 - dy) as usize;
    let off = (ly * drw as usize + lx) * 4;
    assert_eq!(buf[off + 3], 255);
    assert!(
        buf[off] > buf[off + 2],
        "BGRA blue channel should exceed red for #2060E0"
    );
}

#[test]
fn exports_dirty_straight_rgba_with_mirror_bw_and_retry() {
    let mut doc = LiveDocument::new("dirty-rgba-test", 128, 96, 0xFFFF_FFFF);
    let paint_id = doc.layers[1].id.clone();

    // Undersized buffer returns negative required bytes and preserves dirty state.
    let mut tiny = vec![0u8; 16];
    let (st_short, w, h, x, y, rw, rh) = doc.write_dirty_rgba_into(Some(&mut tiny), false);
    assert_eq!(st_short, -((128 * 96 * 4) as i32));
    assert_eq!((w, h, x, y, rw, rh), (128, 96, 0, 0, 128, 96));

    // Retry with full buffer succeeds with status == 2, then returns 0 on idle pull.
    let mut buf = vec![0u8; 128 * 96 * 4];
    let (st_full, ..) = doc.write_dirty_rgba_into(Some(&mut buf), false);
    assert_eq!(st_full, 2);
    assert_eq!(doc.write_dirty_rgba_into(Some(&mut buf), false).0, 0);

    // Localized straight RGBA8 dirty rect at (30, 40) with R=0xE0, G=0x60, B=0x20, A=0xFF.
    let preset = BrushPreset::default();
    assert!(doc.draw_brush_stamp(
        &paint_id,
        30.0,
        40.0,
        6.0,
        0xFFE0_6020,
        &preset,
        false,
        None,
        11,
    ));
    let (st_local, _, _, dx, dy, drw, drh) = doc.write_dirty_rgba_into(Some(&mut buf), false);
    assert_eq!(st_local, 1);
    assert!(drw < 48 && drh < 48);
    assert!(dx <= 30 && dx + drw > 30 && dy <= 40 && dy + drh > 40);
    let off = (((40 - dy) as usize) * drw as usize + ((30 - dx) as usize)) * 4;
    assert!(
        buf[off] > buf[off + 2],
        "Straight RGBA red channel must exceed blue for #E06020"
    );
    assert_eq!(buf[off + 3], 255);

    // Mirror preview flips dirty rect x-coordinates and horizontal pixels.
    doc.mirror_preview = true;
    assert!(doc.draw_brush_stamp(
        &paint_id,
        20.0,
        50.0,
        6.0,
        0xFF10_C040,
        &preset,
        false,
        None,
        12,
    ));
    let (st_mir, _, _, mdx, mdy, mrw, mrh) = doc.write_dirty_rgba_into(Some(&mut buf), false);
    assert_eq!(st_mir, 1);
    let mirrored_x = 128 - 1 - 20;
    assert!(mdx <= mirrored_x && mdx + mrw > mirrored_x && mdy <= 50 && mdy + mrh > 50);
    let moff = (((50 - mdy) as usize) * mrw as usize + ((mirrored_x - mdx) as usize)) * 4;
    assert!(
        buf[moff + 1] > buf[moff],
        "Mirrored RGBA green channel must land at mirrored x"
    );

    // Black & white preview converts RGB to luma while keeping Straight RGBA8 alpha.
    doc.black_white_preview = true;
    let (st_bw, _, _, _, _, bw_w, bw_h) = doc.write_dirty_rgba_into(Some(&mut buf), true);
    assert_eq!((st_bw, bw_w, bw_h), (2, 128, 96));
    let bw_off = (50 * 128 + mirrored_x as usize) * 4;
    assert_eq!(buf[bw_off], buf[bw_off + 1]);
    assert_eq!(buf[bw_off + 1], buf[bw_off + 2]);
    assert_eq!(buf[bw_off + 3], 255);
}

#[test]
fn nearest_thumbnails_preserve_exact_hard_edge_colors_without_bilinear_blending() {
    const COL_A_ARGB: u32 = 0xFF12_34E8;
    const COL_B_ARGB: u32 = 0xFFE8_C010;
    const COL_A_RGBA: [u8; 4] = [0x12, 0x34, 0xE8, 0xFF];
    const COL_B_RGBA: [u8; 4] = [0xE8, 0xC0, 0x10, 0xFF];
    const BORDER: [u8; 4] = [62, 62, 72, 255];

    // 1. 64×64 hard-edge checkerboard + alternating stripe canvas.
    let w = 64u32;
    let h = 64u32;
    let mut doc = LiveDocument::new("nearest-64", w, h, COL_A_ARGB);
    {
        let px = doc.layers[0].pixels_mut();
        for y in 0..h as usize {
            for x in 0..w as usize {
                // Top half: 1px checkerboard; bottom half: 1px vertical stripes.
                let is_b = if y < 32 { (x + y) & 1 == 1 } else { x & 1 == 1 };
                px[y * w as usize + x] = if is_b { COL_B_ARGB } else { COL_A_ARGB };
            }
        }
    }
    doc.layers[0].thumb_dirty = true;
    doc.mark_changed(false);
    doc.ensure_composite_cache_rgba();

    // Navigator thumbnail: 64×64 -> integer 8× upscale -> 512×512.
    let (nw, nh, nav_rgba) = render_rgba_thumbnail_rgba(
        &doc.composite_cache_rgba,
        w,
        h,
        NAV_THUMB_MAX_SIDE,
        NAV_THUMB_CHECKER_CELL,
    );
    assert_eq!((nw, nh), (512, 512));
    for y in 0..nh as usize {
        for x in 0..nw as usize {
            let off = (y * nw as usize + x) * 4;
            let got = [
                nav_rgba[off],
                nav_rgba[off + 1],
                nav_rgba[off + 2],
                nav_rgba[off + 3],
            ];
            if x == 0 || y == 0 || x == nw as usize - 1 || y == nh as usize - 1 {
                assert_eq!(got, BORDER, "border pixel mismatch at ({x}, {y})");
            } else {
                let sx = x / 8;
                let sy = y / 8;
                let is_b = if sy < 32 {
                    (sx + sy) & 1 == 1
                } else {
                    sx & 1 == 1
                };
                let expected = if is_b { COL_B_RGBA } else { COL_A_RGBA };
                assert_eq!(
                    got, expected,
                    "navigator thumbnail pixel ({x},{y}) must match exact nearest color without interpolation"
                );
            }
        }
    }

    // Strided async worker path must match synchronous render_rgba_thumbnail_rgba byte-for-byte.
    let (sw_nav, sh_nav, mut strided_nav) =
        sample_rgba_thumbnail_strided(&doc.composite_cache_rgba, w, h, NAV_THUMB_MAX_SIDE);
    finalize_sampled_rgba_thumbnail(&mut strided_nav, sw_nav, sh_nav, NAV_THUMB_CHECKER_CELL);
    assert_eq!((sw_nav, sh_nav), (512, 512));
    assert_eq!(strided_nav, nav_rgba);

    // Layer thumbnail: 64×64 -> integer 2× upscale -> 128×128.
    let (lw, lh, layer_rgba) = render_argb_thumbnail_rgba(
        &doc.layers[0].pixels,
        w,
        h,
        LAYER_THUMB_MAX_SIDE,
        LAYER_THUMB_CHECKER_CELL,
    );
    assert_eq!((lw, lh), (128, 128));
    for y in 0..lh as usize {
        for x in 0..lw as usize {
            let off = (y * lw as usize + x) * 4;
            let got = [
                layer_rgba[off],
                layer_rgba[off + 1],
                layer_rgba[off + 2],
                layer_rgba[off + 3],
            ];
            if x == 0 || y == 0 || x == lw as usize - 1 || y == lh as usize - 1 {
                assert_eq!(got, BORDER, "layer thumb border mismatch at ({x}, {y})");
            } else {
                let sx = x / 2;
                let sy = y / 2;
                let is_b = if sy < 32 {
                    (sx + sy) & 1 == 1
                } else {
                    sx & 1 == 1
                };
                let expected = if is_b { COL_B_RGBA } else { COL_A_RGBA };
                assert_eq!(
                    got, expected,
                    "layer thumbnail pixel ({x},{y}) must match exact nearest color without interpolation"
                );
            }
        }
    }

    // 2. Project document preview for 64×64 upscales 4× to 256×256 with zero blended pixels.
    let proj = doc.to_project_document();
    let preview_png = proj.preview_bytes.expect("project preview png must exist");
    let decoded = image::load_from_memory(&preview_png)
        .expect("decode project preview png")
        .to_rgba8();
    assert_eq!(decoded.dimensions(), (256, 256));
    for (x, y, px) in decoded.enumerate_pixels() {
        assert!(
            px.0 == COL_A_RGBA || px.0 == COL_B_RGBA,
            "project preview pixel ({x},{y})={:?} has unexpected blended color",
            px.0
        );
    }

    // 3. Non-square large canvas (512×128) keeps exact aspect ratio (256×64) in project preview
    //    and has zero blended colors in nearest downscale.
    let mut wide = LiveDocument::new("wide-512x128", 512, 128, COL_A_ARGB);
    {
        let px = wide.layers[0].pixels_mut();
        for y in 0..128usize {
            for x in 0..512usize {
                px[y * 512 + x] = if (x / 4 + y / 4) & 1 == 1 {
                    COL_B_ARGB
                } else {
                    COL_A_ARGB
                };
            }
        }
    }
    wide.mark_changed(false);
    let wide_proj = wide.to_project_document();
    let wide_dec = image::load_from_memory(&wide_proj.preview_bytes.expect("wide preview png"))
        .expect("decode wide preview png")
        .to_rgba8();
    assert_eq!(wide_dec.dimensions(), (256, 64));
    for (x, y, px) in wide_dec.enumerate_pixels() {
        assert!(
            px.0 == COL_A_RGBA || px.0 == COL_B_RGBA,
            "wide preview pixel ({x},{y})={:?} has unexpected blended color",
            px.0
        );
    }

    // 4. `refresh_thumbnails` publishes un-upscaled 64×64 raw RGBA into `mem_images::by_url_rgba`
    //    (preserving alpha with no checkerboard/border), and downscales 512×128 -> 256×64 / 128×32.
    doc.layers[0].thumb_dirty = true;
    doc.refresh_thumbnails();
    let (nav_rw, nav_rh, nav_raw) = mem_images::read_raw_rgba(&doc.navigator_thumbnail_url.url)
        .expect("navigator raw RGBA cached");
    assert_eq!((nav_rw, nav_rh), (64, 64));
    assert_eq!(&nav_raw[0..4], &COL_A_RGBA);
    let (layer_rw, layer_rh, layer_raw) =
        mem_images::read_raw_rgba(&doc.layers[0].thumbnail_url.url).expect("layer raw RGBA cached");
    assert_eq!((layer_rw, layer_rh), (64, 64));
    assert_eq!(&layer_raw[0..4], &COL_A_RGBA);
    // Transparent layer keeps alpha=0 in raw RGBA (no baked checkerboard).
    let (trw, trh, traw) = mem_images::read_raw_rgba(&doc.layers[1].thumbnail_url.url)
        .expect("transparent layer raw RGBA cached");
    assert_eq!((trw, trh), (64, 64));
    assert_eq!(&traw[0..4], &[0, 0, 0, 0]);
    // Large 512×128 downscales proportionally without upscaling or interpolation.
    let (dw, dh, draw) =
        sample_argb_raw_nearest(&wide.layers[0].pixels, 512, 128, LAYER_THUMB_MAX_SIDE);
    assert_eq!((dw, dh), (128, 32));
    for px in draw.chunks_exact(4) {
        assert!(px == COL_A_RGBA || px == COL_B_RGBA);
    }
}

#[test]
fn downscale_thumbnails_preserve_1px_fine_lines_and_keep_small_pixel_art_exact() {
    // 1. 2048×2048 white opaque canvas with 1px black horizontal line (y = 1001, which
    //    strictly misses nearest-neighbor row hits `4*k + 2`) and 1px black diagonal (x == y).
    let w = 2048u32;
    let h = 2048u32;
    let mut white_rgba = vec![255u8; (w as usize) * (h as usize) * 4];
    let horiz_y = 1001usize;
    for x in 0..w as usize {
        let off_h = (horiz_y * w as usize + x) * 4;
        white_rgba[off_h] = 0;
        white_rgba[off_h + 1] = 0;
        white_rgba[off_h + 2] = 0;
        white_rgba[off_h + 3] = 255;

        let off_d = (x * w as usize + x) * 4;
        white_rgba[off_d] = 0;
        white_rgba[off_d + 1] = 0;
        white_rgba[off_d + 2] = 0;
        white_rgba[off_d + 3] = 255;
    }

    let (nw, nh, nav_white) = sample_rgba_raw_nearest(&white_rgba, w, h, NAV_THUMB_MAX_SIDE);
    assert_eq!((nw, nh), (512, 512));
    let mapped_y = horiz_y / 4;
    for x in 0..nw as usize {
        let off_h = (mapped_y * nw as usize + x) * 4;
        assert_eq!(nav_white[off_h + 3], 255);
        assert!(
            nav_white[off_h] < 220 && nav_white[off_h + 1] < 220 && nav_white[off_h + 2] < 220,
            "horizontal 1px line broke at x={x}: {:?}",
            &nav_white[off_h..off_h + 4]
        );

        let off_d = (x * nw as usize + x) * 4;
        assert_eq!(nav_white[off_d + 3], 255);
        assert!(
            nav_white[off_d] < 220 && nav_white[off_d + 1] < 220 && nav_white[off_d + 2] < 220,
            "diagonal 1px line broke at ({x},{x}): {:?}",
            &nav_white[off_d..off_d + 4]
        );
    }

    // 2. 2048×2048 transparent canvas with 1px pure red horizontal & diagonal lines:
    //    must stay continuous in both navigator (512) and layer (128) thumbnails with
    //    pure straight red (255, 0, 0) and zero black/white halo fringing.
    let mut trans_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut trans_argb = vec![0u32; (w as usize) * (h as usize)];
    for x in 0..w as usize {
        let off_h = (horiz_y * w as usize + x) * 4;
        trans_rgba[off_h..off_h + 4].copy_from_slice(&[255, 0, 0, 255]);
        trans_argb[horiz_y * w as usize + x] = 0xFFFF0000;

        let off_d = (x * w as usize + x) * 4;
        trans_rgba[off_d..off_d + 4].copy_from_slice(&[255, 0, 0, 255]);
        trans_argb[x * w as usize + x] = 0xFFFF0000;
    }

    let (tnw, tnh, nav_trans) = sample_rgba_raw_nearest(&trans_rgba, w, h, NAV_THUMB_MAX_SIDE);
    assert_eq!((tnw, tnh), (512, 512));
    for x in 0..tnw as usize {
        let off_h = (mapped_y * tnw as usize + x) * 4;
        assert!(
            nav_trans[off_h + 3] > 0,
            "transparent horizontal 1px line vanished at x={x}"
        );
        assert_eq!(
            &nav_trans[off_h..off_h + 3],
            &[255, 0, 0],
            "premultiplied box filter must not fringe straight RGB at x={x}"
        );

        let off_d = (x * tnw as usize + x) * 4;
        assert!(
            nav_trans[off_d + 3] > 0,
            "transparent diagonal 1px line vanished at ({x},{x})"
        );
        assert_eq!(&nav_trans[off_d..off_d + 3], &[255, 0, 0]);
    }

    let (tlw, tlh, layer_trans) = sample_argb_raw_nearest(&trans_argb, w, h, LAYER_THUMB_MAX_SIDE);
    assert_eq!((tlw, tlh), (128, 128));
    let mapped_layer_y = horiz_y / 16;
    for x in 0..tlw as usize {
        let off_h = (mapped_layer_y * tlw as usize + x) * 4;
        assert!(
            layer_trans[off_h + 3] > 0,
            "layer thumbnail horizontal 1px line vanished at x={x}"
        );
        assert_eq!(&layer_trans[off_h..off_h + 3], &[255, 0, 0]);

        let off_d = (x * tlw as usize + x) * 4;
        assert!(
            layer_trans[off_d + 3] > 0,
            "layer thumbnail diagonal 1px line vanished at ({x},{x})"
        );
        assert_eq!(&layer_trans[off_d..off_d + 3], &[255, 0, 0]);
    }

    // 3. Non-integer downscale (1000×1000 -> 512×512) preserves 1px line continuously.
    let nw_src = 1000u32;
    let mut non_int_rgba = vec![255u8; (nw_src as usize) * (nw_src as usize) * 4];
    for x in 0..nw_src as usize {
        let off_d = (x * nw_src as usize + x) * 4;
        non_int_rgba[off_d] = 0;
        non_int_rgba[off_d + 1] = 0;
        non_int_rgba[off_d + 2] = 0;
        non_int_rgba[off_d + 3] = 255;
    }
    let (niw, nih, ni_out) =
        sample_rgba_raw_nearest(&non_int_rgba, nw_src, nw_src, NAV_THUMB_MAX_SIDE);
    assert_eq!((niw, nih), (512, 512));
    for d in 0..niw as usize {
        let off = (d * niw as usize + d) * 4;
        assert!(
            ni_out[off] < 240,
            "non-integer downscale diagonal broke at ({d},{d}): {:?}",
            &ni_out[off..off + 4]
        );
    }

    // 4. 16×16 small pixel-art canvas stays exact 1:1 with zero blurring.
    let mut small_rgba = vec![0u8; 16 * 16 * 4];
    let mut small_argb = vec![0u32; 16 * 16];
    for y in 0..16usize {
        for x in 0..16usize {
            let idx = y * 16 + x;
            let (r, g, b, a) = if (x + y) & 1 == 0 {
                (20u8, 40u8, 220u8, 255u8)
            } else {
                (240u8, 210u8, 30u8, 128u8)
            };
            small_rgba[idx * 4..idx * 4 + 4].copy_from_slice(&[r, g, b, a]);
            small_argb[idx] =
                ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
        }
    }
    let (srw, srh, s_rgba_out) = sample_rgba_raw_nearest(&small_rgba, 16, 16, NAV_THUMB_MAX_SIDE);
    assert_eq!((srw, srh), (16, 16));
    assert_eq!(s_rgba_out, small_rgba);
    let (slw, slh, s_argb_out) = sample_argb_raw_nearest(&small_argb, 16, 16, LAYER_THUMB_MAX_SIDE);
    assert_eq!((slw, slh), (16, 16));
    assert_eq!(s_argb_out, small_rgba);
}

#[test]
fn clip_canvas_rect_and_f32_bounds_handle_edge_cases() {
    // Empty canvas dimensions always clip to None.
    assert_eq!(clip_canvas_rect(0, 100, 0, 0, 10, 10), None);
    assert_eq!(clip_canvas_rect(100, 0, 0, 0, 10, 10), None);
    assert_eq!(clip_canvas_f32_bounds(0, 100, 0.0, 0.0, 10.0, 10.0), None);
    assert_eq!(clip_canvas_f32_bounds(100, 0, 0.0, 0.0, 10.0, 10.0), None);

    // Width/height above i32::MAX must not wrap negative and panic in clamp.
    assert_eq!(
        clip_canvas_rect(u32::MAX, 100, -5, 10, 200, 50),
        Some((0, 10, 200, 50))
    );
    assert_eq!(
        clip_canvas_rect(100, u32::MAX, 5, -10, 50, 200),
        Some((5, 0, 50, 200))
    );

    // Negative coordinates completely outside vs partially intersecting.
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, -50.0, -40.0, -10.0, -5.0),
        None
    );
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, -10.0, -5.0, 5.2, 4.1),
        Some((0, 0, 7, 6))
    );

    // Boundary-tangent cases: outside edges clip to None; interior edge pixels remain included.
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, -5.0, 10.0, -1.0, 20.0),
        None
    );
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, 100.0, 10.0, 105.0, 20.0),
        None
    );
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, 0.0, 0.0, 0.0, 0.0),
        Some((0, 0, 1, 1))
    );
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, 99.0, 79.0, 99.0, 79.0),
        Some((99, 79, 100, 80))
    );

    // Huge finite coordinates (3e9 > i32::MAX) must saturate cleanly without overflow panic.
    assert_eq!(clip_canvas_f32_bounds(100, 80, 3e9, 0.0, 3e9, 10.0), None);
    assert_eq!(clip_canvas_f32_bounds(100, 80, -3e9, 0.0, -3e9, 10.0), None);
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, -3e9, -3e9, 3e9, 3e9),
        Some((0, 0, 100, 80))
    );

    // Non-finite inputs (NaN / +Inf / -Inf) must return None.
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, f32::NAN, 0.0, 10.0, 10.0),
        None
    );
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, 0.0, 0.0, f32::INFINITY, 10.0),
        None
    );
    assert_eq!(
        clip_canvas_f32_bounds(100, 80, f32::NEG_INFINITY, 0.0, 10.0, 10.0),
        None
    );
}

#[test]
fn finish_shared_brush_unpainted_skips_layer_clone() {
    let mut doc = LiveDocument::new("unpainted", 1024, 1024, 0);
    let id = doc.selected_layer_id.clone();
    let snapshot = doc.layers[1].pixels.clone();
    doc.prepare_shared_brush(&id);
    assert!(doc.shared_brush.is_some());
    #[cfg(not(target_family = "wasm"))]
    let copy = doc.shared_brush.as_ref().unwrap().copy.clone();
    doc.finish_shared_brush();
    assert!(doc.shared_brush.is_none());
    assert!(Arc::ptr_eq(&doc.layers[1].pixels, &snapshot));
    #[cfg(not(target_family = "wasm"))]
    assert!(copy.ready.get().is_none());
}

#[test]
fn eyedropper_ignore_layer_effects_samples_raw_layer_and_fallbacks() {
    // Start with transparent background so we can also test fully transparent sampling.
    let mut doc = LiveDocument::new("eyedropper_raw", 8, 8, 0x0000_0000);
    // Layer 0 (bottom): warm base color at (1, 1) and (2, 2); transparent elsewhere.
    let base_color = 0xFF80_B0E0u32;
    {
        let px = doc.layers[0].pixels_mut();
        px[1 * 8 + 1] = base_color;
        px[2 * 8 + 2] = 0x8033_6699; // semi-transparent straight pixel
    }
    doc.layers[0].blend_mode = BlendMode::Multiply;
    doc.layers[0].opacity = 0.4;

    // Layer 1 (top, active): Multiply + 50% opacity + vivid coral raw pixel at (1, 1),
    // transparent at (2, 2) and (5, 5), and clipped pixel at (3, 3) where base is transparent.
    let active_raw_rgb = 0x00E0_6040u32;
    let active_pixel = 0xC000_0000 | active_raw_rgb; // straight ARGB with partial pixel alpha
    doc.layers[1].blend_mode = BlendMode::Multiply;
    doc.layers[1].opacity = 0.5;
    {
        let px = doc.layers[1].pixels_mut();
        px[1 * 8 + 1] = active_pixel;
        px[3 * 8 + 3] = 0xFF12_3456;
    }
    let active_id = doc.layers[1].id.clone();
    doc.selected_layer_id = active_id;

    // 1) At (1, 1): composite is darkened by Multiply + 50% opacity over base_color,
    //    whereas ignore_layer_effects=true returns the exact raw unblended active layer RGB.
    let composite = doc.sample_eyedropper_argb(1, 1, false);
    let raw = doc.sample_eyedropper_argb(1, 1, true);
    assert_eq!(raw, 0xFF00_0000 | active_raw_rgb);
    assert_ne!(composite & 0x00FF_FFFF, active_raw_rgb);
    let comp_r = (composite >> 16) & 0xff;
    let raw_r = (raw >> 16) & 0xff;
    assert!(
        comp_r < raw_r,
        "Multiply composite red ({comp_r}) should be darker than raw red ({raw_r})"
    );

    // 2) Clipping mask on active layer over transparent base at (3, 3):
    //    composite yields 0 (clipped out), ignore_layer_effects=true still returns raw RGB.
    doc.layers[1].clipping_mask = true;
    assert_eq!(doc.sample_eyedropper_argb(3, 3, false), 0);
    assert_eq!(doc.sample_eyedropper_argb(3, 3, true), 0xFF12_3456);
    doc.layers[1].clipping_mask = false;

    // 3) At (2, 2): active layer is transparent -> falls back to lower visible layer raw RGB
    //    (ignoring its Multiply blend mode & 0.4 opacity & straight pixel alpha).
    assert_eq!(doc.sample_eyedropper_argb(2, 2, true), 0xFF33_6699);

    // 4) When active layer is hidden, (1, 1) falls back to lower visible layer raw RGB.
    doc.layers[1].visible = false;
    assert_eq!(doc.sample_eyedropper_argb(1, 1, true), base_color);
    doc.layers[1].visible = true;

    // 5) At (5, 5): all visible layers are transparent -> returns 0.
    assert_eq!(doc.sample_eyedropper_argb(5, 5, true), 0);
    assert_eq!(doc.sample_eyedropper_argb(5, 5, false), 0);

    // 6) Out-of-bounds returns 0 safely.
    assert_eq!(doc.sample_raw_layer_argb(-1, 0), 0);
    assert_eq!(doc.sample_raw_layer_argb(8, 0), 0);
    assert_eq!(doc.sample_eyedropper_argb(0, 99, true), 0);
}

#[test]
fn layer_adjust_transparent_overflow_commit_avoids_full_canvas_dirty() {
    let mut doc = LiveDocument::new("layer_adjust_transparent", 64, 64, 0xFFFF_FFFF);
    let layer_id = doc.selected_layer_id.clone();
    doc.selected_layer_mut().unwrap().overflow = Some(LayerOverflowBuffer {
        origin_x: -10,
        origin_y: -10,
        width: 64,
        height: 64,
        pixels: Arc::new(vec![0u32; 64 * 64]),
    });
    doc.ensure_composite_cache_rgba();
    let pixel_rev_before = doc.pixel_revision;

    assert!(doc.begin_layer_adjust_preview(&layer_id, false));
    assert_eq!(
        doc.layer_adjust_preview.as_ref().unwrap().content_bounds,
        None
    );
    assert!(doc.update_layer_adjust_preview(12, -8));
    assert_eq!(doc.pixel_revision, pixel_rev_before);

    assert!(doc.commit_layer_adjust_preview(16));
    assert_eq!(
        doc.pixel_revision, pixel_rev_before,
        "committing a transparent overflow move must not invalidate the full canvas pixel cache"
    );
    assert!(doc.dirty);
    let ov = doc.selected_layer().unwrap().overflow.as_ref().unwrap();
    assert_eq!((ov.origin_x, ov.origin_y), (2, -18));

    // Checked multiplication prevents overflow panic on huge dimensions.
    assert_eq!(
        LiveDocument::non_transparent_bounds_wh(&[], u32::MAX, u32::MAX),
        None
    );
}

#[test]
fn layer_adjust_negative_overflow_drag_back_restores_pixels_with_tight_bounds() {
    let mut doc = LiveDocument::new("layer_adjust_negative", 64, 64, 0xFFFF_FFFF);
    let layer_id = doc.selected_layer_id.clone();
    let red = 0xFFE0_2020u32;
    {
        let px = doc.selected_layer_mut().unwrap().pixels_mut();
        for y in 4..12 {
            for x in 6..14 {
                px[y * 64 + x] = red;
            }
        }
    }
    doc.mark_changed(false);
    doc.ensure_composite_cache_rgba();

    // 1. Drag completely off-canvas into negative coordinates and commit.
    assert!(doc.begin_layer_adjust_preview(&layer_id, false));
    assert_eq!(
        doc.layer_adjust_preview.as_ref().unwrap().content_bounds,
        Some((6, 4, 14, 12))
    );
    assert!(doc.update_layer_adjust_preview(-20, -16));
    assert!(doc.commit_layer_adjust_preview(16));
    assert!(
        doc.selected_layer().unwrap().pixels.iter().all(|&p| p == 0),
        "all pixels should be off-canvas after negative drag"
    );

    // 2. Drag back into the canvas: tight bounds must start at negative overflow coords.
    assert!(doc.begin_layer_adjust_preview(&layer_id, false));
    assert_eq!(
        doc.layer_adjust_preview.as_ref().unwrap().content_bounds,
        Some((-14, -12, -6, -4))
    );
    assert!(doc.update_layer_adjust_preview(24, 20));
    assert_eq!(
        doc.layer_adjust_preview.as_ref().unwrap().last_dirty_rect,
        Some((10, 8, 18, 16))
    );
    assert!(doc.commit_layer_adjust_preview(16));

    let layer = doc.selected_layer().unwrap();
    assert_eq!(layer.pixels[8 * 64 + 10], red);
    assert_eq!(layer.pixels[15 * 64 + 17], red);
    assert_eq!(layer.pixels[7 * 64 + 10], 0);
    assert_eq!(layer.pixels[16 * 64 + 10], 0);
}
