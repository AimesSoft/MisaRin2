//! 通用 3D 图层运行时状态、GLB 资产缓存、多自绘子层合成、屏幕空间代理笔划会话与 64×64 UV 瓦片 Undo Delta。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use misa_rin_creative::{
    composite_paint_sublayers, default_scene3d_camera_presets, recomposite_scene3d_from_gbuffer,
    render_scene3d_frame, render_scene3d_frame_interactive_into, Point2, Scene3dAsset,
    Scene3dCamera, Scene3dGBuffer, Scene3dGuideMode, Scene3dPaintSublayer, Scene3dProxyMode,
    Scene3dRenderParams, Scene3dShadingMode,
};
use misa_rin_formats::rin::{CanvasScene3dData, CanvasScene3dPaintLayer};
use misa_rin_protocol::misarin::{
    ActiveScene3dState, Scene3dCameraPresetSummary, Scene3dPaintSublayerSummary,
};
use sha2::{Digest, Sha256};

use crate::document::{SavedTile, UNDO_TILE_SIZE};

/// 默认 3D 自绘子层 UV 贴图分辨率（2048×2048）。
pub const DEFAULT_SCENE3D_PAINT_RESOLUTION: u32 = 2048;

static NEXT_SCENE3D_SUBLAYER_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn generate_scene3d_sublayer_id() -> String {
    let seq = NEXT_SCENE3D_SUBLAYER_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("scene3d_paint_{seq}")
}

/// 计算字节切片的 SHA-256 十六进制摘要（用于资产缓存键与 `.rin` 校验）。
pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[inline]
pub fn shading_mode_to_u8(mode: Scene3dShadingMode) -> u8 {
    match mode {
        Scene3dShadingMode::Cel => 0,
        Scene3dShadingMode::Sketch => 1,
        Scene3dShadingMode::Sculpt => 2,
        Scene3dShadingMode::Shaded => 3,
    }
}

#[inline]
pub fn shading_mode_from_u8(v: u8) -> Scene3dShadingMode {
    match v {
        0 => Scene3dShadingMode::Cel,
        1 => Scene3dShadingMode::Sketch,
        2 => Scene3dShadingMode::Sculpt,
        _ => Scene3dShadingMode::Shaded,
    }
}

#[inline]
pub fn guide_mode_to_u8(mode: Scene3dGuideMode) -> u8 {
    match mode {
        Scene3dGuideMode::Off => 0,
        Scene3dGuideMode::StructureLines => 1,
        Scene3dGuideMode::ColorPlanes => 2,
        Scene3dGuideMode::Both => 3,
    }
}

#[inline]
pub fn guide_mode_from_u8(v: u8) -> Scene3dGuideMode {
    match v {
        1 => Scene3dGuideMode::StructureLines,
        2 => Scene3dGuideMode::ColorPlanes,
        3 => Scene3dGuideMode::Both,
        _ => Scene3dGuideMode::Off,
    }
}

/// 从 `meta.json` 提取的辅助信息（同时兼容 `Scene3dMeta` 与 `anime_female_head_meta.json` 风格字段）。
#[derive(Debug, Clone, Default)]
pub struct NormalizedMetaExtras {
    pub asset_id: Option<String>,
    pub display_name: Option<String>,
    pub guide_structure_rel: Option<String>,
    pub guide_planes_rel: Option<String>,
    pub default_paint_resolution: Option<u32>,
}

