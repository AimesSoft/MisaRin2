use super::*;
use misa_rin_core::core_state::{DEVICE_STYLUS, DEVICE_STYLUS_ERASER, MOD_SHIFT};

fn sample(device: StylusDevice, phase: StylusPhase) -> gpui::StylusSample {
    gpui::StylusSample {
        device,
        phase,
        pressure: 0.6,
        tilt_x: 0.25,
        tilt_y: -0.5,
        rotation_deg: 45.0,
        distance: 0.3,
    }
}

#[test]
fn pen_sample_carries_clamped_pressure_tilt_and_rotation() {
    let mut s = sample(StylusDevice::Pen, StylusPhase::Move);
    s.pressure = 1.5;
    s.tilt_x = -2.0;
    s.tilt_y = 0.5;
    let details = PointerDetails::from_sample(s);
    assert_eq!(details.pressure, 1.0);
    assert_eq!(details.tilt_x, -1.0);
    assert_eq!(details.tilt_y, 0.5);
    assert_eq!(details.rotation_deg, 45.0);
    assert_eq!(details.device, DEVICE_STYLUS);
    assert!(details.is_stylus);
    assert_eq!(details.phase, Some(StylusPhase::Move));
    assert!(!details.is_proximity_end());
}

#[test]
fn eraser_and_mouse_samples_map_to_their_devices() {
    let eraser = PointerDetails::from_sample(sample(StylusDevice::Eraser, StylusPhase::Down));
    assert_eq!(eraser.device, DEVICE_STYLUS_ERASER);
    assert!(eraser.is_stylus);

    let mouse = PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Hover));
    assert_eq!(mouse.device, DEVICE_MOUSE);
    assert_eq!(mouse.pressure, 1.0);
    assert_eq!(mouse.tilt_x, 0.0);
    assert_eq!(mouse.tilt_y, 0.0);
    assert_eq!(mouse.rotation_deg, 0.0);
    assert!(!mouse.is_stylus);
    assert_eq!(mouse.phase, Some(StylusPhase::Hover));
}

#[test]
fn only_stylus_proximity_out_ends_proximity() {
    let out = PointerDetails::from_sample(sample(StylusDevice::Pen, StylusPhase::ProximityOut));
    assert!(out.is_proximity_end());
    for phase in [
        StylusPhase::Hover,
        StylusPhase::Down,
        StylusPhase::Move,
        StylusPhase::Up,
    ] {
        let pen = PointerDetails::from_sample(sample(StylusDevice::Pen, phase));
        assert!(!pen.is_proximity_end());
    }
    // Tablet Mouse-class tools (Wayland cursor/lens/finger, X11 cursor)
    // still report proximity-out with DEVICE_MOUSE and must end hover.
    let mouse_out =
        PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::ProximityOut));
    assert_eq!(mouse_out.device, DEVICE_MOUSE);
    assert!(mouse_out.is_proximity_end());
    for phase in [
        StylusPhase::Hover,
        StylusPhase::Down,
        StylusPhase::Move,
        StylusPhase::Up,
    ] {
        let mouse = PointerDetails::from_sample(sample(StylusDevice::Mouse, phase));
        assert!(!mouse.is_proximity_end());
    }
}

