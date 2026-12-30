use std::path::Path;
use std::sync::Arc;

use misa_rin_creative::{
    Point2, Scene3dAttachAnchor, Scene3dCamera, Scene3dGizmoMode, Scene3dLtParams,
    Scene3dNodeTransform, Scene3dToneDotStyle, extract_scene3d_lt_layers,
};

use super::codec::{
    Scene3dBodyPosePayload, attach_anchor_from_str, compute_sha256_hex, gizmo_mode_from_str,
    load_or_cache_scene3d_asset,
};
use super::{
    Scene3dGizmoOverlay, Scene3dLayerState, Scene3dNodeKind, Scene3dSceneNodeRecord,
    Scene3dSceneNodeRuntime, generate_scene3d_node_id,
};

impl crate::core_state::CoreState {

    pub fn scene3d_set_gizmo_mode(&mut self, mode: &str) {
        self.scene3d_gizmo_mode = gizmo_mode_from_str(mode);
        self.scene3d_gizmo_drag = None;
        self.scene3d_gizmo_active_axis = None;
        self.active_doc_mut().mark_overlay_changed();
    }

    // ========================================================================
    // V2: 多节点 3D 场景图与全身人偶父子绑定
    // ========================================================================

    pub fn scene3d_attach_body_figure(
        &mut self,
        hide_figure_head: bool,
        custom_glb_path: &str,
    ) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;

        let (glb_bytes, meta_bytes, plugin_id, asset_rel_path, display_name, embed_glb) =
            if !custom_glb_path.trim().is_empty() {
                let bytes =
                    crate::file_io::read_bytes(custom_glb_path.trim()).map_err(|e| e.message)?;
                let fname = crate::file_io::display_name(custom_glb_path.trim());
                let stem = Path::new(&fname)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("全身人偶")
                    .to_string();
                (bytes, None, None, None, stem, true)
            } else {
                let glb_candidates = [
                    "anime_female_6head.glb",
                    "models/anime_female_6head.glb",
                    "assets/anime_female_6head.glb",
                ];
                let meta_candidates = [
                    "anime_female_6head_meta.json",
                    "models/anime_female_6head_meta.json",
                    "assets/anime_female_6head_meta.json",
                ];
                let mut found: Option<(Vec<u8>, String)> = None;
                for rel in &glb_candidates {
                    if let Some(b) = self.plugins.read_plugin_asset_bytes("anime-pose-3d", rel) {
                        found = Some((b, (*rel).to_string()));
                        break;
                    }
                }
                let Some((bytes, matched_rel)) = found else {
                    return Err(
                        "未找到已安装的 anime-pose-3d 全身人偶资产（anime_female_6head.glb），请先安装插件或提供自定义 GLB 路径".to_string(),
                    );
                };
                let meta = meta_candidates
                    .iter()
                    .find_map(|rel| self.plugins.read_plugin_asset_bytes("anime-pose-3d", rel));
                (
                    bytes,
                    meta,
                    Some("anime-pose-3d".to_string()),
                    Some(matched_rel),
                    "二次元全身人偶".to_string(),
                    false,
                )
            };

        let sha = compute_sha256_hex(&glb_bytes);
        let cache_key = if let Some(ref rel) = asset_rel_path {
            format!("body_figure:anime-pose-3d:{rel}:{sha}")
        } else {
            format!("body_figure:local:{sha}")
        };
        let body_asset =
            load_or_cache_scene3d_asset(&cache_key, &glb_bytes, meta_bytes.as_deref(), None, None)?;

        let node_id = generate_scene3d_node_id("body");
        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();

            // 移除已有全身人偶父节点（单父替换）
            s3d.extra_nodes
                .retain(|n| n.record.kind != Scene3dNodeKind::BodyFigure);

