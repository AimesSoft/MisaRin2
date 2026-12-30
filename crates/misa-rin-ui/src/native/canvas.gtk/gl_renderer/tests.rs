use super::*;

fn pattern_pixel(x: u32, y: u32, seed: u32) -> [u8; 4] {
    [
        ((x * 37 + y * 17 + seed * 11) % 256) as u8,
        ((x * 13 + y * 53 + seed * 7) % 256) as u8,
        ((x * 7 + y * 29 + seed * 5) % 256) as u8,
        ((x * 3 + y * 19 + seed * 23 + 97) % 256) as u8,
    ]
}

fn pattern_image(w: u32, h: u32, seed: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            out.extend_from_slice(&pattern_pixel(x, y, seed));
        }
    }
    out
}

fn mip_dimensions(w: u32, h: u32) -> Vec<(u32, u32)> {
    let mut dims = vec![(w, h)];
    let mut pw = w;
    let mut ph = h;
    while pw > 1 || ph > 1 {
        pw = (pw / 2).max(1);
        ph = (ph / 2).max(1);
        dims.push((pw, ph));
    }
    dims
}

#[test]
fn cpu_mip_pyramid_sizes_handle_odd_and_tiny_canvases() {
    let odd = GlCanvasRenderer::build_cpu_mips(17, 13, vec![0u8; 17 * 13 * 4]);
    assert_eq!(
        mip_dimensions(17, 13),
        vec![(17, 13), (8, 6), (4, 3), (2, 1), (1, 1)]
    );
    assert_eq!(
        odd.iter().map(|m| m.len() as u32).collect::<Vec<_>>(),
        vec![17 * 13 * 4, 8 * 6 * 4, 4 * 3 * 4, 2 * 1 * 4, 1 * 1 * 4]
    );

    let tiny = GlCanvasRenderer::build_cpu_mips(1, 1, vec![1, 2, 3, 4]);
    assert_eq!(tiny.len(), 1);
    assert_eq!(tiny[0], vec![1, 2, 3, 4]);
}

#[test]
fn incremental_cpu_mip_updates_match_full_rebuild() {
    let (w, h) = (17u32, 13u32);
    let initial = pattern_image(w, h, 1);
    let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, initial.clone());
    let mut expected = initial;
    let edits = [
        (3u32, 2u32, 5u32, 4u32, 2u32),
        (10, 7, 1, 1, 3),
        (0, 11, 17, 2, 4),
        (15, 0, 2, 3, 5),
    ];

    for (x, y, rw, rh, seed) in edits {
        let copy_w = rw.min(w.saturating_sub(x));
        let copy_h = rh.min(h.saturating_sub(y));
        let mut packed = vec![0u8; (rw * rh * 4) as usize];
        for yy in 0..copy_h {
            for xx in 0..copy_w {
                let pixel = pattern_pixel(x + xx, y + yy, seed);
                let src = ((yy * rw + xx) * 4) as usize;
                packed[src..src + 4].copy_from_slice(&pixel);
                let dst = (((y + yy) * w + (x + xx)) * 4) as usize;
                expected[dst..dst + 4].copy_from_slice(&pixel);
            }
        }
        let uploads = GlCanvasRenderer::update_cpu_mips_dirty(
            &mut mips, w, h, x, y, copy_w, copy_h, &packed, rw,
        );
        for rect in uploads {
            let dims = mip_dimensions(w, h);
            let (mw, mh) = dims[rect.level];
            assert!(rect.w > 0 && rect.h > 0);
            assert!(rect.x + rect.w <= mw);
            assert!(rect.y + rect.h <= mh);
            assert_eq!(rect.row_len, mw);
        }
    }

    let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, expected);
    assert_eq!(mips.len(), rebuilt.len());
    for (level, (actual, reference)) in mips.iter().zip(&rebuilt).enumerate() {
        assert_eq!(
            actual, reference,
            "mip level {level} differs from full rebuild"
        );
    }
}

#[test]
fn incremental_cpu_mip_updates_clear_transparent_erasures() {
    let (w, h) = (16u32, 12u32);
    let initial = pattern_image(w, h, 7);
    let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, initial.clone());
    let before = mips.clone();
    let (x, y, rw, rh) = (4u32, 4u32, 5u32, 5u32);
    let erased = vec![0u8; (rw * rh * 4) as usize];

    let uploads =
        GlCanvasRenderer::update_cpu_mips_dirty(&mut mips, w, h, x, y, rw, rh, &erased, rw);
    assert!(!uploads.is_empty());

    let mut expected = initial;
    for yy in y..y + rh {
        for xx in x..x + rw {
            let off = ((yy * w + xx) * 4) as usize;
            expected[off..off + 4].fill(0);
        }
    }
    let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, expected);
    assert_eq!(mips, rebuilt);
    assert_ne!(mips, before);
}