fn brush_cursor_state() -> CanvasState {
    let mut st = CanvasState::new();
    st.overlay = OverlayData::parse_json(r#"{"cursor_kind":"brush","cursor":{"diameter":20}}"#);
    st.hover_view_pos = Some((100.0, 120.0));
    st.zoom = 2.0;
    st
}

#[test]
fn non_finite_stylus_sample_values_fallback_to_zero() {
    let mut s = sample(StylusDevice::Pen, StylusPhase::Move);
    s.pressure = f32::NAN;
    s.tilt_x = f32::INFINITY;
    s.tilt_y = f32::NEG_INFINITY;
    s.rotation_deg = f32::NAN;
    let details = PointerDetails::from_sample(s);
    assert_eq!(details.pressure, 0.0);
    assert_eq!(details.tilt_x, 0.0);
    assert_eq!(details.tilt_y, 0.0);
    assert_eq!(details.rotation_deg, 0.0);
}

#[test]
fn cursor_resolution_is_exclusive_between_system_and_vector() {
    let mut st = brush_cursor_state();
    match st.resolve_cursor(800.0, 600.0) {
        ResolvedCursor::Vector {
            kind: VectorCursorKind::Brush,
            pos: (x, y),
            diameter,
        } => {
            assert_eq!((x, y), (100.0, 120.0));
            assert_eq!(diameter, 40.0);
        }
        other => panic!("brush must resolve to one vector ring, got {other:?}"),
    }

    // Holding Space replaces the vector ring with the platform hand; it
    // must not return a vector variant at the same time.
    st.sync_space_pan(true);
    assert!(matches!(
        st.resolve_cursor(800.0, 600.0),
        ResolvedCursor::System(CursorStyle::OpenHand)
    ));

    // A pan drag is always the platform closed hand, even if Space is
    // released mid-drag.
    st.view_panning = true;
    st.sync_space_pan(false);
    assert!(matches!(
        st.resolve_cursor(800.0, 600.0),
        ResolvedCursor::System(CursorStyle::ClosedHand)
    ));
}

#[test]
fn missing_vector_cursor_position_falls_back_to_system_arrow() {
    let mut st = brush_cursor_state();
    st.hover_view_pos = None;
    st.active_drawing = true;
    assert!(matches!(
        st.resolve_cursor(800.0, 600.0),
        ResolvedCursor::System(CursorStyle::Arrow)
    ));

    // Even while cursor_resizing is active, if overlay has no visible cursor
    // coordinates, we must not hide the OS cursor without a drawable ring.
    let mut resizing = CanvasState::new();
    resizing.overlay = OverlayData::parse_json(
        r#"{"cursor_kind":"brush","cursor":{"diameter":20,"visible":false,"resizing":true}}"#,
    );
    resizing.hover_view_pos = Some((100.0, 120.0));
    assert!(matches!(
        resizing.resolve_cursor(800.0, 600.0),
        ResolvedCursor::System(CursorStyle::Arrow)
    ));
}

fn mouse_pending(
    kind: u32,
    vx: f64,
    vy: f64,
    mods: u32,
    ts: f64,
    freehand: bool,
) -> PendingMouseMove {
    PendingMouseMove {
        kind,
        vx,
        vy,
        cx_pos: vx * 2.0,
        cy_pos: vy * 2.0,
        pointer: PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Move)),
        mods,
        ts,
        freehand,
    }
}

#[test]
fn hover_coalescing_keeps_only_last_real_event() {
    let mut st = CanvasState::new();
    for i in 1..=12 {
        let x = i as f64 * 5.0;
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_HOVER, x, 10.0, 0, i as f64, false));
    }

    let mut dispatched = Vec::new();
    st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

    assert_eq!(dispatched.len(), 1);
    assert_eq!(dispatched[0].kind, POINTER_HOVER);
    assert_eq!((dispatched[0].cx_pos, dispatched[0].cy_pos), (120.0, 20.0));
    assert_eq!(dispatched[0].ts, 12.0);
    assert!(st.pending_mouse_moves.is_empty());
}

