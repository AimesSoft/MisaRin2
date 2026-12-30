use std::collections::HashMap;
use std::sync::Arc;

use misa_rin_creative::{
    DEFAULT_LINE_THRESHOLD_DEG, DEFAULT_LINE_WIDTH, DEFAULT_NOTAN_THRESHOLD, Scene3dAsset,
    Scene3dAttachAnchor, Scene3dCamera, Scene3dCompositeNode, Scene3dNodeTransform,
    Scene3dPaintSublayer, Scene3dRenderParams, Scene3dShadingMode, composite_paint_sublayers,
    recomposite_scene3d_from_gbuffer, render_scene3d_frame, render_scene3d_quad_view,
    render_scene3d_scene_graph, render_scene3d_scene_graph_interactive_into,
    scene3d::render_scene3d_frame_preview_into,
};
use misa_rin_formats::rin::{CanvasScene3dData, CanvasScene3dPaintLayer};

use crate::plugin_manager::ANIME_HEAD_PLUGIN_ID;

use super::codec::{
    apply_saved_body_pose_to_scene3d_asset, argb_slice_to_rgba_vec, compute_sha256_hex,
    guide_mode_from_u8, guide_mode_to_u8, load_or_cache_scene3d_asset, normalize_meta_json_bytes,
    rgba_slice_to_argb_vec, shading_mode_from_u8, shading_mode_to_u8,
};
use super::{
    DEFAULT_SCENE3D_PAINT_RESOLUTION, Scene3dAttachmentsManifest, Scene3dLayerState,
    Scene3dMetaSnapshot, Scene3dNodeKind, Scene3dSceneNodeRuntime, generate_scene3d_sublayer_id,
};