/// 将外部插件 `meta.json` 规范化为 `Scene3dAsset::from_glb_bytes` 可完整解析的 `Scene3dMeta` JSON，
/// 同时提取 `asset_id` / `display_name` / `guides` 路径。
pub fn normalize_meta_json_bytes(raw: &[u8]) -> (Vec<u8>, NormalizedMetaExtras) {
    let Ok(mut val) = serde_json::from_slice::<serde_json::Value>(raw) else {
        return (raw.to_vec(), NormalizedMetaExtras::default());
    };
    let mut extras = NormalizedMetaExtras::default();
    if let Some(obj) = val.as_object_mut() {
        if let Some(id) = obj.get("asset_id").and_then(|v| v.as_str()) {
            extras.asset_id = Some(id.to_string());
        }
        let disp = obj
            .get("display_name")
            .and_then(|v| v.as_str())
            .or_else(|| obj.get("name").and_then(|v| v.as_str()))
            .map(|s| s.to_string());
        extras.display_name = disp.clone();
        if !obj.contains_key("name") {
            if let Some(d) = disp {
                obj.insert("name".to_string(), serde_json::Value::String(d));
            }
        }
        if let Some(res) = obj
            .get("default_paint_resolution")
            .and_then(|v| v.as_u64())
        {
            extras.default_paint_resolution = Some((res as u32).clamp(256, 4096));
        }

        // 兼容 `guides: { structure_lines, color_planes }` 与扁平字段 `guide_structure_path` / `guide_planes_path`
        let struct_rel = obj
            .get("guide_structure_path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                obj.get("guides")
                    .and_then(|g| g.get("structure_lines"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            });
        let planes_rel = obj
            .get("guide_planes_path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                obj.get("guides")
                    .and_then(|g| g.get("color_planes"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            });
        if let Some(ref s) = struct_rel {
            obj.entry("guide_structure_path".to_string())
                .or_insert_with(|| serde_json::Value::String(s.clone()));
        }
        if let Some(ref p) = planes_rel {
            obj.entry("guide_planes_path".to_string())
                .or_insert_with(|| serde_json::Value::String(p.clone()));
        }
        extras.guide_structure_rel = struct_rel;
        extras.guide_planes_rel = planes_rel;

        // 兼容 `camera_presets` 中仅提供 `label` 而无 `label_zh` / `label_en` 的情况
        if let Some(presets) = obj.get_mut("camera_presets").and_then(|v| v.as_array_mut()) {
            for item in presets.iter_mut() {
                if let Some(pobj) = item.as_object_mut() {
                    let label = pobj
                        .get("label")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    if let Some(lbl) = label {
                        pobj.entry("label_zh".to_string())
                            .or_insert_with(|| serde_json::Value::String(lbl.clone()));
                        pobj.entry("label_en".to_string())
                            .or_insert_with(|| serde_json::Value::String(lbl));
                    }
                    // 确保必填字段有默认值，避免整份 meta 反序列化失败
                    pobj.entry("label_zh".to_string())
                        .or_insert_with(|| serde_json::Value::String(String::new()));
                    pobj.entry("label_en".to_string())
                        .or_insert_with(|| serde_json::Value::String(String::new()));
                    pobj.entry("yaw_deg".to_string())
                        .or_insert_with(|| serde_json::json!(0.0));
                    pobj.entry("pitch_deg".to_string())
                        .or_insert_with(|| serde_json::json!(0.0));
                }
            }
        }
    }
    let normalized = serde_json::to_vec(&val).unwrap_or_else(|_| raw.to_vec());
    (normalized, extras)
}

/// 全局共享已解析 `Scene3dAsset` 缓存，按 `(plugin_id, rel_path)` 或 `sha256` 命中，避免重复解析大体积 GLB。
static SCENE3D_ASSET_CACHE: OnceLock<Mutex<HashMap<String, Arc<Scene3dAsset>>>> = OnceLock::new();

fn asset_cache() -> &'static Mutex<HashMap<String, Arc<Scene3dAsset>>> {
    SCENE3D_ASSET_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn load_or_cache_scene3d_asset(
    cache_key: &str,
    glb_bytes: &[u8],
    meta_json_raw: Option<&[u8]>,
    structure_guide_png: Option<&[u8]>,
    planes_guide_png: Option<&[u8]>,
) -> Result<Arc<Scene3dAsset>, String> {
    if let Ok(guard) = asset_cache().lock() {
        if let Some(hit) = guard.get(cache_key) {
            return Ok(hit.clone());
        }
    }

    let normalized_meta = meta_json_raw.map(|raw| normalize_meta_json_bytes(raw).0);
    let mut asset = Scene3dAsset::from_glb_bytes(glb_bytes, normalized_meta.as_deref())
        .map_err(|e| e.to_string())?;
    if structure_guide_png.is_some() || planes_guide_png.is_some() {
        asset = asset
            .with_guide_textures_bytes(structure_guide_png, planes_guide_png)
            .map_err(|e| e.to_string())?;
    }
    let arc = Arc::new(asset);
    if let Ok(mut guard) = asset_cache().lock() {
        // 简单上限防无限增长
        if guard.len() >= 32 {
            guard.clear();
        }
        guard.insert(cache_key.to_string(), arc.clone());
    }
    Ok(arc)
}

/// 从 ARGB8888 切片转换为 `.rin` 持久化直通 RGBA8888 字节数组。
pub fn argb_slice_to_rgba_vec(argb: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(argb.len() * 4);
    for &px in argb {
        out.push(((px >> 16) & 0xff) as u8);
        out.push(((px >> 8) & 0xff) as u8);
        out.push((px & 0xff) as u8);
        out.push(((px >> 24) & 0xff) as u8);
    }
    out
}

/// 从 `.rin` 持久化直通 RGBA8888 字节数组转换为 ARGB8888 像素切片。
pub fn rgba_slice_to_argb_vec(rgba: &[u8], expected_pixels: usize) -> Vec<u32> {
    let mut out = vec![0u32; expected_pixels];
    for (dst, chunk) in out.iter_mut().zip(rgba.chunks_exact(4)) {
        let r = chunk[0] as u32;
        let g = chunk[1] as u32;
        let b = chunk[2] as u32;
        let a = chunk[3] as u32;
        *dst = (a << 24) | (r << 16) | (g << 8) | b;
    }
    out
}

/// 落笔期间的屏幕空间代理绘制会话（暂存原渲染帧、上下子层缓存与实时合成预览帧）。
#[derive(Clone)]
pub struct Active3dStrokeProxy {
    pub mode: Scene3dProxyMode,
    pub sublayer_id: String,
    /// 落笔前 3D 图层的完整渲染像素（用于取消恢复与脏区外预览底图）。
    pub saved_rendered_pixels: Arc<Vec<u32>>,
    /// 激活子层下方的合成自绘纹理（`Overlay` 模式下包含激活子层原有内容；`Replace` 模式下仅含更底层子层）。
    pub other_below_paint: Vec<u32>,
    /// 激活子层上方的合成自绘纹理。
    pub other_above_paint: Vec<u32>,
    /// `Replace` 模式下落笔前投影到画布的激活子层无光照基线（供抬笔差分防未触碰区重采样）。
    pub proxy_base_argb: Option<Vec<u32>>,
    /// 供 `ThreeTierCompositeCache` 采样的实时 3D 光照合成预览缓冲（仅按脏区增量刷新）。
    pub preview_argb: Vec<u32>,
}

/// 3D 图层元信息与子层结构快照（供轻量 `Scene3dMetaDelta` 撤销/重做使用，内部像素 `Arc` 零拷贝）。
#[derive(Clone)]
pub struct Scene3dMetaSnapshot {
    pub params: Scene3dRenderParams,
    pub paint_layers: Vec<Scene3dPaintSublayer>,
    pub active_paint_layer_id: String,
}

/// 3D 图层配置/相机/子层结构的双向轻量 Undo Delta。
#[derive(Clone)]
pub struct Scene3dMetaDelta {
    pub layer_id: String,
    pub meta: Scene3dMetaSnapshot,
    pub revision: u64,
}

/// 3D 自绘子层 64×64 UV 瓦片的双向增量 Undo Delta。
#[derive(Clone)]
pub struct Scene3dPaintTileDelta {
    pub layer_id: String,
    pub sublayer_id: String,
    pub width: u32,
    pub height: u32,
    pub tiles: Vec<SavedTile>,
    pub revision: u64,
}

/// 3D 图层相机交互拖拽会话（`LayerAdjust` 或 `orbit_mode` 拖动旋转/平移/缩放）。
#[derive(Clone)]
pub struct Scene3dCameraDragSession {
    pub layer_id: String,
    pub start_pos: Point2,
    pub last_pos: Point2,
    pub initial_camera: Scene3dCamera,
    pub initial_meta: Scene3dMetaSnapshot,
    pub moved: bool,
}

/// 挂载在 `LiveLayer.scene_3d` 上的通用 3D 图层完整运行时状态。
#[derive(Clone)]
pub struct Scene3dLayerState {
    pub asset_id: String,
    pub plugin_id: Option<String>,
    pub asset_rel_path: Option<String>,
    pub asset_sha256: Option<String>,
    pub asset_display_name: String,
    /// 本地直接导入 `.glb` 时内嵌字节；插件资产保持 `None` 避免 `.rin` 工程膨胀。
    pub embedded_glb: Option<Arc<Vec<u8>>>,
    /// 元数据 JSON（插件资产也可保留几 KB 以便重开工程时还原参考线与预设路径）。
    pub embedded_meta_json: Option<Arc<Vec<u8>>>,
    /// 已解析并缓存的 3D 模型资产；若依赖插件未安装则为 `None`（只读冻结兜底）。
    pub asset: Option<Arc<Scene3dAsset>>,
    pub missing_asset: bool,
    pub params: Scene3dRenderParams,
    pub paint_width: u32,
    pub paint_height: u32,
    pub paint_layers: Vec<Scene3dPaintSublayer>,
    pub active_paint_layer_id: String,
    /// 全部可见自绘子层合成缓存（`paint_width * paint_height` ARGB8888）。
    pub composited_paint: Arc<Vec<u32>>,
    /// `composited_paint` 中是否存在任意非透明像素（为 `false` 时跳过 16MB UV 纹理采样）。
    pub paint_has_pixels: bool,
    /// 当前视角/光照/轮廓/参考线对应的紧凑 Surface G-Buffer。
    pub gbuffer: Option<Arc<Scene3dGBuffer>>,
    /// 最近一次渲染（完整或交互快速渲染）产生的模型屏幕包围盒 `(x, y, w, h)`。
    pub last_rendered_bbox: Option<(u32, u32, u32, u32)>,
    /// 交互快速渲染复用的紧凑深度缓冲（避免每帧堆分配；不进历史快照）。
    pub depth_scratch: Vec<f32>,
    /// 落笔期间的临时屏幕空间代理会话（不持久化、不进历史快照）。
    pub active_proxy: Option<Box<Active3dStrokeProxy>>,
}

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
        // 非人头/无视角形变的普通静态 GLB 默认使用 Shaded 更自然；人头/动漫模型默认纯白白模（关闭底模贴图）+ Cel
        if !asset.has_view_morphs && !asset.head_info.has_head {
            params.shading_mode = Scene3dShadingMode::Shaded;
            params.view_morph_enabled = false;
        } else {
            params.show_base_texture = false;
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
            last_rendered_bbox: None,
            depth_scratch: Vec::new(),
            active_proxy: None,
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
            last_rendered_bbox: self.last_rendered_bbox,
            depth_scratch: Vec::new(),
            active_proxy: None,
        }
    }

    pub fn meta_snapshot(&self) -> Scene3dMetaSnapshot {
        Scene3dMetaSnapshot {
            params: self.params.clone(),
            paint_layers: self.paint_layers.clone(),
            active_paint_layer_id: self.active_paint_layer_id.clone(),
        }
    }

    pub fn active_sublayer_index(&self) -> Option<usize> {
        self.paint_layers
            .iter()
            .position(|l| l.id == self.active_paint_layer_id)
            .or_else(|| if self.paint_layers.is_empty() { None } else { Some(0) })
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
    pub fn render_full(
        &mut self,
        canvas_w: u32,
        canvas_h: u32,
    ) -> Option<(Vec<u32>, (u32, u32, u32, u32))> {
        let asset = self.asset.as_ref()?;
        let frame = render_scene3d_frame(
            asset,
            self.active_paint_slice(),
            self.paint_width,
            self.paint_height,
            &self.params,
            canvas_w,
            canvas_h,
        );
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
        let asset = self.asset.as_ref()?;
        let prev_bbox = self
            .last_rendered_bbox
            .or_else(|| self.gbuffer.as_ref().map(|g| g.bbox))
            .or(fallback_prev_bbox);
        self.gbuffer = None;
        let paint_opt = if self.paint_has_pixels {
            Some(self.composited_paint.as_slice())
        } else {
            None
        };
        let new_bbox = render_scene3d_frame_interactive_into(
            asset,
            paint_opt,
            self.paint_width,
            self.paint_height,
            &self.params,
            canvas_w,
            canvas_h,
            prev_bbox,
            out_canvas_argb,
            &mut self.depth_scratch,
        );
        self.last_rendered_bbox = Some(new_bbox);
        Some((prev_bbox, new_bbox))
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
                width: sub.width,
                height: sub.height,
                rgba: argb_slice_to_rgba_vec(&sub.pixels),
            })
            .collect();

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

        let mut params = Scene3dRenderParams::default();
        params.camera = Scene3dCamera {
            yaw_deg: data.yaw_deg,
            pitch_deg: data.pitch_deg,
            roll_deg: data.roll_deg,
            fov_deg: data.fov_deg.clamp(15.0, 85.0),
            distance: data.distance.clamp(0.35, 25.0),
            pan_x: data.pan_x,
            pan_y: data.pan_y,
            model_scale: data.model_scale.clamp(0.1, 10.0),
        };
        params.shading_mode = shading_mode_from_u8(data.shading_mode);
        params.light_preset = data.light_preset.min(5);
        params.light_azimuth_deg = data.light_azimuth_deg;
        params.light_elevation_deg = data.light_elevation_deg;
        params.show_outline = data.show_outline;
        params.outline_width = data.outline_width.clamp(0.0, 6.0);
        params.show_base_texture = data.show_base_texture;
        params.show_shading = data.show_shading;
        params.view_morph_enabled = data.view_morph_enabled;
        params.view_morph_strength = data.view_morph_strength.clamp(0.0, 1.5);
        params.guide_mode = guide_mode_from_u8(data.guide_mode);
        params.guide_opacity = data.guide_opacity.clamp(0.0, 1.0);
        params.guide_above_paint = data.guide_above_paint;
        params.symmetry_x = data.symmetry_x;

        let embedded_glb = data.embedded_glb.map(Arc::new);
        let embedded_meta_json = data.embedded_meta_json.map(Arc::new);

        let mut composited = Vec::new();
        composite_paint_sublayers(&paint_layers, paint_width, paint_height, None, &mut composited);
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
            last_rendered_bbox: None,
            depth_scratch: Vec::new(),
            active_proxy: None,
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
                log::warn!(
                    "[scene3d] Failed to parse plugin GLB ({plugin_id}/{asset_rel}): {err}"
                );
                self.missing_asset = true;
                false
            }
        }
    }

    /// 构建协议层 `ActiveScene3dState` 快照供前端画布悬浮条与详情面板绑定。
    pub fn build_active_state(
        &self,
        layer_id: &str,
        orbit_mode: bool,
        panel_expanded: bool,
        is_zh: bool,
    ) -> ActiveScene3dState {
        let paint_layers = self
            .paint_layers
            .iter()
            .rev()
            .map(|sub| Scene3dPaintSublayerSummary {
                id: sub.id.clone(),
                name: sub.name.clone(),
                visible: sub.visible,
                opacity: sub.opacity as f64,
                opacity_pct: (sub.opacity.clamp(0.0, 1.0) * 100.0).round() as i64,
                is_active: sub.id == self.active_paint_layer_id,
            })
            .collect();

        let presets_src = self
            .asset
            .as_ref()
            .map(|a| a.camera_presets.clone())
            .unwrap_or_else(default_scene3d_camera_presets);
        let camera_presets = presets_src
            .into_iter()
            .map(|p| Scene3dCameraPresetSummary {
                id: p.id,
                label: if is_zh {
                    if !p.label_zh.is_empty() {
                        p.label_zh
                    } else {
                        p.label_en
                    }
                } else if !p.label_en.is_empty() {
                    p.label_en
                } else {
                    p.label_zh
                },
                yaw_deg: p.yaw_deg as f64,
                pitch_deg: p.pitch_deg as f64,
                fov_deg: p.fov_deg as f64,
            })
            .collect();

        ActiveScene3dState {
            active: true,
            layer_id: layer_id.to_string(),
            asset_display_name: self.asset_display_name.clone(),
            missing_asset: self.missing_asset,
            missing_plugin_id: if self.missing_asset {
                self.plugin_id.clone().unwrap_or_default()
            } else {
                String::new()
            },
            orbit_mode,
            has_view_morphs: self.asset.as_ref().is_some_and(|a| a.has_view_morphs),
            yaw_deg: round_1dp(self.params.camera.yaw_deg as f64),
            pitch_deg: round_1dp(self.params.camera.pitch_deg as f64),
            roll_deg: round_1dp(self.params.camera.roll_deg as f64),
            fov_deg: round_1dp(self.params.camera.fov_deg as f64),
            distance: round_2dp(self.params.camera.distance as f64),
            pan_x: round_1dp(self.params.camera.pan_x as f64),
            pan_y: round_1dp(self.params.camera.pan_y as f64),
            model_scale: round_2dp(self.params.camera.model_scale as f64),
            shading_mode: shading_mode_to_u8(self.params.shading_mode) as i64,
            light_preset: self.params.light_preset as i64,
            light_azimuth_deg: round_1dp(self.params.light_azimuth_deg as f64),
            light_elevation_deg: round_1dp(self.params.light_elevation_deg as f64),
            show_outline: self.params.show_outline,
            outline_width: round_2dp(self.params.outline_width as f64),
            show_base_texture: self.params.show_base_texture,
            show_shading: self.params.show_shading,
            view_morph_enabled: self.params.view_morph_enabled,
            view_morph_strength: round_2dp(self.params.view_morph_strength as f64),
            guide_mode: guide_mode_to_u8(self.params.guide_mode) as i64,
            guide_opacity: round_2dp(self.params.guide_opacity as f64),
            guide_opacity_pct: (self.params.guide_opacity.clamp(0.0, 1.0) * 100.0).round() as i64,
            guide_above_paint: self.params.guide_above_paint,
            symmetry_x: self.params.symmetry_x,
            panel_expanded,
            active_paint_layer_id: self.active_paint_layer_id.clone(),
            paint_layers,
            camera_presets,
        }
    }
}