#[test]
fn freehand_short_move_and_jitter_dispatch_last_real_point_without_averaging() {
    let mut st = CanvasState::new();
    st.last_mouse_stroke_view_pos = Some((100.0, 100.0));
    for i in 1..=5 {
        st.pending_mouse_moves.push(mouse_pending(
            POINTER_MOVE,
            100.0 + i as f64,
            100.0,
            0,
            10.0 + i as f64,
            true,
        ));
    }
    let mut dispatched = Vec::new();
    st.flush_pending_mouse_moves_with(|item| dispatched.push(item));
    assert_eq!(dispatched.len(), 1);
    assert_eq!((dispatched[0].vx, dispatched[0].vy), (105.0, 100.0));
    assert_eq!((dispatched[0].cx_pos, dispatched[0].cy_pos), (210.0, 200.0));
    assert_eq!(dispatched[0].ts, 15.0);
    assert_eq!(st.last_mouse_stroke_view_pos, Some((105.0, 100.0)));

    // High-rate micro-jitter around anchor (total_arc > 6.0 but reach <= 6.0).
    dispatched.clear();
    for i in 0..16 {
        let x = if i % 2 == 0 { 106.0 } else { 105.0 };
        st.pending_mouse_moves.push(mouse_pending(
            POINTER_MOVE,
            x,
            100.0,
            0,
            20.0 + i as f64,
            true,
        ));
    }
    st.flush_pending_mouse_moves_with(|item| dispatched.push(item));
    assert_eq!(dispatched.len(), 1);
    assert_eq!(dispatched[0].vx, 105.0);
    assert_eq!(dispatched[0].ts, 35.0);
}

#[test]
fn freehand_fast_flick_arc_samples_real_points_and_keeps_exact_endpoint() {
    let mut st = CanvasState::new();
    st.last_mouse_stroke_view_pos = Some((0.0, 0.0));
    for i in 1..=15 {
        st.pending_mouse_moves.push(mouse_pending(
            POINTER_MOVE,
            i as f64,
            0.0,
            0,
            100.0 + i as f64,
            true,
        ));
    }

    let mut dispatched = Vec::new();
    st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

    let xs: Vec<f64> = dispatched.iter().map(|p| p.vx).collect();
    let ts: Vec<f64> = dispatched.iter().map(|p| p.ts).collect();
    assert_eq!(xs, vec![3.0, 6.0, 9.0, 12.0, 15.0]);
    assert_eq!(ts, vec![103.0, 106.0, 109.0, 112.0, 115.0]);
    assert_eq!(st.last_mouse_stroke_view_pos, Some((15.0, 0.0)));
}

#[test]
fn freehand_fast_curved_uturn_preserves_apex_and_endpoint() {
    let mut st = CanvasState::new();
    st.last_mouse_stroke_view_pos = Some((0.0, 0.0));
    let path = [
        (3.0, 3.0, 1.0),
        (6.0, 6.0, 2.0),
        (9.0, 9.0, 3.0),
        (12.0, 12.0, 4.0),
        (9.0, 8.0, 5.0),
        (6.0, 4.0, 6.0),
        (2.0, 0.0, 7.0),
    ];
    for (vx, vy, ts) in path {
        st.pending_mouse_moves
            .push(mouse_pending(POINTER_MOVE, vx, vy, 0, ts, true));
    }

    let mut dispatched = Vec::new();
    st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

    assert!(dispatched.iter().any(|p| (p.vx, p.vy) == (12.0, 12.0)));
    let last = dispatched.last().unwrap();
    assert_eq!((last.vx, last.vy, last.ts), (2.0, 0.0, 7.0));
}

#[test]
fn non_freehand_move_always_dispatches_only_last_real_point() {
    let mut st = CanvasState::new();
    st.last_mouse_stroke_view_pos = Some((0.0, 0.0));
    for i in 1..=20 {
        st.pending_mouse_moves.push(mouse_pending(
            POINTER_MOVE,
            i as f64 * 4.0,
            i as f64 * 2.0,
            0,
            50.0 + i as f64,
            false,
        ));
    }

    let mut dispatched = Vec::new();
    st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

    assert_eq!(dispatched.len(), 1);
    assert_eq!((dispatched[0].vx, dispatched[0].vy), (80.0, 40.0));
    assert_eq!((dispatched[0].cx_pos, dispatched[0].cy_pos), (160.0, 80.0));
    assert_eq!(dispatched[0].ts, 70.0);
}

