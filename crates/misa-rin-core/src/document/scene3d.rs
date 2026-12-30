//! Universal 3D layer runtime operations, LT line extraction, and screen-space stroke proxy.

use super::*;

impl LiveDocument {
    // -------------------------------------------------------------------------
    // Universal 3D Layer Runtime Operations & Screen-Space Stroke Proxy
    // -------------------------------------------------------------------------

    /// 尝试解析文档中所有缺资产或未建 G-Buffer 的 3D 图层，返回本次成功恢复的图层数。
    pub fn resolve_scene3d_assets<F>(&mut self, resolve_plugin_file: &mut F) -> usize
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        let doc_w = self.width;
        let doc_h = self.height;
        let mut resolved = 0usize;
        for layer in &mut self.layers {
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                continue;
            };
            let was_missing = s3d.missing_asset || s3d.gbuffer.is_none();
            if was_missing && s3d.try_resolve_asset(resolve_plugin_file) {
                if let Some((rendered, bbox)) = s3d.render_full(doc_w, doc_h) {
                    layer.pixels = Arc::new(rendered).into();
                    layer.pixel_gen = alloc_pixel_gen();
                    layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                        Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
                    } else {
                        None
                    };
                    layer.content_bbox_dirty = false;
                    layer.thumb_dirty = true;
                    resolved += 1;
                }
            }
        }
        if resolved > 0 {
            self.mark_changed(false);
        }
        resolved
    }

    /// 在当前选中图层上方插入一个通用 3D 图层并渲染首帧（压入 Full Undo）。
    pub fn insert_3d_layer(
        &mut self,
        name: impl Into<String>,
        mut state: Scene3dLayerState,
        history_limit: usize,
    ) -> String {
        self.push_undo(history_limit);
        let doc_w = self.width;
        let doc_h = self.height;
        let mut layer = LiveLayer::blank(name, doc_w, doc_h);
        if let Some((rendered, bbox)) = state.render_full(doc_w, doc_h) {
            layer.pixels = Arc::new(rendered).into();
            layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
            } else {
                None
            };
            layer.content_bbox_dirty = false;
        }
        layer.scene_3d = Some(Box::new(state));
        layer.thumb_dirty = true;
        let new_id = layer.id.clone();
        let insert_pos = self
            .selected_layer_index()
            .map(|i| i + 1)
            .unwrap_or(self.layers.len());
        self.layers.insert(insert_pos, layer);
        self.selected_layer_id = new_id.clone();
        self.mark_changed(true);
        new_id
    }

    /// 在指定 3D 图层上方一次性原子插入 LT 转换生成的「3D 网点阴影」与「3D 线稿（矢量）」图层（单条 Undo）。
    /// 返回 `(line_layer_id, tone_layer_id)`。
    pub fn insert_scene3d_lt_layers_above(
        &mut self,
        source_layer_id: &str,
        line_layer_name: String,
        line_pixels: Vec<u32>,
        vector_strokes: Option<Vec<Vec<[f32; 2]>>>,
        tone_layer: Option<(String, Vec<u32>)>,
        history_limit: usize,
    ) -> Option<(String, Option<String>)> {
        let base_idx = self.layer_index(source_layer_id)?;
        let doc_w = self.width;
        let doc_h = self.height;
        let expected = (doc_w as usize).saturating_mul(doc_h as usize);
        if expected == 0 || line_pixels.len() < expected {
            return None;
        }
        self.push_undo(history_limit);

        let mut insert_at = base_idx + 1;
        let mut tone_id = None;
        if let Some((tone_name, tone_px)) = tone_layer {
            if tone_px.len() >= expected {
                let mut tlayer = LiveLayer::blank(tone_name, doc_w, doc_h);
                tlayer.pixels = Arc::new(tone_px).into();
                tlayer.content_bbox_dirty = true;
                tlayer.ensure_content_bbox(doc_w, doc_h);
                tlayer.thumb_dirty = true;
                tone_id = Some(tlayer.id.clone());
                self.layers.insert(insert_at, tlayer);
                insert_at += 1;
            }
        }

        let mut llayer = LiveLayer::blank(line_layer_name, doc_w, doc_h);
        llayer.pixels = Arc::new(line_pixels).into();
        llayer.vector_strokes = vector_strokes.map(Arc::new);
        llayer.content_bbox_dirty = true;
        llayer.ensure_content_bbox(doc_w, doc_h);
        llayer.thumb_dirty = true;
        let line_id = llayer.id.clone();
        self.layers.insert(insert_at, llayer);
        self.selected_layer_id = line_id.clone();
        self.mark_changed(true);
        Some((line_id, tone_id))
    }

    /// 保存、复制及结构编辑可以发生在抬笔前。仅恢复真正写入过预览的图层，
    /// 保留缺失模型的冻结位图及正在绘制的屏幕代理。
    pub(super) fn finish_3d_previews(&mut self) {
        for idx in 0..self.layers.len() {
            let layer = &self.layers[idx];
            if layer.scene_3d.as_ref().is_some_and(|s| {
                s.interactive_preview
                    && !s.missing_asset
                    && s.asset.is_some()
                    && s.active_proxy.is_none()
            }) {
                let id = layer.id.clone();
                self.rerender_3d_layer_full(&id, false);
            }
        }
    }

    /// 完整重渲染指定 3D 图层（当相机/光照/描边/参考线/视角形变变化时调用），并返回前后 bbox 并集。
    pub fn rerender_3d_layer_full(&mut self, layer_id: &str, bump_dirty: bool) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let doc_w = self.width;
        let doc_h = self.height;
        let dirty = {
            let layer = &mut self.layers[idx];
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            if s3d.missing_asset {
                return false;
            }
            let old_bbox = s3d
                .last_rendered_bbox
                .or_else(|| s3d.gbuffer.as_ref().map(|g| g.bbox));
            let Some((rendered, new_bbox)) = s3d.render_full(doc_w, doc_h) else {
                return false;
            };
            s3d.interactive_preview = false;
            layer.pixels = Arc::new(rendered).into();
            layer.pixel_gen = alloc_pixel_gen();
            layer.content_bbox = if new_bbox.2 > 0 && new_bbox.3 > 0 {
                Some((
                    new_bbox.0,
                    new_bbox.1,
                    new_bbox.0 + new_bbox.2,
                    new_bbox.1 + new_bbox.3,
                ))
            } else {
                None
            };
            layer.content_bbox_dirty = false;
            layer.thumb_dirty = true;
            union_xywh(old_bbox, Some(new_bbox))
        };
        if let Some((x, y, w, h)) = dirty {
            self.mark_layer_changed_rect(
                layer_id,
                x as i32,
                y as i32,
                (x + w) as i32,
                (y + h) as i32,
                bump_dirty,
            );
        } else {
            self.mark_changed(bump_dirty);
        }
        true
    }

    /// 交互拖拽快速重渲染指定 3D 图层：原地复用 `layer.pixels` 与 `depth_scratch`，
    /// 跳过 G-Buffer 与 `TransformedSurfaceCache` 构建，仅标脏前后 bbox 并集。
    pub fn rerender_3d_layer_interactive(&mut self, layer_id: &str, bump_dirty: bool) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let doc_w = self.width;
        let doc_h = self.height;
        let expected_len = (doc_w as usize).saturating_mul(doc_h as usize);
        if expected_len == 0 {
            return false;
        }
        let dirty = {
            let layer = &mut self.layers[idx];
            let content_prev = layer.content_bbox.and_then(|(x0, y0, x1, y1)| {
                if x1 > x0 && y1 > y0 {
                    Some((x0, y0, x1 - x0, y1 - y0))
                } else {
                    None
                }
            });
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            if s3d.missing_asset {
                return false;
            }
            let pixels = Arc::make_mut(&mut layer.pixels);
            let fallback_prev = if pixels.len() != expected_len {
                pixels.clear();
                pixels.resize(expected_len, 0);
                None
            } else {
                content_prev.or(Some((0, 0, doc_w, doc_h)))
            };
            let Some((old_bbox, new_bbox)) =
                s3d.render_interactive_into(doc_w, doc_h, fallback_prev, pixels)
            else {
                return false;
            };
            s3d.interactive_preview = true;
            layer.pixel_gen = alloc_pixel_gen();
            layer.content_bbox = if new_bbox.2 > 0 && new_bbox.3 > 0 {
                Some((
                    new_bbox.0,
                    new_bbox.1,
                    new_bbox.0 + new_bbox.2,
                    new_bbox.1 + new_bbox.3,
                ))
            } else {
                None
            };
            layer.content_bbox_dirty = false;
            layer.thumb_dirty = true;
            union_xywh(old_bbox, Some(new_bbox))
        };
        if let Some((x, y, w, h)) = dirty {
            self.mark_layer_changed_rect(
                layer_id,
                x as i32,
                y as i32,
                (x + w) as i32,
                (y + h) as i32,
                bump_dirty,
            );
        } else {
            self.mark_changed(bump_dirty);
        }
        true
    }

    /// 仅重合成指定 3D 图层的自绘子层栈并走 G-Buffer 微秒级刷新画布像素。
    pub fn recomposite_3d_layer_paint(&mut self, layer_id: &str, bump_dirty: bool) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let doc_w = self.width;
        let doc_h = self.height;
        let dirty = {
            let layer = &mut self.layers[idx];
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            if s3d.missing_asset {
                return false;
            }
            s3d.recomposite_paint_layers(None);
            let rect = if s3d.gbuffer.is_some() {
                let pixels = Arc::make_mut(&mut layer.pixels);
                layer.pixel_gen = alloc_pixel_gen();
                s3d.recomposite_from_gbuffer(pixels, None)
            } else if let Some((rendered, bbox)) = s3d.render_full(doc_w, doc_h) {
                s3d.interactive_preview = false;
                layer.pixels = Arc::new(rendered).into();
                layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                    Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
                } else {
                    None
                };
                layer.content_bbox_dirty = false;
                Some(bbox)
            } else {
                None
            };
            layer.thumb_dirty = true;
            rect
        };
        if let Some((x, y, w, h)) = dirty {
            self.mark_layer_changed_rect(
                layer_id,
                x as i32,
                y as i32,
                (x + w) as i32,
                (y + h) as i32,
                bump_dirty,
            );
        } else {
            self.mark_changed(bump_dirty);
        }
        true
    }

    /// 从当前选中 3D 图层的相机一键生成/同步 MisaRin2 透视尺并设为可见与启用（入 Undo 栈）。
    pub fn sync_perspective_from_active_3d(&mut self, history_limit: usize) -> Result<u8, String> {
        let Some(layer) = self.selected_layer() else {
            return Err("当前没有选中图层".to_string());
        };
        let Some(s3d) = layer.scene_3d.as_deref() else {
            return Err("当前选中图层不是 3D 图层".to_string());
        };
        let synced =
            compute_perspective_guide_from_camera(&s3d.params.camera, self.width, self.height);
        let before = sanitize_perspective_guide(&self.perspective);
        self.perspective.mode = match synced.mode {
            1 => CreativePerspectiveMode::OnePoint,
            2 => CreativePerspectiveMode::TwoPoint,
            _ => CreativePerspectiveMode::ThreePoint,
        };
        self.perspective.horizon_y = synced.horizon_y;
        self.perspective.vp1 = Point2::new(synced.vp1.0, synced.vp1.1);
        self.perspective.vp2 = synced.vp2.map(|(x, y)| Point2::new(x, y));
        self.perspective.vp3 = synced.vp3.map(|(x, y)| Point2::new(x, y));
        self.perspective.visible = true;
        self.perspective.enabled = true;
        self.perspective.reset_lock();
        self.push_perspective_undo(before, history_limit);
        self.mark_overlay_changed();
        Ok(synced.mode)
    }

    /// 栅格化指定 3D 图层为普通像素图层（保留当前渲染像素，移除 `scene_3d`，压入 Full Undo）。
    pub fn rasterize_3d_layer(
        &mut self,
        layer_id: &str,
        history_limit: usize,
    ) -> Result<(), String> {
        let Some(idx) = self.layer_index(layer_id) else {
            return Err("未找到目标图层".to_string());
        };
        if self.layers[idx].scene_3d.is_none() {
            return Err("目标图层不是 3D 图层".to_string());
        }
        if self.layers[idx].locked {
            return Err("图层已锁定，无法栅格化".to_string());
        }
        self.push_undo(history_limit);
        if let Some(layer) = self.layers.get_mut(idx) {
            if let Some(s3d) = layer.scene_3d.as_deref_mut() {
                if let Some(proxy) = s3d.active_proxy.take() {
                    layer.pixels = proxy.saved_rendered_pixels.into();
                    layer.pixel_gen = alloc_pixel_gen();
                }
            }
            layer.scene_3d = None;
            layer.thumb_dirty = true;
        }
        self.mark_changed(true);
        Ok(())
    }

    /// 检查指定图层是否处于活动 3D 屏幕空间代理绘制状态。
    pub fn has_active_3d_stroke_proxy(&self, layer_id: &str) -> bool {
        self.layer_index(layer_id)
            .and_then(|i| self.layers[i].scene_3d.as_deref())
            .is_some_and(|s| s.active_proxy.is_some())
    }

    /// 启动 3D 图层落笔屏幕空间代理绘制会话：
    /// - `Overlay`：将 `layer.pixels` 替换为透明临时画布，原有激活子层并入 `other_below_paint`；
    /// - `Replace`：将激活自绘子层无光照投影写入 `layer.pixels` 并保存 `proxy_base_argb`。
    pub fn begin_3d_stroke_proxy(&mut self, layer_id: &str, mode: Scene3dProxyMode) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let doc_w = self.width;
        let doc_h = self.height;
        let canvas_len = (doc_w as usize).saturating_mul(doc_h as usize);
        if canvas_len == 0 {
            return false;
        }

        let layer = &mut self.layers[idx];
        let Some(s3d) = layer.scene_3d.as_deref_mut() else {
            return false;
        };
        if s3d.missing_asset || s3d.asset.is_none() {
            return false;
        }
        if s3d.active_proxy.is_some() {
            return true;
        }
        if s3d
            .gbuffer
            .as_ref()
            .is_none_or(|g| g.surface.primitives.is_empty())
        {
            if let Some((rendered, bbox)) = s3d.render_full(doc_w, doc_h) {
                s3d.interactive_preview = false;
                layer.pixels = Arc::new(rendered).into();
                layer.pixel_gen = alloc_pixel_gen();
                layer.content_bbox = if bbox.2 > 0 && bbox.3 > 0 {
                    Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3))
                } else {
                    None
                };
                layer.content_bbox_dirty = false;
            }
        }
        let Some(gb) = s3d.gbuffer.clone() else {
            return false;
        };
        s3d.ensure_valid_active_sublayer();
        let Some(active_idx) = s3d.active_sublayer_index() else {
            return false;
        };
        if s3d.paint_layers[active_idx].locked || s3d.paint_layers[active_idx].base_locked {
            return false;
        }
        let pw = s3d.paint_width;
        let ph = s3d.paint_height;
        let sublayer_id = s3d.paint_layers[active_idx].id.clone();

        let mut other_below_paint = Vec::new();
        let mut other_above_paint = Vec::new();
        let saved_rendered_pixels = Arc::clone(&layer.pixels);
        let preview_argb = (*saved_rendered_pixels).clone();

        let (proxy_pixels, proxy_base_argb) = match mode {
            Scene3dProxyMode::Overlay => {
                composite_paint_sublayers(
                    &s3d.paint_layers[0..=active_idx],
                    pw,
                    ph,
                    None,
                    &mut other_below_paint,
                );
                composite_paint_sublayers(
                    &s3d.paint_layers[(active_idx + 1)..],
                    pw,
                    ph,
                    None,
                    &mut other_above_paint,
                );
                (vec![0u32; canvas_len], None)
            }
            Scene3dProxyMode::Replace => {
                composite_paint_sublayers(
                    &s3d.paint_layers[0..active_idx],
                    pw,
                    ph,
                    None,
                    &mut other_below_paint,
                );
                composite_paint_sublayers(
                    &s3d.paint_layers[(active_idx + 1)..],
                    pw,
                    ph,
                    None,
                    &mut other_above_paint,
                );
                let mut unlit = vec![0u32; canvas_len];
                project_paint_sublayer_unlit_to_canvas(
                    &gb,
                    s3d.paint_layers[active_idx].pixels.as_slice(),
                    pw,
                    ph,
                    &mut unlit,
                );
                let base = unlit.clone();
                (unlit, Some(base))
            }
        };

        layer.pixels = Arc::new(proxy_pixels).into();
        layer.content_bbox = None;
        layer.content_bbox_dirty = true;
        s3d.active_proxy = Some(Box::new(Active3dStrokeProxy {
            mode,
            sublayer_id,
            saved_rendered_pixels,
            other_below_paint,
            other_above_paint,
            proxy_base_argb,
            preview_argb,
        }));
        true
    }

    /// 抬笔/提交 3D 代理笔划：
    /// 1. 将 `layer.pixels` 中的屏幕空间代理笔划回投到激活 UV 自绘子层（含 3D 模型空间对称 `symmetry_x`）；
    /// 2. 提取实际改动的 64×64 UV 瓦片压入 `HistoryEntry::Scene3dPaintTiles`；
    /// 3. 局部重合成 `composited_paint`，用 G-Buffer 微秒级刷新 `layer.pixels` 并标脏。
    pub fn commit_3d_stroke_proxy(
        &mut self,
        layer_id: &str,
        dirty_canvas_rect: Option<(u32, u32, u32, u32)>,
        history_limit: usize,
    ) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let (tile_delta_opt, refresh_rect) = {
            let layer = &mut self.layers[idx];
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            let Some(proxy) = s3d.active_proxy.take() else {
                return false;
            };
            let proxy_argb =
                std::mem::replace(&mut layer.pixels, proxy.saved_rendered_pixels.into());
            let Some(gb) = s3d.gbuffer.clone() else {
                return false;
            };
            let Some(sub_idx) = s3d
                .paint_layers
                .iter()
                .position(|p| p.id == proxy.sublayer_id)
                .or_else(|| s3d.active_sublayer_index())
            else {
                return false;
            };
            if s3d.paint_layers[sub_idx].locked || s3d.paint_layers[sub_idx].base_locked {
                return false;
            }
            let pw = s3d.paint_width;
            let ph = s3d.paint_height;
            let sublayer_id = s3d.paint_layers[sub_idx].id.clone();
            let symmetry_x = s3d.params.symmetry_x;

            let before_sub_pixels = s3d.paint_layers[sub_idx].pixels.clone();
            let uv_dirty = {
                let target = Arc::make_mut(&mut s3d.paint_layers[sub_idx].pixels);
                bake_screen_proxy_to_paint_sublayer(
                    &gb,
                    proxy_argb.as_slice(),
                    proxy.proxy_base_argb.as_deref(),
                    proxy.mode,
                    dirty_canvas_rect.or(Some(gb.bbox)),
                    symmetry_x,
                    target,
                    pw,
                    ph,
                )
            };

            let tiles = if let Some(uv_rect) = uv_dirty {
                extract_changed_uv_tiles(
                    before_sub_pixels.as_slice(),
                    s3d.paint_layers[sub_idx].pixels.as_slice(),
                    pw,
                    ph,
                    uv_rect,
                )
            } else {
                Vec::new()
            };
            drop(before_sub_pixels);

            if !tiles.is_empty() {
                if let Some(uv_rect) = uv_dirty {
                    s3d.recomposite_paint_layers(Some(uv_rect));
                } else {
                    s3d.recomposite_paint_layers(None);
                }
                let pixels = Arc::make_mut(&mut layer.pixels);
                layer.pixel_gen = alloc_pixel_gen();
                let rect = s3d.recomposite_from_gbuffer(pixels, Some(gb.bbox));
                layer.content_bbox = if gb.bbox.2 > 0 && gb.bbox.3 > 0 {
                    Some((
                        gb.bbox.0,
                        gb.bbox.1,
                        gb.bbox.0 + gb.bbox.2,
                        gb.bbox.1 + gb.bbox.3,
                    ))
                } else {
                    None
                };
                layer.content_bbox_dirty = false;
                layer.thumb_dirty = true;
                (
                    Some(Scene3dPaintTileDelta {
                        layer_id: layer_id.to_string(),
                        sublayer_id,
                        width: pw,
                        height: ph,
                        tiles,
                        revision: 0,
                    }),
                    rect.or(Some(gb.bbox)),
                )
            } else {
                // 笔划未落在模型上或未产生像素变化：已还原原渲染像素
                (None, dirty_canvas_rect.or(Some(gb.bbox)))
            }
        };

        let committed = if let Some(delta) = tile_delta_opt {
            self.push_scene3d_paint_tiles_undo(delta, history_limit);
            true
        } else {
            false
        };
        if let Some((x, y, w, h)) = refresh_rect {
            if w > 0 && h > 0 {
                self.mark_layer_changed_rect(
                    layer_id,
                    x as i32,
                    y as i32,
                    (x + w) as i32,
                    (y + h) as i32,
                    committed,
                );
            }
        }
        committed
    }

    /// 取消进行中的 3D 代理笔划，无损恢复落笔前的渲染帧像素。
    pub fn cancel_3d_stroke_proxy(&mut self, layer_id: &str) -> bool {
        let Some(idx) = self.layer_index(layer_id) else {
            return false;
        };
        let refresh_rect = {
            let layer = &mut self.layers[idx];
            let Some(s3d) = layer.scene_3d.as_deref_mut() else {
                return false;
            };
            let Some(proxy) = s3d.active_proxy.take() else {
                return false;
            };
            layer.pixels = proxy.saved_rendered_pixels.into();
            layer.pixel_gen = alloc_pixel_gen();
            layer.thumb_dirty = true;
            s3d.gbuffer.as_ref().map(|g| g.bbox)
        };
        if let Some((x, y, w, h)) = refresh_rect {
            if w > 0 && h > 0 {
                self.mark_layer_changed_rect(
                    layer_id,
                    x as i32,
                    y as i32,
                    (x + w) as i32,
                    (y + h) as i32,
                    false,
                );
            }
        } else {
            self.mark_changed(false);
        }
        true
    }
}

