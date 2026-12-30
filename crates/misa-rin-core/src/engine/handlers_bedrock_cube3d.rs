//! Bedrock 3D reference/bake and Cube3D workspace command handlers.

use crate::core_state::make_layer_from_rgba;
use crate::cube3d_host::{Cube3dHost, apply_face_slot, default_cube_object, get_face_slot};
use crate::file_io;
use bern::CommandError;
use misa_rin_formats::rin::generate_project_id;
use misa_rin_protocol::misarin::{
    BakeAtmosphere, BakeGroundMaterial, BakePreset, BakeQuality, BakeResolution, BedrockBakeState,
    BedrockModelKind, BedrockViewMode, CubeExportFormat, CubeMaterialFace, CubeMaterialMode,
    CubeMaterialSlotState, CubeOverlayKind, CubeTextObjectState, DialogKind,
};
use std::path::PathBuf;

use super::MisaRinEngine;

impl MisaRinEngine {
    // =========================================================================
    // Minecraft Bedrock 3D Reference Model & Offline Bake (100% Non-Blocking Async)
    // =========================================================================

    pub(super) fn cmd_select_bedrock_model(
        &mut self,
        kind: BedrockModelKind,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.model_kind = kind.clone();
            core.bedrock_state.model_name = core.bedrock_host.model_display_name(kind.clone());
            if kind != BedrockModelKind::Custom {
                core.bedrock_bake_custom_mesh = None;
            }
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_import_bedrock_model_json(
        &mut self,
        path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let json_text = file_io::read_string(&path)?;
            #[cfg(not(target_family = "wasm"))]
            let source_path = if file_io::is_url_target(&path) {
                bern::files::file_path(&path)
            } else {
                Some(PathBuf::from(&path))
            };
            #[cfg(target_family = "wasm")]
            let source_path: Option<PathBuf> = None;

            let (name, mesh) = core
                .bedrock_host
                .parse_custom_model_json_with_path(&json_text, source_path.as_deref())
                .map_err(|e| CommandError::new("bedrock_import_failed", e))?;
            let _ = core
                .bedrock_host
                .import_custom_model_json_with_path(&json_text, source_path.as_deref());
            core.bedrock_state.model_kind = BedrockModelKind::Custom;
            core.bedrock_state.model_name = name;
            core.bedrock_bake_custom_mesh = Some(mesh);
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_select_bedrock_animation(
        &mut self,
        animation_name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.active_animation = animation_name;
            core.bedrock_state.anim_time_sec = 0.0;
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bedrock_playback(
        &mut self,
        playing: bool,
        time_sec: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.playing = playing;
            core.bedrock_state.anim_time_sec = time_sec.max(0.0);
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_step_bedrock_animation(
        &mut self,
        delta_sec: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let delta = if delta_sec.is_finite() {
                delta_sec
            } else {
                0.0
            };
            core.bedrock_state.anim_time_sec = (core.bedrock_state.anim_time_sec + delta).max(0.0);

            let playing_cards: Vec<String> = core
                .bedrock_scenes
                .iter_mut()
                .filter(|(_, s)| s.playing && !s.animation_name.trim().is_empty())
                .map(|(id, s)| {
                    s.anim_time_sec = (s.anim_time_sec + delta).max(0.0);
                    id.clone()
                })
                .collect();
            for cid in playing_cards {
                core.schedule_bedrock_card_render(&cid);
            }
            if core.active_dialog == DialogKind::BedrockActions
                && !core
                    .bedrock_actions_state
                    .selected_animation
                    .trim()
                    .is_empty()
            {
                core.bedrock_actions_anim_time_sec =
                    (core.bedrock_actions_anim_time_sec + delta).max(0.0);
                core.schedule_bedrock_actions_render();
            }
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bedrock_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.yaw_deg = yaw_deg;
            core.bedrock_state.pitch_deg = pitch_deg.clamp(-89.0, 89.0);
            core.bedrock_state.zoom = zoom.clamp(0.35, 6.0);
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_set_bedrock_view_mode(
        &mut self,
        mode: BedrockViewMode,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.bedrock_state.view_mode = mode.clone();
            core.bedrock_state.bake.view_mode = mode;
            core.schedule_bedrock_camera_render();
            if core.active_dialog == DialogKind::BedrockBake {
                core.schedule_bedrock_bake_preview();
            }
            Ok(())
        })
    }

    pub(super) fn cmd_update_bedrock_bake_options(
        &mut self,
        bake: BedrockBakeState,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let last_url = core.bedrock_state.bake.last_baked_url.clone();
            let last_path = core.bedrock_state.bake.last_export_path.clone();
            let card_id = core.bedrock_state.bake.card_id.clone();
            let viewport_id = if bake.viewport_id.trim().is_empty() {
                core.bedrock_state.bake.viewport_id.clone()
            } else {
                bake.viewport_id.clone()
            };
            let vp_rev = core.bedrock_state.bake.viewport_revision;
            core.bedrock_state.bake = bake;
            core.bedrock_state.bake.custom_width =
                core.bedrock_state.bake.custom_width.clamp(64, 8192);
            core.bedrock_state.bake.custom_height =
                core.bedrock_state.bake.custom_height.clamp(64, 8192);
            core.bedrock_state.bake.last_baked_url = last_url;
            core.bedrock_state.bake.last_export_path = last_path;
            if core.bedrock_state.bake.card_id.trim().is_empty() {
                core.bedrock_state.bake.card_id = card_id;
            }
            core.bedrock_state.bake.viewport_id = viewport_id;
            core.bedrock_state.bake.viewport_revision = vp_rev;
            core.schedule_bedrock_bake_preview();
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_set_bedrock_bake_params(
        &mut self,
        preset: BakePreset,
        time_hours: f64,
        animate_time: bool,
        show_clouds: bool,
        show_sky: bool,
        show_ground: bool,
        transparent_bg: bool,
        brightness: f64,
        contrast: f64,
        resolution: BakeResolution,
        custom_width: i64,
        custom_height: i64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let b = &mut core.bedrock_state.bake;
            b.preset = preset;
            b.time_hours = time_hours.rem_euclid(24.0);
            b.animate_time = animate_time;
            b.show_clouds = show_clouds;
            b.show_sky = show_sky;
            b.show_ground = show_ground;
            b.transparent_bg = transparent_bg;
            b.brightness = brightness.clamp(0.5, 2.0);
            b.contrast = contrast.clamp(0.0, 2.0);
            b.resolution = resolution;
            b.custom_width = custom_width.clamp(64, 8192);
            b.custom_height = custom_height.clamp(64, 8192);
            core.schedule_bedrock_bake_preview();
            Ok(())
        })
    }

    pub(super) fn cmd_render_bedrock_bake_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.schedule_bedrock_bake_preview();
            core.status_notice = "正在后台刷新 Bedrock 烘焙预览…".to_string();
            Ok(())
        })
    }

    pub(super) fn cmd_export_bedrock_bake_png(
        &mut self,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.schedule_bedrock_bake_export_png(output_path)
                .map_err(|e| CommandError::new("bedrock_bake_failed", e))
        })
    }

    pub(super) fn cmd_apply_bedrock_bake_atmosphere(
        &mut self,
        atmosphere: BakeAtmosphere,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.apply_bedrock_bake_atmosphere(atmosphere);
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_set_bedrock_bake_studio_params(
        &mut self,
        ground_material: BakeGroundMaterial,
        quality: BakeQuality,
        sun_azimuth_deg: f64,
        cloud_coverage: f64,
        atmosphere_density: f64,
        surface_roughness: f64,
        surface_clearcoat: f64,
        surface_metallic: f64,
        edge_bevel: f64,
        bloom_strength: f64,
        fov_deg: f64,
        dof_aperture: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.set_bedrock_bake_studio_params(
                ground_material,
                quality,
                sun_azimuth_deg,
                cloud_coverage,
                atmosphere_density,
                surface_roughness,
                surface_clearcoat,
                surface_metallic,
                edge_bevel,
                bloom_strength,
                fov_deg,
                dof_aperture,
            );
            Ok(())
        })
    }

    // =========================================================================
    // Cube 3D Art Text Generator
    // =========================================================================

    pub(super) fn cmd_cube3d_add_object(&mut self, content: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let id = format!("obj_{}", generate_project_id());
            let text = if content.trim().is_empty() {
                "Text".to_string()
            } else {
                content
            };
            let resolved_font = core
                .cube3d_host
                .resolve_font_for_text(&core.cube3d_state.global_font_id, &text);
            if Cube3dHost::is_ascii_only_font(&core.cube3d_state.global_font_id)
                && resolved_font != core.cube3d_state.global_font_id
            {
                core.cube3d_state.global_font_id = resolved_font.clone();
            }
            let mut obj = default_cube_object(&id, &text, &resolved_font);
            if let Some(preset) = core
                .cube3d_host
                .get_material_preset(&core.cube3d_state.selected_material_preset)
            {
                preset.apply_to_object(&mut obj);
            }
            obj.y = -(core.cube3d_state.objects.len() as f64) * 1.1;
            core.cube3d_state.objects.push(obj);
            core.cube3d_state.selected_object_id = id;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_remove_object(
        &mut self,
        object_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if core.cube3d_state.objects.len() <= 1 {
                return Err(CommandError::new(
                    "cannot_remove",
                    "至少保留一个 3D 文本对象",
                ));
            }
            core.cube3d_state.objects.retain(|o| o.id != object_id);
            if core.cube3d_state.selected_object_id == object_id {
                core.cube3d_state.selected_object_id = core.cube3d_state.objects[0].id.clone();
            }
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_select_object(
        &mut self,
        object_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            if !core.cube3d_state.objects.iter().any(|o| o.id == object_id) {
                return Err(CommandError::new("not_found", "未找到 3D 文本对象"));
            }
            core.cube3d_state.selected_object_id = object_id;
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_update_object(
        &mut self,
        mut object: CubeTextObjectState,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let resolved_font = core
                .cube3d_host
                .resolve_font_for_text(&object.font_id, &object.content);
            if resolved_font != object.font_id {
                object.font_id = resolved_font.clone();
                if Cube3dHost::is_ascii_only_font(&core.cube3d_state.global_font_id) {
                    core.cube3d_state.global_font_id = resolved_font;
                }
            }
            let slot = core
                .cube3d_state
                .objects
                .iter_mut()
                .find(|o| o.id == object.id)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            *slot = object;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_update_material_face(
        &mut self,
        object_id: String,
        face: CubeMaterialFace,
        slot: CubeMaterialSlotState,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let obj = core
                .cube3d_state
                .objects
                .iter_mut()
                .find(|o| o.id == object_id)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            apply_face_slot(obj, face, slot);
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_active_text_font(
        &mut self,
        content: String,
        font_id: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let current_font = if font_id.trim().is_empty() {
                core.cube3d_state
                    .objects
                    .get(idx)
                    .map(|o| o.font_id.clone())
                    .unwrap_or_else(|| core.cube3d_state.global_font_id.clone())
            } else {
                font_id.clone()
            };
            let resolved_font = core
                .cube3d_host
                .resolve_font_for_text(&current_font, &content);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            obj.content = content;
            if !resolved_font.trim().is_empty() {
                obj.font_id = resolved_font.clone();
                if !font_id.trim().is_empty()
                    || Cube3dHost::is_ascii_only_font(&core.cube3d_state.global_font_id)
                {
                    core.cube3d_state.global_font_id = resolved_font;
                }
            }
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_active_geometry(
        &mut self,
        size: f64,
        depth: f64,
        outline_width: f64,
        letter_spacing: f64,
        spacing_width: f64,
        overlay: CubeOverlayKind,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            obj.size = size.clamp(0.1, 10.0);
            obj.depth = depth.clamp(0.05, 5.0);
            obj.outline_width = outline_width.clamp(0.0, 1.0);
            obj.letter_spacing = letter_spacing.clamp(-0.5, 2.0);
            obj.spacing_width = spacing_width.clamp(0.1, 3.0);
            obj.overlay = overlay;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_active_transform(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        rot_x: f64,
        rot_y: f64,
        rot_z: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            obj.x = x.clamp(-50.0, 50.0);
            obj.y = y.clamp(-50.0, 50.0);
            obj.z = z.clamp(-50.0, 50.0);
            obj.rot_x = rot_x.clamp(-180.0, 180.0);
            obj.rot_y = rot_y.clamp(-180.0, 180.0);
            obj.rot_z = rot_z.clamp(-180.0, 180.0);
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_select_material_face(
        &mut self,
        face: CubeMaterialFace,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.active_face = face.clone();
            if let Some(obj) = core
                .cube3d_state
                .objects
                .iter()
                .find(|o| o.id == core.cube3d_state.selected_object_id)
                .or_else(|| core.cube3d_state.objects.first())
            {
                core.cube3d_state.active_face_slot = get_face_slot(obj, &face);
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn cmd_cube3d_set_active_face_material(
        &mut self,
        face: CubeMaterialFace,
        mode: CubeMaterialMode,
        color_hex: String,
        gradient_start_hex: String,
        gradient_end_hex: String,
        repeat: f64,
        offset: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.active_face = face.clone();
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            let existing = get_face_slot(obj, &face);
            let next_slot = CubeMaterialSlotState {
                mode,
                color_hex,
                gradient_start_hex,
                gradient_end_hex,
                repeat: repeat.clamp(0.001, 16.0),
                repeat_y: existing.repeat_y.clamp(0.001, 16.0),
                offset: offset.clamp(-10.0, 10.0),
                offset_y: existing.offset_y.clamp(-10.0, 10.0),
                texture_path: existing.texture_path,
            };
            apply_face_slot(obj, face, next_slot.clone());
            core.cube3d_state.active_face_slot = next_slot;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_active_face_texture_uv(
        &mut self,
        repeat_x: f64,
        repeat_y: f64,
        offset_x: f64,
        offset_y: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let face = core.cube3d_state.active_face.clone();
            let sel = core.cube3d_state.selected_object_id.clone();
            let idx = core
                .cube3d_state
                .objects
                .iter()
                .position(|o| o.id == sel)
                .unwrap_or(0);
            let obj = core
                .cube3d_state
                .objects
                .get_mut(idx)
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 文本对象"))?;
            let mut slot = get_face_slot(obj, &face);
            slot.repeat = repeat_x.clamp(0.001, 16.0);
            slot.repeat_y = repeat_y.clamp(0.001, 16.0);
            slot.offset = offset_x.clamp(-10.0, 10.0);
            slot.offset_y = offset_y.clamp(-10.0, 10.0);
            apply_face_slot(obj, face, slot.clone());
            core.cube3d_state.active_face_slot = slot;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_apply_material_preset(
        &mut self,
        preset_name: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bundle = core
                .cube3d_host
                .get_material_preset(&preset_name)
                .cloned()
                .ok_or_else(|| CommandError::new("not_found", "未找到 3D 艺术字材质预设"))?;
            let sel = core.cube3d_state.selected_object_id.clone();
            if let Some(obj) = core.cube3d_state.objects.iter_mut().find(|o| o.id == sel) {
                bundle.apply_to_object(obj);
            }
            core.cube3d_state.selected_material_preset = preset_name;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.camera_yaw_deg = yaw_deg;
            core.cube3d_state.camera_pitch_deg = pitch_deg.clamp(-85.0, 85.0);
            core.cube3d_state.camera_zoom = zoom.clamp(0.25, 6.0);
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_set_export_flags(
        &mut self,
        transparent_bg: bool,
        ssaa_2x: bool,
        trim_transparent: bool,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.cube3d_state.transparent_bg = transparent_bg;
            core.cube3d_state.ssaa_2x = ssaa_2x;
            core.cube3d_state.trim_transparent = trim_transparent;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_convert_ttf_font(&mut self, path: String) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let bytes = if file_io::is_url_target(&path) {
                file_io::read_bytes(&path)?
            } else if let Some(resolved) = core.resolve_system_font_path(&path) {
                file_io::read_bytes(&resolved.to_string_lossy())?
            } else {
                file_io::read_bytes(&path)?
            };
            let font_id = core
                .cube3d_host
                .convert_ttf_bytes(bytes)
                .map_err(|e| CommandError::new("ttf_convert_failed", e))?;
            core.sync_cube3d_fonts();
            core.cube3d_state.global_font_id = font_id.clone();
            let sel = core.cube3d_state.selected_object_id.clone();
            if let Some(obj) = core.cube3d_state.objects.iter_mut().find(|o| o.id == sel) {
                obj.font_id = font_id;
            }
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_render_preview(&mut self) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            core.refresh_cube3d_preview()
                .map_err(|e| CommandError::new("cube3d_render_failed", e))
        })
    }

    pub(super) fn cmd_cube3d_insert_to_canvas_layer(&mut self) -> Result<(), CommandError> {
        self.with_core(true, |core| {
            let out_w = core.cube3d_state.output_width.clamp(64, 4096) as u32;
            let out_h = core.cube3d_state.output_height.clamp(64, 4096) as u32;
            let (rw, rh, rgba) = core
                .cube3d_host
                .render_rgba_sized(&core.cube3d_state, out_w, out_h, false)
                .map_err(|e| CommandError::new("cube3d_render_failed", e))?;
            let limit = core.prefs.history_limit as usize;
            let doc = core.active_doc_mut();
            doc.push_undo(limit);
            let layer = make_layer_from_rgba("3D 艺术字", &rgba, rw, rh, doc.width, doc.height);
            let id = layer.id.clone();
            doc.layers.push(layer);
            doc.selected_layer_id = id;
            doc.mark_changed(true);
            core.schedule_thumbnail_refresh();
            core.active_dialog = DialogKind::None;
            core.status_notice = format!("已将 3D 艺术字 ({rw}×{rh}) 插入画布图层");
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_export_file(
        &mut self,
        format: CubeExportFormat,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let ext = match format {
                CubeExportFormat::Png => "png",
                CubeExportFormat::Glb => "glb",
                CubeExportFormat::Gltf => "gltf",
                CubeExportFormat::Obj => "obj",
                CubeExportFormat::Stl => "stl",
            };
            core.cube3d_state.export_format = format.clone();
            core.cube3d_state.suggested_export_name = Cube3dHost::suggested_export_name(&format);
            let bytes = core
                .cube3d_host
                .export_bytes(&core.cube3d_state, format)
                .map_err(|e| CommandError::new("cube3d_export_failed", e))?;
            let target = file_io::normalize_download_ext(&output_path, ext);
            let display = file_io::write_bytes(&target, &bytes)?;
            core.status_notice = format!("已导出 3D 艺术字: {display}");
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_export_workspace_json(
        &mut self,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let text = Cube3dHost::export_workspace_json_string(&core.cube3d_state)
                .map_err(|e| CommandError::new("io_error", e))?;
            let target = file_io::normalize_download_ext(&output_path, "json");
            let display = file_io::write_bytes(&target, text.as_bytes())?;
            core.status_notice = format!("已导出 3D 工作区: {display}");
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_import_workspace_json(
        &mut self,
        input_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let text = file_io::read_string(&input_path)?;
            Cube3dHost::import_workspace_json_str(&text, &mut core.cube3d_state)
                .map_err(|e| CommandError::new("io_error", e))?;
            core.schedule_cube3d_render();
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_export_material_json(
        &mut self,
        output_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let sel = &core.cube3d_state.selected_object_id;
            let obj = core
                .cube3d_state
                .objects
                .iter()
                .find(|o| &o.id == sel)
                .or_else(|| core.cube3d_state.objects.first())
                .ok_or_else(|| CommandError::new("not_found", "没有 3D 文本对象"))?;
            let text = Cube3dHost::export_material_json_string(obj)
                .map_err(|e| CommandError::new("io_error", e))?;
            let target = file_io::normalize_download_ext(&output_path, "json");
            let display = file_io::write_bytes(&target, text.as_bytes())?;
            core.status_notice = format!("已导出 3D 材质: {display}");
            Ok(())
        })
    }

    pub(super) fn cmd_cube3d_import_material_json(
        &mut self,
        input_path: String,
    ) -> Result<(), CommandError> {
        self.with_core(false, |core| {
            let text = file_io::read_string(&input_path)?;
            let bundle = Cube3dHost::import_material_json_str(&text)
                .map_err(|e| CommandError::new("io_error", e))?;
            let sel = core.cube3d_state.selected_object_id.clone();
            if let Some(obj) = core.cube3d_state.objects.iter_mut().find(|o| o.id == sel) {
                bundle.apply_to_object(obj);
            }
            core.schedule_cube3d_render();
            Ok(())
        })
    }
}
