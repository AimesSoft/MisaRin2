use super::chrome::{
    CanvasChrome, CanvasWidgets, SyncDirty, char_idx_to_utf16, report_gtk_render_backend,
};
use super::gl_renderer::GlCanvasRenderer;
use super::{CanvasState, Props, Theme};
use bern_gtk::glib;
use bern_gtk::gtk::{self, gdk, prelude::*};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::rc::Rc;

pub(super) fn setup_ime_and_surfaces(
    root: &gtk::Overlay,
    widgets: &CanvasWidgets,
    state: &Rc<RefCell<CanvasState>>,
    backdrop_provider_display: Rc<RefCell<Option<gdk::Display>>>,
) -> gtk::IMMulticontext {
    let backdrop_css = &widgets.backdrop_css;
    let gl_area = &widgets.gl_area;
    let fallback_area = &widgets.fallback_area;
    let overlay_area = &widgets.overlay_area;
    let top_ruler = &widgets.top_ruler;
    let left_ruler = &widgets.left_ruler;

    // 0. GTK4 IMMulticontext for direct in-canvas IME (Fcitx5 / IBus / Wayland text-input)
    let im = gtk::IMMulticontext::new();
    im.set_use_preedit(true);
    im.set_client_widget(Some(&root));
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        im.connect_commit(move |_, text| {
            let mut st = state.borrow_mut();
            st.im_has_preedit = false;
            if native_bridge::dispatch_text_insert(text) {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.sync_widget_cursor(&widgets_c.root);
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        im.connect_preedit_changed(move |im_ctx| {
            let (preedit_str, _attrs, cursor_pos) = im_ctx.preedit_string();
            let text = preedit_str.as_str();
            let mut st = state.borrow_mut();
            let changed = if text.is_empty() {
                st.im_has_preedit = false;
                native_bridge::dispatch_text_clear_preedit()
            } else {
                st.im_has_preedit = true;
                let sel_start_utf16 = char_idx_to_utf16(text, cursor_pos);
                native_bridge::dispatch_text_set_preedit(text, sel_start_utf16, 0)
            };
            if changed {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.pending_dirty.overlay = true;
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        im.connect_preedit_end(move |_| {
            let mut st = state.borrow_mut();
            st.im_has_preedit = false;
            if native_bridge::dispatch_text_clear_preedit() {
                st.sync_metadata_from_bridge(false);
                if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                    st.pending_dirty.overlay = true;
                }
                st.pending_dirty.overlay = true;
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let im_realize = im.clone();
        let state_realize = state.clone();
        let backdrop_css_realize = backdrop_css.clone();
        let backdrop_display_realize = Rc::clone(&backdrop_provider_display);
        root.connect_realize(move |w| {
            let display = w.display();
            {
                let mut installed = backdrop_display_realize.borrow_mut();
                if installed.as_ref() != Some(&display) {
                    if let Some(prev) = installed.take() {
                        gtk::style_context_remove_provider_for_display(
                            &prev,
                            &backdrop_css_realize,
                        );
                    }
                    gtk::style_context_add_provider_for_display(
                        &display,
                        &backdrop_css_realize,
                        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
                    );
                    *installed = Some(display);
                }
            }
            im_realize.set_client_widget(Some(w));
            let st = state_realize.borrow();
            report_gtk_render_backend(
                w,
                st.gl_backend_label.as_deref(),
                st.gl_fallback_reason.as_deref(),
            );
        });
        let state_unrealize = state.clone();
        let im_unrealize = im.clone();
        let backdrop_css_unrealize = backdrop_css.clone();
        let backdrop_display_unrealize = Rc::clone(&backdrop_provider_display);
        root.connect_unrealize(move |_| {
            if let Some(display) = backdrop_display_unrealize.borrow_mut().take() {
                gtk::style_context_remove_provider_for_display(&display, &backdrop_css_unrealize);
            }
            native_bridge::reset_frame_clock();
            {
                let mut st = state_unrealize.borrow_mut();
                st.im_focused = false;
                st.im_has_preedit = false;
                st.last_im_cursor_rect = None;
            }
            im_unrealize.reset();
            im_unrealize.focus_out();
            im_unrealize.set_client_widget(gtk::Widget::NONE);
        });
    }
    let focus_ctrl = gtk::EventControllerFocus::new();
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        focus_ctrl.connect_enter(move |_| {
            let mut st = state.borrow_mut();
            if native_bridge::text_is_editing() {
                if !st.im_focused {
                    im_c.focus_in();
                    st.im_focused = true;
                }
                st.reset_caret_blink();
                st.update_im_cursor_location(
                    &im_c,
                    widgets_c.width() as f64,
                    widgets_c.height() as f64,
                );
                st.pending_dirty.overlay = true;
                widgets_c.apply_dirty(&mut st);
            }
        });
    }
    {
        let state = state.clone();
        let im_c = im.clone();
        focus_ctrl.connect_leave(move |_| {
            let mut st = state.borrow_mut();
            if st.im_focused {
                im_c.focus_out();
                st.im_focused = false;
            }
        });
    }
    root.add_controller(focus_ctrl);

    // 0b. GPU GLArea lifecycle & dirty-rect VRAM rendering
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        gl_area.connect_realize(move |gl| {
            gl.make_current();
            let mut st = state.borrow_mut();
            if let Some(err) = gl.error() {
                let reason = err.message().to_string();
                st.gl_active = false;
                st.gl_renderer = None;
                st.gl_backend_label = None;
                st.gl_fallback_reason = Some(reason);
                let _ = native_bridge::misarin_bridge_invalidate_present();
                st.pending_dirty = SyncDirty::ALL;
                report_gtk_render_backend(&widgets_c.root, None, st.gl_fallback_reason.as_deref());
                widgets_c.switch_to_cairo_fallback();
                return;
            }
            let is_gles = gl
                .context()
                .is_some_and(|ctx| ctx.api() == gdk::GLAPI::GLES);
            match GlCanvasRenderer::new(is_gles) {
                Ok(renderer) => {
                    let label = renderer.backend_label.clone();
                    st.gl_renderer = Some(renderer);
                    st.gl_backend_label = Some(label);
                    st.gl_fallback_reason = None;
                    st.gl_active = true;
                    st.cairo_mip.clear();
                    let _ = native_bridge::misarin_bridge_invalidate_present();
                    st.pending_dirty = SyncDirty::ALL;
                    report_gtk_render_backend(
                        &widgets_c.root,
                        st.gl_backend_label.as_deref(),
                        None,
                    );
                    let rw = widgets_c.root.width();
                    let rh = widgets_c.root.height();
                    if rw >= 1 && rh >= 1 {
                        st.report_viewport_size_if_needed(rw as f64, rh as f64);
                        st.update_gl_area_geometry(&widgets_c, rw, rh);
                    }
                    widgets_c.switch_to_gl();
                }
                Err(reason) => {
                    st.gl_active = false;
                    st.gl_renderer = None;
                    st.gl_backend_label = None;
                    st.gl_fallback_reason = Some(reason);
                    let _ = native_bridge::misarin_bridge_invalidate_present();
                    st.pending_dirty = SyncDirty::ALL;
                    report_gtk_render_backend(
                        &widgets_c.root,
                        None,
                        st.gl_fallback_reason.as_deref(),
                    );
                    widgets_c.switch_to_cairo_fallback();
                }
            }
        });
    }
    {
        let state = state.clone();
        gl_area.connect_unrealize(move |gl| {
            gl.make_current();
            let mut st = state.borrow_mut();
            st.gl_fb_w = 0;
            st.gl_fb_h = 0;
            if let Some(mut renderer) = st.gl_renderer.take() {
                renderer.destroy();
            }
        });
    }
    {
        let state = state.clone();
        gl_area.connect_resize(move |gl, fb_w, fb_h| {
            let mut st = state.borrow_mut();
            st.gl_fb_w = fb_w.max(1);
            st.gl_fb_h = fb_h.max(1);
            if st.gl_active {
                gl.queue_render();
            }
        });
    }
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_draw = im.clone();
        gl_area.connect_render(move |gl, _ctx| {
            let mut st = state.borrow_mut();
            if !st.gl_active {
                return glib::Propagation::Stop;
            }
            let lw = gl.width().max(1);
            let lh = gl.height().max(1);
            let scale = gl.scale_factor().max(1);
            let full_w = widgets_c.root.width().max(1);
            let full_h = widgets_c.root.height().max(1);
            let (origin_x, origin_y) = gl
                .compute_point(&widgets_c.root, &gtk::graphene::Point::new(0.0, 0.0))
                .map(|p| (p.x(), p.y()))
                .unwrap_or((st.gl_area_x as f32, st.gl_area_y as f32));
            match st.render_gl(full_w, full_h, origin_x, origin_y, lw, lh, scale) {
                Err(reason) => {
                    if let Some(mut renderer) = st.gl_renderer.take() {
                        renderer.destroy();
                    }
                    st.gl_active = false;
                    st.gl_backend_label = None;
                    st.gl_fallback_reason = Some(reason);
                    let _ = native_bridge::misarin_bridge_invalidate_present();
                    st.pending_dirty = SyncDirty::ALL;
                    report_gtk_render_backend(
                        &widgets_c.root,
                        None,
                        st.gl_fallback_reason.as_deref(),
                    );
                    let widgets_fb = widgets_c.clone();
                    glib::idle_add_local_once(move || {
                        widgets_fb.switch_to_cairo_fallback();
                    });
                }
                Ok(auto_fit_changed) => {
                    st.update_im_cursor_location(&im_draw, full_w as f64, full_h as f64);
                    if auto_fit_changed {
                        let state_fit = state.clone();
                        let widgets_fit = widgets_c.clone();
                        glib::idle_add_local_once(move || {
                            let mut st = state_fit.borrow_mut();
                            if st.gl_active {
                                let rw = widgets_fit.root.width();
                                let rh = widgets_fit.root.height();
                                if rw >= 1 && rh >= 1 {
                                    st.update_gl_area_geometry(&widgets_fit, rw, rh);
                                }
                                st.pending_dirty.canvas = true;
                                st.pending_dirty.rulers = true;
                                if st.has_vector_overlay() {
                                    st.pending_dirty.overlay = true;
                                }
                                widgets_fit.apply_dirty(&mut st);
                            }
                        });
                    }
                }
            }
            glib::Propagation::Stop
        });
    }

    // 0c. Fallback Cairo base DrawingArea, vector overlay DrawingArea & cached 18px rulers
    {
        let state = state.clone();
        let im_draw = im.clone();
        fallback_area.set_draw_func(move |da, cr, w, h| {
            let mut st = state.borrow_mut();
            if st.gl_active {
                return;
            }
            let scale_factor = da.scale_factor().max(1) as f64;
            st.draw_fallback_base(cr, w, h, scale_factor);
            st.update_im_cursor_location(&im_draw, w as f64, h as f64);
        });
    }
    {
        let state = state.clone();
        fallback_area.connect_resize(move |_, w, h| {
            if w >= 1 && h >= 1 {
                let mut st = state.borrow_mut();
                if !st.gl_active {
                    st.report_viewport_size_if_needed(w as f64, h as f64);
                }
            }
        });
    }
    {
        let state = state.clone();
        overlay_area.set_draw_func(move |_, cr, w, h| {
            let mut st = state.borrow_mut();
            st.draw_vector_overlays(cr, w, h);
        });
    }
    {
        let state = state.clone();
        let root_c = root.clone();
        top_ruler.set_draw_func(move |da, cr, w, _h| {
            let mut st = state.borrow_mut();
            let scale = da.scale_factor().max(1);
            let total_vh = root_c.height().max(1) as f64;
            st.draw_top_ruler(cr, w, scale, total_vh);
        });
    }
    {
        let state = state.clone();
        let root_c = root.clone();
        left_ruler.set_draw_func(move |da, cr, _w, h| {
            let mut st = state.borrow_mut();
            let scale = da.scale_factor().max(1);
            let total_vw = root_c.width().max(1) as f64;
            st.draw_left_ruler(cr, h, scale, total_vw);
        });
    }

    im
}

pub(super) fn attach_reactive_props_and_tick(
    root: &gtk::Overlay,
    widgets: &CanvasWidgets,
    state: &Rc<RefCell<CanvasState>>,
    im: &gtk::IMMulticontext,
    props: Props,
    theme: Theme,
) {
    // 6. Reactive Bern Props & Theme sync
    // Never overwrite authoritative full-precision overlay `zoom` / `rotation_deg` with
    // rounded 2-decimal `props.zoom`; instead use prop changes only to trigger bridge sync.
    {
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        let root_c = root.clone();
        bern_gtk::reactive::effect(move || {
            bern_gtk::set_tooltips_enabled((props.show_tooltips)());
            let mut st = state.borrow_mut();
            let next_dark = theme.is_dark();
            let next_chrome = if (props.system_dynamic_color)() {
                CanvasChrome::from_theme(&theme, root_c.upcast_ref())
            } else {
                CanvasChrome::neutral(next_dark)
            };
            if next_dark != st.is_dark || next_chrome != st.chrome {
                st.is_dark = next_dark;
                st.chrome = next_chrome;
                st.ruler_cache.invalidate();
                st.pending_dirty = SyncDirty::ALL;
            }
            let cw = (props.canvas_width)();
            let ch = (props.canvas_height)();
            if cw > 0 && st.canvas_width != cw as u32 {
                st.canvas_width = cw as u32;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            }
            if ch > 0 && st.canvas_height != ch as u32 {
                st.canvas_height = ch as u32;
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            }
            let prop_zoom = (props.zoom)().max(0.05);
            let prop_rot = (props.rotation_deg)();
            let view_prop_changed = (prop_zoom - st.last_prop_zoom).abs() > 1e-6
                || (prop_rot - st.last_prop_rot).abs() > 1e-6;
            st.last_prop_zoom = prop_zoom;
            st.last_prop_rot = prop_rot;
            if st.overlay.is_none() {
                st.zoom = prop_zoom;
                st.rotation_deg = prop_rot;
            }
            let next_grid = (props.show_pixel_grid)();
            if next_grid != st.show_pixel_grid {
                st.show_pixel_grid = next_grid;
                st.pending_dirty.canvas = true;
            }
            let next_mono = (props.monochrome_preview)();
            if next_mono != st.monochrome_preview {
                st.monochrome_preview = next_mono;
                st.pending_dirty.canvas = true;
            }
            let next_mirror = (props.mirror_preview)();
            if next_mirror != st.mirror_preview {
                st.mirror_preview = next_mirror;
                st.ruler_cache.invalidate();
                st.pending_dirty.canvas = true;
                st.pending_dirty.rulers = true;
            }
            let next_touch_draw = (props.touch_drawing_enabled)();
            if next_touch_draw != st.touch_drawing_enabled {
                st.touch_drawing_enabled = next_touch_draw;
                st.clear_single_tap_state(true);
            }
            st.stylus_pressure_enabled = (props.stylus_pressure_enabled)();
            st.block_ui_touch_while_drawing = (props.block_ui_touch_while_drawing)();
            let _ = (props.dark_brightness)();
            let next_filter = (props.canvas_filter_mode)();
            if next_filter != st.canvas_filter_mode {
                st.canvas_filter_mode = next_filter;
                st.pending_dirty.canvas = true;
            }
            st.set_modal_open((props.modal_open)());
            let prev_tool = st.overlay.as_ref().map(|o| o.active_tool.clone());
            let rev = (props.revision)();
            let changed = rev != st.last_prop_rev;
            st.last_prop_rev = rev;
            st.sync_metadata_from_bridge(changed || view_prop_changed);
            let next_tool = st.overlay.as_ref().map(|o| o.active_tool.as_str());
            let tool_changed = prev_tool.as_deref() != next_tool;
            if tool_changed {
                st.clear_single_tap_state(true);
            }
            if st.stylus_contact.is_cancelled() {
                if !native_bridge::is_freehand_stroke_active() {
                    st.stylus_contact.reset();
                    st.active_drawing = false;
                    st.stylus_button = 0;
                    st.last_stylus_pressure = 0.0;
                } else if tool_changed {
                    let _ = st.finalize_cancelled_stylus_stroke(&widgets_c.root);
                }
            }
            if st.sync_text_editing_state(&widgets_c.root, &im_c) {
                st.pending_dirty.overlay = true;
            }
            st.sync_widget_cursor(&widgets_c.root);
            widgets_c.apply_dirty(&mut st);
        });
    }

    // Follow the mapped widget's display clock. All high-frequency pointer/gesture
    // mutations coalesce here once per VSync frame; a clean tick never queues a paint.
    // Skip and reset the frame clock while the surface is unmapped, minimized, or
    // Wayland-suspended so compositor 1 Hz fallback callbacks are never timed as slow frames.
    {
        let is_surface_suspended = |w: &gtk::Overlay| -> bool {
            if !w.is_mapped() {
                return true;
            }
            let Some(surface) = w.native().and_then(|n| n.surface()) else {
                return false;
            };
            let Ok(toplevel) = surface.downcast::<gdk::Toplevel>() else {
                return false;
            };
            toplevel
                .state()
                .intersects(gdk::ToplevelState::SUSPENDED | gdk::ToplevelState::MINIMIZED)
        };
        let state = state.clone();
        let widgets_c = widgets.clone();
        let im_c = im.clone();
        let frame_clock_paused = Rc::new(std::cell::Cell::new(false));
        root.add_tick_callback(move |w, clock| {
            if is_surface_suspended(w) {
                if !frame_clock_paused.replace(true) {
                    native_bridge::reset_frame_clock();
                }
                return glib::ControlFlow::Continue;
            }
            if frame_clock_paused.replace(false) {
                native_bridge::reset_frame_clock();
            }
            native_bridge::frame_tick(clock.frame_time() as f64 / 1000.0);
            let mut st = state.borrow_mut();
            let lw = w.width();
            let lh = w.height();
            if lw >= 1 && lh >= 1 {
                st.report_viewport_size_if_needed(lw as f64, lh as f64);
            }
            if st.active_drawing
                && !st.stylus_contact.is_cancelled()
                && (st.active_tool_is("spray") || st.active_tool_is("scatter"))
            {
                let ts = st.now_ms();
                if native_bridge::dispatch_spray_tick(ts) {
                    st.pending_sync = true;
                    st.pending_dirty.canvas = true;
                }
            }
            st.pending_sync = false;
            st.sync_metadata_from_bridge(false);
            if st.sync_text_editing_state(w, &im_c) {
                st.pending_dirty.overlay = true;
            }
            st.sync_widget_cursor(w);
            if st.gl_active && lw >= 1 && lh >= 1 {
                st.update_gl_area_geometry(&widgets_c, lw, lh);
            }
            widgets_c.apply_dirty(&mut st);
            glib::ControlFlow::Continue
        });
    }

}
