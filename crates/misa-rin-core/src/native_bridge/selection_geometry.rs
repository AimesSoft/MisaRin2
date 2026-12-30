//! Canvas-space quads for the native GPU selection renderer.
use super::active_core;
use crate::document::SelectionContours;
use std::mem::MaybeUninit;

/// Pull only changed selection geometry. Counts are in float4 records. A zero
/// return with generation zero clears the selection, otherwise zero keeps the
/// caller's cached buffer. A negative return gives the required capacity.
/// Only adopt the returned generation after a successful read or clear.
///
/// # Safety
/// Non-null output pointers must be writable, aligned, and non-overlapping.
/// `out_quads` must be null or hold `capacity` groups of four f32 values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn misarin_bridge_selection_geometry(
    known_generation: u64,
    out_generation: *mut u64,
    out_quads: *mut f32,
    capacity: usize,
    out_fill_count: *mut usize,
) -> i32 {
    // Release both locks before writing a potentially large GPU buffer.
    let selection = active_core().and_then(|core| {
        let guard = core.lock().unwrap_or_else(|poison| poison.into_inner());
        let contours = guard.visible_selection_contours()?;
        let doc = guard.active_doc();
        let mask = if guard.active_selection_fill_alpha() > 0.0 {
            doc.selection_mask.clone()
        } else {
            None
        };
        Some((contours, mask, doc.width))
    });
    let (generation, fills): (_, &[[u32; 4]]) = match &selection {
        Some((c, Some(mask), width)) => (
            c.generation | 1,
            c.fill_rects
                .get_or_init(|| mask_rectangles(mask, *width as usize, c.threshold)),
        ),
        Some((c, None, _)) => (c.generation, &[]),
        None => (0, &[]),
    };
    // SAFETY: these optional output slots belong to the caller.
    unsafe {
        if !out_generation.is_null() {
            *out_generation = generation;
        }
        if !out_fill_count.is_null() {
            *out_fill_count = fills.len();
        }
    }
    let Some((contours, ..)) = &selection else {
        return 0;
    };
    if generation == known_generation {
        return 0;
    }
    let count = contours.edge_count + fills.len();
    if out_quads.is_null() || capacity < count {
        return -(count.min(i32::MAX as usize) as i32);
    }
    // SAFETY: capacity was checked in records. A newly allocated MTLBuffer
    // may not yet hold initialized f32 values.
    let out: &mut [MaybeUninit<[f32; 4]>] =
        unsafe { std::slice::from_raw_parts_mut(out_quads.cast(), count) };
    let (rectangles, edges) = out.split_at_mut(fills.len());
    for (dst, rect) in rectangles.iter_mut().zip(fills) {
        dst.write(rect.map(|v| v as f32));
    }
    write_edges(contours, edges);
    count as i32
}

/// Merge equal runs on adjacent rows. Only one index per column is needed,
/// even for full-height alternating stripes. Coordinates are half-open.
fn mask_rectangles(mask: &[u8], width: usize, threshold: u8) -> Vec<[u32; 4]> {
    let mut rects: Vec<[u32; 4]> = Vec::new();
    let mut last_by_left = vec![usize::MAX; width];
    for (y, row) in mask.chunks_exact(width).enumerate() {
        let y = y as u32;
        let mut x = 0;
        while x < width {
            if row[x] < threshold {
                x += 1;
                continue;
            }
            let left = x;
            x += 1;
            while x < width && row[x] >= threshold {
                x += 1;
            }
            if let Some(prev) = rects.get_mut(last_by_left[left])
                && prev[2] == x as u32
                && prev[3] == y
            {
                prev[3] = y + 1;
            } else {
                last_by_left[left] = rects.len();
                rects.push([left as u32, y, x as u32, y + 1]);
            }
        }
    }
    rects
}