#[cfg(test)]
#[test]
fn scene3d_preview_is_finalized_for_save_export_copy_and_rasterize() {
    // One self-contained triangle, so CI needs neither a plugin nor a GPU.
    let mut json = br#"{
        "asset":{"version":"2.0"},"nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "buffers":[{"byteLength":36}],
        "bufferViews":[{"buffer":0,"byteLength":36}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}]
    }"#
    .to_vec();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut glb = Vec::new();
    for word in [
        0x46546c67u32,
        2,
        64 + json.len() as u32,
        json.len() as u32,
        0x4e4f534a,
    ] {
        glb.extend(word.to_le_bytes());
    }
    glb.extend(json);
    glb.extend(36u32.to_le_bytes());
    glb.extend(0x004e4942u32.to_le_bytes());
    for value in [-1f32, -1., 0., 1., -1., 0., 0., 1., 0.] {
        glb.extend(value.to_le_bytes());
    }
    let asset = misa_rin_creative::Scene3dAsset::from_glb_bytes(&glb, None).unwrap();
    let state = Scene3dLayerState::new_with_asset(
        Arc::new(asset),
        "triangle".into(),
        None,
        None,
        None,
        "triangle".into(),
        Some(Arc::new(glb)),
        None,
        256,
        &[],
    );
    let mut doc = LiveDocument::new("preview", 96, 96, 0);
    let id = doc.insert_3d_layer("preview", state, 8);
    let idx = doc.layer_index(&id).unwrap();
    let full = doc.layers[idx].pixels.to_vec();
    let surface = full.iter().position(|&c| c != 0).expect("visible triangle");
    let rgba = argb_to_rgba(&full);
    let composite = doc.ensure_composite_rgba(false);
    let preview = |doc: &mut LiveDocument| {
        assert!(doc.rerender_3d_layer_interactive(&id, false));
        // Force a difference even when a software renderer produced the preview.
        doc.layers[idx].pixels_mut()[surface] = 0xffff00ff;
        doc.mark_changed(false);
        doc.ensure_composite_cache_rgba();
        assert_ne!(doc.composite_cache_rgba, composite);
    };

    preview(&mut doc);
    let saved = doc.to_project_document();
    assert_eq!(saved.layers[idx].bitmap.as_ref().unwrap(), &rgba);
    preview(&mut doc);
    let exported = doc.export_document_view();
    assert_eq!(exported.layers[idx].bitmap.as_ref().unwrap(), &rgba);
    preview(&mut doc);
    assert_eq!(doc.copy_selected_region().unwrap().pixels, full);
    preview(&mut doc);
    assert_eq!(doc.ensure_composite_rgba(false), composite);

    // An absent G-buffer alone must not trigger another render or overwrite pixels.
    doc.layers[idx].scene_3d.as_mut().unwrap().gbuffer = None;
    let generation = doc.layers[idx].pixel_gen;
    let _ = doc.to_project_document();
    assert_eq!(doc.layers[idx].pixel_gen, generation);

    preview(&mut doc);
    doc.rasterize_3d_layer(&id, 8).unwrap();
    assert!(doc.layers[idx].scene_3d.is_none());
    assert_eq!(doc.layers[idx].pixels.as_slice(), full.as_slice());
}
