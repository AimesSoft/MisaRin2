use std::path::{Path, PathBuf};
use std::sync::Arc;

use misa_rin_creative::{Scene3dPaintSublayer, composite_paint_sublayers};
use misa_rin_protocol::misarin::Scene3dTemplateSummary;

use super::codec::{argb_slice_to_rgba_vec, rgba_slice_to_argb_vec};
use super::{
    SCENE3D_QUAD_VIEW_PANE_SIZE, SCENE3D_TEMPLATE_THUMB_SIZE, Scene3dAttachmentsManifest,
    Scene3dLayerState, Scene3dSceneNodeRuntime, Scene3dTemplateRecord,
    generate_scene3d_sublayer_id, generate_scene3d_template_id,
};

impl crate::core_state::CoreState {
    pub fn scene3d_templates_dir(&self) -> PathBuf {
        self.user_data_dir.join("scene3d_templates")
    }

    pub fn scene3d_list_templates(&mut self) -> Vec<Scene3dTemplateSummary> {
        let dir = self.scene3d_templates_dir();
        let list = scan_scene3d_templates(&dir);
        self.scene3d_templates = list.clone();
        list
    }

    pub fn scene3d_save_template(&mut self, name: &str) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let (record, base_paint_rgba, pw, ph, thumb_png, emb_glb, emb_meta, emb_atts) = {
            let doc = self.active_doc();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref()
                .ok_or("图层不是 3D 图层")?;
            let tpl_id = generate_scene3d_template_id();
            let tpl_name = if name.trim().is_empty() {
                format!("{} 模板", s3d.asset_display_name)
            } else {
                name.trim().to_string()
            };
            let created_at_micros = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_micros() as u64)
                .unwrap_or(0);

            // 合成 256×256 缩略图
            let thumb_argb = if let Some([cur, _, _, _]) = s3d
                .render_quad_view_buffers(SCENE3D_TEMPLATE_THUMB_SIZE, SCENE3D_TEMPLATE_THUMB_SIZE)
            {
                cur
            } else {
                vec![0u32; (SCENE3D_TEMPLATE_THUMB_SIZE * SCENE3D_TEMPLATE_THUMB_SIZE) as usize]
            };
            let thumb_rgba = argb_slice_to_rgba_vec(&thumb_argb);
            let thumb_png = misa_rin_formats::export::encode_png_rgba(
                &thumb_rgba,
                SCENE3D_TEMPLATE_THUMB_SIZE,
                SCENE3D_TEMPLATE_THUMB_SIZE,
            )
            .map_err(|e| format!("模板缩略图编码失败: {e}"))?;

            let base_paint_rgba = argb_slice_to_rgba_vec(&s3d.composited_paint);

            let (attachments_json, emb_atts): (Option<String>, Vec<(String, Vec<u8>)>) =
                if s3d.extra_nodes.is_empty()
                    && !s3d.show_parent_figure_head
                    && s3d.head_attach_transform.is_identity()
                {
                    (None, Vec::new())
                } else {
                    let manifest = Scene3dAttachmentsManifest {
                        show_parent_figure_head: s3d.show_parent_figure_head,
                        head_attach_transform: s3d.head_attach_transform,
                        nodes: s3d.extra_nodes.iter().map(|n| n.record.clone()).collect(),
                    };
                    let embs = s3d
                        .extra_nodes
                        .iter()
                        .filter_map(|n| {
                            n.embedded_glb
                                .as_ref()
                                .map(|b| (n.record.id.clone(), (**b).clone()))
                        })
                        .collect();
                    (serde_json::to_string(&manifest).ok(), embs)
                };

