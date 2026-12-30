//! MisaRin2 笔触动力学、工具几何、横竖排漫画文本排版、3D 艺术字几何引擎与 Bedrock 3D 参考模型渲染烘焙引擎。

pub mod anime_pose;
pub mod anime_pose_detector;
pub mod anime_pose_fitter;
pub mod anime_pose_ik;
pub mod bedrock_model;
pub mod bedrock_pathtracer;
pub mod bedrock_renderer;
pub mod cube_text;
pub mod geometry;
pub mod gpu_compute;
pub mod gpu_pathtracer;
#[cfg(not(target_family = "wasm"))]
pub mod gpu_viewport;
pub mod handref;
pub mod scene3d;
pub mod scene3d_graph;
pub mod scene3d_lt;
pub mod scene3d_morph;
pub(crate) mod scene3d_shadow;
#[cfg(test)]
mod scene3d_v2_tests;
pub mod stroke_dynamics;
pub mod stylized_shading;
pub mod text_engine;
pub mod virtual_pressure;

pub use stylized_shading::{
    DEFAULT_LINE_THRESHOLD_DEG, DEFAULT_LINE_TOON_STEPS, DEFAULT_LINE_WIDTH,
    DEFAULT_NOTAN_THRESHOLD, StylizedShadingParams,
};

pub use virtual_pressure::VirtualPressure;