#[test]
fn modifier_and_kind_changes_split_into_ordered_segments() {
    let mut st = CanvasState::new();
    st.last_mouse_stroke_view_pos = Some((0.0, 0.0));
    st.pending_mouse_moves
        .push(mouse_pending(POINTER_MOVE, 2.0, 0.0, 0, 1.0, true));
    st.pending_mouse_moves
        .push(mouse_pending(POINTER_MOVE, 4.0, 0.0, 0, 2.0, true));
    st.pending_mouse_moves
        .push(mouse_pending(POINTER_MOVE, 6.0, 0.0, MOD_SHIFT, 3.0, true));
    st.pending_mouse_moves
        .push(mouse_pending(POINTER_MOVE, 8.0, 0.0, MOD_SHIFT, 4.0, true));
    st.pending_mouse_moves.push(mouse_pending(
        POINTER_HOVER,
        10.0,
        0.0,
        MOD_SHIFT,
        5.0,
        false,
    ));
    st.pending_mouse_moves.push(mouse_pending(
        POINTER_HOVER,
        12.0,
        0.0,
        MOD_SHIFT,
        6.0,
        false,
    ));

    let mut dispatched = Vec::new();
    st.flush_pending_mouse_moves_with(|item| dispatched.push(item));

    assert_eq!(dispatched.len(), 3);
    assert_eq!(
        (
            dispatched[0].kind,
            dispatched[0].mods,
            dispatched[0].vx,
            dispatched[0].ts
        ),
        (POINTER_MOVE, 0, 4.0, 2.0)
    );
    assert_eq!(
        (
            dispatched[1].kind,
            dispatched[1].mods,
            dispatched[1].vx,
            dispatched[1].ts
        ),
        (POINTER_MOVE, MOD_SHIFT, 8.0, 4.0)
    );
    assert_eq!(
        (
            dispatched[2].kind,
            dispatched[2].mods,
            dispatched[2].vx,
            dispatched[2].ts
        ),
        (POINTER_HOVER, MOD_SHIFT, 12.0, 6.0)
    );
}

#[test]
fn queue_clears_on_modal_proximity_cancel_and_bridge_invalidation() {
    let mut st = CanvasState::new();
    st.last_mouse_stroke_view_pos = Some((10.0, 20.0));
    st.pending_pan_dx = 5.0;
    st.pending_rotate_rad = 0.25;
    st.pending_mouse_moves
        .push(mouse_pending(POINTER_HOVER, 12.0, 24.0, 0, 1.0, false));

    st.set_modal_open(true);
    assert!(st.pending_mouse_moves.is_empty());
    assert_eq!(st.last_mouse_stroke_view_pos, None);
    assert_eq!(st.pending_pan_dx, 0.0);
    assert_eq!(st.pending_rotate_rad, 0.0);

    // Proximity cancel clears queued events and anchor.
    st.set_modal_open(false);
    st.last_mouse_stroke_view_pos = Some((15.0, 25.0));
    st.pending_mouse_moves
        .push(mouse_pending(POINTER_MOVE, 16.0, 26.0, 0, 2.0, true));
    let pen_out =
        PointerDetails::from_sample(sample(StylusDevice::Pen, StylusPhase::ProximityOut));
    st.dispatch_proximity_cancel(pen_out);
    assert!(st.pending_mouse_moves.is_empty());
    assert_eq!(st.last_mouse_stroke_view_pos, None);

    // Normal post-flush bridge rev bump keeps anchor intact when queue is empty.
    st.last_mouse_stroke_view_pos = Some((30.0, 40.0));
    st.invalidate_pending_mouse_moves_on_bridge_change(true, false, false);
    assert_eq!(st.last_mouse_stroke_view_pos, Some((30.0, 40.0)));

    // External rev bump while queue is non-empty clears stale events and anchor.
    st.pending_mouse_moves
        .push(mouse_pending(POINTER_MOVE, 32.0, 42.0, 0, 3.0, true));
    st.invalidate_pending_mouse_moves_on_bridge_change(true, false, false);
    assert!(st.pending_mouse_moves.is_empty());
    assert_eq!(st.last_mouse_stroke_view_pos, None);

    // Tool or dimension change clears queue and anchor even when queue was empty.
    st.last_mouse_stroke_view_pos = Some((50.0, 60.0));
    st.invalidate_pending_mouse_moves_on_bridge_change(false, true, false);
    assert_eq!(st.last_mouse_stroke_view_pos, None);
}

