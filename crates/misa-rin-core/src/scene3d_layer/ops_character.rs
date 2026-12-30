use misa_rin_creative::{Scene3dFaceMixer, Scene3dRenderParams};

use super::codec::{
    apply_facial_feature_param, feature_part_from_str, feature_side_from_str, hex_to_rgb_f32,
    shading_mode_from_name,
};

impl crate::core_state::CoreState {
    /// 通用 V2 参数修改辅助（支持 `commit = false` 实时交互预览 + `commit = true` 完整 G-Buffer 与单条 Undo）。
    fn mutate_active_scene3d_params_live<F>(
        &mut self,
        commit: bool,
        mutate: F,
    ) -> Result<(), String>
    where
        F: FnOnce(&mut Scene3dRenderParams) -> Result<bool, String>,
    {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;

        if !commit {
            let need_capture = self
                .scene3d_preview_initial_meta
                .as_ref()
                .is_none_or(|(id, _)| id != &layer_id);
            if need_capture {
                if let Some(meta) = self
                    .active_doc()
                    .layer_index(&layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .map(|s| s.meta_snapshot())
                {
                    self.scene3d_preview_initial_meta = Some((layer_id.clone(), meta));
                }
            }
            let changed = {
                let doc = self.active_doc_mut();
                let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
                let s3d = doc.layers[idx]
                    .scene_3d
                    .as_deref_mut()
                    .ok_or("图层不是 3D 图层")?;
                mutate(&mut s3d.params)?
            };
            if changed {
                self.active_doc_mut()
                    .rerender_3d_layer_interactive(&layer_id, false);
                self.maybe_refresh_scene3d_quad_view();
            }
            return Ok(());
        }

        let before = self
            .scene3d_preview_initial_meta
            .take()
            .filter(|(id, _)| id == &layer_id)
            .map(|(_, m)| m)
            .or_else(|| {
                self.active_doc()
                    .layer_index(&layer_id)
                    .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
                    .map(|s| s.meta_snapshot())
            })
            .ok_or("未找到 3D 图层")?;

        let (mutated_now, changed_vs_before, need_gbuffer) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let mutated_now = mutate(&mut s3d.params)?;
            let changed_vs_before = s3d.params != before.params;
            let need_gbuffer = s3d
                .gbuffer
                .as_ref()
                .is_none_or(|g| g.surface.primitives.is_empty());
            (mutated_now, changed_vs_before, need_gbuffer)
        };

        if changed_vs_before || mutated_now || need_gbuffer {
            self.active_doc_mut()
                .rerender_3d_layer_full(&layer_id, changed_vs_before);
            if changed_vs_before {
                self.active_doc_mut()
                    .push_scene3d_meta_undo(layer_id, before, history_limit);
                self.schedule_thumbnail_refresh();
            }
            self.maybe_refresh_scene3d_quad_view();
        }
        Ok(())
    }