            let record = Scene3dTemplateRecord {
                id: tpl_id,
                name: tpl_name,
                created_at_micros,
                asset_id: s3d.asset_id.clone(),
                plugin_id: s3d.plugin_id.clone(),
                asset_rel_path: s3d.asset_rel_path.clone(),
                asset_sha256: s3d.asset_sha256.clone(),
                asset_display_name: s3d.asset_display_name.clone(),
                has_embedded_glb: s3d.embedded_glb.is_some(),
                has_embedded_meta: s3d.embedded_meta_json.is_some(),
                paint_width: s3d.paint_width,
                paint_height: s3d.paint_height,
                params: s3d.params.clone(),
                attachments_json,
            };
            (
                record,
                base_paint_rgba,
                s3d.paint_width,
                s3d.paint_height,
                thumb_png,
                s3d.embedded_glb.clone(),
                s3d.embedded_meta_json.clone(),
                emb_atts,
            )
        };

        let tpl_dir = self.scene3d_templates_dir().join(&record.id);
        std::fs::create_dir_all(&tpl_dir).map_err(|e| format!("创建模板目录失败: {e}"))?;
        let base_png = misa_rin_formats::export::encode_png_rgba(&base_paint_rgba, pw, ph)
            .map_err(|e| format!("模板底绘编码失败: {e}"))?;
        std::fs::write(tpl_dir.join("base_paint.png"), &base_png)
            .map_err(|e| format!("写入模板底绘失败: {e}"))?;
        std::fs::write(tpl_dir.join("thumb.png"), &thumb_png)
            .map_err(|e| format!("写入模板缩略图失败: {e}"))?;
        if let Some(glb) = emb_glb {
            std::fs::write(tpl_dir.join("model.glb"), glb.as_slice())
                .map_err(|e| format!("写入模板内嵌 GLB 失败: {e}"))?;
        }
        if let Some(meta) = emb_meta {
            std::fs::write(tpl_dir.join("meta.json"), meta.as_slice())
                .map_err(|e| format!("写入模板元数据失败: {e}"))?;
        }
        for (nid, bytes) in emb_atts {
            let safe_nid: String = nid
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            std::fs::write(tpl_dir.join(format!("att_{safe_nid}.glb")), &bytes)
                .map_err(|e| format!("写入模板附件 GLB 失败: {e}"))?;
        }
        let meta_str = serde_json::to_string_pretty(&record)
            .map_err(|e| format!("序列化模板清单失败: {e}"))?;
        std::fs::write(tpl_dir.join("template.json"), meta_str)
            .map_err(|e| format!("写入 template.json 失败: {e}"))?;

        let saved_id = record.id.clone();
        let saved_name = record.name.clone();
        self.scene3d_list_templates();
        self.status_notice = format!("已保存 3D 角色模板: {saved_name}");
        Ok(saved_id)
    }

    pub fn scene3d_load_template(
        &mut self,
        template_id: &str,
        insert_as_new_layer: bool,
    ) -> Result<String, String> {
        let tid = template_id.trim();
        if tid.is_empty() || tid.contains('/') || tid.contains('\\') || tid.contains("..") {
            return Err("无效的模板 ID".to_string());
        }
        let tpl_dir = self.scene3d_templates_dir().join(tid);
        let raw_json = std::fs::read_to_string(tpl_dir.join("template.json"))
            .map_err(|e| format!("未找到角色模板「{tid}」: {e}"))?;
        let rec: Scene3dTemplateRecord =
            serde_json::from_str(&raw_json).map_err(|e| format!("解析角色模板失败: {e}"))?;

        let pw = rec.paint_width.clamp(64, 4096);
        let ph = rec.paint_height.clamp(64, 4096);
        let base_argb = if let Ok(png_bytes) = std::fs::read(tpl_dir.join("base_paint.png")) {
            let decoded = misa_rin_formats::export::decode_bitmap_image(&png_bytes)
                .map_err(|e| format!("解码模板底绘失败: {e}"))?;
            let rgba = if decoded.width == pw && decoded.height == ph {
                decoded.rgba
            } else {
                misa_rin_formats::export::resize_rgba(
                    &decoded.rgba,
                    decoded.width,
                    decoded.height,
                    pw,
                    ph,
                    misa_rin_formats::export::ResampleFilter::Bilinear,
                )
                .map_err(|e| format!("缩放模板底绘失败: {e}"))?
            };
            rgba_slice_to_argb_vec(&rgba, (pw as usize) * (ph as usize))
        } else {
            vec![0u32; (pw as usize) * (ph as usize)]
        };

        let emb_glb = if rec.has_embedded_glb {
            std::fs::read(tpl_dir.join("model.glb")).ok().map(Arc::new)
        } else {
            None
        };
        let emb_meta = if rec.has_embedded_meta {
            std::fs::read(tpl_dir.join("meta.json")).ok().map(Arc::new)
        } else {
            None
        };

        let manifest: Scene3dAttachmentsManifest = rec
            .attachments_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let extra_nodes: Vec<Scene3dSceneNodeRuntime> = manifest
            .nodes
            .into_iter()
            .map(|nrec| {
                let safe_nid: String = nrec
                    .id
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                let glb = if nrec.has_embedded_glb {
                    std::fs::read(tpl_dir.join(format!("att_{safe_nid}.glb")))
                        .ok()
                        .map(Arc::new)
                } else {
                    None
                };
                Scene3dSceneNodeRuntime {
                    record: nrec,
                    embedded_glb: glb,
                    embedded_meta_json: None,
                    asset: None,
                }
            })
            .collect();

        // 构造「锁定底绘子层 + 上方可绘细节子层」工作流
        let base_sub = Scene3dPaintSublayer::new_locked_base(
            generate_scene3d_sublayer_id(),
            "底绘（锁定）",
            pw,
            ph,
            Arc::new(base_argb),
        );
        let top_sub =
            Scene3dPaintSublayer::new_empty(generate_scene3d_sublayer_id(), "眼神/细节层", pw, ph);
        let active_paint_layer_id = top_sub.id.clone();
        let paint_layers = vec![base_sub, top_sub];

        let mut composited = Vec::new();
        composite_paint_sublayers(&paint_layers, pw, ph, None, &mut composited);
        let paint_has_pixels = composited.iter().any(|&p| (p >> 24) != 0);

        let mut new_state = Scene3dLayerState {
            asset_id: rec.asset_id.clone(),
            plugin_id: rec.plugin_id.clone(),
            asset_rel_path: rec.asset_rel_path.clone(),
            asset_sha256: rec.asset_sha256.clone(),
            asset_display_name: rec.asset_display_name.clone(),
            embedded_glb: emb_glb,
            embedded_meta_json: emb_meta,
            asset: None,
            missing_asset: true,
            params: rec.params.clone(),
            paint_width: pw,
            paint_height: ph,
            paint_layers,
            active_paint_layer_id,
            composited_paint: Arc::new(composited),
            paint_has_pixels,
            gbuffer: None,
            interactive_preview: false,
            last_rendered_bbox: None,
            depth_scratch: Vec::new(),
            active_proxy: None,
            extra_nodes,
            show_parent_figure_head: manifest.show_parent_figure_head,
            head_attach_transform: manifest.head_attach_transform,
        };
        let plugins = &self.plugins;
        new_state.try_resolve_asset(&mut |pid, rel| plugins.read_plugin_asset_bytes(pid, rel));

        let history_limit = self.prefs.history_limit as usize;
        let can_apply_in_place = !insert_as_new_layer
            && self
                .active_doc()
                .selected_layer()
                .is_some_and(|l| l.scene_3d.is_some() && !l.locked);

        let result_layer_id = if can_apply_in_place {
            let layer_id = self.active_doc().selected_layer_id.clone();
            let doc = self.active_doc_mut();
            doc.push_undo(history_limit);
            if let Some(idx) = doc.layer_index(&layer_id) {
                doc.layers[idx].scene_3d = Some(Box::new(new_state));
            }
            doc.rerender_3d_layer_full(&layer_id, true);
            layer_id
        } else {
            self.active_doc_mut()
                .insert_3d_layer(rec.name.clone(), new_state, history_limit)
        };

        self.scene3d_preview_initial_meta = None;
        self.schedule_thumbnail_refresh();
        self.maybe_refresh_scene3d_quad_view();
        self.status_notice = format!("已加载 3D 角色模板: {}（底绘已锁定）", rec.name);
        Ok(result_layer_id)
    }

    pub fn scene3d_delete_template(&mut self, template_id: &str) -> Result<(), String> {
        let tid = template_id.trim();
        if tid.is_empty() || tid.contains('/') || tid.contains('\\') || tid.contains("..") {
            return Err("无效的模板 ID".to_string());
        }
        let tpl_dir = self.scene3d_templates_dir().join(tid);
        if tpl_dir.exists() {
            std::fs::remove_dir_all(&tpl_dir).map_err(|e| format!("删除角色模板失败: {e}"))?;
        }
        self.scene3d_list_templates();
        self.status_notice = "已删除 3D 角色模板".to_string();
        Ok(())
    }

    // ========================================================================
    // V2: 四视图面板（All Sides View）
    // ========================================================================

    pub fn scene3d_set_quad_view_open(&mut self, open: bool) -> Result<(), String> {
        self.scene3d_quad_view_open = open;
        if open {
            let _ = self.scene3d_refresh_quad_view();
        }
        Ok(())
    }

    pub fn maybe_refresh_scene3d_quad_view(&mut self) {
        if self.scene3d_quad_view_open {
            let _ = self.scene3d_refresh_quad_view();
        }
    }

    pub fn scene3d_refresh_quad_view(&mut self) -> Result<(), String> {
        let buffers = {
            let Some(layer) = self.active_doc().selected_layer() else {
                return Err("当前没有选中图层".to_string());
            };
            let Some(s3d) = layer.scene_3d.as_deref() else {
                return Err("当前选中图层不是 3D 图层".to_string());
            };
            if s3d.missing_asset || s3d.asset.is_none() {
                return Err("当前 3D 图层资产缺失".to_string());
            }
            s3d.render_quad_view_buffers(SCENE3D_QUAD_VIEW_PANE_SIZE, SCENE3D_QUAD_VIEW_PANE_SIZE)
                .ok_or("四视图渲染失败")?
        };
        let slots = [
            "scene3d/quad/current",
            "scene3d/quad/front",
            "scene3d/quad/side",
            "scene3d/quad/top",
        ];
        let mut urls = [
            crate::mem_images::blank_placeholder(),
            crate::mem_images::blank_placeholder(),
            crate::mem_images::blank_placeholder(),
            crate::mem_images::blank_placeholder(),
        ];
        for (i, buf) in buffers.iter().enumerate() {
            let rgba = argb_slice_to_rgba_vec(buf);
            let png = misa_rin_formats::export::encode_png_rgba(
                &rgba,
                SCENE3D_QUAD_VIEW_PANE_SIZE,
                SCENE3D_QUAD_VIEW_PANE_SIZE,
            )
            .map_err(|e| format!("四视图 PNG 编码失败: {e}"))?;
            urls[i] = crate::mem_images::put_png(slots[i], png);
        }
        self.scene3d_quad_view_urls = urls;
        self.scene3d_quad_view_version = self.scene3d_quad_view_version.saturating_add(1);
        Ok(())
    }

    pub fn scene3d_quad_view_orbit(&mut self, pane: &str, dx: f64, dy: f64) -> Result<(), String> {
        if !dx.is_finite() || !dy.is_finite() {
            return Ok(());
        }
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let pane_key = pane.trim().to_ascii_lowercase();

        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let prev_cam = s3d.params.camera;
            let (dyaw, dpitch, droll) = match pane_key.as_str() {
                "top" => (-(dx as f32) * 0.45, -(dy as f32) * 0.25, 0.0),
                "side" => (-(dx as f32) * 0.35, -(dy as f32) * 0.40, 0.0),
                _ => (-(dx as f32) * 0.35, -(dy as f32) * 0.35, 0.0),
            };
            let mut yaw = s3d.params.camera.yaw_deg + dyaw;
            while yaw > 180.0 {
                yaw -= 360.0;
            }
            while yaw < -180.0 {
                yaw += 360.0;
            }
            s3d.params.camera.yaw_deg = yaw;
            s3d.params.camera.pitch_deg = (s3d.params.camera.pitch_deg + dpitch).clamp(-84.0, 84.0);
            s3d.params.camera.roll_deg += droll;
            (before, s3d.params.camera != prev_cam)
        };

        if changed {
            self.active_doc_mut()
                .rerender_3d_layer_full(&layer_id, true);
            self.active_doc_mut()
                .push_scene3d_meta_undo(layer_id, before, history_limit);
            self.schedule_thumbnail_refresh();
            let _ = self.scene3d_refresh_quad_view();
        }
        Ok(())
    }

    // ========================================================================
    // V2: 画布 3D Gizmo 模式切换
    // ========================================================================
}

/// 扫描 `<user_data_dir>/scene3d_templates/` 目录并构建协议层模板摘要列表（缩略图注册至 `mem_images`）。
pub fn scan_scene3d_templates(dir: &Path) -> Vec<Scene3dTemplateSummary> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut rows: Vec<(u64, Scene3dTemplateSummary)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(path.join("template.json")) else {
            continue;
        };
        let Ok(rec) = serde_json::from_str::<Scene3dTemplateRecord>(&raw) else {
            continue;
        };
        let thumb_file = path.join("thumb.png");
        let thumb_url = if let Ok(png) = std::fs::read(&thumb_file) {
            crate::mem_images::put_png(&format!("scene3d/tpl/{}", rec.id), png)
        } else {
            crate::mem_images::blank_placeholder()
        };
        rows.push((
            rec.created_at_micros,
            Scene3dTemplateSummary {
                id: rec.id,
                name: rec.name,
                asset_display_name: rec.asset_display_name,
                thumb_url,
                thumb_path: thumb_file.to_string_lossy().to_string(),
            },
        ));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    rows.into_iter().map(|(_, s)| s).collect()
}