#[test]
fn continuous_frames_require_active_gesture_or_hover_and_recent_input() {
    let mut st = CanvasState::new();
    assert!(!st.pointer_input_is_recent());
    st.note_pointer_input();
    assert!(st.pointer_input_is_recent());
    assert!(!st.continuous_input_active());

    st.hover_view_pos = Some((10.0, 20.0));
    assert!(st.continuous_input_active());

    st.active_drawing = true;
    assert!(st.pointer_gesture_is_active());
    st.last_pointer_input_at
        .set(Some(Instant::now() - Duration::from_millis(121)));
    assert!(!st.pointer_input_is_recent());
    assert!(!st.continuous_input_active());

    st.active_drawing = false;
    st.view_panning = true;
    st.note_pointer_input();
    assert!(st.pointer_gesture_is_active());
    st.hover_view_pos = None;
    assert!(st.continuous_input_active());

    st.view_panning = false;
    assert!(!st.continuous_input_active());
}

#[test]
fn recent_pointer_hover_chains_frames_and_stops_when_idle_or_hover_cleared() {
    let mut st = CanvasState::new();
    st.hover_view_pos = Some((10.0, 20.0));
    st.note_pointer_input();
    assert!(st.continuous_input_active());

    // Moving over the canvas, then resting briefly, keeps chaining until
    // input goes stale; clearing hover stops immediately.
    st.note_pointer_input();
    assert!(st.continuous_input_active());
    st.last_pointer_input_at
        .set(Some(Instant::now() - Duration::from_millis(121)));
    assert!(!st.continuous_input_active());

    st.note_pointer_input();
    st.hover_view_pos = None;
    assert!(!st.continuous_input_active());

    st.hover_view_pos = Some((10.0, 20.0));
    assert!(st.continuous_input_active());
}

#[test]
fn frame_chain_decision_tracks_spray_hover_gesture_and_timeout() {
    let mut st = CanvasState::new();
    assert!(!st.frame_chain_requested(false));
    // Spraying sustains its own cadence regardless of pointer state.
    assert!(st.frame_chain_requested(true));

    // Recent input alone without hover/gesture is not enough.
    st.note_pointer_input();
    assert!(!st.frame_chain_requested(false));

    st.hover_view_pos = Some((120.0, 90.0));
    assert!(st.frame_chain_requested(false));

    st.hover_view_pos = None;
    st.active_drawing = true;
    assert!(st.frame_chain_requested(false));

    st.active_drawing = false;
    assert!(!st.frame_chain_requested(false));

    st.view_panning = true;
    assert!(st.frame_chain_requested(false));

    // After 120 ms without pointer movement, gesture chaining stops too.
    st.last_pointer_input_at
        .set(Some(Instant::now() - Duration::from_millis(121)));
    assert!(!st.frame_chain_requested(false));
    assert!(st.frame_chain_requested(true));
}

