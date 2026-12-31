use super::*;

#[test]
fn distant_dabs_update_only_two_regions_including_after_undo() {
    let (w, h) = (1024, 256);
    let mut doc = LiveDocument::new("regions", w, h, 0);
    let mut buf = vec![0; (w * h * 4) as usize];
    assert_eq!(doc.write_dirty_bgra_premul_into(Some(&mut buf), false).0, 2);
    assert!(doc.composite_cache_rgba.is_empty());
    let id = doc.selected_layer_id.clone();
    let dabs = [
        BrushDab::simple_circle(32.5, 32.5, 12.),
        BrushDab::simple_circle(987.5, 225.5, 12.),
    ];
    let mut params = BrushDrawParams::from_preset(&BrushPreset::default());
    params.shape = 0;
    params.flow = 1.;
    params.opacity = 1.;
    params.smudge_enabled = false;
    assert!(doc.begin_tile_undo(&id, 20));
    assert!(doc.draw_brush_dabs(&id, &dabs, 0xff123456, params, false, None));
    assert_eq!(doc.tile_undo_recorder.as_ref().unwrap().tiles.len(), 2);
    assert!(doc.commit_tile_undo(20));
    let mut parts = [[0; 4]; 16];
    let need = -doc.try_pack_bgra(None, &mut parts).unwrap();
    assert_eq!(need, 2 * 13 * 13 * 4);
    assert_eq!(
        doc.try_pack_bgra(Some(&mut buf[..need as usize - 1]), &mut parts),
        Some(-need)
    );
    assert_eq!(
        doc.try_pack_bgra(Some(&mut buf[..need as usize]), &mut parts),
        Some(2)
    );
    assert_eq!(doc.present_dirty_rect, None);
    assert!(doc.composite_cache_rgba.is_empty());
    let mut start = 0;
    for &[x, y, rw, rh] in &parts[..2] {
        for row in y..y + rh {
            let i = ((row * w + x) * 4) as usize;
            let n = rw as usize * 4;
            assert_eq!(
                &buf[start..start + n],
                &doc.composite_cache_bgra_premul[i..i + n]
            );
            start += n;
        }
    }
    assert_eq!(start, need as usize);
    assert!(buf[..start].iter().any(|&v| v != 0));
    let painted = doc.composite_cache_bgra_premul.clone();
    assert!(doc.undo(20));
    assert_eq!(doc.try_pack_bgra(Some(&mut buf), &mut parts), Some(2));
    assert!(doc.composite_cache_bgra_premul.iter().all(|&v| v == 0));
    assert!(doc.redo(20));
    doc.ensure_composite_cache_rgba();
    assert_eq!(doc.composite_cache_bgra_premul, painted);
}

#[test]
fn preview_requires_repeated_overload_and_repairs_on_commit_or_cancel() {
    for cancel in [true, false] {
        let (w, h) = (513, 301);
        let mut doc = LiveDocument::new("preview", w, h, 0xff112233);
        let mut buf = vec![0; (w * h * 4) as usize];
        doc.write_dirty_bgra_premul_into(Some(&mut buf), true);
        let id = doc.selected_layer_id.clone();
        doc.begin_tile_undo(&id, 20);
        doc.record_tile_undo_rect(&id, 1, 1, 512, 300);
        let at = (2 * w + 2) as usize;
        doc.layers[1].pixels_mut()[at] = 0xff123456;
        doc.mark_dirty_rect(1, 1, 512, 300);
        assert!(doc.begin_brush_preview(&id, false));
        doc.updates.observe_composite(18_000, 1);
        assert_eq!(doc.updates.slow_frames, 1);
        doc.updates.observe_composite(9_000, 1);
        assert_eq!(doc.updates.slow_frames, 0);
        for _ in 0..2 {
            doc.updates.observe_composite(18_000, 1);
        }
        let frame = doc.write_dirty_bgra_premul_into(Some(&mut buf), false);
        assert_eq!((frame.5, frame.6), (511, 299));
        assert_eq!(doc.updates.reduced.bounds(), Some((1, 1, 512, 300)));
        assert_eq!(
            &doc.composite_cache_bgra_premul[at * 4..at * 4 + 4],
            &[0x33, 0x22, 0x11, 255]
        );
        assert_eq!(doc.layers[1].pixels[at], 0xff123456);
        doc.end_brush_preview();
        if cancel {
            assert!(doc.cancel_tile_undo());
        } else {
            assert!(doc.commit_tile_undo(20));
        }
        assert!(doc.updates.reduced.rects().is_empty());
        assert!(doc.write_dirty_bgra_premul_into(Some(&mut buf), false).0 > 0);
        let expected = if cancel {
            [0x33, 0x22, 0x11, 255]
        } else {
            [0x56, 0x34, 0x12, 255]
        };
        assert_eq!(
            &doc.composite_cache_bgra_premul[at * 4..at * 4 + 4],
            &expected
        );
        assert_eq!(
            doc.ensure_composite_rgba(false),
            argb_to_rgba(&doc.composite_argb())
        );
    }
}

