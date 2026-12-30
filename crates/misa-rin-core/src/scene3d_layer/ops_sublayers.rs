use std::sync::Arc;

use misa_rin_creative::Scene3dPaintSublayer;

use super::codec::{argb_slice_to_rgba_vec, rgba_slice_to_argb_vec};
use super::generate_scene3d_sublayer_id;

impl crate::core_state::CoreState {
    pub fn scene3d_add_paint_sublayer(&mut self, name: &str) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let (before, new_id) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let sub_name = if name.trim().is_empty() {
                format!("自绘层 {}", s3d.paint_layers.len() + 1)
            } else {
                name.trim().to_string()
            };
            let sub = Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                sub_name,
                s3d.paint_width,
                s3d.paint_height,
            );
            let new_id = sub.id.clone();
            s3d.paint_layers.push(sub);
            s3d.active_paint_layer_id = new_id.clone();
            (before, new_id)
        };
        self.active_doc_mut()
            .push_scene3d_meta_undo(layer_id, before, history_limit);
        Ok(new_id)
    }

    pub fn scene3d_select_paint_sublayer(&mut self, sublayer_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let doc = self.active_doc_mut();
        let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
        let s3d = doc.layers[idx]
            .scene_3d
            .as_deref_mut()
            .ok_or("图层不是 3D 图层")?;
        if !s3d.paint_layers.iter().any(|l| l.id == sublayer_id) {
            return Err(format!("未找到 3D 自绘子层: {sublayer_id}"));
        }
        s3d.active_paint_layer_id = sublayer_id.to_string();
        Ok(())
    }

    pub fn scene3d_toggle_paint_sublayer_visible(
        &mut self,
        sublayer_id: &str,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == sublayer_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {sublayer_id}"))?;
            sub.visible = !sub.visible;
            before
        };
        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_set_paint_sublayer_opacity(
        &mut self,
        sublayer_id: &str,
        opacity: f64,
    ) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let op = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0) as f32
        } else {
            return Ok(());
        };
        let (before, changed) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == sublayer_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {sublayer_id}"))?;
            if (sub.opacity - op).abs() <= 1e-4 {
                (before, false)
            } else {
                sub.opacity = op;
                (before, true)
            }
        };
        if !changed {
            return Ok(());
        }
        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_rename_paint_sublayer(
        &mut self,
        sublayer_id: &str,
        name: &str,
    ) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("子层名称不能为空".to_string());
        }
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
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == sublayer_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {sublayer_id}"))?;
            if sub.name == trimmed {
                (before, false)
            } else {
                sub.name = trimmed.to_string();
                (before, true)
            }
        };
        if changed {
            self.active_doc_mut()
                .push_scene3d_meta_undo(layer_id, before, history_limit);
        }
        Ok(())
    }

    pub fn scene3d_clear_paint_sublayer(&mut self, sublayer_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let target_id = if sublayer_id.trim().is_empty() {
                s3d.active_paint_layer_id.clone()
            } else {
                sublayer_id.to_string()
            };
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == target_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {target_id}"))?;
            if sub.locked || sub.base_locked {
                return Err(format!("自绘子层「{}」已锁定，请先解锁后再清空", sub.name));
            }
            let len = (sub.width as usize).saturating_mul(sub.height as usize);
            sub.pixels = Arc::new(vec![0u32; len]);
            before
        };
        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_delete_paint_sublayer(&mut self, sublayer_id: &str) -> Result<(), String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let history_limit = self.prefs.history_limit as usize;
        let before = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let target_pos = s3d
                .paint_layers
                .iter()
                .position(|l| l.id == sublayer_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {sublayer_id}"))?;
            if s3d.paint_layers[target_pos].locked || s3d.paint_layers[target_pos].base_locked {
                return Err(format!(
                    "自绘子层「{}」已锁定，请先解锁后再删除",
                    s3d.paint_layers[target_pos].name
                ));
            }
            if s3d.paint_layers.len() <= 1 {
                // 至少保留 1 个自绘子层：仅清空像素内容
                let sub = &mut s3d.paint_layers[0];
                let len = (sub.width as usize).saturating_mul(sub.height as usize);
                sub.pixels = Arc::new(vec![0u32; len]);
            } else {
                s3d.paint_layers.remove(target_pos);
                s3d.ensure_valid_active_sublayer();
            }
            before
        };
        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        Ok(())
    }

    pub fn scene3d_export_paint_sublayer_png(
        &mut self,
        sublayer_id: &str,
        path: &str,
    ) -> Result<(), String> {
        let Some(layer) = self.active_doc().selected_layer() else {
            return Err("当前没有选中图层".to_string());
        };
        let Some(s3d) = layer.scene_3d.as_deref() else {
            return Err("当前选中图层不是 3D 图层".to_string());
        };
        let target_id = if sublayer_id.trim().is_empty() {
            s3d.active_paint_layer_id.as_str()
        } else {
            sublayer_id.trim()
        };
        let sub = s3d
            .paint_layers
            .iter()
            .find(|l| l.id == target_id)
            .ok_or_else(|| format!("未找到 3D 自绘子层: {target_id}"))?;
        let rgba = argb_slice_to_rgba_vec(&sub.pixels);
        let png = misa_rin_formats::export::encode_png_rgba(&rgba, sub.width, sub.height)
            .map_err(|e| e.to_string())?;
        crate::file_io::write_bytes(path, &png).map_err(|e| e.message)?;
        self.status_notice = format!("已导出 3D 自绘子层贴图: {}", sub.name);
        Ok(())
    }

    pub fn scene3d_import_paint_sublayer_png(&mut self, path: &str) -> Result<String, String> {
        let layer_id = self.require_editable_active_scene3d_layer()?;
        let bytes = crate::file_io::read_bytes(path).map_err(|e| e.message)?;
        let decoded = misa_rin_formats::export::decode_bitmap_image(&bytes)
            .map_err(|e| format!("PNG 解码失败: {e}"))?;
        let display_file = crate::file_io::display_name(path);
        let stem = std::path::Path::new(&display_file)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("导入贴图")
            .to_string();

        let history_limit = self.prefs.history_limit as usize;
        let (before, new_id) = {
            let doc = self.active_doc_mut();
            let idx = doc.layer_index(&layer_id).ok_or("未找到 3D 图层")?;
            let s3d = doc.layers[idx]
                .scene_3d
                .as_deref_mut()
                .ok_or("图层不是 3D 图层")?;
            let before = s3d.meta_snapshot();
            let pw = s3d.paint_width;
            let ph = s3d.paint_height;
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
                .map_err(|e| format!("缩放导入贴图失败: {e}"))?
            };
            let argb = rgba_slice_to_argb_vec(&rgba, (pw as usize) * (ph as usize));
            let new_id = generate_scene3d_sublayer_id();
            s3d.paint_layers.push(Scene3dPaintSublayer {
                id: new_id.clone(),
                name: stem.clone(),
                visible: true,
                opacity: 1.0,
                locked: false,
                base_locked: false,
                width: pw,
                height: ph,
                pixels: Arc::new(argb),
            });
            s3d.active_paint_layer_id = new_id.clone();
            (before, new_id)
        };

        let doc = self.active_doc_mut();
        doc.recomposite_3d_layer_paint(&layer_id, true);
        doc.push_scene3d_meta_undo(layer_id, before, history_limit);
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("已导入 3D 自绘子层: {stem}");
        Ok(new_id)
    }

    pub fn scene3d_set_paint_sublayer_locked(
        &mut self,
        sublayer_id: &str,
        locked: bool,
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
            let target_id = if sublayer_id.trim().is_empty() {
                s3d.active_paint_layer_id.clone()
            } else {
                sublayer_id.trim().to_string()
            };
            let sub = s3d
                .paint_layers
                .iter_mut()
                .find(|l| l.id == target_id)
                .ok_or_else(|| format!("未找到 3D 自绘子层: {target_id}"))?;
            let cur_eff = sub.locked || sub.base_locked;
            if cur_eff == locked && sub.locked == locked {
                (before, false)
            } else {
                sub.locked = locked;
                if !locked {
                    sub.base_locked = false;
                }
                (before, true)
            }
        };
        if changed {
            self.active_doc_mut()
                .push_scene3d_meta_undo(layer_id, before, history_limit);
        }
        Ok(())
    }
}