    // ========================================================================
    // V2: Face Mixer（9 风格 + 限幅）
    // ========================================================================

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_set_face_mixer(
        &mut self,
        realistic: f64,
        manga_soft: f64,
        manga_hard: f64,
        anime_soft: f64,
        anime_hard: f64,
        toon_soft: f64,
        tough: f64,
        chibi: f64,
        limit_face_mixer: bool,
        commit: bool,
    ) -> Result<(), String> {
        let next = Scene3dFaceMixer {
            realistic: if realistic.is_finite() {
                realistic.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            manga_soft: if manga_soft.is_finite() {
                manga_soft.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            manga_hard: if manga_hard.is_finite() {
                manga_hard.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            anime_soft: if anime_soft.is_finite() {
                anime_soft.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            anime_hard: if anime_hard.is_finite() {
                anime_hard.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            toon_soft: if toon_soft.is_finite() {
                toon_soft.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            tough: if tough.is_finite() {
                tough.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            chibi: if chibi.is_finite() {
                chibi.clamp(0.0, 1.5) as f32
            } else {
                0.0
            },
            limit_face_mixer,
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            if p.face_mixer == next {
                Ok(false)
            } else {
                p.face_mixer = next;
                Ok(true)
            }
        })
    }

    pub fn scene3d_apply_style_preset(&mut self, preset_id: &str) -> Result<(), String> {
        let pid = preset_id.trim().to_string();
        self.mutate_active_scene3d_params_live(true, |p| {
            let mut next = p.face_mixer;
            next.set_preset(&pid);
            if p.face_mixer == next {
                Ok(false)
            } else {
                p.face_mixer = next;
                Ok(true)
            }
        })
    }

    pub fn scene3d_reset_face_mixer(&mut self) -> Result<(), String> {
        self.mutate_active_scene3d_params_live(true, |p| {
            let mut next = p.face_mixer;
            next.reset();
            if p.face_mixer == next {
                Ok(false)
            } else {
                p.face_mixer = next;
                Ok(true)
            }
        })
    }

    // ========================================================================
    // V2: 7 部位五官精细调节与独立头颈转向
    // ========================================================================

    pub fn scene3d_select_feature_part(&mut self, part: &str, side: &str) {
        self.scene3d_selected_feature_part = feature_part_from_str(part);
        if !side.trim().is_empty() {
            self.scene3d_selected_feature_side = feature_side_from_str(side);
        }
    }

    pub fn scene3d_set_facial_feature(
        &mut self,
        part: &str,
        side: &str,
        param: &str,
        value: f64,
        commit: bool,
    ) -> Result<(), String> {
        let p_enum = if part.trim().is_empty() {
            self.scene3d_selected_feature_part
        } else {
            let pe = feature_part_from_str(part);
            self.scene3d_selected_feature_part = pe;
            pe
        };
        let s_enum = if side.trim().is_empty() {
            self.scene3d_selected_feature_side
        } else {
            let se = feature_side_from_str(side);
            self.scene3d_selected_feature_side = se;
            se
        };
        let param_owned = param.to_string();
        self.mutate_active_scene3d_params_live(commit, |p| {
            apply_facial_feature_param(
                &mut p.facial_features,
                p_enum,
                s_enum,
                &param_owned,
                value as f32,
            )
        })
    }

    pub fn scene3d_reset_facial_feature(&mut self, part: &str, side: &str) -> Result<(), String> {
        let trimmed = part.trim().to_ascii_lowercase();
        let s_enum = if side.trim().is_empty() {
            self.scene3d_selected_feature_side
        } else {
            feature_side_from_str(side)
        };
        let selected_part = self.scene3d_selected_feature_part;
        self.mutate_active_scene3d_params_live(true, |p| {
            let before = p.facial_features;
            if trimmed == "all" {
                p.facial_features.reset_all();
            } else {
                let p_enum = if trimmed.is_empty() {
                    selected_part
                } else {
                    feature_part_from_str(&trimmed)
                };
                p.facial_features.reset_part(p_enum, s_enum);
            }
            Ok(p.facial_features != before)
        })
    }

    pub fn scene3d_set_head_scale_xyz(
        &mut self,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), String> {
        let target = [
            if sx.is_finite() {
                sx.clamp(0.4, 2.2) as f32
            } else {
                1.0
            },
            if sy.is_finite() {
                sy.clamp(0.4, 2.2) as f32
            } else {
                1.0
            },
            if sz.is_finite() {
                sz.clamp(0.4, 2.2) as f32
            } else {
                1.0
            },
        ];
        self.mutate_active_scene3d_params_live(commit, |p| {
            if p.facial_features.head.scale_xyz == target {
                Ok(false)
            } else {
                p.facial_features.head.scale_xyz = target;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_head_direction(
        &mut self,
        tilt: f64,
        angle: f64,
        side_tilt: f64,
        commit: bool,
    ) -> Result<(), String> {
        let t = if tilt.is_finite() {
            tilt.clamp(-45.0, 45.0) as f32
        } else {
            0.0
        };
        let a = if angle.is_finite() {
            angle.clamp(-70.0, 70.0) as f32
        } else {
            0.0
        };
        let s = if side_tilt.is_finite() {
            side_tilt.clamp(-40.0, 40.0) as f32
        } else {
            0.0
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            let d = &mut p.facial_features.direction;
            if (d.tilt_deg - t).abs() <= 1e-4
                && (d.angle_deg - a).abs() <= 1e-4
                && (d.side_tilt_deg - s).abs() <= 1e-4
            {
                Ok(false)
            } else {
                d.tilt_deg = t;
                d.angle_deg = a;
                d.side_tilt_deg = s;
                Ok(true)
            }
        })
    }

    // ========================================================================
    // V2: 着色器名称、漫画透视、双光源、自阴影、PBR 材质与参考线细分
    // ========================================================================

    pub fn scene3d_set_shading_mode_name(&mut self, mode: &str) -> Result<(), String> {
        let target =
            shading_mode_from_name(mode).ok_or_else(|| format!("未知的 3D 着色模式: {mode}"))?;
        self.mutate_active_scene3d_params_live(true, |p| {
            if p.shading_mode == target {
                Ok(false)
            } else {
                p.shading_mode = target;
                Ok(true)
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_set_stylized_params(
        &mut self,
        notan_threshold: f64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
        toon_steps: i64,
        commit: bool,
    ) -> Result<(), String> {
        let nt = if notan_threshold.is_finite() {
            Some(notan_threshold.clamp(0.05, 0.95) as f32)
        } else {
            None
        };
        let lw = if line_width.is_finite() {
            Some(line_width.clamp(0.5, 4.0) as f32)
        } else {
            None
        };
        let lt = if line_threshold_deg.is_finite() {
            Some(line_threshold_deg.clamp(2.0, 45.0) as f32)
        } else {
            None
        };
        let ts = toon_steps.clamp(2, 3) as u8;
        self.mutate_active_scene3d_params_live(commit, |p| {
            let next_nt = nt.unwrap_or(p.notan_threshold);
            let next_lw = lw.unwrap_or(p.line_width);
            let next_lt = lt.unwrap_or(p.line_threshold_deg);
            if (p.notan_threshold - next_nt).abs() <= 1e-4
                && (p.line_width - next_lw).abs() <= 1e-4
                && (p.line_threshold_deg - next_lt).abs() <= 1e-4
                && p.line_shade == line_shade
                && p.toon_steps == ts
            {
                Ok(false)
            } else {
                p.notan_threshold = next_nt;
                p.line_width = next_lw;
                p.line_threshold_deg = next_lt;
                p.line_shade = line_shade;
                p.toon_steps = ts;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_manga_perspective(
        &mut self,
        strength: f64,
        commit: bool,
    ) -> Result<(), String> {
        let s = if strength.is_finite() {
            strength.clamp(0.0, 1.0) as f32
        } else {
            return Ok(());
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            if (p.camera.manga_perspective - s).abs() <= 1e-4 {
                Ok(false)
            } else {
                p.camera.manga_perspective = s;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_key_light(
        &mut self,
        enabled: bool,
        color_hex: &str,
        intensity: f64,
        commit: bool,
    ) -> Result<(), String> {
        let color = hex_to_rgb_f32(color_hex);
        let inten = if intensity.is_finite() {
            intensity.clamp(0.0, 4.0) as f32
        } else {
            1.0
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            let new_color = color.unwrap_or(p.key_light_color);
            if p.key_light_enabled == enabled
                && p.key_light_color == new_color
                && (p.key_light_intensity - inten).abs() <= 1e-4
            {
                Ok(false)
            } else {
                p.key_light_enabled = enabled;
                p.key_light_color = new_color;
                p.key_light_intensity = inten;
                Ok(true)
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_set_fill_light(
        &mut self,
        enabled: bool,
        azimuth_deg: f64,
        elevation_deg: f64,
        color_hex: &str,
        intensity: f64,
        commit: bool,
    ) -> Result<(), String> {
        let az = if azimuth_deg.is_finite() {
            azimuth_deg.clamp(-360.0, 360.0) as f32
        } else {
            -55.0
        };
        let el = if elevation_deg.is_finite() {
            elevation_deg.clamp(-89.0, 89.0) as f32
        } else {
            12.0
        };
        let color = hex_to_rgb_f32(color_hex);
        let inten = if intensity.is_finite() {
            intensity.clamp(0.0, 4.0) as f32
        } else {
            0.45
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            let new_color = color.unwrap_or(p.fill_light_color);
            if p.fill_light_enabled == enabled
                && (p.fill_light_azimuth_deg - az).abs() <= 1e-4
                && (p.fill_light_elevation_deg - el).abs() <= 1e-4
                && p.fill_light_color == new_color
                && (p.fill_light_intensity - inten).abs() <= 1e-4
            {
                Ok(false)
            } else {
                p.fill_light_enabled = enabled;
                p.fill_light_azimuth_deg = az;
                p.fill_light_elevation_deg = el;
                p.fill_light_color = new_color;
                p.fill_light_intensity = inten;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_shadows(
        &mut self,
        enabled: bool,
        softness: f64,
        strength: f64,
        commit: bool,
    ) -> Result<(), String> {
        let soft = if softness.is_finite() {
            softness.clamp(0.0, 3.0) as f32
        } else {
            1.0
        };
        let strn = if strength.is_finite() {
            strength.clamp(0.0, 1.0) as f32
        } else {
            0.65
        };
        self.mutate_active_scene3d_params_live(commit, |p| {
            if p.cast_shadows == enabled
                && (p.shadow_softness - soft).abs() <= 1e-4
                && (p.shadow_strength - strn).abs() <= 1e-4
            {
                Ok(false)
            } else {
                p.cast_shadows = enabled;
                p.shadow_softness = soft;
                p.shadow_strength = strn;
                Ok(true)
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_set_material(
        &mut self,
        base_color_hex: &str,
        opacity: f64,
        roughness: f64,
        metallic: f64,
        glow_color_hex: &str,
        glow_strength: f64,
        ao_strength: f64,
        normal_strength: f64,
        commit: bool,
    ) -> Result<(), String> {
        let base_c = hex_to_rgb_f32(base_color_hex);
        let glow_c = hex_to_rgb_f32(glow_color_hex);
        self.mutate_active_scene3d_params_live(commit, |p| {
            let mut m = p.material;
            if let Some(bc) = base_c {
                m.base_color = bc;
            }
            if opacity.is_finite() {
                m.opacity = opacity.clamp(0.0, 1.0) as f32;
            }
            if roughness.is_finite() {
                m.roughness = roughness.clamp(0.04, 1.0) as f32;
            }
            if metallic.is_finite() {
                m.metallic = metallic.clamp(0.0, 1.0) as f32;
            }
            if let Some(gc) = glow_c {
                m.glow_color = gc;
            }
            if glow_strength.is_finite() {
                m.glow_strength = glow_strength.clamp(0.0, 4.0) as f32;
            }
            if ao_strength.is_finite() {
                m.ao_strength = ao_strength.clamp(0.0, 2.0) as f32;
            }
            if normal_strength.is_finite() {
                m.normal_strength = normal_strength.clamp(0.0, 2.0) as f32;
            }
            if p.material == m {
                Ok(false)
            } else {
                p.material = m;
                Ok(true)
            }
        })
    }

    pub fn scene3d_set_guide_options(
        &mut self,
        show_center_line: bool,
        show_plane_break: bool,
        show_neck_planes: bool,
    ) -> Result<(), String> {
        self.mutate_active_scene3d_params_live(true, |p| {
            if p.guide_show_center_line == show_center_line
                && p.guide_show_plane_break == show_plane_break
                && p.guide_show_neck_planes == show_neck_planes
            {
                Ok(false)
            } else {
                p.guide_show_center_line = show_center_line;
                p.guide_show_plane_break = show_plane_break;
                p.guide_show_neck_planes = show_neck_planes;
                Ok(true)
            }
        })
    }

    // ========================================================================
    // V2: 角色模板库（保存 / 列表 / 加载+锁定底绘 / 删除）
    // ========================================================================


}