/// 当选中图层不是 3D 图层时返回的默认空 `ActiveScene3dState`。
pub fn empty_active_scene3d_state(orbit_mode: bool, panel_expanded: bool) -> ActiveScene3dState {
    ActiveScene3dState {
        active: false,
        layer_id: String::new(),
        asset_display_name: String::new(),
        missing_asset: false,
        missing_plugin_id: String::new(),
        orbit_mode,
        has_view_morphs: false,
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        fov_deg: 35.0,
        distance: 2.6,
        pan_x: 0.0,
        pan_y: 0.0,
        model_scale: 1.0,
        shading_mode: 0,
        light_preset: 1,
        light_azimuth_deg: 36.0,
        light_elevation_deg: 28.0,
        show_outline: true,
        outline_width: 1.35,
        show_base_texture: true,
        show_shading: true,
        view_morph_enabled: true,
        view_morph_strength: 1.0,
        guide_mode: 0,
        guide_opacity: 0.65,
        guide_opacity_pct: 65,
        guide_above_paint: true,
        symmetry_x: false,
        panel_expanded,
        active_paint_layer_id: String::new(),
        paint_layers: Vec::new(),
        camera_presets: Vec::new(),
    }
}

/// 判断两组 `Scene3dRenderParams` 的差异是否需要完整重建 Surface G-Buffer（若仅改 `symmetry_x` 或 `guide_above_paint` 则无需重建 G-Buffer）。
pub fn params_require_gbuffer_rebuild(a: &Scene3dRenderParams, b: &Scene3dRenderParams) -> bool {
    a.camera != b.camera
        || a.shading_mode != b.shading_mode
        || a.light_preset != b.light_preset
        || (a.sun_time_hours - b.sun_time_hours).abs() > 1e-5
        || (a.light_azimuth_deg - b.light_azimuth_deg).abs() > 1e-5
        || (a.light_elevation_deg - b.light_elevation_deg).abs() > 1e-5
        || a.follow_camera_light != b.follow_camera_light
        || (a.ambient_strength - b.ambient_strength).abs() > 1e-5
        || (a.rim_strength - b.rim_strength).abs() > 1e-5
        || (a.cel_threshold - b.cel_threshold).abs() > 1e-5
        || a.show_outline != b.show_outline
        || (a.outline_width - b.outline_width).abs() > 1e-5
        || a.outline_argb != b.outline_argb
        || a.show_base_texture != b.show_base_texture
        || a.show_shading != b.show_shading
        || a.view_morph_enabled != b.view_morph_enabled
        || (a.view_morph_strength - b.view_morph_strength).abs() > 1e-5
        || a.guide_mode != b.guide_mode
        || (a.guide_opacity - b.guide_opacity).abs() > 1e-5
}

