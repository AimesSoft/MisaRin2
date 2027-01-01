//! MisaRin2 文件格式编解码、项目管理、笔刷库、动作集（`.mra`/`.atn`）、调色盘、导出/矢量化、色彩范围减色与偏好持久化。

pub mod abr;
pub mod actions;
pub mod atn;
pub mod blend;
pub mod brush_library;
pub mod bucket_plaid;
pub mod color_range;
pub mod export;
pub mod gbr;
pub mod kpp;
pub mod kpp_bundle;
pub mod myb;
pub mod palette;
pub mod pattern_library;
pub mod preferences;
pub mod project_store;
mod psd_adjustments;
mod psd_effects;
pub mod psd_export;
mod psd_icc;
pub mod psd_import;
pub mod rin;
pub mod sai2;
pub mod timelapse;

pub use abr::{AbrFile, AbrTip, abr_decode};
pub use actions::{
    ActionDef, ActionLabelColor, ActionLibrary, ActionPlaybackMode, ActionPlaybackOptions,
    ActionSet, ActionSetFile, ActionStep, ActionStepKind, LayerTargetRef, RecordedStrokePoint,
    default_action_library, default_action_sets, export_action_set_json,
    import_action_sets_from_json, parse_action_library_json, serialize_action_library_json,
};
pub use atn::{parse_atn_bytes, parse_atn_file};
pub use bucket_plaid::{
    BUCKET_PLAID_CUSTOM_PRESETS_FILE_NAME, BucketPlaidPreset, BucketTexturesFile,
    PlaidBandAxisSpec, PlaidBandRoleSpec, PlaidBandSpec, PlaidColorModeSpec,
    custom_plaid_presets_path, format_hex_argb, format_hex_rgb, load_custom_plaid_presets,
    parse_hex_argb, save_custom_plaid_presets,
};
pub use gbr::{GbrFrame, GihBrush, GihSelectionMode, decode_gbr, decode_gih};
pub use kpp::{
    KppImportResult, PresetExternalResources, convert_kpp_bytes_to_mrb,
    convert_kpp_bytes_to_mrb_with_resources,
};
pub use kpp_bundle::{KppBundleImportResult, import_kpp_bundle_bytes};
pub use myb::convert_myb_bytes_to_mrb;
pub use pattern_library::{
    BrushPatternDefinition, BrushPatternLibrary, BrushPatternRaster, decode_pat_to_gray,
};
pub use psd_import::{PsdDocument, PsdLayer, import_psd};

use thiserror::Error;

/// `misa-rin-formats` 统一错误类型。
#[derive(Debug, Error)]
pub enum FormatError {
    #[error("I/O 错误: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON 序列化/解析错误: {0}")]
    Json(#[from] serde_json::Error),
    #[error("数据格式无效: {0}")]
    InvalidData(String),
    #[error("不支持的格式或版本: {0}")]
    Unsupported(String),
    #[error("未找到目标资源: {0}")]
    NotFound(String),
}

/// `misa-rin-formats` 统一返回结果类型。
pub type Result<T> = std::result::Result<T, FormatError>;
