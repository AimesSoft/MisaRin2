//! 通用 3D 图层运行时状态、GLB 资产缓存、多自绘子层合成、屏幕空间代理笔划会话与 64×64 UV 瓦片 Undo Delta。

mod codec;
mod ops_attachments;
mod ops_character;
mod ops_layer;
mod ops_sublayers;
mod ops_templates_quad;
mod protocol;
mod state;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use misa_rin_creative::{
    Point2, Scene3dAsset, Scene3dAttachAnchor, Scene3dCamera, Scene3dGBuffer, Scene3dGizmoMode,
    Scene3dNodeTransform, Scene3dPaintSublayer, Scene3dProxyMode, Scene3dRenderParams,
};
use serde::{Deserialize, Serialize};

use crate::document::SavedTile;

pub use codec::{
    NormalizedMetaExtras, active_feature_scalars, apply_facial_feature_param,
    argb_slice_to_rgba_vec, attach_anchor_from_str, attach_anchor_to_str, compute_sha256_hex,
    extract_changed_uv_tiles, feature_part_from_str, feature_part_to_str, feature_side_from_str,
    feature_side_to_str, gizmo_mode_from_str, gizmo_mode_to_str, guide_mode_from_u8,
    guide_mode_to_u8, hex_to_rgb_f32, load_or_cache_scene3d_asset, normalize_meta_json_bytes,
    params_require_gbuffer_rebuild, rgb_f32_to_hex, rgba_slice_to_argb_vec, shading_mode_from_name,
    shading_mode_from_u8, shading_mode_to_name, shading_mode_to_u8, union_xywh,
};
pub use ops_attachments::{
    compute_scene3d_gizmo_overlay, hit_test_scene3d_gizmo, project_scene3d_world_point,
};
pub use ops_templates_quad::scan_scene3d_templates;
pub use protocol::empty_active_scene3d_state;

/// 默认 3D 自绘子层 UV 贴图分辨率（2048×2048）。
pub const DEFAULT_SCENE3D_PAINT_RESOLUTION: u32 = 2048;
/// 四视图面板每格渲染尺寸（240×240）。
pub const SCENE3D_QUAD_VIEW_PANE_SIZE: u32 = 240;
/// 角色模板缩略图尺寸（256×256）。
pub const SCENE3D_TEMPLATE_THUMB_SIZE: u32 = 256;

static NEXT_SCENE3D_SUBLAYER_SEQ: AtomicU64 = AtomicU64::new(1);
static NEXT_SCENE3D_NODE_SEQ: AtomicU64 = AtomicU64::new(1);
static NEXT_SCENE3D_TEMPLATE_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn generate_scene3d_sublayer_id() -> String {
    let seq = NEXT_SCENE3D_SUBLAYER_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("scene3d_paint_{seq}")
}

pub fn generate_scene3d_node_id(prefix: &str) -> String {
    let seq = NEXT_SCENE3D_NODE_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("scene3d_{prefix}_{seq}")
}

pub fn generate_scene3d_template_id() -> String {
    let seq = NEXT_SCENE3D_TEMPLATE_SEQ.fetch_add(1, Ordering::Relaxed);
    let micros = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0);
    format!("tpl_{micros}_{seq}")
}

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

/// 多节点场景图附加节点类别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scene3dNodeKind {
    /// 父级全身 3D 人偶（如 `anime-pose-3d` 的 `anime_female_6head.glb`）
    BodyFigure,
    /// 挂接在头/身体各挂点上的 3D 配件（眼镜、帽子、发饰等）
    Attachment,
}

/// 可序列化的场景图附加节点元数据（存入 `.rin` 与角色模板）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene3dSceneNodeRecord {
    pub id: String,
    pub name: String,
    pub kind: Scene3dNodeKind,
    /// 父节点 ID：`None` 表示根节点，`"primary_head"` 表示挂在主人头上
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub attach_anchor: Scene3dAttachAnchor,
    #[serde(default = "default_true_node")]
    pub visible: bool,
    #[serde(default)]
    pub transform: Scene3dNodeTransform,
    #[serde(default)]
    pub plugin_id: Option<String>,
    #[serde(default)]
    pub asset_rel_path: Option<String>,
    #[serde(default)]
    pub asset_sha256: Option<String>,
    #[serde(default)]
    pub has_embedded_glb: bool,
    /// 可选保存的全身人偶蒙皮姿势与体型参数（JSON，向后兼容）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_pose_json: Option<String>,
}

fn default_true_node() -> bool {
    true
}

/// 持久化到 `CanvasScene3dData.attachments_json` 的多节点清单
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene3dAttachmentsManifest {
    #[serde(default)]
    pub show_parent_figure_head: bool,
    #[serde(default)]
    pub head_attach_transform: Scene3dNodeTransform,
    #[serde(default)]
    pub nodes: Vec<Scene3dSceneNodeRecord>,
}