            // 根据人偶头围半径与独立人头半径自动计算合理挂接比例
            let head_scale = if let Some(head_asset) = s3d.asset.as_ref() {
                let br = body_asset.head_info.radius.max(0.05);
                let hr = head_asset.head_info.radius.max(0.05);
                (br / hr).clamp(0.12, 1.5)
            } else {
                0.35
            };
            s3d.head_attach_transform = Scene3dNodeTransform {
                translation: [0.0, 0.0, 0.0],
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [head_scale, head_scale, head_scale],
            };
            s3d.show_parent_figure_head = !hide_figure_head;

            let runtime = Scene3dSceneNodeRuntime {
                record: Scene3dSceneNodeRecord {
                    id: node_id.clone(),
                    name: display_name,
                    kind: Scene3dNodeKind::BodyFigure,
                    parent_id: None,
                    attach_anchor: Scene3dAttachAnchor::Root,
                    visible: true,
                    transform: Scene3dNodeTransform::default(),
                    plugin_id,
                    asset_rel_path,
                    asset_sha256: Some(sha),
                    has_embedded_glb: embed_glb,
                    body_pose_json: None,
                },
                embedded_glb: if embed_glb {
                    Some(Arc::new(glb_bytes))
                } else {
                    None
                },
                embedded_meta_json: meta_bytes.map(Arc::new),
                asset: Some(body_asset),
            };
            s3d.extra_nodes.insert(0, runtime);
            before
        };

        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = "已将 3D 人头挂接到全身人偶".to_string();
        Ok(node_id)
    }

    /// 将当前二次元人偶工作台的全身姿势与体型形变同步应用到活动 3D 图层的 `BodyFigure` 节点。
    /// 若活动 3D 图层尚未绑定全身人偶，则自动绑定 `anime-pose-3d` 默认全身人偶并应用当前姿势。
    pub fn anime_pose_apply_to_scene3d(&mut self) -> Result<(), String> {
        self.ensure_anime_pose_model();
        let pose_asset = self
            .anime_pose_host
            .asset()
            .ok_or_else(|| "未加载二次元人偶模型，请先安装 anime-pose-3d 插件".to_string())?;
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;

        let glb_candidates = [
            "anime_female_6head.glb",
            "models/anime_female_6head.glb",
            "assets/anime_female_6head.glb",
        ];
        let meta_candidates = [
            "anime_female_6head_meta.json",
            "models/anime_female_6head_meta.json",
            "assets/anime_female_6head_meta.json",
        ];
        let mut found: Option<(Vec<u8>, String)> = None;
        for rel in &glb_candidates {
            if let Some(b) = self.plugins.read_plugin_asset_bytes("anime-pose-3d", rel) {
                found = Some((b, (*rel).to_string()));
                break;
            }
        }
        let Some((glb_bytes, matched_rel)) = found else {
            return Err(
                "未找到已安装的 anime-pose-3d 全身人偶资产（anime_female_6head.glb）".to_string(),
            );
        };
        let meta_bytes = meta_candidates
            .iter()
            .find_map(|rel| self.plugins.read_plugin_asset_bytes("anime-pose-3d", rel));

        let sha = compute_sha256_hex(&glb_bytes);
        let cache_key = format!("body_figure:anime-pose-3d:{matched_rel}:{sha}");
        let base_body_asset =
            load_or_cache_scene3d_asset(&cache_key, &glb_bytes, meta_bytes.as_deref(), None, None)?;

        let mut current_pose = self.anime_pose_host.current_pose.clone();
        current_pose.clamp_all();
        let body_shape = crate::anime_pose_host::body_shape_from_state(&self.anime_pose_state);
        let posed_asset = Arc::new(pose_asset.pose_scene3d_body_asset(
            &base_body_asset,
            &current_pose,
            &body_shape,
        ));
        let body_pose_json = serde_json::to_string(&Scene3dBodyPosePayload {
            pose: current_pose,
            body_shape,
        })
        .ok();

        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();

            if let Some(existing) = s3d
                .extra_nodes
                .iter_mut()
                .find(|n| n.record.kind == Scene3dNodeKind::BodyFigure)
            {
                existing.record.plugin_id = Some("anime-pose-3d".to_string());
                existing.record.asset_rel_path = Some(matched_rel);
                existing.record.asset_sha256 = Some(sha);
                existing.record.has_embedded_glb = false;
                existing.record.body_pose_json = body_pose_json;
                existing.embedded_glb = None;
                existing.embedded_meta_json = meta_bytes.map(Arc::new);
                existing.asset = Some(posed_asset);
            } else {
                let head_scale = if let Some(head_asset) = s3d.asset.as_ref() {
                    let br = base_body_asset.head_info.radius.max(0.05);
                    let hr = head_asset.head_info.radius.max(0.05);
                    (br / hr).clamp(0.12, 1.5)
                } else {
                    0.35
                };
                s3d.head_attach_transform = Scene3dNodeTransform {
                    translation: [0.0, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [head_scale, head_scale, head_scale],
                };
                s3d.show_parent_figure_head = false;
                let node_id = generate_scene3d_node_id("body");
                let runtime = Scene3dSceneNodeRuntime {
                    record: Scene3dSceneNodeRecord {
                        id: node_id,
                        name: "二次元全身人偶".to_string(),
                        kind: Scene3dNodeKind::BodyFigure,
                        parent_id: None,
                        attach_anchor: Scene3dAttachAnchor::Root,
                        visible: true,
                        transform: Scene3dNodeTransform::default(),
                        plugin_id: Some("anime-pose-3d".to_string()),
                        asset_rel_path: Some(matched_rel),
                        asset_sha256: Some(sha),
                        has_embedded_glb: false,
                        body_pose_json,
                    },
                    embedded_glb: None,
                    embedded_meta_json: meta_bytes.map(Arc::new),
                    asset: Some(posed_asset),
                };
                s3d.extra_nodes.insert(0, runtime);
            }
            before
        };

        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = "已将人偶工作台姿势同步到 3D 图层".to_string();
        Ok(())
    }

    pub fn scene3d_detach_body_figure(&mut self) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, removed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let prev_len = s3d.extra_nodes.len();
            s3d.extra_nodes
                .retain(|n| n.record.kind != Scene3dNodeKind::BodyFigure);
            let removed = s3d.extra_nodes.len() != prev_len;
            if removed {
                s3d.head_attach_transform = Scene3dNodeTransform::default();
                s3d.show_parent_figure_head = false;
            }
            (before, removed)
        };
        if !removed {
            return Ok(());
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = "已解除全身人偶父子绑定".to_string();
        Ok(())
    }

    pub fn scene3d_set_show_parent_figure_head(&mut self, show: bool) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            if s3d.show_parent_figure_head == show {
                (before, false)
            } else {
                s3d.show_parent_figure_head = show;
                (before, true)
            }
        };
        if !changed {
            return Ok(());
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        Ok(())
    }

    pub fn scene3d_add_attachment_glb(
        &mut self,
        path: &str,
        name: &str,
        anchor: &str,
    ) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let bytes = crate::file_io::read_bytes(path.trim()).map_err(|e| e.message)?;
        let sha = compute_sha256_hex(&bytes);
        let cache_key = format!("att_local:{sha}");
        let att_asset = load_or_cache_scene3d_asset(&cache_key, &bytes, None, None, None)?;

        let display_name = if !name.trim().is_empty() {
            name.trim().to_string()
        } else {
            let fname = crate::file_io::display_name(path.trim());
            Path::new(&fname)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("3D 配件")
                .to_string()
        };
        let attach_anchor = if anchor.trim().is_empty() {
            Scene3dAttachAnchor::Head
        } else {
            attach_anchor_from_str(anchor)
        };
        let node_id = generate_scene3d_node_id("att");

        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let runtime = Scene3dSceneNodeRuntime {
                record: Scene3dSceneNodeRecord {
                    id: node_id.clone(),
                    name: display_name.clone(),
                    kind: Scene3dNodeKind::Attachment,
                    parent_id: Some("primary_head".to_string()),
                    attach_anchor,
                    visible: true,
                    transform: Scene3dNodeTransform {
                        translation: [0.0, 0.0, 0.0],
                        rotation_deg: [0.0, 0.0, 0.0],
                        scale: [0.35, 0.35, 0.35],
                    },
                    plugin_id: None,
                    asset_rel_path: None,
                    asset_sha256: Some(sha),
                    has_embedded_glb: true,
                    body_pose_json: None,
                },
                embedded_glb: Some(Arc::new(bytes)),
                embedded_meta_json: None,
                asset: Some(att_asset),
            };
            s3d.extra_nodes.push(runtime);
            before
        };

        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = format!("已挂接 3D 配件: {display_name}");
        Ok(node_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_update_attachment_transform(
        &mut self,
        node_id: &str,
        tx: f64,
        ty: f64,
        tz: f64,
        rx: f64,
        ry: f64,
        rz: f64,
        sx: f64,
        sy: f64,
        sz: f64,
        commit: bool,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let next = Scene3dNodeTransform {
            translation: [
                if tx.is_finite() { tx as f32 } else { 0.0 },
                if ty.is_finite() { ty as f32 } else { 0.0 },
                if tz.is_finite() { tz as f32 } else { 0.0 },
            ],
            rotation_deg: [
                if rx.is_finite() { rx as f32 } else { 0.0 },
                if ry.is_finite() { ry as f32 } else { 0.0 },
                if rz.is_finite() { rz as f32 } else { 0.0 },
            ],
            scale: [
                if sx.is_finite() {
                    sx.clamp(0.01, 20.0) as f32
                } else {
                    1.0
                },
                if sy.is_finite() {
                    sy.clamp(0.01, 20.0) as f32
                } else {
                    1.0
                },
                if sz.is_finite() {
                    sz.clamp(0.01, 20.0) as f32
                } else {
                    1.0
                },
            ],
        };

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
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            if node_id == "primary_head" {
                s3d.head_attach_transform = next;
            } else if let Some(n) = s3d.extra_nodes.iter_mut().find(|n| n.record.id == node_id) {
                n.record.transform = next;
            } else {
                return Err(format!("未找到场景图节点: {node_id}"));
            }
            self.active_doc_mut()
                .rerender_3d_layer_interactive(&layer_id, false);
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

        {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            if node_id == "primary_head" {
                s3d.head_attach_transform = next;
            } else if let Some(n) = s3d.extra_nodes.iter_mut().find(|n| n.record.id == node_id) {
                n.record.transform = next;
            } else {
                return Err(format!("未找到场景图节点: {node_id}"));
            }
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        Ok(())
    }

    pub fn scene3d_set_attachment_visible(
        &mut self,
        node_id: &str,
        visible: bool,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let node = s3d
                .extra_nodes
                .iter_mut()
                .find(|n| n.record.id == node_id)
                .ok_or_else(|| format!("未找到场景图节点: {node_id}"))?;
            if node.record.visible == visible {
                (before, false)
            } else {
                node.record.visible = visible;
                (before, true)
            }
        };
        if !changed {
            return Ok(());
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        Ok(())
    }

    pub fn scene3d_remove_attachment(&mut self, node_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, removed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let prev = s3d.extra_nodes.len();
            s3d.extra_nodes.retain(|n| n.record.id != node_id);
            let removed = s3d.extra_nodes.len() != prev;
            if removed && !s3d.attached_to_body_figure() {
                s3d.head_attach_transform = Scene3dNodeTransform::default();
                s3d.show_parent_figure_head = false;
            }
            (before, removed)
        };
        if !removed {
            return Err(format!("未找到场景图节点: {node_id}"));
        }
        self.active_doc_mut()
            .rerender_3d_layer_full(&layer_id, true);
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        Ok(())
    }

    // ========================================================================
    // V2: 一键 G-Buffer LT 转换（线稿矢量层 + 漫画网点阴影层）
    // ========================================================================

    #[allow(clippy::too_many_arguments)]
    pub fn scene3d_convert_lt(
        &mut self,
        edge_threshold: f64,
        normal_threshold: f64,
        line_width: f64,
        extract_vector_lines: bool,
        extract_tone: bool,
        tone_levels: i64,
        tone_lpi: f64,
        tone_angle_deg: f64,
        tone_dot_style: &str,
    ) -> Result<(String, Option<String>), String> {
        self.flush_pending_scene3d_interactive_render();
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;

        // 1. 确保当前 3D 图层具备最新完整 G-Buffer
        let needs_gbuffer = self
            .active_doc()
            .layer_index(&layer_id)
            .and_then(|i| self.active_doc().layers[i].scene_3d.as_deref())
            .is_some_and(|s| s.gbuffer.is_none());
        if needs_gbuffer {
            self.active_doc_mut()
                .rerender_3d_layer_full(&layer_id, false);
        }

        let (gb, params) = {
            let doc = self.active_doc();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref()
                .ok_or("图层不是 3D 图层")?;
            let gb = s3d.gbuffer.clone().ok_or("当前 3D 图层 G-Buffer 未就绪")?;
            (gb, s3d.params.clone())
        };

        let dot_style = match tone_dot_style.trim().to_ascii_lowercase().as_str() {
            "line" | "lines" => Scene3dToneDotStyle::Line,
            "cross" | "hatch" => Scene3dToneDotStyle::Cross,
            _ => Scene3dToneDotStyle::Circle,
        };
        let lt_params = Scene3dLtParams {
            edge_threshold: if edge_threshold.is_finite() {
                edge_threshold.clamp(0.05, 0.95) as f32
            } else {
                0.28
            },
            normal_threshold: if normal_threshold.is_finite() {
                normal_threshold.clamp(0.05, 1.95) as f32
            } else {
                0.35
            },
            line_width: if line_width.is_finite() {
                line_width.clamp(0.5, 8.0) as f32
            } else {
                1.5
            },
            extract_vector_lines,
            extract_tone,
            tone_levels: tone_levels.clamp(2, 6) as u8,
            tone_lpi: if tone_lpi.is_finite() {
                tone_lpi.clamp(15.0, 180.0) as f32
            } else {
                60.0
            },
            tone_angle_deg: if tone_angle_deg.is_finite() {
                tone_angle_deg as f32
            } else {
                45.0
            },
            tone_dot_style: dot_style,
            ..Scene3dLtParams::default()
        };

        let out = extract_scene3d_lt_layers(&gb, &params, &lt_params);
        let line_name = if extract_vector_lines {
            "3D 线稿（矢量）".to_string()
        } else {
            "3D 线稿".to_string()
        };
        let vec_strokes = if extract_vector_lines {
            Some(out.vector_polylines)
        } else {
            None
        };
        let tone_opt = if extract_tone {
            Some(("3D 网点阴影".to_string(), out.tone_argb_pixels))
        } else {
            None
        };

        let (line_id, tone_id) = self
            .active_doc_mut()
            .insert_scene3d_lt_layers_above(
                &layer_id,
                line_name,
                out.line_argb_pixels,
                vec_strokes,
                tone_opt,
                history_limit,
            )
            .ok_or("LT 转换写入图层失败")?;

        self.schedule_thumbnail_refresh();
        self.status_notice = if tone_id.is_some() {
            "已完成 3D LT 转换（已生成线稿与网点阴影图层）".to_string()
        } else {
            "已完成 3D LT 转换（已生成线稿图层）".to_string()
        };
        Ok((line_id, tone_id))
    }
}