#[test]
fn incremental_cpu_mip_update_honors_source_stride_and_clipping() {
    let (w, h) = (7u32, 5u32);
    let initial = pattern_image(w, h, 11);
    let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, initial.clone());
    let (rx, ry, requested_w, requested_h) = (5u32, 2u32, 4u32, 2u32);
    let copy_w = requested_w.min(w.saturating_sub(rx));
    let copy_h = requested_h.min(h.saturating_sub(ry));
    let mut packed = vec![0u8; (requested_w * requested_h * 4) as usize];
    for yy in 0..requested_h {
        for xx in 0..requested_w {
            let pixel = if xx < copy_w {
                pattern_pixel(rx + xx, ry + yy, 13)
            } else {
                [255, 0, 255, 255]
            };
            let off = ((yy * requested_w + xx) * 4) as usize;
            packed[off..off + 4].copy_from_slice(&pixel);
        }
    }

    let uploads = GlCanvasRenderer::update_cpu_mips_dirty(
        &mut mips,
        w,
        h,
        rx,
        ry,
        copy_w,
        copy_h,
        &packed,
        requested_w,
    );
    assert!(!uploads.is_empty());

    let mut expected = initial;
    for yy in ry..ry + copy_h {
        for xx in rx..rx + copy_w {
            let off = ((yy * w + xx) * 4) as usize;
            expected[off..off + 4].copy_from_slice(&pattern_pixel(xx, yy, 13));
        }
    }
    let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, expected);
    assert_eq!(mips, rebuilt);
}

#[test]
fn odd_dimensions_preserve_trailing_edge_pixels_and_match_full_rebuild() {
    for (w, h) in [(9u32, 7u32), (5u32, 5u32)] {
        let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, vec![0u8; (w * h * 4) as usize]);
        let mut expected = vec![0u8; (w * h * 4) as usize];

        // Paint only the rightmost column and bottommost row with valid premultiplied BGRA8.
        let right_px = [180u8, 90, 40, 200];
        let mut right_col = Vec::with_capacity((h * 4) as usize);
        for y in 0..h {
            right_col.extend_from_slice(&right_px);
            let off = ((y * w + (w - 1)) * 4) as usize;
            expected[off..off + 4].copy_from_slice(&right_px);
        }
        let uploads_right = GlCanvasRenderer::update_cpu_mips_dirty(
            &mut mips,
            w,
            h,
            w - 1,
            0,
            1,
            h,
            &right_col,
            1,
        );
        assert!(!uploads_right.is_empty());

        // Level 1 rightmost column must reflect the trailing edge pixels (not dropped).
        let l1_w = (w / 2).max(1) as usize;
        let l1_h = (h / 2).max(1) as usize;
        let l1_right_top = ((0 * l1_w) + (l1_w - 1)) * 4;
        assert!(
            mips[1][l1_right_top + 3] > 0,
            "{w}x{h}: rightmost edge pixel was dropped in mip level 1"
        );

        let bottom_px = [60u8, 150, 210, 240];
        let mut bottom_row = Vec::with_capacity((w * 4) as usize);
        for x in 0..w {
            bottom_row.extend_from_slice(&bottom_px);
            let off = (((h - 1) * w + x) * 4) as usize;
            expected[off..off + 4].copy_from_slice(&bottom_px);
        }
        let uploads_bottom = GlCanvasRenderer::update_cpu_mips_dirty(
            &mut mips,
            w,
            h,
            0,
            h - 1,
            w,
            1,
            &bottom_row,
            w,
        );
        assert!(!uploads_bottom.is_empty());

        let l1_bottom_left = ((l1_h - 1) * l1_w) * 4;
        assert!(
            mips[1][l1_bottom_left + 3] > 0,
            "{w}x{h}: bottommost edge pixel was dropped in mip level 1"
        );

        // Also edit an interior even pixel (2, 2) that contributes to two 3-tap neighbors.
        let mid_px = [120u8, 120, 120, 160];
        let mid_off = ((2 * w + 2) * 4) as usize;
        expected[mid_off..mid_off + 4].copy_from_slice(&mid_px);
        let uploads_mid =
            GlCanvasRenderer::update_cpu_mips_dirty(&mut mips, w, h, 2, 2, 1, 1, &mid_px, 1);
        assert!(!uploads_mid.is_empty());

        let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, expected);
        assert_eq!(
            mips, rebuilt,
            "{w}x{h}: incremental odd-size polyphase update diverged from full rebuild"
        );

        // Verify premultiplied C <= A invariant across all mip levels.
        for (level, buf) in mips.iter().enumerate() {
            for px in buf.chunks_exact(4) {
                assert!(
                    px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3],
                    "{w}x{h} level {level}: premultiplied invariant violated: {px:?}"
                );
            }
        }
    }
}

#[test]
fn full_match_update_reuses_cpu_mip_buffers_without_reallocation() {
    let (w, h) = (33u32, 25u32);
    let initial = pattern_image(w, h, 3);
    let mut mips = GlCanvasRenderer::build_cpu_mips(w, h, initial);
    let original_ptrs: Vec<*const u8> = mips.iter().map(|buf| buf.as_ptr()).collect();

    let next = pattern_image(w, h, 19);
    GlCanvasRenderer::update_cpu_mips_full(&mut mips, w, h, 0, 0, w, h, &next, w, true);

    let updated_ptrs: Vec<*const u8> = mips.iter().map(|buf| buf.as_ptr()).collect();
    assert_eq!(
        original_ptrs, updated_ptrs,
        "full_match update should reuse existing cpu_mips buffers in place"
    );

    let rebuilt = GlCanvasRenderer::build_cpu_mips(w, h, next);
    assert_eq!(mips, rebuilt);
}