/// 场景图附加节点运行时状态（携带已缓存 `Scene3dAsset` 与可选内嵌 GLB 字节）
#[derive(Clone)]
pub struct Scene3dSceneNodeRuntime {
    pub record: Scene3dSceneNodeRecord,
    pub embedded_glb: Option<Arc<Vec<u8>>>,
    pub embedded_meta_json: Option<Arc<Vec<u8>>>,
    pub asset: Option<Arc<Scene3dAsset>>,
}

/// 角色模板库本地持久化清单（存入 `<user_data_dir>/scene3d_templates/<id>/template.json`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene3dTemplateRecord {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_at_micros: u64,
    pub asset_id: String,
    #[serde(default)]
    pub plugin_id: Option<String>,
    #[serde(default)]
    pub asset_rel_path: Option<String>,
    #[serde(default)]
    pub asset_sha256: Option<String>,
    pub asset_display_name: String,
    #[serde(default)]
    pub has_embedded_glb: bool,
    #[serde(default)]
    pub has_embedded_meta: bool,
    pub paint_width: u32,
    pub paint_height: u32,
    pub params: Scene3dRenderParams,
    #[serde(default)]
    pub attachments_json: Option<String>,
}

/// 画布 3D 操纵器（Gizmo）屏幕投影结果（导出到 `overlay_json` 并用于指针拖拽命中）。
#[derive(Debug, Clone)]
pub struct Scene3dGizmoOverlay {
    pub mode: Scene3dGizmoMode,
    pub active_axis: Option<char>,
    pub center: [f64; 2],
    pub x_end: [f64; 2],
    pub y_end: [f64; 2],
    pub z_end: [f64; 2],
}

/// 画布 3D Gizmo 拖拽会话（实时修改 `head.scale_xyz` / 旋转 / 平移，松手压入单条 Undo）。
#[derive(Clone)]
pub struct Scene3dGizmoDragSession {
    pub layer_id: String,
    pub mode: Scene3dGizmoMode,
    pub axis: char,
    pub start_pos: Point2,
    pub last_pos: Point2,
    pub axis_dir_2d: [f64; 2],
    pub initial_camera: Scene3dCamera,
    pub initial_scale_xyz: [f32; 3],
    pub initial_meta: Scene3dMetaSnapshot,
    pub moved: bool,
}

/// 3D 图层元信息、资产绑定、子层结构与多节点场景图快照（供轻量 `Scene3dMetaDelta` 撤销/重做使用，内部像素与资产均 `Arc` 零拷贝）。
#[derive(Clone)]
pub struct Scene3dMetaSnapshot {
    pub asset_id: String,
    pub plugin_id: Option<String>,
    pub asset_rel_path: Option<String>,
    pub asset_sha256: Option<String>,
    pub asset_display_name: String,
    pub embedded_glb: Option<Arc<Vec<u8>>>,
    pub embedded_meta_json: Option<Arc<Vec<u8>>>,
    pub asset: Option<Arc<Scene3dAsset>>,
    pub missing_asset: bool,
    pub params: Scene3dRenderParams,
    pub paint_layers: Vec<Scene3dPaintSublayer>,
    pub active_paint_layer_id: String,
    pub extra_nodes: Vec<Scene3dSceneNodeRuntime>,
    pub show_parent_figure_head: bool,
    pub head_attach_transform: Scene3dNodeTransform,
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
    /// 当前图层像素是拖拽预览。单独跟踪，避免把未加载缓存的正常图层当成预览。
    pub(crate) interactive_preview: bool,
    /// 最近一次渲染（完整或交互快速渲染）产生的模型屏幕包围盒 `(x, y, w, h)`。
    pub last_rendered_bbox: Option<(u32, u32, u32, u32)>,
    /// 交互快速渲染复用的紧凑深度缓冲（避免每帧堆分配；不进历史快照）。
    pub depth_scratch: Vec<f32>,
    /// 落笔期间的临时屏幕空间代理会话（不持久化、不进历史快照）。
    pub active_proxy: Option<Box<Active3dStrokeProxy>>,
    /// 多节点 3D 场景图附加节点（父级全身人偶 / 眼镜帽子等配件）。
    pub extra_nodes: Vec<Scene3dSceneNodeRuntime>,
    /// 当绑定全身人偶父节点时，是否保留显示原人偶头部网格（默认 `false` 自动隐藏原人偶头部）。
    pub show_parent_figure_head: bool,
    /// 主人头在绑定父级全身人偶时的局部微调变换（默认自动匹配头围比例）。
    pub head_attach_transform: Scene3dNodeTransform,
}