/// 将 3D 世界坐标点按 `Scene3dCamera` 严格匹配光栅化相机矩阵投影到画布像素坐标 `[x, y]`。
pub fn project_scene3d_world_point(
    camera: &Scene3dCamera,
    canvas_w: u32,
    canvas_h: u32,
    p: [f32; 3],
) -> Option<[f64; 2]> {
    let w = canvas_w.max(1) as f32;
    let h = canvas_h.max(1) as f32;
    let base_dist = camera.distance.clamp(0.35, 25.0);
    let base_fov_deg = camera.fov_deg.clamp(15.0, 85.0);
    let mp = camera.manga_perspective.clamp(0.0, 1.0);
    let (eff_fov_rad, eff_dist, z_stretch) = if mp <= 1e-5 {
        (base_fov_deg.to_radians(), base_dist, 1.0f32)
    } else {
        let eff_fov_deg = (base_fov_deg + mp * 44.0).clamp(15.0, 118.0);
        let base_tan = (base_fov_deg.to_radians() * 0.5).tan();
        let eff_tan = (eff_fov_deg.to_radians() * 0.5).tan();
        let dist_dolly = (base_dist * (base_tan / eff_tan.max(1e-4))).max(0.55);
        (eff_fov_deg.to_radians(), dist_dolly, 1.0 + mp * 0.35)
    };

    let yaw_r = camera.yaw_deg.to_radians();
    let pitch_r = camera.pitch_deg.clamp(-84.0, 84.0).to_radians();
    let roll_r = camera.roll_deg.to_radians();
    let cp = pitch_r.cos();
    let cam_dir = [cp * yaw_r.sin(), -pitch_r.sin(), cp * yaw_r.cos()];
    let cam_pos = [
        cam_dir[0] * eff_dist,
        cam_dir[1] * eff_dist,
        cam_dir[2] * eff_dist,
    ];

    // right = normalize(Y x cam_dir)
    let mut right = [cam_dir[2], 0.0, -cam_dir[0]];
    let rlen = (right[0] * right[0] + right[2] * right[2]).sqrt();
    if rlen > 1e-5 {
        right[0] /= rlen;
        right[2] /= rlen;
    } else {
        right = [1.0, 0.0, 0.0];
    }
    // up0 = cam_dir x right
    let up0 = [
        cam_dir[1] * right[2] - cam_dir[2] * right[1],
        cam_dir[2] * right[0] - cam_dir[0] * right[2],
        cam_dir[0] * right[1] - cam_dir[1] * right[0],
    ];
    let rc = roll_r.cos();
    let rs = roll_r.sin();
    let up = [
        up0[0] * rc + right[0] * rs,
        up0[1] * rc + right[1] * rs,
        up0[2] * rc + right[2] * rs,
    ];
    // Right-handed look_at basis: f = -cam_dir, s = f x up = right_rolled, u = s x f
    let f = [-cam_dir[0], -cam_dir[1], -cam_dir[2]];
    let s = [
        f[1] * up[2] - f[2] * up[1],
        f[2] * up[0] - f[0] * up[2],
        f[0] * up[1] - f[1] * up[0],
    ];
    let slen = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1e-6);
    let s = [s[0] / slen, s[1] / slen, s[2] / slen];
    let u = [
        s[1] * f[2] - s[2] * f[1],
        s[2] * f[0] - s[0] * f[2],
        s[0] * f[1] - s[1] * f[0],
    ];

    let rel = [p[0] - cam_pos[0], p[1] - cam_pos[1], p[2] - cam_pos[2]];
    let vx = rel[0] * s[0] + rel[1] * s[1] + rel[2] * s[2];
    let vy = rel[0] * u[0] + rel[1] * u[1] + rel[2] * u[2];
    let vz_raw = -(rel[0] * f[0] + rel[1] * f[1] + rel[2] * f[2]);
    let vz = (vz_raw + eff_dist) * z_stretch - eff_dist;
    if vz >= -0.05 {
        return None;
    }

    let aspect = w / h;
    let tan_half = (eff_fov_rad * 0.5).tan().max(1e-5);
    let ndc_x = (vx / (-vz * tan_half * aspect)) + camera.pan_x * 2.0 / w;
    let ndc_y = (vy / (-vz * tan_half)) - camera.pan_y * 2.0 / h;
    let sx = ((ndc_x * 0.5 + 0.5) * w) as f64;
    let sy = ((0.5 - ndc_y * 0.5) * h) as f64;
    if sx.is_finite() && sy.is_finite() {
        Some([sx, sy])
    } else {
        None
    }
}