/// 对比自绘子层修改前后的像素，在 `dirty_uv` 范围内仅提取真正发生变动的 64×64 UV 瓦片（存储修改前像素，用于双向 Swap Undo）。
pub fn extract_changed_uv_tiles(
    before: &[u32],
    after: &[u32],
    width: u32,
    height: u32,
    dirty_uv: (u32, u32, u32, u32),
) -> Vec<SavedTile> {
    let total = (width as usize).saturating_mul(height as usize);
    if total == 0 || before.len() < total || after.len() < total {
        return Vec::new();
    }
    let (dx, dy, dw, dh) = dirty_uv;
    if dw == 0 || dh == 0 {
        return Vec::new();
    }
    let x0 = dx.min(width);
    let y0 = dy.min(height);
    let x1 = x0.saturating_add(dw).min(width);
    let y1 = y0.saturating_add(dh).min(height);
    if x0 >= x1 || y0 >= y1 {
        return Vec::new();
    }

    let tx0 = x0 / UNDO_TILE_SIZE;
    let ty0 = y0 / UNDO_TILE_SIZE;
    let tx1 = (x1 - 1) / UNDO_TILE_SIZE;
    let ty1 = (y1 - 1) / UNDO_TILE_SIZE;
    let stride = width as usize;
    let mut tiles = Vec::new();

    for ty in ty0..=ty1 {
        let py0 = ty * UNDO_TILE_SIZE;
        let th = (height - py0).min(UNDO_TILE_SIZE);
        for tx in tx0..=tx1 {
            let px0 = tx * UNDO_TILE_SIZE;
            let tw = (width - px0).min(UNDO_TILE_SIZE);
            let mut changed = false;
            'check: for row in 0..th as usize {
                let off = (py0 as usize + row) * stride + px0 as usize;
                if before[off..off + tw as usize] != after[off..off + tw as usize] {
                    changed = true;
                    break 'check;
                }
            }
            if !changed {
                continue;
            }
            let mut saved = Vec::with_capacity((tw as usize) * (th as usize));
            for row in 0..th as usize {
                let off = (py0 as usize + row) * stride + px0 as usize;
                saved.extend_from_slice(&before[off..off + tw as usize]);
            }
            tiles.push(SavedTile {
                tx,
                ty,
                w: tw,
                h: th,
                pixels: saved,
            });
        }
    }
    tiles
}