fn write_edges(contours: &SelectionContours, edges: &mut [MaybeUninit<[f32; 4]>]) {
    let mut output = edges.iter_mut();
    for polygon in &contours.polygons {
        let mut distance = 0u64;
        for (&[x, y], &[nx, ny]) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
            // Pixel-boundary contours are axis aligned. The fourth component
            // carries both the axis and the length already traversed in this loop.
            let (delta, start) = if y == ny {
                (nx as f32 - x as f32, distance as f32)
            } else {
                (ny as f32 - y as f32, -((distance + 1) as f32))
            };
            output
                .next()
                .unwrap()
                .write([x as f32, y as f32, delta, start]);
            distance += u64::from(x.abs_diff(nx)) + u64::from(y.abs_diff(ny));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MisaRinEngine;
    use crate::native_bridge::{misarin_bridge_overlay_metadata_json, overlay_json_string};
    use misa_rin_protocol::misarin::{
        CanvasCommands as _, CanvasTool, ColorRangeEyedropperMode, ColorRangePreviewMode,
        ColorRangeSelectMode, ColorRangeThumbView, WorkspaceCommands as _,
    };

    fn pull(known: u64, dst: &mut [[f32; 4]]) -> (i32, u64, usize) {
        let mut generation = u64::MAX;
        let mut fills = usize::MAX;
        // SAFETY: dst has exactly one float4 per element and both outputs are local.
        let status = unsafe {
            misarin_bridge_selection_geometry(
                known,
                &mut generation,
                dst.as_mut_ptr().cast(),
                dst.len(),
                &mut fills,
            )
        };
        (status, generation, fills)
    }

    #[test]
    fn selection_geometry_vertical_stripes_use_one_rect_per_column() {
        let mask = [255, 0].repeat(4096 * 2048);
        let rects = mask_rectangles(&mask, 4096, 128);
        assert_eq!(rects.len(), 2048);
        for (i, rect) in rects.iter().enumerate() {
            let x = i as u32 * 2;
            assert_eq!(*rect, [x, 0, x + 1, 4096]);
        }
    }

    #[test]
    fn selection_geometry_dense_mask_is_transferred_once() {
        let dir = std::env::temp_dir().join(format!("misarin-dense-{}", std::process::id()));
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.bind_native_bridge();
        engine.new_canvas(1024, 768).unwrap();
        engine.select_tool(CanvasTool::MagicWand).unwrap();
        let mask = (0..1024 * 768)
            .map(|i| {
                if i % 8 < 4 && i / 1024 % 8 < 4 {
                    255
                } else {
                    0
                }
            })
            .collect();
        let shared = engine.shared_core();
        shared
            .lock()
            .unwrap()
            .active_doc_mut()
            .set_selection_mask_owned(Some(mask));
        let islands = (1024 / 8) * (768 / 8);
        let mut quads = vec![[0.0; 4]; islands * 5];
        let (n, id, fills) = pull(0, &mut quads);
        assert_eq!((n as usize, fills), (islands * 5, islands));
        let mut json = [0; 8192];
        quads.fill([-10.0; 4]);
        for i in 0..16 {
            engine.set_view_zoom(1.0 + i as f64 / 20.0).unwrap();
            let n = misarin_bridge_overlay_metadata_json(json.as_mut_ptr(), json.len());
            assert!(n > 0);
            assert_eq!(pull(id, &mut quads), (0, id, fills));
        }
        assert!(quads.iter().all(|q| q == &[-10.0; 4]));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn selection_geometry_matches_legacy_contours_and_preserves_holes() {
        let dir = std::env::temp_dir().join(format!("misarin-contours-{}", std::process::id()));
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.bind_native_bridge();
        engine.new_canvas(64, 64).unwrap();
        engine.select_tool(CanvasTool::MagicWand).unwrap();
        let mut mask = vec![0u8; 64 * 64];
        for row in mask.chunks_exact_mut(64).take(5) {
            row[..5].fill(128);
            row[5] = 127;
        }
        mask[2 * 64 + 2] = 0;
        mask[63 * 64 + 63] = 255;
        let core = engine.shared_core();
        core.lock()
            .unwrap()
            .active_doc_mut()
            .set_selection_mask_owned(Some(mask.clone()));
        let mut buf = vec![0u8; 8192];
        let n = misarin_bridge_overlay_metadata_json(buf.as_mut_ptr(), buf.len());
        assert!(n > 0);
        let meta: serde_json::Value = serde_json::from_slice(&buf[..n as usize]).unwrap();
        let mut full: serde_json::Value = serde_json::from_str(&overlay_json_string()).unwrap();
        let polygons = full["selection_polygons"].take();
        full["selection_polygons"] = serde_json::json!([]);
        assert_eq!(meta, full);
        assert_eq!(polygons.as_array().unwrap().len(), 3);

        let (size, generation, fills) = pull(0, &mut []);
        assert_ne!(generation, 0);
        assert_eq!(fills, 5);
        assert!(size < 0);
        let mut output = vec![[f32::NAN; 4]; (-size) as usize];
        assert_eq!(pull(0, &mut output), (-size, generation, fills));
        let mut filled = vec![false; mask.len()];
        for &[left, top, right, bottom] in &output[..fills] {
            for y in top as usize..bottom as usize {
                let row = &mut filled[y * 64 + left as usize..y * 64 + right as usize];
                assert!(!row.contains(&true));
                row.fill(true);
            }
        }
        assert_eq!(filled, mask.iter().map(|&m| m >= 128).collect::<Vec<_>>());
        let mut edges = output[fills..].iter();
        let paths: Vec<Vec<[u32; 2]>> = serde_json::from_value(polygons).unwrap();
        for path in paths {
            let mut distance = 0.0;
            for (i, &[x, y]) in path.iter().enumerate() {
                let [nx, ny] = path[(i + 1) % path.len()];
                let &[a, b, length, phase] = edges.next().unwrap();
                assert_eq!([a, b], [x as f32, y as f32]);
                if y == ny {
                    assert_eq!((a + length, phase), (nx as f32, distance));
                } else {
                    assert_eq!((b + length, phase), (ny as f32, -distance - 1.0));
                }
                distance += length.abs();
            }
        }
        assert!(edges.next().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn selection_geometry_reuses_view_changes_and_invalidates_edits() {
        let dir = std::env::temp_dir().join(format!("misarin-contour-id-{}", std::process::id()));
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.bind_native_bridge();
        engine
            .new_canvas_with_options("a".into(), 16, 16, 0xFFFF_FFFF)
            .unwrap();
        engine.select_tool(CanvasTool::Pen).unwrap();
        let shared = engine.shared_core();
        let mut faint = vec![0; 16 * 16];
        faint[0] = 12;
        shared
            .lock()
            .unwrap()
            .active_doc_mut()
            .set_selection_mask_owned(Some(faint));
        let mut buf = [[0.0; 4]; 32];
        let (n, id, _) = pull(0, &mut buf);
        assert_eq!(n, 4);
        engine.set_view_zoom(3.0).unwrap();
        engine.set_view_pan(-7.0, 11.0).unwrap();
        assert_eq!(pull(id, &mut []), (0, id, 0));
        engine.select_tool(CanvasTool::MagicWand).unwrap();
        let (n, filled, count) = pull(id, &mut buf);
        assert_eq!((n, count), (5, 1));
        assert_eq!(buf[0], [0.0, 0.0, 1.0, 1.0]);
        assert_ne!(filled, id);
        assert_eq!(pull(filled, &mut []), (0, filled, 1));
        {
            let mut core = shared.lock().unwrap();
            let doc = core.active_doc_mut();
            std::sync::Arc::make_mut(doc.selection_mask.as_mut().unwrap())[1] = 1;
            doc.invalidate_selection_cache();
        }
        let (_, edited, _) = pull(filled, &mut buf);
        assert_ne!(edited, filled);
        assert_eq!(buf[0], [0.0, 0.0, 2.0, 1.0]);
        engine.select_tool(CanvasTool::SelectionPen).unwrap();
        assert_eq!(pull(edited, &mut []), (0, 0, 0));
        engine.select_tool(CanvasTool::MagicWand).unwrap();
        engine.deselect().unwrap();
        assert_eq!(pull(edited, &mut []), (0, 0, 0));
        engine.undo().unwrap();
        let (n, restored, _) = pull(0, &mut buf);
        assert_eq!(n, 5);
        assert_ne!(restored, edited);

        engine.begin_color_range_selection().unwrap();
        assert_eq!(pull(restored, &mut []), (0, 0, 0));
        engine
            .update_color_range_selection(
                ColorRangeSelectMode::Highlights,
                ColorRangeEyedropperMode::Sample,
                40,
                false,
                100,
                105,
                150,
                false,
                ColorRangePreviewMode::None,
                ColorRangeThumbView::Selection,
            )
            .unwrap();
        let (n, preview, fills) = pull(restored, &mut buf);
        assert_eq!((n, fills), (4, 0));
        assert_ne!(preview, restored);
        engine.cancel_color_range_selection().unwrap();
        assert_eq!(pull(preview, &mut buf), (5, restored, 1));
        engine.new_canvas(16, 16).unwrap();
        engine.select_all().unwrap();
        let (n, other, _) = pull(restored, &mut buf);
        assert!(n > 0);
        assert_ne!(other, restored);
        let _ = std::fs::remove_dir_all(dir);
    }
}