#[test]
fn pointer_exit_clears_hover_indicator_and_stops_frame_chain() {
    let pointer =
        || PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Hover));
    let mut st = CanvasState::new();
    st.hover_view_pos = Some((120.0, 90.0));
    st.hover_canvas_pos = Some((240.0, 180.0));
    st.pending_mouse_moves
        .push(mouse_pending(POINTER_HOVER, 120.0, 90.0, 0, 1.0, false));
    st.note_pointer_input();
    assert_eq!(
        st.ruler_indicator_view_pos(800.0, 600.0),
        Some((120.0, 90.0))
    );
    assert!(st.frame_chain_requested(false));

    // Leaving the window directly clears the indicator/queued hover and
    // requests one redraw without waiting for the 120 ms timeout.
    assert!(st.clear_hover_on_pointer_exit(pointer()));
    assert_eq!(st.hover_view_pos, None);
    assert_eq!(st.hover_canvas_pos, None);
    assert!(st.pending_mouse_moves.is_empty());
    assert_eq!(st.ruler_indicator_view_pos(800.0, 600.0), None);
    assert!(st.pointer_input_is_recent());
    assert!(!st.continuous_input_active());
    assert!(!st.frame_chain_requested(false));

    // Repeating exit with no restored hover does not request another redraw.
    assert!(!st.clear_hover_on_pointer_exit(pointer()));
}

#[test]
fn pointer_exit_during_drag_clears_indicator_but_preserves_stroke_chain() {
    let pointer =
        || PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Hover));
    let mut st = CanvasState::new();
    st.active_button = Some(MouseButton::Left);
    st.active_drawing = true;
    st.hover_view_pos = Some((120.0, 90.0));
    st.hover_canvas_pos = Some((240.0, 180.0));
    st.pending_mouse_moves
        .push(mouse_pending(POINTER_MOVE, 120.0, 90.0, 0, 1.0, true));
    st.note_pointer_input();

    assert!(st.clear_hover_on_pointer_exit(pointer()));
    assert_eq!(st.hover_view_pos, None);
    assert_eq!(st.hover_canvas_pos, None);
    assert_eq!(st.pending_mouse_moves.len(), 1);
    // The stored sample and recent active gesture keep the drag chain alive.
    assert!(st.frame_chain_requested(false));
}

#[test]
fn pointer_exit_suppresses_visible_overlay_cursor_until_reentry() {
    let pointer =
        || PointerDetails::from_sample(sample(StylusDevice::Mouse, StylusPhase::Hover));
    let mut st = brush_cursor_state();
    st.overlay.as_mut().expect("brush overlay").cursor_visible = true;
    let (cursor_visible, fallback) = {
        let overlay = st.overlay.as_ref().expect("brush overlay");
        (
            overlay.cursor_visible,
            st.canvas_to_view(overlay.cursor_x, overlay.cursor_y, 800.0, 600.0),
        )
    };
    assert!(cursor_visible);
    assert_eq!(
        st.ruler_indicator_view_pos(800.0, 600.0),
        Some((100.0, 120.0))
    );
    st.hover_view_pos = None;
    assert_eq!(st.ruler_indicator_view_pos(800.0, 600.0), Some(fallback));
    assert!(st.cursor_view_position(800.0, 600.0).is_some());

    assert!(st.clear_hover_on_pointer_exit(pointer()));
    assert!(st.pointer_outside_window);
    assert_eq!(st.ruler_indicator_view_pos(800.0, 600.0), None);
    assert_eq!(st.cursor_view_position(800.0, 600.0), None);
    assert!(!st.clear_hover_on_pointer_exit(pointer()));

    st.note_pointer_entered_window();
    assert!(!st.pointer_outside_window);
    assert_eq!(st.ruler_indicator_view_pos(800.0, 600.0), Some(fallback));
    assert!(st.cursor_view_position(800.0, 600.0).is_some());
}

#[test]
fn canvas_redraw_falls_back_to_window_refresh_before_first_paint() {
    let st = CanvasState::new();
    let win_a = gpui::WindowId::from(1);
    let mut notified = Vec::new();
    let mut refreshed = 0usize;

    st.dispatch_canvas_redraw(win_a, |view| notified.push(view), || refreshed += 1);

    assert!(notified.is_empty());
    assert_eq!(refreshed, 1);
    assert_eq!(st.tracked_redraw_view_for(win_a), None);
    // Generic redraw scheduling must NOT refresh `last_pointer_input_at`,
    // otherwise non-pointer events (Space/wheel) would keep the 120ms frame chain alive.
    assert!(!st.pointer_input_is_recent());
}