pub use anime_pose::{
    ANIME_BONE_DOF_SPECS, ANIME_POSE_BONE_NAMES, AnimeBodyMorphSpec, AnimeBodyShapeParams,
    AnimeBoneDofSpec, AnimeBuiltinBustPreset, AnimeBuiltinHandPose, AnimeBuiltinPose,
    AnimeCameraPreset, AnimeCustomPose, AnimeHandPose, AnimeLightingPreset, AnimeModelMeta,
    AnimeNodeNeutralInfo, AnimePoseAsset, AnimePoseError, AnimePoseRenderParams, AnimeRenderMode,
    BUILTIN_ANIME_BUST_PRESETS, BUILTIN_ANIME_HAND_POSES, BUILTIN_ANIME_POSES,
    ResolvedAnimeLighting, anatomical_bone_quat, clamp_anatomical_bone_degs, find_bone_dof_spec,
    find_builtin_bust_preset, find_builtin_hand_pose, find_builtin_pose,
    quat_to_anatomical_bone_degs, render_anime_pose_rgba, render_anime_pose_studio_rgba,
    resolve_anime_lighting,
};
pub use anime_pose_detector::{
    DetectedBodyPose, POSE_LANDMARKER_FULL_DOWNLOAD_URL, POSE_LANDMARKER_LITE_DOWNLOAD_URL,
    PoseLandmarkDetector, validate_pose_task_bundle,
};
pub use anime_pose_fitter::{
    AnimeFittedPhotoPose, AnimePosePhotoEngine, fit_detected_body_pose_to_anime_rig,
};
pub use anime_pose_ik::{
    ANIME_SKELETON_SEGMENTS, AnimeIkHandle, AnimeLimbKind, AnimePoseDragMode, AnimePoseGizmoHit,
    AnimePoseGizmoOverlay, AnimePoseInteractiveState, AnimePoseResetPart, apply_auto_ground,
    apply_contrapposto, apply_look_at_camera, apply_torso_arch, build_pose_gizmo_overlay,
    compute_limb_pole_angle_deg, draw_pose_gizmo_overlay, flip_pose_left_right, mirror_pose_side,
    reset_pose_part, set_limb_pole_angle_deg, solve_limb_two_bone_ik, sync_symmetric_bone,
};
pub use bedrock_model::{
    BedrockAnimatedVec3, BedrockAnimation, BedrockAnimationLibrary, BedrockBone,
    BedrockBoneAnimation, BedrockBonePose, BedrockCube, BedrockCubeUv, BedrockGeometryModel,
    BedrockMesh, BedrockMeshTriangle, BedrockModelError, BedrockModelMesh, BedrockMolangContext,
    BedrockUvFace, KeyframeLerpMode, MolangExpr, build_bedrock_mesh_for_pose,
    build_bedrock_model_mesh,
};
pub use bedrock_pathtracer::{
    DirectionalAreaLight, GroundMaterialKind, HdrEnvMap, PathTraceOptions, ProgressiveBakeSession,
    SkyEnvironmentKind, render_path_traced_bake,
};
pub use bedrock_renderer::{
    BAKE_MAX_SIDE_PX, BakeRenderOptions, BakeRendererPreset, BakeResolutionPreset,
    BedrockRenderError, BedrockRenderer, CAMERA_ZOOM_MAX, CAMERA_ZOOM_MIN, CloudNoiseTexture,
    DayNightLighting, RealtimeRenderOptions, RenderViewMode, RenderedFrame, Rgba8, SkyboxPalette,
    TextureView, VolumetricCloudParams, composite_volumetric_skybox_parallel,
    compute_lighting_for_time, compute_skybox_palette, default_light_direction,
    render_volumetric_skybox_parallel,
};
pub use cube_text::{
    CubeTextExportResult, CubeTextFontAsset, CubeTextFontConvertResult, CubeTextMaterialOption,
    CubeTextMaterials, CubeTextObject, CubeTextOptions, CubeTextScene, CubeTextSceneMaterial,
    cube_text_build_scene, cube_text_convert_ttf_face_to_font_json,
    cube_text_convert_ttf_to_font_json, cube_text_export_scene,
    cube_text_face_has_outline_for_char,
};
pub use geometry::{
    Affine2D, CurveControlPoint, CurveInterpolationMode, CurvePenPath, CurveSampledPoint,
    FreeTransformHandle, FreeTransformParams, FreeTransformState, GuideLineSegment,
    PerspectiveGuide, PerspectiveGuideMode, PerspectiveHandle, PerspectiveSnapResult, Rect2D,
    ShapeGenerator, ShapeToolVariant,
};
pub use gpu_pathtracer::{
    GPU_BVH_INDEX_MASK, GPU_BVH_LEAF_FLAG, GPU_MAX_AREA_LIGHTS, GPU_SCENE_BLOB_HEADER_BYTES,
    GPU_SCENE_BLOB_MAGIC, GPU_SCENE_BLOB_VERSION, GPU_TRI_EDGE0_BEVEL_BIT, GPU_TRI_EDGE1_BEVEL_BIT,
    GPU_TRI_EDGE2_BEVEL_BIT, GpuAreaLight, GpuBvhNode, GpuPathTraceScenePacket,
    GpuPathTraceUniforms, GpuPathTracerContext, GpuSubViewCamera, GpuTriangle,
    encode_ground_material, encode_sky_mode,
};
pub use scene3d::{
    Scene3dAsset, Scene3dCamera, Scene3dCameraPreset, Scene3dError, Scene3dFrameOutput,
    Scene3dGBuffer, Scene3dGBufferPixel, Scene3dGuideMode, Scene3dHeadInfo,
    Scene3dMaterialOverride, Scene3dMeta, Scene3dPaintSublayer, Scene3dProxyMode,
    Scene3dRenderParams, Scene3dShadingMode, SyncedPerspectiveGuide, TransformedPrimitiveCache,
    TransformedSurfaceCache, bake_screen_proxy_to_paint_sublayer, composite_paint_sublayers,
    composite_stroke_proxy_with_gbuffer, compute_perspective_guide_from_camera,
    default_scene3d_camera_presets, project_paint_sublayer_unlit_to_canvas,
    recomposite_scene3d_from_gbuffer, render_scene3d_frame, render_scene3d_frame_interactive_into,
};
pub use scene3d_graph::{
    Scene3dAttachAnchor, Scene3dCompositeNode, Scene3dGizmoMode, Scene3dNodeTransform,
    Scene3dQuadViewPane, render_scene3d_quad_view, render_scene3d_scene_graph,
    render_scene3d_scene_graph_interactive_into, resolve_attach_anchor_matrix,
    resolve_scene_graph_world_matrices,
};
pub use scene3d_lt::{
    Scene3dLtOutput, Scene3dLtParams, Scene3dToneDotStyle, extract_scene3d_lt_layers,
};
pub use scene3d_morph::{
    FACE_MIXER_MORPH_NAMES, FACE_MIXER_STYLE_KEYS, Scene3dBrowFeatures, Scene3dBrowSideParams,
    Scene3dEarFeatures, Scene3dEarSideParams, Scene3dEyeFeatures, Scene3dEyeSideParams,
    Scene3dFaceMixer, Scene3dFacialFeatures, Scene3dFeaturePart, Scene3dFeatureSide,
    Scene3dHeadDirection, Scene3dHeadFeatures, Scene3dMouthFeatures, Scene3dNeckFeatures,
    Scene3dNoseFeatures,
};
pub use stroke_dynamics::{
    CanvasBounds, DEFAULT_STYLUS_PRESSURE_CURVE, Point2, STYLUS_PRESSURE_CURVE_MAX,
    STYLUS_PRESSURE_CURVE_MIN, SplatterSprayEngine, SplatterSprayParticle, SplatterSpraySettings,
    SprayBrushShape, SprayRadialDistribution, StrokeStabilizer, VelocitySmoother,
    apply_stylus_pressure_curve, clamp_stylus_pressure_curve, map_stroke_stabilizer_strength,
};
pub use text_engine::{
    CanvasTextAlign, CanvasTextData, CanvasTextOrientation, RenderedTextBitmap,
    SystemOutlineFontInfo, TEXT_FONT_SIZE_MAX, TEXT_FONT_SIZE_MIN, TEXT_LETTER_SPACING_MAX,
    TEXT_LETTER_SPACING_MIN, TEXT_LINE_HEIGHT_MAX, TEXT_LINE_HEIGHT_MIN, TEXT_STROKE_WIDTH_MAX,
    TEXT_STROKE_WIDTH_MIN, TextEngine, TextEngineError, TextHandleKind, TextLayoutCell,
    TextLayoutGeometry, TextLayoutLine, TextTransformHandle, list_system_outline_fonts,
    next_char_offset, next_word_offset, prev_char_offset, prev_word_offset,
    read_system_font_face_bytes, utf8_offset_to_utf16, utf16_offset_to_utf8, word_bounds_at,
};
