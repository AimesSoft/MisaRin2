//! `.mrb` 笔刷包（`MRB-TEXT 1` / ZIP）、23 项 `BrushPreset` 属性、自定义笔尖栅格化与 `.abr` 转换器。
//!
//! 对照原 Dart `lib/brushes/{brush_preset.dart, brush_package.dart, brush_library.dart,
//! brush_shape_library.dart, brush_shape_raster.dart, abr_brush_converter.dart}` 1:1 实现。


mod abr_convert;
mod library;
mod localization;
mod package;
mod preset;
mod preset_json;
mod shape;
#[cfg(test)]
mod tests;

/// `.mrb` 文本打包格式魔数。
pub const MRB_TEXT_MAGIC: &str = "MRB-TEXT 1";
/// 笔刷包内默认配置文件名。
pub const BRUSH_CONFIG_FILE_NAME: &str = "brush.json";
/// 笔刷包内默认多语言文件名。
pub const DEFAULT_LOCALIZATION_FILE_NAME: &str = "brush_lang.txt";
/// 笔刷包 JSON 中多语言文件名键。
pub const LOCALIZATION_FILE_KEY: &str = "langFile";

/// 默认内置 11 个笔刷文件名（前 10 个顺序与原 Dart `_defaultBrushAssets` 一致）。
pub const DEFAULT_BUILTIN_BRUSH_FILES: &[&str] = &[
    "pencil.mrb",
    "cel.mrb",
    "pen.mrb",
    "sumi_e.mrb",
    "chalk.mrb",
    "screentone.mrb",
    "pixel.mrb",
    "triangle.mrb",
    "square.mrb",
    "star.mrb",
    "foam.mrb",
];

/// 内置基础笔尖形状枚举（索引 0..=3 与 `.mrb` / `app_preferences.rinconfig` 一致）。

pub use abr_convert::{
    AbrConvertedPackage, AbrNativeConversionResult, convert_abr_bytes_to_mrb,
    convert_abr_file_to_mrb,
};
pub(crate) use abr_convert::{sanitize_file_id, unique_id, unique_name};
pub use library::BrushLibrary;
pub use localization::{
    BrushLocalizationTable, PackBrushLocalizationTable, builtin_brush_display_name,
    builtin_shape_display_name, canonical_ui_locale, clean_imported_brush_name,
};
pub use package::{BrushPackageCodec, BrushPackageData};
pub use preset::{
    BrushDynamics, BrushPreset, BrushShape, BrushShapeFileType, BrushShapeSource,
};
pub use shape::{
    BrushShapeDefinition, BrushShapeLibrary, BrushShapeRaster, BrushTipAsset,
    rasterize_brush_shape,
};
