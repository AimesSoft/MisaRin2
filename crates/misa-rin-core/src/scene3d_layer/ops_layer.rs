use std::sync::Arc;

use misa_rin_creative::{
    Scene3dCamera, Scene3dRenderParams, default_scene3d_camera_presets,
};

use crate::plugin_manager::{ANIME_HEAD_MODEL, normalize_plugin_asset_rel, supports_scene3d_model};

use super::codec::{
    NormalizedMetaExtras, compute_sha256_hex, guide_mode_from_u8, load_or_cache_scene3d_asset,
    normalize_meta_json_bytes, shading_mode_from_u8,
};
use super::ops_attachments::apply_camera_scalars;
use super::{DEFAULT_SCENE3D_PAINT_RESOLUTION, Scene3dLayerState};

impl crate::core_state::CoreState {
    /// 尝试使用当前已安装的 `self.plugins` 解析指定文档中缺失资产的 3D 图层。
    pub fn resolve_scene3d_assets_in_doc(&mut self, doc_index: usize) -> usize {
        if doc_index >= self.documents.len() {
            return 0;
        }
        let plugins = &self.plugins;
        let doc = &mut self.documents[doc_index];
        doc.resolve_scene3d_assets(&mut |plugin_id, rel_path| {
            plugins.read_plugin_asset_bytes(plugin_id, rel_path)
        })
    }

    pub fn resolve_scene3d_assets_in_active_doc(&mut self) -> usize {
        let idx = self.active_doc_index;
        self.resolve_scene3d_assets_in_doc(idx)
    }

    /// 检查当前选中图层是否为缺失资产的 3D 图层；若是则弹出清晰提示并返回 `true`（拒绝修改）。
    pub(crate) fn guard_active_scene3d_missing(&mut self) -> bool {
        let Some((missing, plugin_id)) = self.active_doc().selected_layer().and_then(|l| {
            l.scene_3d
                .as_ref()
                .map(|s| (s.missing_asset, s.plugin_id.clone().unwrap_or_default()))
        }) else {
            return false;
        };
        if !missing {
            return false;
        }
        self.status_notice = if plugin_id.is_empty() {
            "当前 3D 图层资产缺失，已冻结为只读预览，无法绘制或调整视角".to_string()
        } else {
            format!(
                "当前 3D 图层依赖插件「{plugin_id}」资产缺失，已冻结为只读预览，请安装插件后再编辑"
            )
        };
        true
    }

    /// 检查当前选中 3D 图层的激活自绘子层是否处于锁定状态（`locked || base_locked`）。
    /// 若已锁定则设置状态栏提示并返回 `true`（拒绝笔刷/橡皮擦/涂抹/液化/油漆桶修改）。
    pub(crate) fn guard_active_scene3d_sublayer_locked(&mut self) -> bool {
        let locked_name = self.active_doc().selected_layer().and_then(|l| {
            let s3d = l.scene_3d.as_deref()?;
            let idx = s3d.active_sublayer_index()?;
            let sub = s3d.paint_layers.get(idx)?;
            if sub.locked || sub.base_locked {
                Some(sub.name.clone())
            } else {
                None
            }
        });
        if let Some(name) = locked_name {
            self.status_notice = format!("3D 自绘子层「{name}」已锁定，请切换或解锁子层后再绘制");
            true
        } else {
            false
        }
    }

    /// 获取当前选中且未锁定、未缺资产的 3D 图层 id。
    pub(super) fn require_editable_active_scene3d_layer(&self) -> Result<String, String> {
        let Some(layer) = self.active_doc().selected_layer() else {
            return Err("当前没有选中图层".to_string());
        };
        let Some(s3d) = layer.scene_3d.as_deref() else {
            return Err("当前选中图层不是 3D 图层".to_string());
        };
        if layer.locked {
            return Err("当前 3D 图层已锁定".to_string());
        }
        if s3d.missing_asset || s3d.asset.is_none() {
            let pid = s3d.plugin_id.as_deref().unwrap_or("");
            if pid.is_empty() {
                return Err("3D 图层资产缺失，处于只读冻结状态".to_string());
            }
            return Err(format!(
                "3D 图层依赖的插件「{pid}」未安装或资产缺失，处于只读冻结状态"
            ));
        }
        Ok(layer.id.clone())
    }