#[test]
fn layer_opacity_over_opaque_background_matches_recursive_blend() {
    let mut doc = LiveDocument::new("opacity", 256, 3, 0xff1253b2);
    for (i, c) in doc.layers[1].pixels_mut().iter_mut().enumerate() {
        *c = ((i as u32) << 24) | ((i as u32 * 72419) & 0x00ff_ffff);
    }
    let id = doc.selected_layer_id.clone();
    for opacity in 0..=255 {
        doc.layers[1].opacity = opacity as f64 / 255.;
        doc.mark_layer_opacity_changed(&id, false);
        let expected = argb_to_rgba(&doc.composite_argb());
        assert_eq!(doc.ensure_composite_rgba(false), expected);
    }
}

#[test]
fn group_prefix_matches_fresh_recursive_blending() {
    let (w, h) = (137, 76);
    let mut doc = LiveDocument::new("group", w, h, 0xff456789);
    let mut active = doc.layers.pop().unwrap();
    let group = LiveLayer::new_group("folder");
    let mut base = LiveLayer::filled("base", w, h, 0x81886622);
    active.parent_id = Some(group.id.clone());
    active.clipping_mask = true;
    base.parent_id = active.parent_id.clone();
    doc.layers.extend([base, active, group]);
    let id = doc.selected_layer_id.clone();
    for (blend, opacity, visible) in [
        (BlendMode::PassThrough, 1., true),
        (BlendMode::PassThrough, 0.61, true),
        (BlendMode::Normal, 1., true),
        (BlendMode::Normal, 1., false),
    ] {
        doc.layers[3].blend_mode = blend;
        doc.layers[3].opacity = opacity;
        doc.layers[1].visible = visible;
        doc.mark_changed(false);
        for i in 1..5u32 {
            doc.layers[2].pixels_mut()[i as usize] = 0x94351287 + i * 765;
            doc.mark_layer_changed_rect(&id, 0, 0, 5, 2, true);
            let expected = argb_to_rgba(&doc.composite_argb());
            assert_eq!(doc.ensure_composite_rgba(false), expected);
            assert!(doc.tier_cache.group_prefix.is_some());
        }
    }
}

