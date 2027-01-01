//! In-process `bern::script::CliDispatcher` host for headless plugin CLI integration tests.

use crate::core_state::{
    CoreState, build_bedrock_card_actions, parse_floating_card_actions_json,
    parse_plugin_modal_fields_json,
};
use crate::plugin_manager::default_plugin_modal_state;
use crate::{mem_images, native_bridge};
use misa_rin_protocol::misarin::{
    AnimePoseBakeResolution, AnimePoseCameraPreset, AnimePoseLightingPreset, AnimePoseRenderMode,
    BakeAtmosphere, BakeGroundMaterial, BakeQuality, BedrockModelKind, BedrockViewMode, DialogKind,
    FloatingCardState, HandRefBakeResolution, HandRefGarmentKind, HandRefHandSide,
    HandRefHandStyle, HandRefHandsMode, HandRefShadingMode, HandRefShirtFit, HandRefShirtSleeve,
    HandRefSubject, HandRefUpperFigure, HandRefViewportTool, PluginModalState,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

use super::MisaRinEngine;

impl MisaRinEngine {
    pub fn install_in_process_cli_host(&self) -> bern::script::CliRegistration {
        struct CoreCliDispatcher {
            core: Arc<Mutex<CoreState>>,
        }

        impl bern::script::CliDispatcher for CoreCliDispatcher {
            fn dispatch(
                &self,
                input: bern::script::CliInput,
                policy: Arc<bern::script::CliPolicy>,
                done: Box<dyn FnOnce(std::result::Result<Value, bern::script::CliError>) + Send>,
            ) {
                let (target, params): (String, serde_json::Map<String, Value>) = match input {
                    bern::script::CliInput::Command { target, params, .. } => (target, params),
                    bern::script::CliInput::Line { line, .. } => {
                        let parts = bern::script::split_line(&line).unwrap_or_default();
                        let target = parts.first().cloned().unwrap_or_default();
                        (target, serde_json::Map::new())
                    }
                    bern::script::CliInput::Args { args, .. } => {
                        let target = args.first().cloned().unwrap_or_default();
                        (target, serde_json::Map::new())
                    }
                };

                let kind = if target == "state" {
                    bern::script::CliTargetKind::State
                } else {
                    bern::script::CliTargetKind::EngineCommand
                };
                if !policy.allows_target(&target, kind) {
                    done(Err(bern::script::CliError::new(
                        "permission_denied",
                        format!("CliPolicy denied target: {target}"),
                    )));
                    return;
                }

                let core = Arc::clone(&self.core);
                let run = move || {
                    let result = dispatch_plugin_cli_on_core(&core, &target, &params);
                    native_bridge::wake_ui();
                    done(result);
                };
                #[cfg(not(target_family = "wasm"))]
                std::thread::spawn(run);
                #[cfg(target_family = "wasm")]
                run();
            }
        }

        bern::script::host::install_cli(Arc::new(CoreCliDispatcher {
            core: Arc::clone(&self.inner),
        }))
    }
}

fn dispatch_plugin_cli_on_core(
    core_arc: &Arc<Mutex<CoreState>>,
    target: &str,
    params: &serde_json::Map<String, Value>,
) -> std::result::Result<Value, bern::script::CliError> {
    let str_param = |k: &str| -> String {
        params
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let f64_param =
        |k: &str, def: f64| -> f64 { params.get(k).and_then(|v| v.as_f64()).unwrap_or(def) };
    let i64_param =
        |k: &str, def: i64| -> i64 { params.get(k).and_then(|v| v.as_i64()).unwrap_or(def) };
    let bool_param =
        |k: &str, def: bool| -> bool { params.get(k).and_then(|v| v.as_bool()).unwrap_or(def) };

    let mut core = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    let out: std::result::Result<Value, String> = match target {
        "state" => Ok(json!({
            "active_dialog": format!("{:?}", core.active_dialog),
            "floating_card_count": core.floating_cards.len(),
        })),
        "misarin.host3d_open_bedrock_card" => {
            let kind = match str_param("model_kind").as_str() {
                "Alex" => BedrockModelKind::Alex,
                "Cube" => BedrockModelKind::Cube,
                "Custom" => BedrockModelKind::Custom,
                _ => BedrockModelKind::Steve,
            };
            let path = str_param("import_json_path");
            core.open_bedrock_floating_card(kind, &path)
                .map(|cid| json!({ "ok": true, "card_id": cid }))
        }
        "misarin.host3d_bedrock_card_refresh_texture" => {
            let cid = str_param("card_id");
            core.bedrock_cached_skin = None;
            if cid.is_empty() {
                let ids: Vec<String> = core.bedrock_scenes.keys().cloned().collect();
                for id in ids {
                    core.schedule_bedrock_card_render(&id);
                }
            } else {
                core.schedule_bedrock_card_render(&cid);
            }
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_card_reset_camera" => {
            let cid = str_param("card_id");
            let ok = core.host3d_viewport_reset(&format!("bedrock:card:{cid}"));
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_bedrock_card_toggle_six_view" => {
            let cid = str_param("card_id");
            if let Some((model_kind, next_mode)) = core.bedrock_scenes.get_mut(&cid).map(|s| {
                if s.model_kind != BedrockModelKind::Cube {
                    s.view_mode = match s.view_mode {
                        BedrockViewMode::SixView => BedrockViewMode::Single,
                        _ => BedrockViewMode::SixView,
                    };
                }
                (s.model_kind.clone(), s.view_mode.clone())
            }) {
                if let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == cid) {
                    card.show_six_view_labels = next_mode == BedrockViewMode::SixView;
                    card.actions = build_bedrock_card_actions(&model_kind, &next_mode);
                }
                core.schedule_bedrock_card_render(&cid);
                Ok(json!({ "ok": true }))
            } else {
                Err(format!("card not found: {cid}"))
            }
        }
        "misarin.host3d_bedrock_card_open_actions" => {
            let cid = str_param("card_id");
            core.open_bedrock_actions_modal(&cid)
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_actions_set_filter" => {
            core.bedrock_actions_state.search = str_param("search");
            let cat = str_param("category");
            core.bedrock_actions_state.category = if cat.is_empty() { "all".into() } else { cat };
            core.rebuild_filtered_bedrock_animations();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_actions_select" => {
            let anim = str_param("animation_name");
            let is_dyn = core
                .bedrock_state
                .animations
                .iter()
                .find(|a| a.name == anim)
                .is_some_and(|a| a.is_dynamic);
            core.bedrock_actions_state.selected_animation = anim.clone();
            let cid = core.bedrock_actions_state.card_id.clone();
            if let Some(scene) = core.bedrock_scenes.get_mut(&cid) {
                scene.animation_name = anim.clone();
                scene.anim_time_sec = 0.0;
                scene.playing = is_dyn && !anim.trim().is_empty();
                if let Some(card) = core.floating_cards.iter_mut().find(|c| c.id == cid) {
                    card.subtitle = if anim.trim().is_empty() {
                        "无动作".into()
                    } else {
                        anim.clone()
                    };
                }
                core.schedule_bedrock_card_render(&cid);
            }
            core.schedule_bedrock_actions_render();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_card_open_bake" => {
            let cid = str_param("card_id");
            core.sync_bedrock_bake_from_card(&cid);
            core.active_dialog = DialogKind::BedrockBake;
            core.schedule_bedrock_bake_preview();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_bake_step_time" => {
            let delta = f64_param("delta_sec", 0.0);
            if core.bedrock_state.bake.animate_time {
                core.bedrock_state.bake.time_hours =
                    (core.bedrock_state.bake.time_hours + delta * 2.0).rem_euclid(24.0);
            }
            core.schedule_bedrock_bake_preview();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_bedrock_bake_insert_to_canvas" => core
            .schedule_bedrock_bake_insert_to_canvas()
            .map(|()| json!({ "ok": true })),
        "misarin.apply_bedrock_bake_atmosphere" => {
            let atmosphere = match str_param("atmosphere").as_str() {
                "SunsetClouds" | "sunset_clouds" => BakeAtmosphere::SunsetClouds,
                "MoonlitNight" | "moonlit_night" => BakeAtmosphere::MoonlitNight,
                "StudioFigure" | "studio_figure" => BakeAtmosphere::StudioFigure,
                "TransparentCutout" | "transparent_cutout" => BakeAtmosphere::TransparentCutout,
                _ => BakeAtmosphere::DawnWater,
            };
            core.apply_bedrock_bake_atmosphere(atmosphere);
            Ok(json!({ "ok": true }))
        }
        "misarin.set_bedrock_bake_studio_params" => {
            let ground_material = match str_param("ground_material").as_str() {
                "WetReflective" | "wet_reflective" => BakeGroundMaterial::WetReflective,
                "StudioFloor" | "studio_floor" => BakeGroundMaterial::StudioFloor,
                "MatteGround" | "matte_ground" => BakeGroundMaterial::MatteGround,
                "TransparentShadow" | "transparent_shadow" => BakeGroundMaterial::TransparentShadow,
                _ => BakeGroundMaterial::WaterMirror,
            };
            let quality = match str_param("quality").as_str() {
                "Fast" | "fast" => BakeQuality::Fast,
                "Cinema" | "cinema" => BakeQuality::Cinema,
                "Ultra" | "ultra" => BakeQuality::Ultra,
                _ => BakeQuality::Standard,
            };
            let b = core.bedrock_state.bake.clone();
            core.set_bedrock_bake_studio_params(
                ground_material,
                quality,
                f64_param("sun_azimuth_deg", b.sun_azimuth_deg),
                f64_param("cloud_coverage", b.cloud_coverage),
                f64_param("atmosphere_density", b.atmosphere_density),
                f64_param("surface_roughness", b.surface_roughness),
                f64_param("surface_clearcoat", b.surface_clearcoat),
                f64_param("surface_metallic", b.surface_metallic),
                f64_param("edge_bevel", b.edge_bevel),
                f64_param("bloom_strength", b.bloom_strength),
                f64_param("fov_deg", b.fov_deg),
                f64_param("dof_aperture", b.dof_aperture),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_viewport_orbit" => {
            let ok = core.host3d_viewport_orbit(
                &str_param("viewport_id"),
                f64_param("dyaw_deg", 0.0),
                f64_param("dpitch_deg", 0.0),
            );
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_viewport_pan" => {
            let ok = core.host3d_viewport_pan(
                &str_param("viewport_id"),
                f64_param("dx_norm", 0.0),
                f64_param("dy_norm", 0.0),
            );
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_viewport_roll" => {
            let ok = core.host3d_viewport_roll(
                &str_param("viewport_id"),
                f64_param("droll_deg", 0.0),
            );
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_viewport_zoom" => {
            let ok = core.host3d_viewport_zoom(
                &str_param("viewport_id"),
                f64_param("factor", 1.0),
            );
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_viewport_reset" => {
            let ok = core.host3d_viewport_reset(&str_param("viewport_id"));
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_open_cube3d_modal" => {
            core.active_dialog = DialogKind::Cube3dText;
            core.schedule_cube3d_render();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_open_anime_pose_card" => core
            .open_anime_pose_floating_card()
            .map(|card_id| json!({ "ok": true, "card_id": card_id })),
        "misarin.host3d_open_anime_pose_studio" => core
            .open_anime_pose_studio_modal(None)
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_card_open_studio" => {
            let cid = str_param("card_id");
            core.open_anime_pose_studio_modal(if cid.is_empty() { None } else { Some(cid.as_str()) })
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_card_next_pose" => {
            let cid = str_param("card_id");
            core.anime_pose_card_next_pose(&cid);
            Ok(json!({ "ok": true, "pose_id": core.anime_pose_state.pose_id }))
        }
        "misarin.host3d_anime_pose_card_reset_camera" => {
            let cid = str_param("card_id");
            core.anime_pose_card_reset_camera(&cid);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_pose" => {
            core.anime_pose_set_pose(&str_param("pose_id"));
            Ok(json!({ "ok": true, "pose_id": core.anime_pose_state.pose_id }))
        }
        "misarin.host3d_anime_pose_set_hand_preset" => {
            let side = str_param("side");
            let side_s = if side.is_empty() { "both" } else { side.as_str() };
            core.anime_pose_set_hand_preset(side_s, &str_param("preset_id"));
            Ok(json!({
                "ok": true,
                "left_hand_preset": core.anime_pose_state.left_hand.preset_id,
                "right_hand_preset": core.anime_pose_state.right_hand.preset_id,
            }))
        }
        "misarin.host3d_anime_pose_set_hand_fingers" => {
            let side = str_param("side");
            let side_s = if side.is_empty() { "both" } else { side.as_str() };
            let base = if side_s.eq_ignore_ascii_case("right") || side_s.eq_ignore_ascii_case("r") {
                core.anime_pose_state.right_hand.clone()
            } else {
                core.anime_pose_state.left_hand.clone()
            };
            core.anime_pose_set_hand_fingers(
                side_s,
                f64_param("thumb_curl", base.thumb_curl),
                f64_param("index_curl", base.index_curl),
                f64_param("middle_curl", base.middle_curl),
                f64_param("ring_curl", base.ring_curl),
                f64_param("pinky_curl", base.pinky_curl),
                f64_param("spread", base.spread),
                f64_param("thumb_oppose", base.thumb_oppose),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_bust_preset" => {
            core.anime_pose_set_bust_preset(&str_param("preset_id"));
            Ok(json!({
                "ok": true,
                "bust_preset": core.anime_pose_state.bust_preset,
                "bust_size": core.anime_pose_state.bust_size,
                "bust_gravity": core.anime_pose_state.bust_gravity,
                "bust_cleavage": core.anime_pose_state.bust_cleavage,
            }))
        }
        "misarin.host3d_anime_pose_set_bust_params" => {
            let bs = f64_param("bust_size", core.anime_pose_state.bust_size);
            let bg = f64_param("bust_gravity", core.anime_pose_state.bust_gravity);
            let bc = f64_param("bust_cleavage", core.anime_pose_state.bust_cleavage);
            core.anime_pose_set_bust_params(bs, bg, bc);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_body_morph" => {
            core.anime_pose_set_body_morph(&str_param("morph_id"), f64_param("value", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_reset_body_shape" => {
            core.anime_pose_reset_body_shape();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_camera_preset" => {
            let preset = match str_param("preset").to_ascii_lowercase().as_str() {
                "face_front" | "facefront" => AnimePoseCameraPreset::FaceFront,
                "face_34" | "face34" => AnimePoseCameraPreset::Face34,
                "face_profile" | "faceprofile" => AnimePoseCameraPreset::FaceProfile,
                "low_angle" | "lowangle" => AnimePoseCameraPreset::LowAngle,
                "high_angle" | "highangle" => AnimePoseCameraPreset::HighAngle,
                "wide_action" | "wideaction" => AnimePoseCameraPreset::WideAction,
                _ => AnimePoseCameraPreset::FrontFull,
            };
            core.anime_pose_set_camera_preset(preset);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_lighting_preset" => {
            let preset = match str_param("preset").to_ascii_lowercase().as_str() {
                "studio" => AnimePoseLightingPreset::Studio,
                "backlight" | "rim" => AnimePoseLightingPreset::Backlight,
                "top_drama" | "topdrama" | "top" => AnimePoseLightingPreset::TopDrama,
                "moonlight" | "night" => AnimePoseLightingPreset::Moonlight,
                "neon_dual" | "neondual" | "neon" => AnimePoseLightingPreset::NeonDual,
                _ => AnimePoseLightingPreset::Sun,
            };
            core.anime_pose_set_lighting_preset(preset);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_render_mode" => {
            let mode = match str_param("mode").trim().to_ascii_lowercase().as_str() {
                "sketch" => AnimePoseRenderMode::Sketch,
                "sculpt" => AnimePoseRenderMode::Sculpt,
                "notan" => AnimePoseRenderMode::Notan,
                "lineart" | "line_art" | "line" => AnimePoseRenderMode::LineArt,
                _ => AnimePoseRenderMode::Cel,
            };
            core.anime_pose_state.render_mode = mode;
            core.render_anime_pose_studio_and_cards();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_stylized_params" => {
            let cur = core.anime_pose_state.clone();
            let nt = f64_param("notan_threshold", cur.notan_threshold);
            if nt.is_finite() {
                core.anime_pose_state.notan_threshold =
                    crate::anime_pose_host::round_slider_2dp(nt.clamp(0.05, 0.95));
            }
            let lw = f64_param("line_width", cur.line_width);
            if lw.is_finite() {
                core.anime_pose_state.line_width =
                    crate::anime_pose_host::round_deg_1dp(lw.clamp(0.5, 4.0));
            }
            let lt = f64_param("line_threshold_deg", cur.line_threshold_deg);
            if lt.is_finite() {
                core.anime_pose_state.line_threshold_deg =
                    crate::anime_pose_host::round_deg_1dp(lt.clamp(2.0, 45.0));
            }
            core.anime_pose_state.line_shade = params
                .get("line_shade")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.line_shade);
            core.anime_pose_state.toon_steps = i64_param("toon_steps", cur.toon_steps).clamp(2, 3);
            core.render_anime_pose_studio_and_cards();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_studio_params" => {
            let cur = core.anime_pose_state.clone();
            let sun_h = f64_param("sun_time_hours", cur.sun_time_hours).clamp(5.0, 20.0);
            core.anime_pose_state.sun_time_hours = sun_h;
            core.anime_pose_state.sun_time_label = crate::anime_pose_host::format_sun_time_label(sun_h);
            core.anime_pose_state.sun_azimuth_offset_deg =
                f64_param("sun_azimuth_offset_deg", cur.sun_azimuth_offset_deg).clamp(-180.0, 180.0);
            core.anime_pose_state.light_azimuth_deg =
                f64_param("light_azimuth_deg", cur.light_azimuth_deg).clamp(-180.0, 180.0);
            core.anime_pose_state.light_elevation_deg =
                f64_param("light_elevation_deg", cur.light_elevation_deg).clamp(-45.0, 86.0);
            core.anime_pose_state.follow_camera_light = params
                .get("follow_camera_light")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.follow_camera_light);
            core.anime_pose_state.ambient_strength =
                f64_param("ambient_strength", cur.ambient_strength).clamp(0.0, 1.0);
            core.anime_pose_state.rim_strength =
                f64_param("rim_strength", cur.rim_strength).clamp(0.0, 1.4);
            core.anime_pose_state.cel_threshold =
                f64_param("cel_threshold", cur.cel_threshold).clamp(-0.5, 0.5);
            core.anime_pose_state.fov_deg = f64_param("fov_deg", cur.fov_deg).clamp(18.0, 80.0);
            core.render_anime_pose_studio_and_cards();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_display_flags" => {
            let cur = core.anime_pose_state.clone();
            let bool_p = |k: &str, d: bool| params.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
            core.anime_pose_state.anime_correct_enabled = bool_p("anime_correct_enabled", cur.anime_correct_enabled);
            core.anime_pose_state.anime_correct_strength =
                f64_param("anime_correct_strength", cur.anime_correct_strength).clamp(0.0, 1.5);
            core.anime_pose_state.show_outline = bool_p("show_outline", cur.show_outline);
            core.anime_pose_state.outline_width = f64_param("outline_width", cur.outline_width).clamp(0.0, 4.0);
            core.anime_pose_state.show_face_guides = bool_p("show_face_guides", cur.show_face_guides);
            core.anime_pose_state.show_body_guides = bool_p("show_body_guides", cur.show_body_guides);
            core.anime_pose_state.show_texture = bool_p("show_texture", cur.show_texture);
            core.render_anime_pose_studio_and_cards();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_bake_options" => {
            let cur = core.anime_pose_state.clone();
            core.anime_pose_state.bake_transparent_bg = params
                .get("transparent_bg")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.bake_transparent_bg);
            if let Some(res) = params.get("resolution").and_then(|v| v.as_str()) {
                core.anime_pose_state.bake_resolution = match res.to_ascii_lowercase().as_str() {
                    "hd1080" | "1080" => AnimePoseBakeResolution::Hd1080,
                    "uhd2k" | "2k" | "2048" => AnimePoseBakeResolution::Uhd2k,
                    _ => AnimePoseBakeResolution::Canvas,
                };
            }
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_bake_insert_to_canvas" => core
            .anime_pose_bake_insert_to_canvas()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_export_png" => core
            .anime_pose_export_png(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_set_gizmo_options" => {
            let cur = core.anime_pose_state.clone();
            let bool_p = |k: &str, d: bool| params.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
            core.anime_pose_set_gizmo_options(
                bool_p("show_gizmo", cur.show_gizmo),
                bool_p("pin_feet", cur.pin_feet),
                bool_p("symmetry_mode", cur.symmetry_mode),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_camera_pan_mode" => {
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(!core.anime_pose_state.camera_pan_mode);
            core.anime_pose_set_camera_pan_mode(enabled);
            Ok(json!({ "ok": true, "camera_pan_mode": core.anime_pose_state.camera_pan_mode }))
        }
        "misarin.host3d_anime_pose_set_camera_roll" => {
            let roll_deg = f64_param("roll_deg", 0.0);
            core.anime_pose_set_camera_roll(roll_deg);
            Ok(json!({ "ok": true, "roll_deg": core.anime_pose_state.roll_deg }))
        }
        "misarin.host3d_anime_pose_select_bone" => {
            let idx = params
                .get("bone_index")
                .and_then(|v| v.as_i64())
                .unwrap_or(-1);
            core.anime_pose_select_bone(idx);
            Ok(json!({ "ok": true, "selected_bone_index": core.anime_pose_state.selected_bone_index }))
        }
        "misarin.host3d_anime_pose_set_selected_bone_axis" => {
            let axis = params.get("axis").and_then(|v| v.as_i64()).unwrap_or(0);
            core.anime_pose_set_selected_bone_axis(axis, f64_param("deg", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_selected_limb_pole" => {
            core.anime_pose_set_selected_limb_pole(f64_param("pole_deg", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_undo" => {
            core.anime_pose_undo();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_redo" => {
            core.anime_pose_redo();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_look_at_camera" => {
            core.anime_pose_look_at_camera();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_flip_horizontal" => {
            core.anime_pose_flip_horizontal();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_mirror_side" => {
            let ltr = params
                .get("left_to_right")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            core.anime_pose_mirror_side(ltr);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_reset_part" => {
            core.anime_pose_reset_part(&str_param("part"));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_macro_contrapposto" => {
            core.anime_pose_set_macro_contrapposto(f64_param("val", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_set_macro_torso_arch" => {
            core.anime_pose_set_macro_torso_arch(f64_param("val", 0.0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_save_custom_pose" => core
            .anime_pose_save_custom_pose(&str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_apply_custom_pose" => core
            .anime_pose_apply_custom_pose(&str_param("id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_delete_custom_pose" => core
            .anime_pose_delete_custom_pose(&str_param("id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_download_pose_model" => core
            .anime_pose_download_pose_model()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_import_pose_model" => core
            .anime_pose_import_pose_model(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_fit_photo_path" => core
            .anime_pose_fit_photo_path(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_fit_photo_clipboard" => core
            .anime_pose_fit_photo_clipboard()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_anime_pose_set_photo_options" => {
            let cur = core.anime_pose_state.clone();
            let bool_p = |k: &str, d: bool| params.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
            core.anime_pose_set_photo_options(
                bool_p("align_camera", cur.photo_align_camera),
                bool_p("show_ref_overlay", cur.show_ref_overlay),
                f64_param("ref_overlay_opacity", cur.ref_overlay_opacity),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_clear_ref_image" => {
            core.anime_pose_clear_ref_image();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_anime_pose_apply_to_scene3d" => core
            .anime_pose_apply_to_scene3d()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_open_handref_studio" => core
            .open_handref_studio(None)
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_open_handref_card" => core
            .open_handref_floating_card(None)
            .map(|card_id| json!({ "ok": true, "card_id": card_id })),
        "misarin.host3d_handref_open_studio" => {
            let subj = str_param("subject");
            core.open_handref_studio(if subj.is_empty() { None } else { Some(subj.as_str()) })
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_handref_open_card" => {
            let subj = str_param("subject");
            core.open_handref_floating_card(if subj.is_empty() {
                None
            } else {
                Some(subj.as_str())
            })
            .map(|card_id| json!({ "ok": true, "card_id": card_id }))
        }
        "misarin.host3d_handref_select_torso_joint" => {
            core.handref_select_torso_joint(i64_param("joint_index", -1));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_torso_dof" => core
            .handref_set_torso_dof(i64_param("index", 0), f64_param("value_deg", 0.0))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_card_cycle_shading" => {
            let cid = str_param("card_id");
            core.handref_card_cycle_shading(&cid)
                .map(|mode| json!({ "ok": true, "shading_mode": format!("{mode:?}") }))
        }
        "misarin.host3d_handref_card_open_studio" => {
            let cid = str_param("card_id");
            core.handref_card_open_studio(&cid)
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_handref_card_bake_to_canvas" => {
            let cid = str_param("card_id");
            core.handref_card_bake_to_canvas(&cid)
                .map(|()| json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_subject" => {
            let subj = crate::handref_host::parse_subject_str(&str_param("subject"))
                .unwrap_or(HandRefSubject::Hands);
            core.handref_set_subject(subj);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_viewport_tool" => {
            let tool = match str_param("tool").to_ascii_lowercase().as_str() {
                "pull_cloth" | "pullcloth" | "pull" => HandRefViewportTool::PullCloth,
                "fine_tune_joints" | "finetunejoints" | "joints" => {
                    HandRefViewportTool::FineTuneJoints
                }
                _ => HandRefViewportTool::Orbit,
            };
            core.handref_set_viewport_tool(tool);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_camera_view_preset" => {
            let ok = core.handref_set_camera_view_preset(&str_param("preset_id"));
            Ok(json!({ "ok": ok }))
        }
        "misarin.host3d_handref_set_camera_fov" => {
            let fov = f64_param("fov_deg", core.handref_state.camera_fov_deg);
            core.handref_set_camera_fov(fov);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_hands_mode" => {
            let mode = match str_param("mode").to_ascii_lowercase().as_str() {
                "both" | "pair" => HandRefHandsMode::Both,
                _ => HandRefHandsMode::Single,
            };
            core.handref_set_hands_mode(mode);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_single_side" => {
            let side = match str_param("side").to_ascii_lowercase().as_str() {
                "left" | "l" => HandRefHandSide::Left,
                _ => HandRefHandSide::Right,
            };
            core.handref_set_single_side(side);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_edit_side" => {
            let side = match str_param("side").to_ascii_lowercase().as_str() {
                "left" | "l" => HandRefHandSide::Left,
                _ => HandRefHandSide::Right,
            };
            core.handref_set_edit_side(side);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_hand_style" => {
            let style = match str_param("style").to_ascii_lowercase().as_str() {
                "doll" => HandRefHandStyle::Doll,
                "planar" => HandRefHandStyle::Planar,
                _ => HandRefHandStyle::Realistic,
            };
            core.handref_set_hand_style(style);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_boniness" => {
            let boniness = f64_param("boniness", core.handref_state.boniness);
            core.handref_set_boniness(boniness);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_apply_hand_preset" => core
            .handref_apply_hand_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_hand_dof" => core
            .handref_set_hand_dof(i64_param("index", 0), f64_param("value_deg", 0.0))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_reset_hand_pose" => {
            core.handref_reset_hand_pose();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_mirror_hand_pose" => {
            core.handref_mirror_hand_pose();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_refresh_models" => {
            core.handref_refresh_models();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_download_task_model" => core
            .handref_download_task_model()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_open_models_dir" => core
            .handref_open_models_dir()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_import_model_file" => core
            .handref_import_model_file(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_fit_photo_path" => core
            .handref_fit_photo_path(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_fit_photo_clipboard" => core
            .handref_fit_photo_clipboard()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_upper_figure" => {
            let fig = match str_param("figure").to_ascii_lowercase().as_str() {
                "female" | "f" => HandRefUpperFigure::Female,
                _ => HandRefUpperFigure::Male,
            };
            core.handref_set_upper_figure(fig);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_garment_kind" => {
            let kind = match str_param("kind").to_ascii_lowercase().as_str() {
                "coat" => HandRefGarmentKind::Coat,
                "down" => HandRefGarmentKind::Down,
                "pleated" => HandRefGarmentKind::Pleated,
                "skirt" => HandRefGarmentKind::Skirt,
                "trousers" => HandRefGarmentKind::Trousers,
                _ => HandRefGarmentKind::Shirt,
            };
            core.handref_set_garment_kind(kind);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_shirt_options" => {
            let fit = match str_param("fit").to_ascii_lowercase().as_str() {
                "slim" => HandRefShirtFit::Slim,
                "loose" => HandRefShirtFit::Loose,
                _ => HandRefShirtFit::Regular,
            };
            let sleeve = match str_param("sleeve").to_ascii_lowercase().as_str() {
                "short" => HandRefShirtSleeve::Short,
                _ => HandRefShirtSleeve::Long,
            };
            core.handref_set_shirt_options(fit, sleeve);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_toggle_shirt_button" => core
            .handref_toggle_shirt_button(i64_param("index", 0))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_shirt_unbuttoned_mask" => {
            core.handref_set_shirt_unbuttoned_mask(i64_param("mask", 0));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_pleated_length" => {
            let len = f64_param("length_cm", core.handref_state.pleated_length_cm);
            core.handref_set_pleated_length(len);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_fabric_tuning" => {
            let stiffness = f64_param("stiffness", core.handref_state.fabric_stiffness);
            let sharpness = f64_param("sharpness", core.handref_state.fabric_sharpness);
            core.handref_set_fabric_tuning(stiffness, sharpness);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_fabric_stiffness_log2" => {
            let log2_val = f64_param("log2_val", core.handref_state.fabric_stiffness_log2);
            core.handref_set_fabric_stiffness_log2(log2_val);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_wind" => {
            let held = params
                .get("held")
                .and_then(|v| v.as_bool())
                .unwrap_or(core.handref_state.wind_held);
            let speed = f64_param("speed", core.handref_state.wind_speed);
            let azimuth = f64_param("azimuth_deg", core.handref_state.wind_azimuth_deg);
            core.handref_set_wind(speed, azimuth, held);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_apply_torso_preset" => core
            .handref_apply_torso_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_redrape_cloth" => {
            core.handref_redrape_cloth();
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_cloth_sim_running" => {
            let running = params
                .get("running")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            core.handref_set_cloth_sim_running(running);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_step_cloth" => {
            core.handref_step_cloth(i64_param("frames", 4));
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_save_cloth_archive" => core
            .handref_save_cloth_archive(&str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_load_cloth_archive" => core
            .handref_load_cloth_archive(&str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_delete_cloth_archive" => core
            .handref_delete_cloth_archive(&str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_shading_mode" => {
            let mode = match str_param("mode").to_ascii_lowercase().as_str() {
                "notan" => HandRefShadingMode::Notan,
                "lineart" | "line_art" | "line" => HandRefShadingMode::LineArt,
                _ => HandRefShadingMode::Skin,
            };
            core.handref_set_shading_mode(mode);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_shading_params" => {
            let cur = core.handref_state.clone();
            let line_shade = params
                .get("line_shade")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.line_shade);
            core.handref_set_shading_params(
                i64_param("skin_tone_index", cur.skin_tone_index),
                i64_param("bg_index", cur.bg_index),
                f64_param("notan_threshold", cur.notan_threshold),
                i64_param("toon_steps", cur.toon_steps),
                f64_param("line_width", cur.line_width),
                f64_param("line_threshold_deg", cur.line_threshold_deg),
                line_shade,
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_apply_light_preset" => core
            .handref_apply_light_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_set_light_params" => {
            let cur = core.handref_state.clone();
            core.handref_set_light_params(
                f64_param("azimuth_deg", cur.light_azimuth_deg),
                f64_param("elevation_deg", cur.light_elevation_deg),
                f64_param("intensity", cur.light_intensity),
                f64_param("ambient", cur.light_ambient),
                f64_param("rim", cur.light_rim),
            );
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_set_bake_options" => {
            let cur = core.handref_state.clone();
            let include_bg = params
                .get("include_bg")
                .and_then(|v| v.as_bool())
                .unwrap_or(cur.bake_include_bg);
            let res = match str_param("resolution").to_ascii_lowercase().as_str() {
                "r512" | "512" => HandRefBakeResolution::R512,
                "r2048" | "2048" | "2k" => HandRefBakeResolution::R2048,
                "r1024" | "1024" | "1k" => HandRefBakeResolution::R1024,
                _ => cur.bake_resolution,
            };
            core.handref_set_bake_options(res, include_bg);
            Ok(json!({ "ok": true }))
        }
        "misarin.host3d_handref_bake_to_canvas" => core
            .handref_bake_to_canvas()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_add_as_reference" => core
            .handref_add_as_reference()
            .map(|()| json!({ "ok": true })),
        "misarin.host3d_handref_export_png" => core
            .handref_export_png(&str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.cube3d_set_output_size" => {
            core.cube3d_state.output_width = i64_param("width", 1600).clamp(64, 4096);
            core.cube3d_state.output_height = i64_param("height", 900).clamp(64, 4096);
            Ok(json!({ "ok": true }))
        }
        "misarin.cube3d_set_fov" => {
            core.cube3d_state.fov_deg = f64_param("fov_deg", 35.0).clamp(0.0, 120.0);
            core.schedule_cube3d_render();
            Ok(json!({ "ok": true }))
        }
        "misarin.plugin_open_floating_card" => {
            let cid = {
                let raw = str_param("card_id");
                if raw.trim().is_empty() {
                    let seq = core.next_card_seq;
                    core.next_card_seq = core.next_card_seq.wrapping_add(1);
                    format!("card_{seq}")
                } else {
                    raw
                }
            };
            let z = core.next_card_z_order;
            core.next_card_z_order += 1;
            let cascade = (core.floating_cards.len() % 8) as f64 * 28.0;
            let card = FloatingCardState {
                id: cid.clone(),
                plugin_id: str_param("plugin_id"),
                title: str_param("title"),
                subtitle: str_param("subtitle"),
                x: 28.0 + cascade,
                y: 28.0 + cascade,
                width: f64_param("width", 420.0).clamp(180.0, 1600.0),
                height: f64_param("height", 440.0).clamp(160.0, 1400.0),
                z_order: z,
                viewport_id: str_param("viewport_id"),
                viewport_revision: 0,
                viewport_url: mem_images::blank_placeholder(),
                show_zoom_slider: bool_param("show_zoom_slider", true),
                zoom: f64_param("zoom", 1.0),
                zoom_min: f64_param("zoom_min", 0.35),
                zoom_max: f64_param("zoom_max", 6.0),
                show_six_view_labels: bool_param("show_six_view_labels", false),
                actions: parse_floating_card_actions_json(&str_param("actions_json")),
            };
            if let Some(existing) = core.floating_cards.iter_mut().find(|c| c.id == cid) {
                *existing = card;
            } else {
                core.floating_cards.push(card);
            }
            crate::core_state::open_floating_card_window(&cid);
            Ok(json!({ "ok": true, "card_id": cid }))
        }
        "misarin.plugin_close_floating_card" => {
            let ok = core.close_floating_card(&str_param("card_id"));
            Ok(json!({ "ok": ok }))
        }
        "misarin.plugin_open_modal" => {
            core.plugin_modal = PluginModalState {
                active: true,
                plugin_id: str_param("plugin_id"),
                modal_id: str_param("modal_id"),
                title: str_param("title"),
                description: str_param("description"),
                viewport_id: str_param("viewport_id"),
                viewport_revision: 0,
                viewport_url: mem_images::blank_placeholder(),
                fields: parse_plugin_modal_fields_json(&str_param("fields_json")),
                primary_action_id: str_param("primary_action_id"),
                primary_action_label: str_param("primary_action_label"),
            };
            core.active_dialog = DialogKind::PluginModal;
            Ok(json!({ "ok": true }))
        }
        "misarin.close_dialog" => {
            core.active_dialog = DialogKind::None;
            core.plugin_modal = default_plugin_modal_state();
            Ok(json!({ "ok": true }))
        }
        "misarin.import_glb_as_3d_layer" => core
            .import_glb_as_3d_layer(&str_param("path"))
            .map(|id| json!({ "ok": true, "layer_id": id })),
        "misarin.scene3d_insert_layer_from_plugin" => core
            .scene3d_insert_layer_from_plugin(
                &str_param("plugin_id"),
                &str_param("asset_rel_path"),
                &str_param("meta_rel_path"),
                &str_param("layer_name"),
            )
            .map(|id| json!({ "ok": true, "layer_id": id })),
        "misarin.scene3d_switch_plugin_model" => core
            .scene3d_switch_plugin_model(
                &str_param("asset_rel_path"),
                &str_param("meta_rel_path"),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_orbit_mode" => {
            core.scene3d_set_orbit_mode(bool_param("enabled", false));
            Ok(json!({ "ok": true }))
        }
        "misarin.scene3d_toggle_panel_expanded" => {
            core.scene3d_toggle_panel_expanded();
            Ok(json!({ "ok": true, "expanded": core.scene3d_panel_expanded }))
        }
        "misarin.scene3d_apply_camera_preset" => core
            .scene3d_apply_camera_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_preview_camera" => core
            .scene3d_preview_camera(
                f64_param("yaw_deg", 0.0),
                f64_param("pitch_deg", 0.0),
                f64_param("roll_deg", 0.0),
                f64_param("fov_deg", 35.0),
                f64_param("distance", 2.6),
                f64_param("pan_x", 0.0),
                f64_param("pan_y", 0.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_commit_camera" => core
            .scene3d_commit_camera(
                f64_param("yaw_deg", 0.0),
                f64_param("pitch_deg", 0.0),
                f64_param("roll_deg", 0.0),
                f64_param("fov_deg", 35.0),
                f64_param("distance", 2.6),
                f64_param("pan_x", 0.0),
                f64_param("pan_y", 0.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_shading_mode" => core
            .scene3d_set_shading_mode(i64_param("mode", 0))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_light_preset" => core
            .scene3d_set_light_preset(i64_param("preset", 1))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_light_angles" => core
            .scene3d_set_light_angles(
                f64_param("azimuth_deg", 36.0),
                f64_param("elevation_deg", 28.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_outline" => core
            .scene3d_set_outline(bool_param("enabled", true), f64_param("width", 1.35))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_base_texture" => core
            .scene3d_set_base_texture(bool_param("enabled", true))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_shading" => core
            .scene3d_set_shading(bool_param("enabled", true))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_view_morph" => core
            .scene3d_set_view_morph(bool_param("enabled", true), f64_param("strength", 1.0))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_guide" => core
            .scene3d_set_guide(
                i64_param("mode", 0),
                f64_param("opacity", 0.65),
                bool_param("above_paint", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_symmetry_x" => core
            .scene3d_set_symmetry_x(bool_param("enabled", false))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_sync_perspective_guide" => core
            .scene3d_sync_perspective_guide()
            .map(|mode| json!({ "ok": true, "mode": mode })),
        "misarin.scene3d_rasterize_layer" => core
            .scene3d_rasterize_layer(&str_param("layer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_add_paint_sublayer" => core
            .scene3d_add_paint_sublayer(&str_param("name"))
            .map(|id| json!({ "ok": true, "sublayer_id": id })),
        "misarin.scene3d_select_paint_sublayer" => core
            .scene3d_select_paint_sublayer(&str_param("sublayer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_toggle_paint_sublayer_visible" => core
            .scene3d_toggle_paint_sublayer_visible(&str_param("sublayer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_paint_sublayer_opacity" => core
            .scene3d_set_paint_sublayer_opacity(
                &str_param("sublayer_id"),
                f64_param("opacity", 1.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_rename_paint_sublayer" => core
            .scene3d_rename_paint_sublayer(&str_param("sublayer_id"), &str_param("name"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_clear_paint_sublayer" => core
            .scene3d_clear_paint_sublayer(&str_param("sublayer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_delete_paint_sublayer" => core
            .scene3d_delete_paint_sublayer(&str_param("sublayer_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_export_paint_sublayer_png" => core
            .scene3d_export_paint_sublayer_png(&str_param("sublayer_id"), &str_param("path"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_import_paint_sublayer_png" => core
            .scene3d_import_paint_sublayer_png(&str_param("path"))
            .map(|id| json!({ "ok": true, "sublayer_id": id })),
        "misarin.scene3d_set_paint_sublayer_locked" => core
            .scene3d_set_paint_sublayer_locked(
                &str_param("sublayer_id"),
                bool_param("locked", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_face_mixer" => core
            .scene3d_set_face_mixer(
                f64_param("realistic", 0.0),
                f64_param("manga_soft", 0.0),
                f64_param("manga_hard", 0.0),
                f64_param("anime_soft", 0.0),
                f64_param("anime_hard", 0.0),
                f64_param("toon_soft", 0.0),
                f64_param("tough", 0.0),
                f64_param("chibi", 0.0),
                bool_param("limit_face_mixer", true),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_apply_style_preset" => core
            .scene3d_apply_style_preset(&str_param("preset_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_reset_face_mixer" => core
            .scene3d_reset_face_mixer()
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_select_feature_part" => {
            core.scene3d_select_feature_part(&str_param("part"), &str_param("side"));
            Ok(json!({ "ok": true }))
        }
        "misarin.scene3d_set_facial_feature" => core
            .scene3d_set_facial_feature(
                &str_param("part"),
                &str_param("side"),
                &str_param("param"),
                f64_param("value", 0.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_reset_facial_feature" => core
            .scene3d_reset_facial_feature(&str_param("part"), &str_param("side"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_head_scale_xyz" => core
            .scene3d_set_head_scale_xyz(
                f64_param("sx", 1.0),
                f64_param("sy", 1.0),
                f64_param("sz", 1.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_head_direction" => core
            .scene3d_set_head_direction(
                f64_param("tilt", 0.0),
                f64_param("angle", 0.0),
                f64_param("side_tilt", 0.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_shading_mode_name" => core
            .scene3d_set_shading_mode_name(&str_param("mode"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_stylized_params" => core
            .scene3d_set_stylized_params(
                f64_param("notan_threshold", 0.35),
                f64_param("line_width", 1.5),
                f64_param("line_threshold_deg", 12.0),
                bool_param("line_shade", false),
                i64_param("toon_steps", 2),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_manga_perspective" => core
            .scene3d_set_manga_perspective(
                f64_param("strength", 0.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_key_light" => core
            .scene3d_set_key_light(
                bool_param("enabled", true),
                &str_param("color_hex"),
                f64_param("intensity", 1.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_fill_light" => core
            .scene3d_set_fill_light(
                bool_param("enabled", false),
                f64_param("azimuth_deg", -55.0),
                f64_param("elevation_deg", 12.0),
                &str_param("color_hex"),
                f64_param("intensity", 0.45),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_shadows" => core
            .scene3d_set_shadows(
                bool_param("enabled", false),
                f64_param("softness", 1.0),
                f64_param("strength", 0.65),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_material" => core
            .scene3d_set_material(
                &str_param("base_color_hex"),
                f64_param("opacity", 1.0),
                f64_param("roughness", 0.55),
                f64_param("metallic", 0.0),
                &str_param("glow_color_hex"),
                f64_param("glow_strength", 0.0),
                f64_param("ao_strength", 1.0),
                f64_param("normal_strength", 1.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_guide_options" => core
            .scene3d_set_guide_options(
                bool_param("show_center_line", true),
                bool_param("show_plane_break", true),
                bool_param("show_neck_planes", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_save_template" => core
            .scene3d_save_template(&str_param("name"))
            .map(|id| json!({ "ok": true, "template_id": id })),
        "misarin.scene3d_list_templates" => {
            let list = core.scene3d_list_templates();
            Ok(json!({ "ok": true, "count": list.len() }))
        }
        "misarin.scene3d_load_template" => core
            .scene3d_load_template(
                &str_param("template_id"),
                bool_param("insert_as_new_layer", true),
            )
            .map(|id| json!({ "ok": true, "layer_id": id })),
        "misarin.scene3d_delete_template" => core
            .scene3d_delete_template(&str_param("template_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_quad_view_open" => core
            .scene3d_set_quad_view_open(bool_param("open", true))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_refresh_quad_view" => core
            .scene3d_refresh_quad_view()
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_quad_view_orbit" => core
            .scene3d_quad_view_orbit(
                &str_param("pane"),
                f64_param("dx", 0.0),
                f64_param("dy", 0.0),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_gizmo_mode" => {
            core.scene3d_set_gizmo_mode(&str_param("mode"));
            Ok(json!({ "ok": true }))
        }
        "misarin.scene3d_attach_body_figure" => core
            .scene3d_attach_body_figure(
                bool_param("hide_figure_head", true),
                &str_param("custom_glb_path"),
            )
            .map(|id| json!({ "ok": true, "node_id": id })),
        "misarin.scene3d_detach_body_figure" => core
            .scene3d_detach_body_figure()
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_show_parent_figure_head" => core
            .scene3d_set_show_parent_figure_head(bool_param("show", false))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_add_attachment_glb" => core
            .scene3d_add_attachment_glb(
                &str_param("path"),
                &str_param("name"),
                &str_param("anchor"),
            )
            .map(|id| json!({ "ok": true, "node_id": id })),
        "misarin.scene3d_update_attachment_transform" => core
            .scene3d_update_attachment_transform(
                &str_param("node_id"),
                f64_param("tx", 0.0),
                f64_param("ty", 0.0),
                f64_param("tz", 0.0),
                f64_param("rx", 0.0),
                f64_param("ry", 0.0),
                f64_param("rz", 0.0),
                f64_param("sx", 1.0),
                f64_param("sy", 1.0),
                f64_param("sz", 1.0),
                bool_param("commit", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_set_attachment_visible" => core
            .scene3d_set_attachment_visible(
                &str_param("node_id"),
                bool_param("visible", true),
            )
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_remove_attachment" => core
            .scene3d_remove_attachment(&str_param("node_id"))
            .map(|()| json!({ "ok": true })),
        "misarin.scene3d_convert_lt" => core
            .scene3d_convert_lt(
                f64_param("edge_threshold", 0.28),
                f64_param("normal_threshold", 0.35),
                f64_param("line_width", 1.5),
                bool_param("extract_vector_lines", true),
                bool_param("extract_tone", true),
                i64_param("tone_levels", 3),
                f64_param("tone_lpi", 60.0),
                f64_param("tone_angle_deg", 45.0),
                &str_param("tone_dot_style"),
            )
            .map(|(line_id, tone_id)| {
                json!({ "ok": true, "line_layer_id": line_id, "tone_layer_id": tone_id })
            }),
        "misarin.select_tool" => {
            if let Some(tool) = match str_param("tool").trim().to_ascii_lowercase().as_str() {
                "bucket" => Some(misa_rin_protocol::misarin::CanvasTool::Bucket),
                "pen" => Some(misa_rin_protocol::misarin::CanvasTool::Pen),
                "eraser" => Some(misa_rin_protocol::misarin::CanvasTool::Eraser),
                _ => None,
            } {
                core.cancel_bucket_drag_session();
                core.active_tool = tool;
            }
            Ok(json!({ "ok": true }))
        }
        "misarin.set_bucket_texture" => {
            let next = match str_param("texture").trim().to_ascii_lowercase().as_str() {
                "screentone" => {
                    misa_rin_formats::preferences::BucketTexturePreference::Screentone
                }
                "manga_grid" | "mangagrid" => {
                    misa_rin_formats::preferences::BucketTexturePreference::MangaGrid
                }
                "plaid" => misa_rin_formats::preferences::BucketTexturePreference::Plaid,
                _ => misa_rin_formats::preferences::BucketTexturePreference::Solid,
            };
            if next != misa_rin_formats::preferences::BucketTexturePreference::Plaid
                || core.bucket_plaid_available()
            {
                core.prefs.bucket_texture = next;
                core.refresh_bucket_texture_preview();
                core.save_preferences_best_effort();
            }
            Ok(json!({ "ok": true }))
        }
        "misarin.set_bucket_plaid_preset" => {
            let pid = str_param("preset_id");
            if let Some(found_id) = core
                .find_bucket_plaid_preset(&pid)
                .map(|p| p.id.clone())
            {
                core.prefs.bucket_plaid_preset_id = found_id;
                core.refresh_bucket_plaid_active_preview();
                core.save_preferences_best_effort();
            }
            Ok(json!({ "ok": true }))
        }
        "misarin.open_bucket_plaid_editor" => {
            let pid = str_param("preset_id");
            core.open_bucket_plaid_editor_for(&pid);
            Ok(json!({ "ok": true }))
        }
        "misarin.close_bucket_plaid_editor" => {
            core.close_bucket_plaid_editor();
            Ok(json!({ "ok": true }))
        }
        other => Err(format!("unsupported in-process test CLI target: {other}")),
    };
    core.sync_thumbnail_refresh_if_needed();
    core.bridge_mutated = true;
    out.map_err(|msg| bern::script::CliError::new("command_failed", msg))
}