/// 合并两个 `(x, y, w, h)` 矩形，忽略空矩形。
pub fn union_xywh(
    a: Option<(u32, u32, u32, u32)>,
    b: Option<(u32, u32, u32, u32)>,
) -> Option<(u32, u32, u32, u32)> {
    match (a, b) {
        (Some((ax, ay, aw, ah)), Some((bx, by, bw, bh))) if aw > 0 && ah > 0 && bw > 0 && bh > 0 => {
            let x0 = ax.min(bx);
            let y0 = ay.min(by);
            let x1 = ax.saturating_add(aw).max(bx.saturating_add(bw));
            let y1 = ay.saturating_add(ah).max(by.saturating_add(bh));
            Some((x0, y0, x1 - x0, y1 - y0))
        }
        (Some((ax, ay, aw, ah)), _) if aw > 0 && ah > 0 => Some((ax, ay, aw, ah)),
        (_, Some((bx, by, bw, bh))) if bw > 0 && bh > 0 => Some((bx, by, bw, bh)),
        _ => None,
    }
}

#[inline]
fn round_1dp(v: f64) -> f64 {
    let r = (v * 10.0).round() / 10.0;
    if r == 0.0 { 0.0 } else { r }
}

#[inline]
fn round_2dp(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

// ============================================================================
// CoreState 3D 图层命令与资产解析实现
// ============================================================================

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

    /// 获取当前选中且未锁定、未缺资产的 3D 图层 id。
    fn require_editable_active_scene3d_layer(&self) -> Result<String, String> {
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

        let state = Scene3dLayerState::new_with_asset(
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
        let history_limit = self.prefs.history_limit as usize;
        let layer_id = self
            .active_doc_mut()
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
        let layer_id = self
            .active_doc_mut()
            .insert_3d_layer(final_layer_name.clone(), state, history_limit);
        self.scene3d_preview_initial_meta = None;
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("已插入 3D 图层: {final_layer_name}");
        Ok(layer_id)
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
        let target = shading_mode_from_u8(mode.clamp(0, 3) as u8);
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
}

#[allow(clippy::too_many_arguments)]
fn apply_camera_scalars(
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