impl Scene3dLayerState {
    /// 构建一个新的 3D 图层状态（自动初始化默认自绘子层与空合成缓存）。
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_asset(
        asset: Arc<Scene3dAsset>,
        asset_id: String,
        plugin_id: Option<String>,
        asset_rel_path: Option<String>,
        asset_sha256: Option<String>,
        asset_display_name: String,
        embedded_glb: Option<Arc<Vec<u8>>>,
        embedded_meta_json: Option<Arc<Vec<u8>>>,
        paint_resolution: u32,
        default_sublayer_names: &[&str],
    ) -> Self {
        let res = paint_resolution.clamp(256, 4096);
        let mut paint_layers = Vec::new();
        for &name in default_sublayer_names {
            paint_layers.push(Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                name,
                res,
                res,
            ));
        }
        if paint_layers.is_empty() {
            paint_layers.push(Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                "草稿",
                res,
                res,
            ));
        }
        let active_paint_layer_id = paint_layers[0].id.clone();

        let mut params = Scene3dRenderParams::default();
        if let Some(first_preset) = asset.camera_presets.first() {
            params.camera = Scene3dCamera::from_preset(first_preset);
        }
        // 少女人头新建时显示原绘五官。重开工程时直接使用已保存的渲染参数。
        if !asset.has_view_morphs && !asset.head_info.has_head {
            params.shading_mode = Scene3dShadingMode::Shaded;
            params.view_morph_enabled = false;
        } else {
            params.show_base_texture = plugin_id.as_deref() == Some(ANIME_HEAD_PLUGIN_ID);
        }
        let composited_paint = Arc::new(vec![0u32; (res as usize) * (res as usize)]);

        Self {
            asset_id,
            plugin_id,
            asset_rel_path,
            asset_sha256,
            asset_display_name,
            embedded_glb,
            embedded_meta_json,
            asset: Some(asset),
            missing_asset: false,
            params,
            paint_width: res,
            paint_height: res,
            paint_layers,
            active_paint_layer_id,
            composited_paint,
            paint_has_pixels: false,
            gbuffer: None,
            interactive_preview: false,
            last_rendered_bbox: None,
            depth_scratch: Vec::new(),
            active_proxy: None,
            extra_nodes: Vec::new(),
            show_parent_figure_head: false,
            head_attach_transform: Scene3dNodeTransform::default(),
        }
    }

    /// 供 `HistorySnapshot` 克隆：剔除临时 `active_proxy` 与 `depth_scratch`，其余重量级缓冲均走 `Arc` O(1) 克隆。
    pub fn clone_for_history(&self) -> Self {
        Self {
            asset_id: self.asset_id.clone(),
            plugin_id: self.plugin_id.clone(),
            asset_rel_path: self.asset_rel_path.clone(),
            asset_sha256: self.asset_sha256.clone(),
            asset_display_name: self.asset_display_name.clone(),
            embedded_glb: self.embedded_glb.clone(),
            embedded_meta_json: self.embedded_meta_json.clone(),
            asset: self.asset.clone(),
            missing_asset: self.missing_asset,
            params: self.params.clone(),
            paint_width: self.paint_width,
            paint_height: self.paint_height,
            paint_layers: self.paint_layers.clone(),
            active_paint_layer_id: self.active_paint_layer_id.clone(),
            composited_paint: self.composited_paint.clone(),
            paint_has_pixels: self.paint_has_pixels,
            gbuffer: self.gbuffer.clone(),
            interactive_preview: self.interactive_preview,
            last_rendered_bbox: self.last_rendered_bbox,
            depth_scratch: Vec::new(),
            active_proxy: None,
            extra_nodes: self.extra_nodes.clone(),
            show_parent_figure_head: self.show_parent_figure_head,
            head_attach_transform: self.head_attach_transform,
        }
    }

    pub fn meta_snapshot(&self) -> Scene3dMetaSnapshot {
        Scene3dMetaSnapshot {
            asset_id: self.asset_id.clone(),
            plugin_id: self.plugin_id.clone(),
            asset_rel_path: self.asset_rel_path.clone(),
            asset_sha256: self.asset_sha256.clone(),
            asset_display_name: self.asset_display_name.clone(),
            embedded_glb: self.embedded_glb.clone(),
            embedded_meta_json: self.embedded_meta_json.clone(),
            asset: self.asset.clone(),
            missing_asset: self.missing_asset,
            params: self.params.clone(),
            paint_layers: self.paint_layers.clone(),
            active_paint_layer_id: self.active_paint_layer_id.clone(),
            extra_nodes: self.extra_nodes.clone(),
            show_parent_figure_head: self.show_parent_figure_head,
            head_attach_transform: self.head_attach_transform,
        }
    }

    /// 是否存在已加载的附加场景图节点（父人偶或配件）。
    #[inline]
    pub fn has_scene_graph_nodes(&self) -> bool {
        self.extra_nodes.iter().any(|n| n.asset.is_some())
    }

    /// 当前 3D 人头是否已绑定到父级全身人偶。
    #[inline]
    pub fn attached_to_body_figure(&self) -> bool {
        self.extra_nodes
            .iter()
            .any(|n| n.record.kind == Scene3dNodeKind::BodyFigure)
    }

    /// 构建多节点场景图渲染列表（自动处理全身人偶父节点 + 主人头 + 任意挂点配件）。
    pub fn build_composite_nodes<'a>(&'a self) -> Option<Vec<Scene3dCompositeNode<'a>>> {
        let primary_asset = self.asset.as_ref()?;
        let mut nodes: Vec<Scene3dCompositeNode<'a>> =
            Vec::with_capacity(self.extra_nodes.len() + 1);
        let mut id_to_idx: HashMap<&str, usize> = HashMap::new();

        // 1. 若有父级全身人偶节点，先放入根节点 0
        let body_idx = if let Some(body) = self
            .extra_nodes
            .iter()
            .find(|n| n.record.kind == Scene3dNodeKind::BodyFigure && n.asset.is_some())
        {
            let mut n = Scene3dCompositeNode::new(body.asset.as_ref().unwrap());
            n.transform = body.record.transform;
            n.parent_index = None;
            n.attach_anchor = Scene3dAttachAnchor::Root;
            n.hide_head_primitives = !self.show_parent_figure_head;
            n.visible = body.record.visible;
            let idx = nodes.len();
            id_to_idx.insert(body.record.id.as_str(), idx);
            nodes.push(n);
            Some(idx)
        } else {
            None
        };

        // 2. 放入主人头节点
        let mut head_node = Scene3dCompositeNode::new(primary_asset);
        head_node.paint_composited = self.active_paint_slice();
        head_node.paint_w = self.paint_width;
        head_node.paint_h = self.paint_height;
        head_node.visible = true;
        if let Some(bidx) = body_idx {
            head_node.parent_index = Some(bidx);
            head_node.attach_anchor = Scene3dAttachAnchor::Head;
            head_node.transform = self.head_attach_transform;
        }
        let head_idx = nodes.len();
        id_to_idx.insert("primary_head", head_idx);
        nodes.push(head_node);

        // 3. 放入所有附件节点
        for att in self
            .extra_nodes
            .iter()
            .filter(|n| n.record.kind == Scene3dNodeKind::Attachment)
        {
            let Some(att_asset) = att.asset.as_ref() else {
                continue;
            };
            let mut n = Scene3dCompositeNode::new(att_asset);
            n.transform = att.record.transform;
            n.attach_anchor = att.record.attach_anchor.clone();
            n.visible = att.record.visible;
            n.parent_index = match att.record.parent_id.as_deref() {
                None | Some("") | Some("primary_head") => Some(head_idx),
                Some("root") => None,
                Some(pid) => id_to_idx.get(pid).copied().or(Some(head_idx)),
            };
            let idx = nodes.len();
            id_to_idx.insert(att.record.id.as_str(), idx);
            nodes.push(n);
        }

        Some(nodes)
    }

    pub fn active_sublayer_index(&self) -> Option<usize> {
        self.paint_layers
            .iter()
            .position(|l| l.id == self.active_paint_layer_id)
            .or_else(|| {
                if self.paint_layers.is_empty() {
                    None
                } else {
                    Some(0)
                }
            })
    }

    pub fn ensure_valid_active_sublayer(&mut self) {
        if self.paint_layers.is_empty() {
            let sub = Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                "草稿",
                self.paint_width.max(256),
                self.paint_height.max(256),
            );
            self.active_paint_layer_id = sub.id.clone();
            self.paint_layers.push(sub);
            return;
        }
        if !self
            .paint_layers
            .iter()
            .any(|l| l.id == self.active_paint_layer_id)
        {
            self.active_paint_layer_id = self.paint_layers[0].id.clone();
        }
    }

    /// 重新合成全部可见自绘子层到 `composited_paint`（支持局部 UV 脏区）并精确维护 `paint_has_pixels`。
    pub fn recomposite_paint_layers(&mut self, dirty_uv: Option<(u32, u32, u32, u32)>) {
        let out = Arc::make_mut(&mut self.composited_paint);
        composite_paint_sublayers(
            &self.paint_layers,
            self.paint_width,
            self.paint_height,
            dirty_uv,
            out,
        );
        if let Some((dx, dy, dw, dh)) = dirty_uv {
            let pw = self.paint_width as usize;
            let ph = self.paint_height as usize;
            let x0 = (dx as usize).min(pw);
            let y0 = (dy as usize).min(ph);
            let x1 = (dx.saturating_add(dw) as usize).min(pw);
            let y1 = (dy.saturating_add(dh) as usize).min(ph);
            let mut dirty_has_px = false;
            'scan: for py in y0..y1 {
                let row = py * pw;
                for &px in &out[row + x0..row + x1] {
                    if (px >> 24) != 0 {
                        dirty_has_px = true;
                        break 'scan;
                    }
                }
            }
            if dirty_has_px {
                self.paint_has_pixels = true;
            } else if self.paint_has_pixels {
                self.paint_has_pixels = out.iter().any(|&p| (p >> 24) != 0);
            }
        } else {
            self.paint_has_pixels = out.iter().any(|&p| (p >> 24) != 0);
        }
    }

    #[inline]
    pub fn active_paint_slice(&self) -> Option<&[u32]> {
        if self.paint_has_pixels {
            Some(self.composited_paint.as_slice())
        } else {
            None
        }
    }

    /// 完整渲染一帧 3D 图层并更新紧凑 G-Buffer，返回 `(canvas_argb, bbox)`。
    /// 若存在附加场景图节点（父人偶或配件）自动走多节点场景图渲染，单节点保持零开销快路径。
    pub fn render_full(
        &mut self,
        canvas_w: u32,
        canvas_h: u32,
    ) -> Option<(Vec<u32>, (u32, u32, u32, u32))> {
        let frame = if self.has_scene_graph_nodes() {
            let nodes = self.build_composite_nodes()?;
            render_scene3d_scene_graph(&nodes, &self.params, canvas_w, canvas_h)
        } else {
            let asset = self.asset.as_ref()?;
            render_scene3d_frame(
                asset,
                self.active_paint_slice(),
                self.paint_width,
                self.paint_height,
                &self.params,
                canvas_w,
                canvas_h,
            )
        };
        self.last_rendered_bbox = Some(frame.bbox);
        self.gbuffer = Some(Arc::new(frame.gbuffer));
        Some((frame.canvas_argb, frame.bbox))
    }

    /// 交互拖拽快速渲染一帧 3D 图层并直接复用调用方 `out_canvas_argb` 与内部 `depth_scratch`。
    /// 交互期间会失效旧 `gbuffer`（由抬笔或落笔前兜底重建），返回 `(prev_bbox, new_bbox)`。
    pub fn render_interactive_into(
        &mut self,
        canvas_w: u32,
        canvas_h: u32,
        fallback_prev_bbox: Option<(u32, u32, u32, u32)>,
        out_canvas_argb: &mut [u32],
    ) -> Option<(Option<(u32, u32, u32, u32)>, (u32, u32, u32, u32))> {
        let prev_bbox = self
            .last_rendered_bbox
            .or_else(|| self.gbuffer.as_ref().map(|g| g.bbox))
            .or(fallback_prev_bbox);
        self.gbuffer = None;
        let new_bbox = if self.has_scene_graph_nodes() {
            let mut depth_scratch = std::mem::take(&mut self.depth_scratch);
            let new_bbox = {
                let nodes = self.build_composite_nodes()?;
                render_scene3d_scene_graph_interactive_into(
                    &nodes,
                    &self.params,
                    canvas_w,
                    canvas_h,
                    prev_bbox,
                    out_canvas_argb,
                    &mut depth_scratch,
                )
            };
            self.depth_scratch = depth_scratch;
            new_bbox
        } else {
            let asset = self.asset.as_ref()?;
            let paint_opt = if self.paint_has_pixels {
                Some(self.composited_paint.as_slice())
            } else {
                None
            };
            render_scene3d_frame_preview_into(
                asset,
                paint_opt,
                self.paint_width,
                self.paint_height,
                &self.params,
                canvas_w,
                canvas_h,
                prev_bbox,
                out_canvas_argb,
            )
        };
        self.last_rendered_bbox = Some(new_bbox);
        Some((prev_bbox, new_bbox))
    }

    /// 渲染四视图预览（`[Current, Front, Side, Top]`，每格 `pane_w × pane_h`），支持多节点场景图。
    pub fn render_quad_view_buffers(&self, pane_w: u32, pane_h: u32) -> Option<[Vec<u32>; 4]> {
        if !self.has_scene_graph_nodes() {
            let asset = self.asset.as_ref()?;
            return Some(render_scene3d_quad_view(
                asset,
                self.active_paint_slice(),
                self.paint_width,
                self.paint_height,
                &self.params,
                pane_w,
                pane_h,
            ));
        }
        let nodes = self.build_composite_nodes()?;
        let pw = pane_w.max(1);
        let ph = pane_h.max(1);
        let total = (pw as usize).saturating_mul(ph as usize);
        let make_pane = |yaw: Option<f32>, pitch: Option<f32>, reset_roll: bool| -> Vec<u32> {
            let mut p = self.params.clone();
            p.camera.pan_x = 0.0;
            p.camera.pan_y = 0.0;
            if let Some(y) = yaw {
                p.camera.yaw_deg = y;
            }
            if let Some(pt) = pitch {
                p.camera.pitch_deg = pt;
            }
            if reset_roll {
                p.camera.roll_deg = 0.0;
            }
            let mut buf = vec![0u32; total];
            let mut depth = Vec::new();
            let _ = render_scene3d_scene_graph_interactive_into(
                &nodes, &p, pw, ph, None, &mut buf, &mut depth,
            );
            buf
        };
        Some([
            make_pane(None, None, false),
            make_pane(Some(0.0), Some(0.0), true),
            make_pane(Some(90.0), Some(0.0), true),
            make_pane(Some(0.0), Some(-82.0), true),
        ])
    }

    /// 相机/光照/描边未变时，用缓存 G-Buffer 微秒级重合成 `out_canvas_argb`。
    /// 返回本次受影响的画布区域 `Option<(x, y, w, h)>`。
    pub fn recomposite_from_gbuffer(
        &self,
        out_canvas_argb: &mut [u32],
        dirty_canvas_rect: Option<(u32, u32, u32, u32)>,
    ) -> Option<(u32, u32, u32, u32)> {
        let gb = self.gbuffer.as_ref()?;
        let rect = dirty_canvas_rect.unwrap_or(gb.bbox);
        recomposite_scene3d_from_gbuffer(
            gb,
            self.active_paint_slice(),
            self.paint_width,
            self.paint_height,
            &self.params,
            out_canvas_argb,
            Some(rect),
        );
        Some(rect)
    }

    /// 转换为 `.rin` 持久化数据结构。
    pub fn to_rin_data(&self) -> CanvasScene3dData {
        let paint_layers = self
            .paint_layers
            .iter()
            .map(|sub| CanvasScene3dPaintLayer {
                id: sub.id.clone(),
                name: sub.name.clone(),
                visible: sub.visible,
                opacity: sub.opacity,
                locked: sub.locked,
                base_locked: sub.base_locked,
                width: sub.width,
                height: sub.height,
                rgba: argb_slice_to_rgba_vec(&sub.pixels),
            })
            .collect();

        let params_json = serde_json::to_string(&self.params).ok();
        let (attachments_json, embedded_attachments) = if self.extra_nodes.is_empty()
            && !self.show_parent_figure_head
            && self.head_attach_transform.is_identity()
        {
            (None, Vec::new())
        } else {
            let manifest = Scene3dAttachmentsManifest {
                show_parent_figure_head: self.show_parent_figure_head,
                head_attach_transform: self.head_attach_transform,
                nodes: self.extra_nodes.iter().map(|n| n.record.clone()).collect(),
            };
            let json = serde_json::to_string(&manifest).ok();
            let emb = self
                .extra_nodes
                .iter()
                .filter_map(|n| {
                    n.embedded_glb
                        .as_ref()
                        .map(|b| (n.record.id.clone(), (**b).clone()))
                })
                .collect();
            (json, emb)
        };

        CanvasScene3dData {
            asset_id: self.asset_id.clone(),
            plugin_id: self.plugin_id.clone(),
            asset_rel_path: self.asset_rel_path.clone(),
            asset_sha256: self.asset_sha256.clone(),
            asset_display_name: self.asset_display_name.clone(),
            embedded_glb: self.embedded_glb.as_ref().map(|b| (**b).clone()),
            embedded_meta_json: self.embedded_meta_json.as_ref().map(|b| (**b).clone()),
            yaw_deg: self.params.camera.yaw_deg,
            pitch_deg: self.params.camera.pitch_deg,
            roll_deg: self.params.camera.roll_deg,
            fov_deg: self.params.camera.fov_deg,
            distance: self.params.camera.distance,
            pan_x: self.params.camera.pan_x,
            pan_y: self.params.camera.pan_y,
            model_scale: self.params.camera.model_scale,
            shading_mode: shading_mode_to_u8(self.params.shading_mode),
            light_preset: self.params.light_preset,
            light_azimuth_deg: self.params.light_azimuth_deg,
            light_elevation_deg: self.params.light_elevation_deg,
            show_outline: self.params.show_outline,
            outline_width: self.params.outline_width,
            show_base_texture: self.params.show_base_texture,
            show_shading: self.params.show_shading,
            view_morph_enabled: self.params.view_morph_enabled,
            view_morph_strength: self.params.view_morph_strength,
            guide_mode: guide_mode_to_u8(self.params.guide_mode),
            guide_opacity: self.params.guide_opacity,
            guide_above_paint: self.params.guide_above_paint,
            symmetry_x: self.params.symmetry_x,
            active_paint_layer_id: self.active_paint_layer_id.clone(),
            paint_layers,
            params_json,
            attachments_json,
            embedded_attachments,
        }
    }

    /// 从 `.rin` 持久化数据恢复 `Scene3dLayerState`。
    /// 优先加载 `embedded_glb`；若是插件资产则通过 `resolve_plugin_file(plugin_id, rel_path)` 解析。
    /// 若依赖插件未安装，保持 `missing_asset = true` 并完整保留持久化字段与自绘子层数据（只读冻结兜底）。
    pub fn from_rin_data<F>(data: CanvasScene3dData, resolve_plugin_file: &mut F) -> Self
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        let mut paint_width = DEFAULT_SCENE3D_PAINT_RESOLUTION;
        let mut paint_height = DEFAULT_SCENE3D_PAINT_RESOLUTION;
        let mut paint_layers = Vec::with_capacity(data.paint_layers.len().max(1));
        for pl in data.paint_layers {
            let w = pl.width.clamp(64, 4096);
            let h = pl.height.clamp(64, 4096);
            if paint_layers.is_empty() {
                paint_width = w;
                paint_height = h;
            }
            let expected = (w as usize).saturating_mul(h as usize);
            let argb = rgba_slice_to_argb_vec(&pl.rgba, expected);
            paint_layers.push(Scene3dPaintSublayer {
                id: if pl.id.is_empty() {
                    generate_scene3d_sublayer_id()
                } else {
                    pl.id
                },
                name: pl.name,
                visible: pl.visible,
                opacity: pl.opacity.clamp(0.0, 1.0),
                locked: pl.locked,
                base_locked: pl.base_locked,
                width: w,
                height: h,
                pixels: Arc::new(argb),
            });
        }
        if paint_layers.is_empty() {
            paint_layers.push(Scene3dPaintSublayer::new_empty(
                generate_scene3d_sublayer_id(),
                "草稿",
                paint_width,
                paint_height,
            ));
        }
        let active_paint_layer_id = if paint_layers
            .iter()
            .any(|l| l.id == data.active_paint_layer_id)
        {
            data.active_paint_layer_id
        } else {
            paint_layers[0].id.clone()
        };

        let mut params = data
            .params_json
            .as_deref()
            .and_then(|s| serde_json::from_str::<Scene3dRenderParams>(s).ok())
            .unwrap_or_else(|| {
                let mut p = Scene3dRenderParams::default();
                p.camera = Scene3dCamera {
                    yaw_deg: data.yaw_deg,
                    pitch_deg: data.pitch_deg,
                    roll_deg: data.roll_deg,
                    fov_deg: data.fov_deg.clamp(15.0, 85.0),
                    distance: data.distance.clamp(0.35, 25.0),
                    pan_x: data.pan_x,
                    pan_y: data.pan_y,
                    model_scale: data.model_scale.clamp(0.1, 10.0),
                    manga_perspective: 0.0,
                };
                p.shading_mode = shading_mode_from_u8(data.shading_mode);
                p.light_preset = data.light_preset.min(5);
                p.light_azimuth_deg = data.light_azimuth_deg;
                p.light_elevation_deg = data.light_elevation_deg;
                p.show_outline = data.show_outline;
                p.outline_width = data.outline_width.clamp(0.0, 6.0);
                p.show_base_texture = data.show_base_texture;
                p.show_shading = data.show_shading;
                p.view_morph_enabled = data.view_morph_enabled;
                p.view_morph_strength = data.view_morph_strength.clamp(0.0, 1.5);
                p.guide_mode = guide_mode_from_u8(data.guide_mode);
                p.guide_opacity = data.guide_opacity.clamp(0.0, 1.0);
                p.guide_above_paint = data.guide_above_paint;
                p.symmetry_x = data.symmetry_x;
                p
            });
        // 安全范围收口
        params.camera.fov_deg = params.camera.fov_deg.clamp(15.0, 85.0);
        params.camera.distance = params.camera.distance.clamp(0.35, 25.0);
        params.camera.model_scale = params.camera.model_scale.clamp(0.1, 10.0);
        params.camera.manga_perspective = params.camera.manga_perspective.clamp(0.0, 1.0);
        params.notan_threshold = if params.notan_threshold.is_finite() {
            params.notan_threshold.clamp(0.05, 0.95)
        } else {
            DEFAULT_NOTAN_THRESHOLD
        };
        params.line_width = if params.line_width.is_finite() {
            params.line_width.clamp(0.5, 4.0)
        } else {
            DEFAULT_LINE_WIDTH
        };
        params.line_threshold_deg = if params.line_threshold_deg.is_finite() {
            params.line_threshold_deg.clamp(2.0, 45.0)
        } else {
            DEFAULT_LINE_THRESHOLD_DEG
        };
        params.toon_steps = params.toon_steps.clamp(2, 3);

        let embedded_glb = data.embedded_glb.map(Arc::new);
        let embedded_meta_json = data.embedded_meta_json.map(Arc::new);

        let mut emb_att_map: HashMap<String, Vec<u8>> =
            data.embedded_attachments.into_iter().collect();
        let manifest: Scene3dAttachmentsManifest = data
            .attachments_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let extra_nodes: Vec<Scene3dSceneNodeRuntime> = manifest
            .nodes
            .into_iter()
            .map(|rec| {
                let glb = emb_att_map.remove(&rec.id).map(Arc::new);
                Scene3dSceneNodeRuntime {
                    record: rec,
                    embedded_glb: glb,
                    embedded_meta_json: None,
                    asset: None,
                }
            })
            .collect();

        let mut composited = Vec::new();
        composite_paint_sublayers(
            &paint_layers,
            paint_width,
            paint_height,
            None,
            &mut composited,
        );
        let paint_has_pixels = composited.iter().any(|&p| (p >> 24) != 0);

        let mut state = Self {
            asset_id: data.asset_id,
            plugin_id: data.plugin_id,
            asset_rel_path: data.asset_rel_path,
            asset_sha256: data.asset_sha256,
            asset_display_name: data.asset_display_name,
            embedded_glb,
            embedded_meta_json,
            asset: None,
            missing_asset: true,
            params,
            paint_width,
            paint_height,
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

        state.try_resolve_asset(resolve_plugin_file);
        state
    }

    /// 尝试解析本 3D 图层依赖的资产（先检查内嵌 GLB，再通过插件回调读取 GLB + Meta + Guides）。
    /// 返回 `true` 表示资产已就绪（`missing_asset == false`）。
    pub fn try_resolve_asset<F>(&mut self, resolve_plugin_file: &mut F) -> bool
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        self.try_resolve_extra_nodes(resolve_plugin_file);
        if self.asset.is_some() {
            self.missing_asset = false;
            return true;
        }

        // 1. 本地内嵌 GLB
        if let Some(glb) = self.embedded_glb.as_ref() {
            let sha = self
                .asset_sha256
                .clone()
                .unwrap_or_else(|| compute_sha256_hex(glb));
            let meta_hash = self
                .embedded_meta_json
                .as_ref()
                .map(|m| compute_sha256_hex(m))
                .unwrap_or_default();
            let key = format!("embedded:{sha}:{meta_hash}");
            match load_or_cache_scene3d_asset(
                &key,
                glb,
                self.embedded_meta_json.as_deref().map(|v| v.as_slice()),
                None,
                None,
            ) {
                Ok(asset) => {
                    self.asset = Some(asset);
                    self.missing_asset = false;
                    return true;
                }
                Err(err) => {
                    log::warn!("[scene3d] Failed to parse embedded GLB: {err}");
                    self.missing_asset = true;
                    return false;
                }
            }
        }

        // 2. 插件资产解析
        let (Some(plugin_id), Some(asset_rel)) =
            (self.plugin_id.as_deref(), self.asset_rel_path.as_deref())
        else {
            self.missing_asset = true;
            return false;
        };

        let Some(glb_bytes) = resolve_plugin_file(plugin_id, asset_rel) else {
            self.missing_asset = true;
            return false;
        };

        let meta_bytes: Option<Vec<u8>> = self
            .embedded_meta_json
            .as_ref()
            .map(|b| (**b).clone())
            .or_else(|| {
                // 尝试自动推断 `<stem>_meta.json`
                let stem = asset_rel.strip_suffix(".glb").unwrap_or(asset_rel);
                resolve_plugin_file(plugin_id, &format!("{stem}_meta.json"))
            });

        let (structure_png, planes_png) = if let Some(ref mb) = meta_bytes {
            let (_, extras) = normalize_meta_json_bytes(mb);
            let s_png = extras
                .guide_structure_rel
                .as_deref()
                .and_then(|rel| resolve_plugin_file(plugin_id, rel));
            let p_png = extras
                .guide_planes_rel
                .as_deref()
                .and_then(|rel| resolve_plugin_file(plugin_id, rel));
            (s_png, p_png)
        } else {
            (None, None)
        };

        let sha = compute_sha256_hex(&glb_bytes);
        let key = format!("plugin:{plugin_id}:{asset_rel}:{sha}");
        match load_or_cache_scene3d_asset(
            &key,
            &glb_bytes,
            meta_bytes.as_deref(),
            structure_png.as_deref(),
            planes_png.as_deref(),
        ) {
            Ok(asset) => {
                self.asset = Some(asset);
                self.missing_asset = false;
                true
            }
            Err(err) => {
                log::warn!("[scene3d] Failed to parse plugin GLB ({plugin_id}/{asset_rel}): {err}");
                self.missing_asset = true;
                false
            }
        }
    }

    /// 尝试解析所有附加场景图节点（父级全身人偶、外部配件）的 `.glb` 资产。
    pub fn try_resolve_extra_nodes<F>(&mut self, resolve_plugin_file: &mut F)
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        for node in &mut self.extra_nodes {
            if node.asset.is_some() {
                continue;
            }
            if let Some(glb) = node.embedded_glb.as_ref() {
                let sha = node
                    .record
                    .asset_sha256
                    .clone()
                    .unwrap_or_else(|| compute_sha256_hex(glb));
                let key = format!("embedded_att:{sha}");
                if let Ok(asset) = load_or_cache_scene3d_asset(
                    &key,
                    glb,
                    node.embedded_meta_json.as_deref().map(|v| v.as_slice()),
                    None,
                    None,
                ) {
                    let final_asset = if node.record.kind == Scene3dNodeKind::BodyFigure {
                        apply_saved_body_pose_to_scene3d_asset(
                            asset,
                            glb,
                            node.embedded_meta_json.as_deref().map(|v| v.as_slice()),
                            node.record.body_pose_json.as_deref(),
                            &format!("pose_emb:{sha}"),
                        )
                    } else {
                        asset
                    };
                    node.asset = Some(final_asset);
                }
                continue;
            }
            if let (Some(pid), Some(rel)) = (
                node.record.plugin_id.as_deref(),
                node.record.asset_rel_path.as_deref(),
            ) {
                if let Some(glb_bytes) = resolve_plugin_file(pid, rel) {
                    let stem = rel.strip_suffix(".glb").unwrap_or(rel);
                    let meta_bytes = resolve_plugin_file(pid, &format!("{stem}_meta.json"));
                    let sha = compute_sha256_hex(&glb_bytes);
                    let key = format!("plugin_att:{pid}:{rel}:{sha}");
                    if let Ok(asset) = load_or_cache_scene3d_asset(
                        &key,
                        &glb_bytes,
                        meta_bytes.as_deref(),
                        None,
                        None,
                    ) {
                        let final_asset = if node.record.kind == Scene3dNodeKind::BodyFigure {
                            apply_saved_body_pose_to_scene3d_asset(
                                asset,
                                &glb_bytes,
                                meta_bytes.as_deref(),
                                node.record.body_pose_json.as_deref(),
                                &format!("pose_plugin:{pid}:{rel}:{sha}"),
                            )
                        } else {
                            asset
                        };
                        node.asset = Some(final_asset);
                    }
                }
            }
        }
    }
}