#[test]
fn group_opacity_change_updates_dirty_rect_and_incremental_caches() {
    let (w, h) = (96, 64);
    let mut doc = LiveDocument::new("group_opacity", w, h, 0xffff_ffff);
    doc.layers.pop(); // remove default blank layer

    let outer = LiveLayer::new_group("outer");
    let inner = LiveLayer::new_group("inner");
    let mut child_a = LiveLayer::blank("child_a", w, h);
    child_a.parent_id = Some(outer.id.clone());
    for y in 4..12 {
        for x in 6..18 {
            child_a.pixels_mut()[(y * w + x) as usize] = 0xffff_0000;
        }
    }
    let mut child_b = LiveLayer::blank("child_b", w, h);
    child_b.parent_id = Some(inner.id.clone());
    for y in 20..30 {
        for x in 40..52 {
            child_b.pixels_mut()[(y * w + x) as usize] = 0xff00_00ff;
        }
    }
    let mut hidden_child = LiveLayer::blank("hidden_child", w, h);
    hidden_child.parent_id = Some(outer.id.clone());
    hidden_child.visible = false;
    hidden_child.pixels_mut()[(60 * w + 90) as usize] = 0xff00_ff00;

    let mut inner_group = inner;
    inner_group.parent_id = Some(outer.id.clone());
    let outer_id = outer.id.clone();
    let child_a_id = child_a.id.clone();
    doc.layers
        .extend([child_a, child_b, inner_group, hidden_child, outer]);
    doc.set_single_selected_layer(outer_id.clone());
    doc.mark_changed(false);

    let mut bgra_buf = vec![0u8; (w * h * 4) as usize];
    assert_eq!(
        doc.write_dirty_bgra_premul_into(Some(&mut bgra_buf), false)
            .0,
        2
    );
    assert_eq!(
        doc.ensure_composite_rgba(false),
        argb_to_rgba(&doc.composite_argb())
    );

    for blend in [BlendMode::PassThrough, BlendMode::Normal] {
        let outer_idx = doc.layer_index(&outer_id).unwrap();
        doc.layers[outer_idx].blend_mode = blend;
        doc.mark_changed(false);
        doc.write_dirty_bgra_premul_into(Some(&mut bgra_buf), false);

        for opacity in [0.5, 0.0, 0.25, 1.0] {
            let prev_pixel_rev = doc.pixel_revision;
            let prev_thumb_rev = doc.thumb_content_revision;
            let outer_idx = doc.layer_index(&outer_id).unwrap();
            doc.layers[outer_idx].opacity = opacity;
            doc.mark_layer_opacity_changed(&outer_id, true);

            // Tight union of visible descendants: [6, 4, 18, 12) U [40, 20, 52, 30) = [6, 4, 52, 30).
            // Hidden child at (90, 60) must not expand the dirty rect.
            assert_eq!(doc.dirty_rect, Some((6, 4, 52, 30)));
            assert_eq!(doc.present_dirty_rect, Some((6, 4, 52, 30)));
            assert!(doc.pixel_revision > prev_pixel_rev);
            assert!(doc.thumb_content_revision > prev_thumb_rev);

            let (status, _, _, _, _, _, _) =
                doc.write_dirty_bgra_premul_into(Some(&mut bgra_buf), false);
            assert!(
                status > 0,
                "group opacity change must trigger presenter update"
            );
            let expected = argb_to_rgba(&doc.composite_argb());
            assert_eq!(doc.ensure_composite_rgba(false), expected);
        }
    }

    // Adjusting a non-selected group's opacity (while a child is selected) must invalidate tier_cache
    // and keep incremental compositing identical to fresh compositing.
    doc.set_single_selected_layer(child_a_id);
    doc.mark_changed(false);
    doc.write_dirty_bgra_premul_into(Some(&mut bgra_buf), false);
    let outer_idx = doc.layer_index(&outer_id).unwrap();
    doc.layers[outer_idx].blend_mode = BlendMode::PassThrough;
    doc.layers[outer_idx].opacity = 0.4;
    doc.mark_layer_opacity_changed(&outer_id, true);
    assert!(
        doc.write_dirty_bgra_premul_into(Some(&mut bgra_buf), false)
            .0
            > 0
    );
    assert_eq!(
        doc.ensure_composite_rgba(false),
        argb_to_rgba(&doc.composite_argb())
    );

    // PassThrough group followed by a clipping_mask sibling must also stay exact across opacity changes.
    let mut clipped_above = LiveLayer::filled("clipped_above", w, h, 0xff00_aa44);
    clipped_above.clipping_mask = true;
    doc.layers.push(clipped_above);
    doc.set_single_selected_layer(outer_id.clone());
    doc.mark_changed(false);
    doc.write_dirty_bgra_premul_into(Some(&mut bgra_buf), false);
    for opacity in [1.0, 0.5, 0.0, 1.0] {
        let outer_idx = doc.layer_index(&outer_id).unwrap();
        doc.layers[outer_idx].opacity = opacity;
        doc.mark_layer_opacity_changed(&outer_id, true);
        assert!(
            doc.write_dirty_bgra_premul_into(Some(&mut bgra_buf), false)
                .0
                > 0
        );
        assert_eq!(
            doc.ensure_composite_rgba(false),
            argb_to_rgba(&doc.composite_argb())
        );
    }
}