    /// 导入任意本地 `.glb` 文件成为通用 3D 图层（字节内嵌到 `.rin`）。
    pub fn import_glb_as_3d_layer(&mut self, path: &str) -> Result<String, String> {
        let bytes = crate::file_io::read_bytes(path).map_err(|e| e.message)?;
        let display_file = crate::file_io::display_name(path);
        let stem = std::path::Path::new(&display_file)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("3D 模型")
            .to_string();

        let sha = compute_sha256_hex(&bytes);
        let cache_key = format!("embedded:{sha}:");
        let asset = load_or_cache_scene3d_asset(&cache_key, &bytes, None, None, None)?;
        let display_name = asset
            .meta
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| stem.clone());
        let res = asset
            .meta
            .default_paint_resolution
            .unwrap_or(DEFAULT_SCENE3D_PAINT_RESOLUTION);
        let default_sublayers: &[&str] = if asset.head_info.has_head || asset.has_view_morphs {
            &["草稿", "五官"]
        } else {
            &["草稿", "绘制"]
        };

        let use_original_face = display_file == ANIME_HEAD_MODEL && asset.has_view_morphs;
        let mut state = Scene3dLayerState::new_with_asset(
            asset,
            format!("local:{sha}"),
            None,
            None,
            Some(sha),
            display_name.clone(),
            Some(Arc::new(bytes)),
            None,
            res,
            default_sublayers,
        );
        if use_original_face {
            state.params.show_base_texture = true;
        }
        let history_limit = self.prefs.history_limit as usize;
        let layer_id =
            self.active_doc_mut()
                .insert_3d_layer(display_name.clone(), state, history_limit);
        self.scene3d_preview_initial_meta = None;
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("已导入 3D 图层: {display_name}");
        Ok(layer_id)
    }

    /// 供插件通过 `"canvas.scene3d"` 权限调用：从插件 `assets/`（或 VFS）加载 `.glb`、可选 `meta.json`
    /// 与 `guides/` 参考线贴图，插入通用 3D 图层并默认初始化「草稿」与「五官」两个自绘子层。
    pub fn scene3d_insert_layer_from_plugin(
        &mut self,
        plugin_id: &str,
        asset_rel_path: &str,
        meta_rel_path: &str,
        layer_name: &str,
    ) -> Result<String, String> {
        let pid = plugin_id.trim();
        let asset_rel = asset_rel_path.trim();
        if pid.is_empty() || asset_rel.is_empty() {
            return Err("插件 ID 与模型路径不能为空".to_string());
        }
        if !supports_scene3d_model(pid, asset_rel) {
            return Err("人头插件仅支持二次元少女模型".into());
        }
        let glb_bytes = self
            .plugins
            .read_plugin_asset_bytes(pid, asset_rel)
            .ok_or_else(|| format!("未在插件「{pid}」中找到 3D 资产: {asset_rel}"))?;

        let meta_bytes = if !meta_rel_path.trim().is_empty() {
            self.plugins
                .read_plugin_asset_bytes(pid, meta_rel_path.trim())
        } else {
            let stem = asset_rel.strip_suffix(".glb").unwrap_or(asset_rel);
            self.plugins
                .read_plugin_asset_bytes(pid, &format!("{stem}_meta.json"))
        };

        let (extras, structure_png, planes_png) = if let Some(ref mb) = meta_bytes {
            let (_, extras) = normalize_meta_json_bytes(mb);
            let s_png = extras
                .guide_structure_rel
                .as_deref()
                .and_then(|rel| self.plugins.read_plugin_asset_bytes(pid, rel));
            let p_png = extras
                .guide_planes_rel
                .as_deref()
                .and_then(|rel| self.plugins.read_plugin_asset_bytes(pid, rel));
            (extras, s_png, p_png)
        } else {
            (NormalizedMetaExtras::default(), None, None)
        };

        let sha = compute_sha256_hex(&glb_bytes);
        let cache_key = format!("plugin:{pid}:{asset_rel}:{sha}");
        let asset = load_or_cache_scene3d_asset(
            &cache_key,
            &glb_bytes,
            meta_bytes.as_deref(),
            structure_png.as_deref(),
            planes_png.as_deref(),
        )?;

        let fallback_stem = std::path::Path::new(asset_rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("3D 图层")
            .to_string();
        let display_name = extras
            .display_name
            .clone()
            .or_else(|| asset.meta.name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| fallback_stem.clone());
        let final_layer_name = if !layer_name.trim().is_empty() {
            layer_name.trim().to_string()
        } else {
            display_name.clone()
        };
        let asset_id = extras
            .asset_id
            .unwrap_or_else(|| format!("{pid}:{asset_rel}"));
        let res = extras
            .default_paint_resolution
            .or(asset.meta.default_paint_resolution)
            .unwrap_or(DEFAULT_SCENE3D_PAINT_RESOLUTION);

        let state = Scene3dLayerState::new_with_asset(
            asset,
            asset_id,
            Some(pid.to_string()),
            Some(asset_rel.to_string()),
            Some(sha),
            display_name,
            None, // 插件资产不内嵌 GLB，避免 `.rin` 工程膨胀
            meta_bytes.map(Arc::new),
            res,
            &["草稿", "五官"],
        );

        let history_limit = self.prefs.history_limit as usize;
        let layer_id =
            self.active_doc_mut()
                .insert_3d_layer(final_layer_name.clone(), state, history_limit);
        self.scene3d_preview_initial_meta = None;
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("已插入 3D 图层: {final_layer_name}");
        Ok(layer_id)
    }

    /// 在 3D 工作台内热切换当前 3D 图层的主模型到同一插件内的另一个 `.glb` 资产，
    /// 保留当前镜头、光照、参考线与自绘 UV 子层，并写入可撤销/重做的轻量快照。
    pub fn scene3d_switch_plugin_model(
        &mut self,
        asset_rel_path: &str,
        meta_rel_path: &str,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let target_asset_rel = asset_rel_path.trim();
        if target_asset_rel.is_empty() {
            return Err("目标模型路径不能为空".to_string());
        }

        let (plugin_id, current_rel, before) = {
            let doc = self.active_doc();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref()
                .ok_or("图层不是 3D 图层")?;
            let pid = s3d
                .plugin_id
                .clone()
                .filter(|s| !s.trim().is_empty())
                .ok_or("当前 3D 图层不是插件模型，无法在插件内切换")?;
            (pid, s3d.asset_rel_path.clone(), s3d.meta_snapshot())
        };

        if !supports_scene3d_model(&plugin_id, target_asset_rel) {
            return Err("人头插件仅支持二次元少女模型".into());
        }
        let target_norm = normalize_plugin_asset_rel(target_asset_rel);
        if current_rel
            .as_deref()
            .is_some_and(|cur| normalize_plugin_asset_rel(cur) == target_norm)
        {
            return Ok(());
        }

        let glb_bytes = self
            .plugins
            .read_plugin_asset_bytes(&plugin_id, target_asset_rel)
            .ok_or_else(|| format!("未在插件「{plugin_id}」中找到 3D 资产: {target_asset_rel}"))?;

        let meta_bytes = if !meta_rel_path.trim().is_empty() {
            self.plugins
                .read_plugin_asset_bytes(&plugin_id, meta_rel_path.trim())
        } else {
            let stem = target_asset_rel
                .strip_suffix(".glb")
                .unwrap_or(target_asset_rel);
            self.plugins
                .read_plugin_asset_bytes(&plugin_id, &format!("{stem}_meta.json"))
        };

        let (extras, structure_png, planes_png) = if let Some(ref mb) = meta_bytes {
            let (_, extras) = normalize_meta_json_bytes(mb);
            let s_png = extras
                .guide_structure_rel
                .as_deref()
                .and_then(|rel| self.plugins.read_plugin_asset_bytes(&plugin_id, rel));
            let p_png = extras
                .guide_planes_rel
                .as_deref()
                .and_then(|rel| self.plugins.read_plugin_asset_bytes(&plugin_id, rel));
            (extras, s_png, p_png)
        } else {
            (NormalizedMetaExtras::default(), None, None)
        };

        let sha = compute_sha256_hex(&glb_bytes);
        let stored_rel = format!("assets/{target_norm}");
        let cache_key = format!("plugin:{plugin_id}:{stored_rel}:{sha}");
        let asset = load_or_cache_scene3d_asset(
            &cache_key,
            &glb_bytes,
            meta_bytes.as_deref(),
            structure_png.as_deref(),
            planes_png.as_deref(),
        )?;

        let fallback_stem = std::path::Path::new(&target_norm)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("3D 模型")
            .to_string();
        let display_name = extras
            .display_name
            .clone()
            .or_else(|| asset.meta.name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_stem);
        let asset_id = extras
            .asset_id
            .unwrap_or_else(|| format!("{plugin_id}:{stored_rel}"));

        let history_limit = self.prefs.history_limit as usize;
        self.scene3d_preview_initial_meta = None;
        {
            let doc = self.active_doc_mut();
            if let Some(idx) = doc.layer_index(&layer_id) {
                if let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() {
                    s3d.asset_id = asset_id;
                    s3d.asset_rel_path = Some(stored_rel);
                    s3d.asset_sha256 = Some(sha);
                    s3d.asset_display_name = display_name.clone();
                    s3d.embedded_glb = None;
                    s3d.embedded_meta_json = meta_bytes.map(Arc::new);
                    if asset.has_view_morphs
                        && before
                            .asset
                            .as_ref()
                            .is_some_and(|prev| !prev.has_view_morphs && !prev.head_info.has_head)
                    {
                        s3d.params.view_morph_enabled = true;
                    }
                    s3d.asset = Some(asset);
                    s3d.missing_asset = false;
                }
            }
            doc.rerender_3d_layer_full(&layer_id, true);
            doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        }
        self.maybe_refresh_scene3d_quad_view();
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("已切换 3D 模型: {display_name}");
        Ok(())
    }

    pub fn scene3d_set_orbit_mode(&mut self, enabled: bool) {
        self.scene3d_orbit_mode = enabled;
    }

    pub fn scene3d_toggle_panel_expanded(&mut self) {
        self.scene3d_panel_expanded = !self.scene3d_panel_expanded;
    }

    pub fn scene3d_apply_camera_preset(&mut self, preset_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        self.scene3d_preview_initial_meta = None;
        let pid = preset_id.trim();

        let (before, new_camera) = {
            let doc = self.active_doc();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let cam = if pid.eq_ignore_ascii_case("reset") {
                s3d.asset
                    .as_ref()
                    .and_then(|a| a.camera_presets.first())
                    .map(Scene3dCamera::from_preset)
                    .unwrap_or_default()
            } else if let Some(preset) = s3d
                .asset
                .as_ref()
                .and_then(|a| a.camera_presets.iter().find(|p| p.id == pid))
            {
                let mut c = Scene3dCamera::from_preset(preset);
                c.model_scale = s3d.params.camera.model_scale;
                c
            } else if let Some(preset) = default_scene3d_camera_presets()
                .into_iter()
                .find(|p| p.id == pid)
            {
                let mut c = Scene3dCamera::from_preset(&preset);
                c.model_scale = s3d.params.camera.model_scale;
                c
            } else {
                return Err(format!("未知的 3D 机位预设: {pid}"));
            };
            (before, cam)
        };

        let doc = self.active_doc_mut();
        if let Some(idx) = doc.layer_index(&layer_id) {
            if let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() {
                if s3d.params.camera == new_camera {
                    return Ok(());
                }
                s3d.params.camera = new_camera;
            }
        }
        doc.rerender_3d_layer_full(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_preview_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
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

        let doc = self.active_doc_mut();
        if let Some(idx) = doc.layer_index(&layer_id) {
            if let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() {
                apply_camera_scalars(
                    &mut s3d.params.camera,
                    yaw_deg,
                    pitch_deg,
                    roll_deg,
                    fov_deg,
                    distance,
                    pan_x,
                    pan_y,
                );
            }
        }
        doc.rerender_3d_layer_interactive(&layer_id, false);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_commit_camera(
        &mut self,
        yaw_deg: f64,
        pitch_deg: f64,
        roll_deg: f64,
        fov_deg: f64,
        distance: f64,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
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

        let (changed, need_gbuffer) = {
            let doc = self.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err("未找到 3D 图层".to_string());
            };
            let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() else {
                return Err("图层不是 3D 图层".to_string());
            };
            apply_camera_scalars(
                &mut s3d.params.camera,
                yaw_deg,
                pitch_deg,
                roll_deg,
                fov_deg,
                distance,
                pan_x,
                pan_y,
            );
            (
                s3d.params.camera != before.params.camera,
                s3d.gbuffer
                    .as_ref()
                    .is_none_or(|g| g.surface.primitives.is_empty()),
            )
        };
        if changed || need_gbuffer {
            let doc = self.active_doc_mut();
            doc.rerender_3d_layer_full(&layer_id, changed);
            if changed {
                doc.push_scene3d_meta_undo(layer_id, before, history_limit);
                self.schedule_thumbnail_refresh();
            }
        }
        Ok(())
    }

    fn mutate_active_scene3d_params<F>(
        &mut self,
        rebuild_gbuffer: bool,
        recomposite_only: bool,
        mutate: F,
    ) -> Result<(), String>
    where
        F: FnOnce(&mut Scene3dRenderParams) -> bool,
    {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        self.scene3d_preview_initial_meta = None;
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err("未找到 3D 图层".to_string());
            };
            let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() else {
                return Err("图层不是 3D 图层".to_string());
            };
            let before = s3d.meta_snapshot();
            let changed = mutate(&mut s3d.params);
            (before, changed)
        };
        if !changed {
            return Ok(());
        }
        let doc = self.active_doc_mut();
        if rebuild_gbuffer {
            doc.rerender_3d_layer_full(&layer_id, true);
        } else if recomposite_only {
            doc.recomposite_3d_layer_paint(&layer_id, true);
        }
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        if rebuild_gbuffer || recomposite_only {
            self.schedule_thumbnail_refresh();
        }
        Ok(())
    }

    pub fn scene3d_set_shading_mode(&mut self, mode: i64) -> Result<(), String> {
        let target = shading_mode_from_u8(mode.clamp(0, 8) as u8);
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.shading_mode == target {
                false
            } else {
                p.shading_mode = target;
                true
            }
        })
    }

    pub fn scene3d_set_light_preset(&mut self, preset: i64) -> Result<(), String> {
        let target = preset.clamp(0, 5) as u8;
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.light_preset == target {
                false
            } else {
                p.light_preset = target;
                true
            }
        })
    }

    pub fn scene3d_set_light_angles(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
    ) -> Result<(), String> {
        let az = if azimuth_deg.is_finite() {
            azimuth_deg.clamp(-360.0, 360.0) as f32
        } else {
            return Ok(());
        };
        let el = if elevation_deg.is_finite() {
            elevation_deg.clamp(-89.0, 89.0) as f32
        } else {
            return Ok(());
        };
        self.mutate_active_scene3d_params(true, false, |p| {
            if (p.light_azimuth_deg - az).abs() <= 1e-4
                && (p.light_elevation_deg - el).abs() <= 1e-4
            {
                false
            } else {
                p.light_azimuth_deg = az;
                p.light_elevation_deg = el;
                true
            }
        })
    }

    pub fn scene3d_set_outline(&mut self, enabled: bool, width: f64) -> Result<(), String> {
        let w = if width.is_finite() {
            width.clamp(0.0, 6.0) as f32
        } else {
            1.35
        };
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.show_outline == enabled && (p.outline_width - w).abs() <= 1e-4 {
                false
            } else {
                p.show_outline = enabled;
                p.outline_width = w;
                true
            }
        })
    }

    pub fn scene3d_set_base_texture(&mut self, enabled: bool) -> Result<(), String> {
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.show_base_texture == enabled {
                false
            } else {
                p.show_base_texture = enabled;
                true
            }
        })
    }

    pub fn scene3d_set_shading(&mut self, enabled: bool) -> Result<(), String> {
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.show_shading == enabled {
                false
            } else {
                p.show_shading = enabled;
                true
            }
        })
    }

    pub fn scene3d_set_view_morph(&mut self, enabled: bool, strength: f64) -> Result<(), String> {
        let s = if strength.is_finite() {
            strength.clamp(0.0, 1.5) as f32
        } else {
            1.0
        };
        self.mutate_active_scene3d_params(true, false, |p| {
            if p.view_morph_enabled == enabled && (p.view_morph_strength - s).abs() <= 1e-4 {
                false
            } else {
                p.view_morph_enabled = enabled;
                p.view_morph_strength = s;
                true
            }
        })
    }

    pub fn scene3d_set_guide(
        &mut self,
        mode: i64,
        opacity: f64,
        above_paint: bool,
    ) -> Result<(), String> {
        let target_mode = guide_mode_from_u8(mode.clamp(0, 3) as u8);
        let target_op = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0) as f32
        } else {
            0.65
        };
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        self.scene3d_preview_initial_meta = None;
        let (before, need_gbuffer, changed) = {
            let doc = self.active_doc_mut();
            let Some(idx) = doc.layer_index(&layer_id) else {
                return Err("未找到 3D 图层".to_string());
            };
            let Some(s3d) = doc.layers[idx].scene_3d.as_deref_mut() else {
                return Err("图层不是 3D 图层".to_string());
            };
            let before = s3d.meta_snapshot();
            let g_changed = s3d.params.guide_mode != target_mode
                || (s3d.params.guide_opacity - target_op).abs() > 1e-4;
            let o_changed = s3d.params.guide_above_paint != above_paint;
            if !g_changed && !o_changed {
                (before, false, false)
            } else {
                s3d.params.guide_mode = target_mode;
                s3d.params.guide_opacity = target_op;
                s3d.params.guide_above_paint = above_paint;
                (before, g_changed, true)
            }
        };
        if !changed {
            return Ok(());
        }
        let doc = self.active_doc_mut();
        if need_gbuffer {
            doc.rerender_3d_layer_full(&layer_id, true);
        } else {
            doc.recomposite_3d_layer_paint(&layer_id, true);
        }
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_set_symmetry_x(&mut self, enabled: bool) -> Result<(), String> {
        self.mutate_active_scene3d_params(false, false, |p| {
            if p.symmetry_x == enabled {
                false
            } else {
                p.symmetry_x = enabled;
                true
            }
        })
    }

    pub fn scene3d_sync_perspective_guide(&mut self) -> Result<u8, String> {
        let history_limit = self.prefs.history_limit as usize;
        let mode = self
            .active_doc_mut()
            .sync_perspective_from_active_3d(history_limit)?;
        self.status_notice = format!("已从 3D 视角同步 {mode} 点透视尺");
        Ok(mode)
    }

    pub fn scene3d_rasterize_layer(&mut self, layer_id: &str) -> Result<(), String> {
        self.flush_pending_scene3d_interactive_render();
        let target_id = if layer_id.trim().is_empty() {
            self.active_doc().selected_layer_id.clone()
        } else {
            layer_id.trim().to_string()
        };
        let history_limit = self.prefs.history_limit as usize;
        self.active_doc_mut()
            .rasterize_3d_layer(&target_id, history_limit)?;
        self.scene3d_preview_initial_meta = None;
        self.schedule_thumbnail_refresh();
        self.status_notice = "已将 3D 图层栅格化为普通像素图层".to_string();
        Ok(())
    }


}
