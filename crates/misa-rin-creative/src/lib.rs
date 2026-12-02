//! MisaRin2 笔触动力学、工具几何、横竖排漫画文本排版、3D 艺术字几何引擎与 Bedrock 3D 参考模型渲染烘焙引擎。

pub mod bedrock_model;
pub mod bedrock_renderer;
pub mod cube_text;
pub mod geometry;
pub mod stroke_dynamics;
pub mod text_engine;

pub use bedrock_model::{
    build_bedrock_mesh_for_pose, build_bedrock_model_mesh, BedrockAnimatedVec3, BedrockAnimation,
    BedrockAnimationLibrary, BedrockBone, BedrockBoneAnimation, BedrockBonePose, BedrockCube,
    BedrockCubeUv, BedrockGeometryModel, BedrockMesh, BedrockMeshTriangle, BedrockModelError,
    BedrockModelMesh, BedrockMolangContext, BedrockUvFace, KeyframeLerpMode, MolangExpr,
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
pub use stroke_dynamics::{
    apply_stylus_pressure_curve, clamp_stylus_pressure_curve, map_stroke_stabilizer_strength,
    CanvasBounds, KritaRadialDistributionType, KritaSprayEngine, KritaSprayEngineSettings,
    KritaSprayParticle, Point2, SimulatedTailInstruction, SprayBrushShape, StrokeDynamics,
    StrokePressureProfile, StrokePressureSimulator, StrokeSample, StrokeSampleMetrics,
    StrokeSampleSeries, StrokeStabilizer, VelocitySmoother, DEFAULT_STYLUS_PRESSURE_CURVE,
    STYLUS_PRESSURE_CURVE_MAX, STYLUS_PRESSURE_CURVE_MIN,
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
