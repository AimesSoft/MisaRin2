//! Headless CLI simulator for tablet/stylus brush input, incremental dirty-rect
//! presentation verification, and PNG + quantitative metrics export.
//!
//! Usage examples:
//!   cargo run -p misa-rin-core --bin misarin-stylus-sim -- --preset all --out-dir ./out
//!   cargo run -p misa-rin-core --bin misarin-stylus-sim -- --script stroke.json --compare-mouse --out-dir ./out

#[cfg(target_family = "wasm")]
fn main() {}

#[cfg(not(target_family = "wasm"))]
mod native {
    use std::fs;
    use std::path::{Path, PathBuf};

    use misa_rin_core::{
        MisaRinEngine,
        core_state::{
            DEVICE_MOUSE, DEVICE_STYLUS, DEVICE_STYLUS_ERASER, DEVICE_TOUCH, POINTER_CANCEL,
            POINTER_DOWN, POINTER_HOVER, POINTER_MOVE, POINTER_UP,
        },
    };
    use misa_rin_formats::export::encode_png_rgba;
    use misa_rin_protocol::misarin::{CanvasCommands, CanvasTool, WorkspaceCommands};
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Debug, Deserialize, Serialize)]
    pub struct SimPointerEvent {
        /// "down" | "move" | "up" | "cancel" | "hover"
        pub kind: String,
        pub x: f64,
        pub y: f64,
        pub pressure: f64,
        #[serde(default)]
        pub tilt_x: f64,
        #[serde(default)]
        pub tilt_y: f64,
        /// "stylus" | "stylus_eraser" | "mouse" | "touch"
        #[serde(default = "default_device")]
        pub device: String,
        #[serde(default)]
        pub modifiers: u32,
        pub timestamp_ms: f64,
    }

    fn default_device() -> String {
        "stylus".to_string()
    }

    #[derive(Clone, Debug, Deserialize, Serialize)]
    pub struct SimStrokeConfig {
        #[serde(default = "default_brush")]
        pub brush: String,
        #[serde(default = "default_size")]
        pub size: f64,
        #[serde(default = "default_aa")]
        pub antialias_level: u32,
        #[serde(default)]
        pub stabilizer: f64,
        #[serde(default)]
        pub streamline: f64,
        #[serde(default)]
        pub pressure_curve: Option<f64>,
        #[serde(default)]
        pub simulate_pressure: bool,
        #[serde(default = "default_color")]
        pub color_argb: u32,
    }

    fn default_brush() -> String {
        "pen".to_string()
    }
    fn default_size() -> f64 {
        40.0
    }
    fn default_aa() -> u32 {
        1
    }
    fn default_color() -> u32 {
        0xFF00_0000
    }

    #[derive(Clone, Debug, Deserialize, Serialize)]
    pub struct SimScript {
        pub name: String,
        #[serde(default = "default_width")]
        pub width: u32,
        #[serde(default = "default_height")]
        pub height: u32,
        #[serde(default = "default_bg")]
        pub background_argb: u32,
        pub strokes: Vec<SimStrokeSpec>,
    }

    fn default_width() -> u32 {
        960
    }
    fn default_height() -> u32 {
        720
    }
    fn default_bg() -> u32 {
        0xFFE5_E5E5
    }

    #[derive(Clone, Debug, Deserialize, Serialize)]
    pub struct SimStrokeSpec {
        pub label: String,
        pub config: SimStrokeConfig,
        pub events: Vec<SimPointerEvent>,
    }

    #[derive(Clone, Debug, Serialize)]
    pub struct ScenarioReport {
        pub name: String,
        pub width: u32,
        pub height: u32,
        pub stroke_count: usize,
        pub dirty_sync_mismatch_pixels: usize,
        pub max_dirty_channel_diff: u8,
        pub full_png: String,
        pub presented_png: String,
        pub metrics: serde_json::Value,
    }

    fn parse_kind(s: &str) -> u32 {
        match s.to_ascii_lowercase().as_str() {
            "down" | "pointer_down" => POINTER_DOWN,
            "move" | "pointer_move" => POINTER_MOVE,
            "up" | "pointer_up" => POINTER_UP,
            "cancel" | "pointer_cancel" => POINTER_CANCEL,
            "hover" | "pointer_hover" => POINTER_HOVER,
            _ => POINTER_MOVE,
        }
    }

    fn parse_device(s: &str) -> u32 {
        match s.to_ascii_lowercase().as_str() {
            "mouse" => DEVICE_MOUSE,
            "touch" => DEVICE_TOUCH,
            "stylus_eraser" | "eraser" => DEVICE_STYLUS_ERASER,
            _ => DEVICE_STYLUS,
        }
    }

    /// Convert premultiplied BGRA8 buffer to straight RGBA8 for PNG output.
    fn bgra_premul_to_rgba(bgra: &[u8]) -> Vec<u8> {
        let mut rgba = vec![0u8; bgra.len()];
        for (src, dst) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
            let b = src[0];
            let g = src[1];
            let r = src[2];
            let a = src[3];
            if a == 0 {
                dst.copy_from_slice(&[0, 0, 0, 0]);
            } else if a == 255 {
                dst[0] = r;
                dst[1] = g;
                dst[2] = b;
                dst[3] = 255;
            } else {
                let af = a as f32 / 255.0;
                dst[0] = ((r as f32 / af).round().clamp(0.0, 255.0)) as u8;
                dst[1] = ((g as f32 / af).round().clamp(0.0, 255.0)) as u8;
                dst[2] = ((b as f32 / af).round().clamp(0.0, 255.0)) as u8;
                dst[3] = a;
            }
        }
        rgba
    }

    fn pull_incremental_into(
        engine: &mut MisaRinEngine,
        presented_bgra: &mut Vec<u8>,
        dirty_scratch: &mut Vec<u8>,
        force_full: bool,
    ) {
        let core = engine.shared_core();
        let mut g = core.lock().unwrap();
        let doc = g.active_doc_mut();
        let w = doc.width as usize;
        let h = doc.height as usize;
        if presented_bgra.len() != w * h * 4 {
            presented_bgra.resize(w * h * 4, 0);
        }
        let (status, _, _, rx, ry, rw, rh) =
            g.write_canvas_dirty_bgra(Some(dirty_scratch.as_mut_slice()), force_full);
        let (status, rx, ry, rw, rh) = if status < 0 {
            let needed = (-status) as usize;
            if dirty_scratch.len() < needed {
                dirty_scratch.resize(needed, 0);
            }
            let (s2, _, _, x2, y2, w2, h2) =
                g.write_canvas_dirty_bgra(Some(dirty_scratch.as_mut_slice()), force_full);
            (s2, x2, y2, w2, h2)
        } else {
            (status, rx, ry, rw, rh)
        };
        if status <= 0 || rw == 0 || rh == 0 {
            return;
        }
        let src_stride = (rw as usize) * 4;
        let dst_stride = w * 4;
        for row in 0..(rh as usize) {
            let src_off = row * src_stride;
            let dst_off = (ry as usize + row) * dst_stride + (rx as usize) * 4;
            presented_bgra[dst_off..dst_off + src_stride]
                .copy_from_slice(&dirty_scratch[src_off..src_off + src_stride]);
        }
    }

    fn run_script(script: &SimScript, out_dir: &Path) -> Result<ScenarioReport, String> {
        let temp_dir = std::env::temp_dir().join(format!(
            "misarin-stylus-sim-{}-{}",
            script.name,
            std::process::id()
        ));
        let _ = fs::create_dir_all(&temp_dir);
        let mut engine = MisaRinEngine::with_user_data_dir(Some(temp_dir.clone()));
        engine
            .new_canvas_with_options(
                script.name.clone(),
                script.width as i64,
                script.height as i64,
                script.background_argb as i64,
            )
            .map_err(|e| format!("new_canvas failed: {e:?}"))?;

        let mut presented_bgra = Vec::new();
        let mut dirty_scratch = Vec::new();
        pull_incremental_into(&mut engine, &mut presented_bgra, &mut dirty_scratch, true);

        for stroke in &script.strokes {
            let cfg = &stroke.config;
            engine
                .select_brush(cfg.brush.clone())
                .map_err(|e| format!("select_brush({}) failed: {e:?}", cfg.brush))?;
            engine
                .select_tool(CanvasTool::Pen)
                .map_err(|e| format!("select_tool failed: {e:?}"))?;
            engine
                .set_primary_color_argb(cfg.color_argb as i64)
                .map_err(|e| format!("set_primary_color failed: {e:?}"))?;
            engine
                .set_pen_size(cfg.size)
                .map_err(|e| format!("set_pen_size failed: {e:?}"))?;
            engine
                .set_pen_antialias_level(cfg.antialias_level as i64)
                .map_err(|e| format!("set_pen_antialias_level failed: {e:?}"))?;
            engine
                .set_streamline_strength(cfg.streamline)
                .map_err(|e| format!("set_streamline_strength failed: {e:?}"))?;
            {
                let core = engine.shared_core();
                let mut g = core.lock().unwrap();
                g.prefs.stroke_stabilizer_strength = cfg.stabilizer;
                g.prefs.stylus_pressure_enabled = true;
                g.prefs.touch_drawing_enabled = true;
                g.prefs.simulate_pen_pressure = cfg.simulate_pressure;
                g.prefs.stylus_pressure_curve = cfg
                    .pressure_curve
                    .unwrap_or(misa_rin_creative::DEFAULT_STYLUS_PRESSURE_CURVE);
                g.active_doc_mut().view_zoom = 1.0;
            }

            for ev in &stroke.events {
                let changed = {
                    let core = engine.shared_core();
                    let mut g = core.lock().unwrap();
                    g.handle_pointer_event(
                        parse_kind(&ev.kind),
                        ev.x,
                        ev.y,
                        ev.pressure,
                        ev.tilt_x,
                        ev.tilt_y,
                        parse_device(&ev.device),
                        ev.modifiers,
                        ev.timestamp_ms,
                    )
                };
                if changed {
                    pull_incremental_into(
                        &mut engine,
                        &mut presented_bgra,
                        &mut dirty_scratch,
                        false,
                    );
                }
            }
            // Flush any trailing dirty rect at stroke end.
            pull_incremental_into(&mut engine, &mut presented_bgra, &mut dirty_scratch, false);
        }

        // Pull authoritative full canvas for ground truth comparison.
        let mut full_bgra = Vec::new();
        pull_incremental_into(&mut engine, &mut full_bgra, &mut dirty_scratch, true);

        let mut mismatch_pixels = 0usize;
        let mut max_diff = 0u8;
        for (a, b) in presented_bgra
            .chunks_exact(4)
            .zip(full_bgra.chunks_exact(4))
        {
            if a != b {
                mismatch_pixels += 1;
                for c in 0..4 {
                    max_diff = max_diff.max(a[c].abs_diff(b[c]));
                }
            }
        }

        let metrics = compute_stroke_metrics(&engine, script);

        fs::create_dir_all(out_dir).map_err(|e| format!("create_dir_all failed: {e}"))?;
        let full_path = out_dir.join(format!("{}_full.png", script.name));
        let pres_path = out_dir.join(format!("{}_presented.png", script.name));

        let full_rgba = bgra_premul_to_rgba(&full_bgra);
        let pres_rgba = bgra_premul_to_rgba(&presented_bgra);
        let full_png_bytes = encode_png_rgba(&full_rgba, script.width, script.height)
            .map_err(|e| format!("encode full png failed: {e:?}"))?;
        let pres_png_bytes = encode_png_rgba(&pres_rgba, script.width, script.height)
            .map_err(|e| format!("encode presented png failed: {e:?}"))?;
        fs::write(&full_path, full_png_bytes).map_err(|e| format!("write full png failed: {e}"))?;
        fs::write(&pres_path, pres_png_bytes)
            .map_err(|e| format!("write presented png failed: {e}"))?;

        let _ = fs::remove_dir_all(&temp_dir);

        Ok(ScenarioReport {
            name: script.name.clone(),
            width: script.width,
            height: script.height,
            stroke_count: script.strokes.len(),
            dirty_sync_mismatch_pixels: mismatch_pixels,
            max_dirty_channel_diff: max_diff,
            full_png: full_path.to_string_lossy().into_owned(),
            presented_png: pres_path.to_string_lossy().into_owned(),
            metrics,
        })
    }

    // Stop at the first gap on each side. The scan can reach neighboring
    // strokes even when their ink never touches this cross-section.
    fn center_width(half_scan: i32, ink: impl Fn(i32) -> bool) -> usize {
        if !ink(0) {
            return 0;
        }
        1 + (1..=half_scan).take_while(|s| ink(-s)).count()
            + (1..=half_scan).take_while(|&s| ink(s)).count()
    }

    #[test]
    fn width_excludes_disconnected_neighboring_ink() {
        assert_eq!(center_width(72, |s| (-4..4).contains(&s) || s >= 70), 8);
        assert_eq!(center_width(72, |s| s < -63 || s > 63), 0);
        assert_eq!(center_width(72, |s| s == 0), 1);
    }

    /// Measure cross-sectional thickness profiles along each stroke's main axis.
    fn compute_stroke_metrics(engine: &MisaRinEngine, script: &SimScript) -> serde_json::Value {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let w = doc.width as usize;
        let h = doc.height as usize;
        let Some(layer) = doc.selected_layer() else {
            return serde_json::json!({});
        };

        let mut stroke_stats = Vec::new();
        for stroke in &script.strokes {
            let Some(first) = stroke.events.first() else {
                continue;
            };
            let Some(last) = stroke.events.last() else {
                continue;
            };
            let dx = last.x - first.x;
            let dy = last.y - first.y;
            let len = dx.hypot(dy);
            if len < 4.0 {
                continue;
            }
            let ux = dx / len;
            let uy = dy / len;
            // Normal vector perpendicular to stroke direction
            let nx = -uy;
            let ny = ux;

            let samples = 40usize;
            let mut widths = Vec::with_capacity(samples + 1);
            let mut center_alphas = Vec::with_capacity(samples + 1);
            let half_scan = (stroke.config.size * 1.2).max(20.0) as i32;

            for i in 0..=samples {
                let frac = i as f64 / samples as f64;
                let sx = first.x + dx * frac;
                let sy = first.y + dy * frac;

                let cx = sx.round() as i32;
                let cy = sy.round() as i32;
                let ca = if cx >= 0 && cy >= 0 && (cx as usize) < w && (cy as usize) < h {
                    ((layer.pixels[cy as usize * w + cx as usize] >> 24) & 0xff) as u32
                } else {
                    0
                };
                center_alphas.push(ca);

                let width = center_width(half_scan, |s| {
                    let px = (sx + nx * s as f64).round() as i32;
                    let py = (sy + ny * s as f64).round() as i32;
                    (px as usize) < w
                        && (py as usize) < h
                        && layer.pixels[py as usize * w + px as usize] >> 24 >= 24
                });
                widths.push(width as f64);
            }

            // Check overshoot beyond end point along tangent (fake tail detection).
            let mut overshoot_px = 0i32;
            for step in 2..=140i32 {
                let px = (last.x + ux * step as f64).round() as i32;
                let py = (last.y + uy * step as f64).round() as i32;
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    let a = (layer.pixels[py as usize * w + px as usize] >> 24) & 0xff;
                    if a >= 16 {
                        overshoot_px = step;
                    }
                }
            }
            let mut lead_in_overshoot_px = 0i32;
            for step in 2..=80i32 {
                let px = (first.x - ux * step as f64).round() as i32;
                let py = (first.y - uy * step as f64).round() as i32;
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    let a = (layer.pixels[py as usize * w + px as usize] >> 24) & 0xff;
                    if a >= 16 {
                        lead_in_overshoot_px = step;
                    }
                }
            }

            let max_step_jump = widths
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0f64, f64::max);
            let max_w = widths.iter().copied().fold(0.0f64, f64::max);

            stroke_stats.push(serde_json::json!({
                "label": stroke.label,
                "max_width_px": max_w,
                "max_adjacent_width_jump_px": max_step_jump,
                "lead_in_overshoot_px": lead_in_overshoot_px,
                "exit_overshoot_px": overshoot_px,
                "entry_width_px": widths[1],
                "mid_width_px": widths[samples / 2],
                "exit_width_px": widths[samples - 1],
                "entry_center_alpha": center_alphas[1],
                "exit_center_alpha": center_alphas[samples - 1],
            }));
        }

        serde_json::json!({ "strokes": stroke_stats })
    }

    fn diagonal_events(
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        steps: usize,
        dt_ms: f64,
        peak_pressure: f64,
        t_start: f64,
        start_zero: bool,
        end_zero: bool,
    ) -> Vec<SimPointerEvent> {
        let mut events = Vec::with_capacity(steps + 2);
        let p_at = |t: f64| -> f64 {
            // Smooth bell-like tablet pressure profile for natural diagonal swipe:
            // sin(pi * t)^1.15 gives natural entry/exit taper with smooth mid-body.
            (std::f64::consts::PI * t.clamp(0.0, 1.0)).sin().powf(1.15) * peak_pressure
        };
        events.push(SimPointerEvent {
            kind: "down".into(),
            x: x0,
            y: y0,
            pressure: if start_zero { 0.0 } else { p_at(0.02) },
            tilt_x: 0.0,
            tilt_y: 0.0,
            device: "stylus".into(),
            modifiers: 0,
            timestamp_ms: t_start,
        });
        for i in 1..steps {
            let t = i as f64 / steps as f64;
            events.push(SimPointerEvent {
                kind: "move".into(),
                x: x0 + (x1 - x0) * t,
                y: y0 + (y1 - y0) * t,
                pressure: p_at(t),
                tilt_x: 0.0,
                tilt_y: 0.0,
                device: "stylus".into(),
                modifiers: 0,
                timestamp_ms: t_start + i as f64 * dt_ms,
            });
        }
        events.push(SimPointerEvent {
            kind: "up".into(),
            x: x1,
            y: y1,
            pressure: if end_zero { 0.0 } else { p_at(0.98) },
            tilt_x: 0.0,
            tilt_y: 0.0,
            device: "stylus".into(),
            modifiers: 0,
            timestamp_ms: t_start + steps as f64 * dt_ms,
        });
        events
    }

    fn build_preset(
        preset: &str,
        brush: &str,
        size: f64,
        stabilizer_override: Option<f64>,
        streamline_override: Option<f64>,
        curve_override: Option<f64>,
    ) -> Vec<SimScript> {
        let base_cfg = |stab: f64, sl: f64| SimStrokeConfig {
            brush: brush.to_string(),
            size,
            antialias_level: 1,
            stabilizer: stabilizer_override.unwrap_or(stab),
            streamline: streamline_override.unwrap_or(sl),
            pressure_curve: curve_override,
            simulate_pressure: false,
            color_argb: 0xFF00_0000,
        };

        let natural_diagonals = || SimScript {
            name: "natural_diagonals".into(),
            width: 960,
            height: 720,
            background_argb: 0xFFE2_E2E2,
            strokes: vec![
                // 1. 200Hz high-frequency natural diagonal
                SimStrokeSpec {
                    label: "diag_200hz_natural".into(),
                    config: base_cfg(0.0, 0.0),
                    events: diagonal_events(
                        170.0, 560.0, 470.0, 180.0, 90, 5.0, 0.55, 100.0, true, true,
                    ),
                },
                // 2. 200Hz heavier mid-pressure diagonal
                SimStrokeSpec {
                    label: "diag_200hz_medium".into(),
                    config: base_cfg(0.0, 0.0),
                    events: diagonal_events(
                        260.0, 590.0, 590.0, 150.0, 90, 5.0, 0.70, 1000.0, true, true,
                    ),
                },
                // 3. 200Hz with stabilizer=0.45 (tests position+pressure phase alignment & no tail drag)
                SimStrokeSpec {
                    label: "diag_200hz_stabilized".into(),
                    config: base_cfg(0.45, 0.0),
                    events: diagonal_events(
                        360.0, 610.0, 690.0, 180.0, 90, 5.0, 0.65, 2000.0, true, true,
                    ),
                },
                // 4. 60Hz sparse diagonal (simulates rapid swipe / low report rate)
                SimStrokeSpec {
                    label: "diag_60hz_sparse".into(),
                    config: base_cfg(0.0, 0.0),
                    events: diagonal_events(
                        480.0, 610.0, 810.0, 180.0, 14, 16.6, 0.65, 3000.0, true, true,
                    ),
                },
            ],
        };

        let tablet_quirks = || {
            // Stroke 1: First event misclassified as mouse(1.0), subsequent moves have real stylus pressure
            let mut s1 = diagonal_events(
                100.0, 560.0, 340.0, 220.0, 50, 6.0, 0.65, 100.0, false, true,
            );
            s1[0].device = "mouse".into();
            s1[0].pressure = 1.0;

            // Stroke 2: Very light long ramp-in + rapid mid-pressure + abrupt high-speed lift-off (Fig 2 stroke 3)
            let mut s2 = Vec::new();
            let pts2 = [
                (230.0, 590.0, 0.00, 1000.0),
                (250.0, 564.0, 0.015, 1016.0),
                (275.0, 532.0, 0.02, 1032.0),
                (305.0, 494.0, 0.03, 1048.0),
                (345.0, 444.0, 0.25, 1064.0),
                (400.0, 374.0, 0.62, 1080.0),
                (455.0, 304.0, 0.68, 1096.0),
                (505.0, 240.0, 0.55, 1112.0),
                (535.0, 202.0, 0.025, 1128.0),
                (565.0, 164.0, 0.015, 1144.0),
                (595.0, 126.0, 0.00, 1160.0),
            ];
            for (i, &(x, y, p, ts)) in pts2.iter().enumerate() {
                s2.push(SimPointerEvent {
                    kind: if i == 0 {
                        "down"
                    } else if i + 1 == pts2.len() {
                        "up"
                    } else {
                        "move"
                    }
                    .into(),
                    x,
                    y,
                    pressure: p,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    device: "stylus".into(),
                    modifiers: 0,
                    timestamp_ms: ts,
                });
            }

            // Stroke 3: High-pressure lift-off (tests that real stylus does NOT draw a 130px fake sharp tail)
            let s3 = diagonal_events(
                410.0, 580.0, 680.0, 240.0, 40, 6.0, 0.75, 2000.0, true, false,
            );

            // Stroke 4: W3C 0.5 placeholder down + light onset
            let mut s4 = diagonal_events(
                540.0, 580.0, 810.0, 240.0, 45, 6.0, 0.60, 3000.0, false, true,
            );
            s4[0].pressure = 0.5;
            s4[1].pressure = 0.03;
            s4[2].pressure = 0.06;

            SimScript {
                name: "tablet_quirks".into(),
                width: 960,
                height: 720,
                background_argb: 0xFFFF_FFFF,
                strokes: vec![
                    SimStrokeSpec {
                        label: "quirk_mouse_down_upgrade".into(),
                        config: base_cfg(0.0, 0.0),
                        events: s1,
                    },
                    SimStrokeSpec {
                        label: "quirk_light_onset_rat_tail".into(),
                        config: base_cfg(0.0, 0.0),
                        events: s2,
                    },
                    SimStrokeSpec {
                        label: "quirk_no_fake_exit_tail".into(),
                        config: base_cfg(0.0, 0.0),
                        events: s3,
                    },
                    SimStrokeSpec {
                        label: "quirk_w3c_half_down".into(),
                        config: base_cfg(0.0, 0.0),
                        events: s4,
                    },
                ],
            }
        };

        let subpixel_taper = || {
            // Long smooth horizontal & diagonal taper from p=0.002 to p=0.35 (r = 0.04px .. 7px)
            let mut horiz = Vec::new();
            let steps = 160usize;
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                // Ramp up from 0.0 to 0.35 and back to 0.0
                let tri = if t < 0.5 { t * 2.0 } else { (1.0 - t) * 2.0 };
                let p = tri * tri * 0.35;
                horiz.push(SimPointerEvent {
                    kind: if i == 0 {
                        "down"
                    } else if i == steps {
                        "up"
                    } else {
                        "move"
                    }
                    .into(),
                    x: 60.0 + t * 840.0,
                    y: 220.0,
                    pressure: p,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    device: "stylus".into(),
                    modifiers: 0,
                    timestamp_ms: 100.0 + i as f64 * 4.0,
                });
            }
            let mut diag = Vec::new();
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let tri = if t < 0.5 { t * 2.0 } else { (1.0 - t) * 2.0 };
                let p = tri * tri * 0.50;
                diag.push(SimPointerEvent {
                    kind: if i == 0 {
                        "down"
                    } else if i == steps {
                        "up"
                    } else {
                        "move"
                    }
                    .into(),
                    x: 100.0 + t * 760.0,
                    y: 580.0 - t * 260.0,
                    pressure: p,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    device: "stylus".into(),
                    modifiers: 0,
                    timestamp_ms: 1000.0 + i as f64 * 4.0,
                });
            }
            SimScript {
                name: "subpixel_taper".into(),
                width: 960,
                height: 720,
                background_argb: 0xFFFF_FFFF,
                strokes: vec![
                    SimStrokeSpec {
                        label: "subpixel_horiz_cone".into(),
                        config: base_cfg(0.0, 0.0),
                        events: horiz,
                    },
                    SimStrokeSpec {
                        label: "subpixel_diag_cone".into(),
                        config: base_cfg(0.0, 0.0),
                        events: diag,
                    },
                ],
            }
        };

        let dirty_sync = || {
            // Fast S-curve crossing many 64x64 tile boundaries with streamline=0.65
            let mut s_curve = Vec::new();
            let steps = 40usize;
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let x = 80.0 + t * 780.0;
                let y = 360.0 + (t * std::f64::consts::PI * 3.0).sin() * 190.0;
                let p = (std::f64::consts::PI * t).sin().clamp(0.0, 1.0) * 0.85;
                s_curve.push(SimPointerEvent {
                    kind: if i == 0 {
                        "down"
                    } else if i == steps {
                        "up"
                    } else {
                        "move"
                    }
                    .into(),
                    x,
                    y,
                    pressure: p,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    device: "stylus".into(),
                    modifiers: 0,
                    timestamp_ms: 100.0 + i as f64 * 8.0,
                });
            }
            // Also a rapid diagonal near top edge with virtual pressure on mouse + streamline
            let mut top_curve = Vec::new();
            for i in 0..=20usize {
                let t = i as f64 / 20.0;
                let x = 180.0 + t * 420.0;
                let y = 180.0 - t * 140.0 + (t * std::f64::consts::PI * 2.0).sin() * 45.0;
                top_curve.push(SimPointerEvent {
                    kind: if i == 0 {
                        "down"
                    } else if i == 20 {
                        "up"
                    } else {
                        "move"
                    }
                    .into(),
                    x,
                    y,
                    pressure: 1.0,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    device: "mouse".into(),
                    modifiers: 0,
                    timestamp_ms: 1000.0 + i as f64 * 10.0,
                });
            }
            let mut mouse_cfg = base_cfg(0.0, 0.70);
            mouse_cfg.simulate_pressure = true;

            SimScript {
                name: "dirty_sync".into(),
                width: 960,
                height: 720,
                background_argb: 0xFFFF_FFFF,
                strokes: vec![
                    SimStrokeSpec {
                        label: "streamline_stylus_s_curve".into(),
                        config: base_cfg(0.0, 0.65),
                        events: s_curve,
                    },
                    SimStrokeSpec {
                        label: "streamline_mouse_top_curve".into(),
                        config: mouse_cfg,
                        events: top_curve,
                    },
                ],
            }
        };

        match preset {
            "natural-diagonals" | "natural_diagonals" => vec![natural_diagonals()],
            "tablet-quirks" | "tablet_quirks" => vec![tablet_quirks()],
            "subpixel-taper" | "subpixel_taper" => vec![subpixel_taper()],
            "dirty-sync" | "dirty_sync" => vec![dirty_sync()],
            _ => vec![
                natural_diagonals(),
                tablet_quirks(),
                subpixel_taper(),
                dirty_sync(),
            ],
        }
    }

    pub fn run_cli() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut preset = "all".to_string();
        let mut script_path: Option<PathBuf> = None;
        let mut out_dir = PathBuf::from("target/stylus-sim-out");
        let mut brush = "pen".to_string();
        let mut size = 40.0f64;
        let mut stabilizer_override: Option<f64> = None;
        let mut streamline_override: Option<f64> = None;
        let mut curve_override: Option<f64> = None;
        let mut json_only = false;
        let mut compare_mouse = false;

        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "-h" | "--help" => {
                    println!(
                        "misarin-stylus-sim: Headless tablet/stylus brush CLI test harness\n\
                         Options:\n\
                         \t--preset <natural-diagonals|tablet-quirks|subpixel-taper|dirty-sync|all>\n\
                         \t--compare-mouse     replay the same path and timestamps without tablet data\n\
                         \t--script <path.json>\n\
                         \t--out-dir <dir>\n\
                         \t--brush <id>           (default: pen)\n\
                         \t--size <px>            (default: 40.0)\n\
                         \t--stabilizer <0..1>\n\
                         \t--streamline <0..1>\n\
                         \t--pressure-curve <f64>\n\
                         \t--json"
                    );
                    return;
                }
                "--preset" if i + 1 < args.len() => {
                    preset = args[i + 1].clone();
                    i += 2;
                }
                "--script" if i + 1 < args.len() => {
                    script_path = Some(PathBuf::from(&args[i + 1]));
                    i += 2;
                }
                "--out-dir" if i + 1 < args.len() => {
                    out_dir = PathBuf::from(&args[i + 1]);
                    i += 2;
                }
                "--brush" if i + 1 < args.len() => {
                    brush = args[i + 1].clone();
                    i += 2;
                }
                "--size" if i + 1 < args.len() => {
                    size = args[i + 1].parse().unwrap_or(40.0);
                    i += 2;
                }
                "--stabilizer" if i + 1 < args.len() => {
                    stabilizer_override = args[i + 1].parse().ok();
                    i += 2;
                }
                "--streamline" if i + 1 < args.len() => {
                    streamline_override = args[i + 1].parse().ok();
                    i += 2;
                }
                "--pressure-curve" if i + 1 < args.len() => {
                    curve_override = args[i + 1].parse().ok();
                    i += 2;
                }
                "--compare-mouse" => {
                    compare_mouse = true;
                    i += 1;
                }
                "--json" => {
                    json_only = true;
                    i += 1;
                }
                other => {
                    eprintln!("Unknown argument: {other}");
                    std::process::exit(2);
                }
            }
        }

        let mut scripts = if let Some(path) = script_path {
            let text = fs::read_to_string(&path).unwrap_or_else(|e| {
                eprintln!("Failed to read script {}: {e}", path.display());
                std::process::exit(1);
            });
            let s: SimScript = serde_json::from_str(&text).unwrap_or_else(|e| {
                eprintln!("Failed to parse JSON script {}: {e}", path.display());
                std::process::exit(1);
            });
            vec![s]
        } else {
            build_preset(
                &preset,
                &brush,
                size,
                stabilizer_override,
                streamline_override,
                curve_override,
            )
        };

        if compare_mouse {
            let mut mouse = scripts.clone();
            for script in &mut mouse {
                script.name.push_str("_mouse");
                for stroke in &mut script.strokes {
                    stroke.config.simulate_pressure = true;
                    for ev in &mut stroke.events {
                        ev.device = "mouse".into();
                        ev.pressure = 0.0;
                        ev.tilt_x = 0.0;
                        ev.tilt_y = 0.0;
                    }
                }
            }
            scripts.extend(mouse);
        }

        let mut reports = Vec::new();
        for s in &scripts {
            match run_script(s, &out_dir) {
                Ok(r) => reports.push(r),
                Err(err) => {
                    eprintln!("Scenario {} failed: {err}", s.name);
                    std::process::exit(1);
                }
            }
        }

        let json_str = serde_json::to_string_pretty(&reports).unwrap();
        let report_path = out_dir.join("report.json");
        let _ = fs::write(&report_path, &json_str);
        if json_only {
            println!("{json_str}");
        } else {
            println!(
                "Saved {} scenario(s) to {}",
                reports.len(),
                out_dir.display()
            );
            for r in &reports {
                println!(
                    "- {}: dirty_mismatch={}px (max_diff={}), png={}",
                    r.name, r.dirty_sync_mismatch_pixels, r.max_dirty_channel_diff, r.full_png
                );
                println!("  metrics: {}", r.metrics);
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    native::run_cli();
}
