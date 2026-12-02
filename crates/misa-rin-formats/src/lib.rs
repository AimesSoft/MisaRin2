//! MisaRin2 文件格式编解码、项目管理、笔刷库、调色盘、导出/矢量化、色彩范围减色与偏好持久化。

pub mod abr;
pub mod blend;
pub mod brush_library;
pub mod color_range;
pub mod export;
pub mod palette;
pub mod preferences;
pub mod project_store;
pub mod psd_export;
pub mod psd_import;
pub mod rin;
pub mod sai2;

pub use abr::{abr_decode, AbrFile, AbrTip};
pub use psd_import::{import_psd, PsdDocument, PsdLayer};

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
