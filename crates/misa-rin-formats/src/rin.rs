//! `.rin` 原生工程二进制编解码器（读取兼容 v4–v10，写出 v10）。
//!
//! 对照原 Dart `project_binary_codec.dart` 与 `project_document.dart` 实现字节级 1:1 兼容：
//! - Magic: `MISARIN`（7 字节 ASCII）
//! - Version: Big-Endian `u16`（v4..=v10）
//! - 整数/浮点均使用 Big-Endian
//! - 字符串为 Big-Endian `u32` 长度前缀 + UTF-8 字节
//! - 位图与预览图按需使用 zlib（`1`）或 raw（`0`），取较小者

mod codec;
mod io;
mod model;
#[cfg(test)]
mod tests;

/// `.rin` 文件魔数。
pub const RIN_MAGIC: &[u8; 7] = b"MISARIN";
/// 当前写出格式版本（v10）。
pub const RIN_CURRENT_VERSION: u16 = 10;
/// 支持读取的最低格式版本（v4）。
pub const RIN_MIN_VERSION: u16 = 4;

pub use codec::{decode, decode_summary, encode};
pub use model::{
    CanvasCreationLogic, CanvasLayerBlendMode, CanvasLayerData, CanvasScene3dData,
    CanvasScene3dPaintLayer, CanvasSettings, CanvasTextAlign, CanvasTextData,
    CanvasTextOrientation, PerspectiveGuideMode, PerspectiveGuideState, PointF, ProjectDocument,
    ProjectSummary, generate_layer_id, generate_project_id, now_micros,
};