#[test]
fn canvas_redraw_uses_tracked_notify_only_for_matching_window() {
    let _: fn(&mut CanvasState, gpui::WindowId, gpui::EntityId) =
        CanvasState::begin_canvas_frame;
    let _: fn(&CanvasState, &mut Window, &mut gpui::App) = CanvasState::request_canvas_redraw;

    let mut st = CanvasState::new();
    let win_a = gpui::WindowId::from(1);
    let win_b = gpui::WindowId::from(2);
    let view_a = gpui::EntityId::from(10);
    let view_b = gpui::EntityId::from(20);

    st.begin_canvas_frame(win_a, view_a);
    assert_eq!(st.tracked_redraw_view_for(win_a), Some(view_a));
    assert_eq!(st.tracked_redraw_view_for(win_b), None);

    // Same window: every request reaches GPUI's tracked invalidation path
    // (no manual boolean lock suppressing repeated input notifications).
    let mut notified = Vec::new();
    let mut refreshed = 0usize;
    for _ in 0..3 {
        st.dispatch_canvas_redraw(win_a, |view| notified.push(view), || refreshed += 1);
    }
    assert_eq!(notified, vec![view_a, view_a, view_a]);
    assert_eq!(refreshed, 0);

    // Cross-window request must fall back safely to `window.refresh()`.
    st.dispatch_canvas_redraw(win_b, |view| notified.push(view), || refreshed += 1);
    assert_eq!(notified.len(), 3);
    assert_eq!(refreshed, 1);

    // Painting on another window rebinds the tracked pair to that window.
    st.begin_canvas_frame(win_b, view_b);
    notified.clear();
    refreshed = 0;
    st.dispatch_canvas_redraw(win_b, |view| notified.push(view), || refreshed += 1);
    st.dispatch_canvas_redraw(win_a, |view| notified.push(view), || refreshed += 1);
    assert_eq!(notified, vec![view_b]);
    assert_eq!(refreshed, 1);
}

#[test]
fn pending_pan_and_rotate_deltas_accumulate_and_clear_coalesced_motion() {
    let mut st = CanvasState::new();
    st.pending_pan_dx += 3.5;
    st.pending_pan_dy -= 1.25;
    st.pending_pan_dx += -0.5;
    st.pending_pan_dy += 2.0;
    st.pending_rotate_rad += 0.15;
    st.pending_rotate_rad -= 0.05;
    assert_eq!(st.pending_pan_dx, 3.0);
    assert_eq!(st.pending_pan_dy, 0.75);
    assert!((st.pending_rotate_rad - 0.10).abs() < 1e-12);
    st.clear_pending_pan();
    st.clear_pending_rotate();
    assert_eq!(st.pending_pan_dx, 0.0);
    assert_eq!(st.pending_pan_dy, 0.0);
    assert_eq!(st.pending_rotate_rad, 0.0);
    // Zero pending delta is a no-op and must not touch bridge state.
    st.flush_pending_pan();
    st.flush_pending_rotate();
    assert_eq!(st.pending_pan_dx, 0.0);
    assert_eq!(st.pending_pan_dy, 0.0);
    assert_eq!(st.pending_rotate_rad, 0.0);
}

#[test]
fn releasing_space_does_not_cancel_an_ongoing_pan_drag() {
    let mut st = brush_cursor_state();
    st.sync_space_pan(true);
    st.view_panning = true;

    st.sync_space_pan(false);
    assert!(st.view_panning, "Space release must not end the pan drag");
    assert!(matches!(
        st.resolve_cursor(800.0, 600.0),
        ResolvedCursor::System(CursorStyle::ClosedHand)
    ));

    // Only the pointer-up path clears view_panning; the cursor then
    // returns to the brush ring.
    st.view_panning = false;
    assert!(matches!(
        st.resolve_cursor(800.0, 600.0),
        ResolvedCursor::Vector {
            kind: VectorCursorKind::Brush,
            ..
        }
    ));
}