/// 计算当前 3D 图层画布操纵器（Gizmo）的屏幕坐标投影。
pub fn compute_scene3d_gizmo_overlay(
    s3d: &Scene3dLayerState,
    canvas_w: u32,
    canvas_h: u32,
    mode: Scene3dGizmoMode,
    active_axis: Option<char>,
) -> Option<Scene3dGizmoOverlay> {
    if mode == Scene3dGizmoMode::None || s3d.missing_asset || s3d.asset.is_none() {
        return None;
    }
    let scale = s3d.params.camera.model_scale.clamp(0.1, 10.0);
    let arm = 0.65 * scale;
    let center =
        project_scene3d_world_point(&s3d.params.camera, canvas_w, canvas_h, [0.0, 0.0, 0.0])?;
    let x_end =
        project_scene3d_world_point(&s3d.params.camera, canvas_w, canvas_h, [arm, 0.0, 0.0])?;
    let y_end =
        project_scene3d_world_point(&s3d.params.camera, canvas_w, canvas_h, [0.0, arm, 0.0])?;
    let z_end =
        project_scene3d_world_point(&s3d.params.camera, canvas_w, canvas_h, [0.0, 0.0, arm])?;
    Some(Scene3dGizmoOverlay {
        mode,
        active_axis,
        center,
        x_end,
        y_end,
        z_end,
    })
}

