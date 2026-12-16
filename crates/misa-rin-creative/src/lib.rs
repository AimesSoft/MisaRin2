//! MisaRin2 笔触动力学、工具几何、横竖排漫画文本排版、3D 艺术字几何引擎与 Bedrock 3D 参考模型渲染烘焙引擎。

pub mod anime_pose;
pub mod bedrock_model;
pub mod bedrock_pathtracer;
pub mod bedrock_renderer;
pub mod cube_text;
pub mod geometry;
pub mod gpu_pathtracer;
pub mod scene3d;
pub mod scene3d_graph;
pub mod scene3d_lt;
pub mod scene3d_morph;
pub(crate) mod scene3d_shadow;
#[cfg(test)]
mod scene3d_v2_tests;
pub mod stroke_dynamics;
pub mod text_engine;
pub mod virtual_pressure;

pub use virtual_pressure::VirtualPressure;

pub use anime_pose::{
    find_builtin_bust_preset, find_builtin_hand_pose, find_builtin_pose, render_anime_pose_rgba,
    resolve_anime_lighting, AnimeBodyMorphSpec, AnimeBodyShapeParams, AnimeBuiltinBustPreset,
    AnimeBuiltinHandPose, AnimeBuiltinPose, AnimeCameraPreset, AnimeHandPose, AnimeLightingPreset,
    AnimeModelMeta, AnimePoseAsset, AnimePoseError, AnimePoseRenderParams, AnimeRenderMode,
    ResolvedAnimeLighting, BUILTIN_ANIME_BUST_PRESETS, BUILTIN_ANIME_HAND_POSES,
    BUILTIN_ANIME_POSES,
};
pub use bedrock_model::{
    build_bedrock_mesh_for_pose, build_bedrock_model_mesh, BedrockAnimatedVec3, BedrockAnimation,
    BedrockAnimationLibrary, BedrockBone, BedrockBoneAnimation, BedrockBonePose, BedrockCube,
    BedrockCubeUv, BedrockGeometryModel, BedrockMesh, BedrockMeshTriangle, BedrockModelError,
    BedrockModelMesh, BedrockMolangContext, BedrockUvFace, KeyframeLerpMode, MolangExpr,
};
pub use bedrock_pathtracer::{
    render_path_traced_bake, DirectionalAreaLight, GroundMaterialKind, HdrEnvMap, PathTraceOptions,
    ProgressiveBakeSession, SkyEnvironmentKind,
};
pub use gpu_pathtracer::{
    encode_ground_material, encode_sky_mode, GpuAreaLight, GpuBvhNode, GpuPathTraceScenePacket,
    GpuPathTraceUniforms, GpuPathTracerContext, GpuSubViewCamera, GpuTriangle,
    GPU_BVH_INDEX_MASK, GPU_BVH_LEAF_FLAG, GPU_MAX_AREA_LIGHTS, GPU_SCENE_BLOB_HEADER_BYTES,
    GPU_SCENE_BLOB_MAGIC, GPU_SCENE_BLOB_VERSION, GPU_TRI_EDGE0_BEVEL_BIT,
    GPU_TRI_EDGE1_BEVEL_BIT, GPU_TRI_EDGE2_BEVEL_BIT,
};
pub use bedrock_renderer::{
    composite_volumetric_skybox_parallel, compute_lighting_for_time, compute_skybox_palette,
    default_light_direction, render_volumetric_skybox_parallel, BakeRenderOptions,
    BakeRendererPreset, BakeResolutionPreset, BedrockRenderError, BedrockRenderer,
    CloudNoiseTexture, DayNightLighting, RealtimeRenderOptions, RenderViewMode, RenderedFrame,
    Rgba8, SkyboxPalette, TextureView, VolumetricCloudParams, BAKE_MAX_SIDE_PX, CAMERA_ZOOM_MAX,
    CAMERA_ZOOM_MIN,
};
pub use cube_text::{
    cube_text_build_scene, cube_text_convert_ttf_face_to_font_json,
    cube_text_convert_ttf_to_font_json, cube_text_export_scene,
    cube_text_face_has_outline_for_char, CubeTextExportResult, CubeTextFontAsset,
    CubeTextFontConvertResult, CubeTextMaterialOption, CubeTextMaterials, CubeTextObject,
    CubeTextOptions, CubeTextScene, CubeTextSceneMaterial,
};
pub use geometry::{
    Affine2D, CurveControlPoint, CurveInterpolationMode, CurvePenPath, CurveSampledPoint,
    FreeTransformHandle, FreeTransformParams, FreeTransformState, GuideLineSegment,
    PerspectiveGuide, PerspectiveGuideMode, PerspectiveHandle, PerspectiveSnapResult, Rect2D,
    ShapeGenerator, ShapeToolVariant,
};
pub use scene3d::{
    bake_screen_proxy_to_paint_sublayer, composite_paint_sublayers,
    composite_stroke_proxy_with_gbuffer, compute_perspective_guide_from_camera,
    default_scene3d_camera_presets, project_paint_sublayer_unlit_to_canvas,
    recomposite_scene3d_from_gbuffer, render_scene3d_frame,
    render_scene3d_frame_interactive_into, Scene3dAsset, Scene3dCamera,
    Scene3dCameraPreset, Scene3dError, Scene3dFrameOutput, Scene3dGBuffer, Scene3dGBufferPixel,
    Scene3dGuideMode, Scene3dHeadInfo, Scene3dMaterialOverride, Scene3dMeta,
    Scene3dPaintSublayer, Scene3dProxyMode, Scene3dRenderParams, Scene3dShadingMode,
    SyncedPerspectiveGuide, TransformedPrimitiveCache, TransformedSurfaceCache,
};
pub use scene3d_graph::{
    render_scene3d_quad_view, render_scene3d_scene_graph,
    render_scene3d_scene_graph_interactive_into, resolve_attach_anchor_matrix,
    resolve_scene_graph_world_matrices, Scene3dAttachAnchor, Scene3dCompositeNode,
    Scene3dGizmoMode, Scene3dNodeTransform, Scene3dQuadViewPane,
};
pub use scene3d_lt::{
    extract_scene3d_lt_layers, Scene3dLtOutput, Scene3dLtParams, Scene3dToneDotStyle,
};
pub use scene3d_morph::{
    Scene3dBrowFeatures, Scene3dBrowSideParams, Scene3dEarFeatures, Scene3dEarSideParams,
    Scene3dEyeFeatures, Scene3dEyeSideParams, Scene3dFaceMixer, Scene3dFacialFeatures,
    Scene3dFeaturePart, Scene3dFeatureSide, Scene3dHeadDirection, Scene3dHeadFeatures,
    Scene3dMouthFeatures, Scene3dNeckFeatures, Scene3dNoseFeatures, FACE_MIXER_MORPH_NAMES,
    FACE_MIXER_STYLE_KEYS,
};
pub use stroke_dynamics::{
    apply_stylus_pressure_curve, clamp_stylus_pressure_curve,
    map_stroke_stabilizer_strength, CanvasBounds, Point2,
    SplatterSprayEngine, SplatterSprayParticle, SplatterSpraySettings, SprayBrushShape,
    SprayRadialDistribution, StrokeStabilizer, VelocitySmoother,
    DEFAULT_STYLUS_PRESSURE_CURVE, STYLUS_PRESSURE_CURVE_MAX, STYLUS_PRESSURE_CURVE_MIN,
};
pub use text_engine::{
    list_system_outline_fonts, next_char_offset, next_word_offset, prev_char_offset,
    prev_word_offset, read_system_font_face_bytes, utf16_offset_to_utf8, utf8_offset_to_utf16,
    word_bounds_at, CanvasTextAlign, CanvasTextData, CanvasTextOrientation, RenderedTextBitmap,
    SystemOutlineFontInfo, TextEngine, TextEngineError, TextHandleKind, TextLayoutCell,
    TextLayoutGeometry, TextLayoutLine, TextTransformHandle, TEXT_FONT_SIZE_MAX,
    TEXT_FONT_SIZE_MIN, TEXT_LETTER_SPACING_MAX, TEXT_LETTER_SPACING_MIN, TEXT_LINE_HEIGHT_MAX,
    TEXT_LINE_HEIGHT_MIN, TEXT_STROKE_WIDTH_MAX, TEXT_STROKE_WIDTH_MIN,
};