#[test]
fn sparse_layer_round_trip_and_snapshot_ownership() {
    let (w, h) = (1025, 530);
    let mut doc = LiveDocument::new("legacy", w, h, 0xffeeeeee);
    let id = doc.selected_layer_id.clone();
    doc.layers[1].pixels_mut()[127] = 0x92a0cdef;
    doc.layers[1].pixels_mut()[(w * h - 1) as usize] = 0xff123456;
    doc.push_undo(10);
    let next = LiveLayer::blank("new", w, h);
    let new_id = next.id.clone();
    doc.layers.push(next);
    doc.set_single_selected_layer(new_id);
    doc.mark_changed(true);
    doc.refresh_thumbnails();
    assert!(doc.composite_cache_rgba.is_empty());
    assert!(doc.layers[1].pixels.tiles(w, h).is_some());
    let bitmap = doc.composite_argb();
    let project = doc.to_project_document();
    let bytes = misa_rin_formats::rin::encode(&project).unwrap();
    let read = misa_rin_formats::rin::decode(&bytes, None).unwrap();
    let mut restored = LiveDocument::from_project_document(read);
    assert_eq!(restored.composite_argb(), bitmap);
    assert!(restored.layers[1].pixels.tiles(w, h).is_some());
    assert!(restored.set_single_selected_layer(id));
    let saved = restored.capture_snapshot();
    restored.layers[1].pixels_mut()[127] = 0;
    restored.restore_snapshot(saved);
    assert_eq!(restored.layers[1].pixels[127], 0x92a0cdef);
    assert!(doc.undo(10));
    assert_eq!(doc.layers.len(), 2);
    assert_eq!(doc.composite_argb(), bitmap);
}

#[test]
fn straight_preview_repairs_in_time_for_export_and_navigator() {
    let (w, h) = (521, 309);
    let mut doc = LiveDocument::new("rgba", w, h, 0);
    let id = doc.selected_layer_id.clone();
    let mut buf = vec![0; (w * h * 4) as usize];
    doc.write_dirty_rgba_into(Some(&mut buf), true);
    doc.begin_tile_undo(&id, 12);
    doc.record_tile_undo_rect(&id, 0, 0, 519, 307);
    let at = (w + 1) as usize;
    doc.layers[1].pixels_mut()[at] = 0x81de4265;
    doc.mark_dirty_rect(0, 0, 519, 307);
    doc.begin_brush_preview(&id, false);
    doc.updates.slow_frames = 2;
    assert_eq!(doc.write_dirty_rgba_into(Some(&mut buf), false).0, 1);
    assert_eq!(doc.updates.reduced.bounds(), Some((0, 0, 519, 307)));
    assert_eq!(&buf[(519 + 1) * 4..(519 + 2) * 4], &[0; 4]);
    doc.end_brush_preview();
    assert_eq!(
        doc.ensure_composite_rgba(false),
        argb_to_rgba(&doc.composite_argb())
    );
    assert!(doc.updates.reduced.rects().is_empty());
    assert_eq!(doc.present_dirty_rect, Some((0, 0, 519, 307)));
    doc.commit_tile_undo(12);
    let reference = doc.sample_navigator();
    doc.composite_cache_rgba = Vec::new();
    let bgra = doc.sample_navigator();
    assert_eq!((reference.0, reference.1), (bgra.0, bgra.1));
    assert!(
        reference
            .2
            .iter()
            .zip(bgra.2)
            .all(|(a, b)| a.abs_diff(b) <= 1)
    );
    assert!(doc.composite_cache_rgba.is_empty());
}

#[test]
fn region_count_is_bounded_without_losing_any_scattered_dab() {
    let mut damage = Damage::default();
    let points = (0..500)
        .map(|i| ((i * 17) % 1024, (i * 53) % 1024))
        .collect::<Vec<_>>();
    for &(x, y) in &points {
        damage.add((x, y, x + 1, y + 1));
    }
    assert!(damage.rects().len() <= 16);
    for (x, y) in points {
        assert!(
            damage
                .rects()
                .iter()
                .any(|&(a, b, c, d)| x >= a && x < c && y >= b && y < d)
        );
    }
}