/// 命中测试 3D Gizmo 三轴手柄，返回命中的轴字符 (`'x' | 'y' | 'z'`) 与归一化 2D 轴方向向量。
pub fn hit_test_scene3d_gizmo(
    overlay: &Scene3dGizmoOverlay,
    pos: Point2,
    view_zoom: f64,
) -> Option<(char, [f64; 2])> {
    let threshold = 16.0 / view_zoom.clamp(0.1, 16.0);
    let c = overlay.center;
    let axes = [
        ('x', overlay.x_end),
        ('y', overlay.y_end),
        ('z', overlay.z_end),
    ];
    let mut best: Option<(f64, char, [f64; 2])> = None;
    for (axis, end) in axes {
        let dx = end[0] - c[0];
        let dy = end[1] - c[1];
        let len = dx.hypot(dy);
        let dir = if len > 1e-4 {
            [dx / len, dy / len]
        } else {
            [1.0, 0.0]
        };
        // 点到线段与端点的最小距离（终点优先略有加成）
        let end_dist = (pos.x - end[0]).hypot(pos.y - end[1]);
        let seg_dist = if len > 1e-4 {
            let t = (((pos.x - c[0]) * dx + (pos.y - c[1]) * dy) / (len * len)).clamp(0.15, 1.0);
            let px = c[0] + dx * t;
            let py = c[1] + dy * t;
            (pos.x - px).hypot(pos.y - py)
        } else {
            end_dist
        };
        let d = (end_dist * 0.85).min(seg_dist);
        if d <= threshold {
            if best.is_none_or(|(bd, _, _)| d < bd) {
                best = Some((d, axis, dir));
            }
        }
    }
    best.map(|(_, axis, dir)| (axis, dir))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_camera_scalars(
    cam: &mut Scene3dCamera,
    yaw_deg: f64,
    pitch_deg: f64,
    roll_deg: f64,
    fov_deg: f64,
    distance: f64,
    pan_x: f64,
    pan_y: f64,
) {
    if yaw_deg.is_finite() {
        cam.yaw_deg = yaw_deg as f32;
    }
    if pitch_deg.is_finite() {
        cam.pitch_deg = pitch_deg.clamp(-84.0, 84.0) as f32;
    }
    if roll_deg.is_finite() {
        cam.roll_deg = roll_deg as f32;
    }
    if fov_deg.is_finite() {
        cam.fov_deg = fov_deg.clamp(15.0, 85.0) as f32;
    }
    if distance.is_finite() {
        cam.distance = distance.clamp(0.35, 25.0) as f32;
    }
    if pan_x.is_finite() {
        cam.pan_x = pan_x as f32;
    }
    if pan_y.is_finite() {
        cam.pan_y = pan_y as f32;
    }
}
