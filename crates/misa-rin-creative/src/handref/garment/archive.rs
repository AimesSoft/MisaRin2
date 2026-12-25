//! 布形存档序列化与完整性校验（对应 HandRef `clothArchive.ts`）。
//!
//! 存档包含：
//! - 服装配置（款式、体型、衬衫版型/袖长/解扣掩码、百褶裙长度、面料软硬与折痕锐度）；
//! - 人台 27 个关节角度、预设与座位标记；
//! - 风力状态；
//! - FNV-1a 64-bit `pattern_hash`（与当前版型拓扑校验，不匹配则拒绝加载）；
//! - 粒子位置数组（拒绝任何 NaN / Inf 损坏数据）。

use crate::handref::types::{GarmentKind, ShirtFit, ShirtSleeve, TORSO_ANGLE_COUNT, UpperFigure};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 存档格式版本号。
pub const CLOTH_ARCHIVE_VERSION: u32 = 1;

/// 面料可调参数。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FabricTuning {
    /// 软硬倍数 ∈ [0.25, 4.0]。
    pub stiffness: f32,
    /// 折痕锐度 ∈ [0.0, 1.0]。
    pub sharpness: f32,
}

impl Default for FabricTuning {
    fn default() -> Self {
        Self {
            stiffness: 1.0,
            sharpness: 0.5,
        }
    }
}

/// 下装风力配置。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindConfig {
    /// 风速（m/s），范围 [0.0, 6.0]。
    pub speed: f32,
    /// 风向方位角（度，0 = 正前方，90 = 人的左侧，180 = 后方，-90 = 右侧）。
    pub azimuth_deg: f32,
    /// 风中定格：为 true 时冻结当前布形，不再继续推进风力模拟。
    pub held: bool,
}

impl Default for WindConfig {
    fn default() -> Self {
        Self {
            speed: 0.0,
            azimuth_deg: 90.0,
            held: false,
        }
    }
}

/// 服装配置快照。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GarmentOptionsSnapshot {
    pub kind: GarmentKind,
    pub upper_figure: UpperFigure,
    pub shirt_fit: ShirtFit,
    pub shirt_sleeve: ShirtSleeve,
    /// 衬衫 7 颗纽扣解开位掩码（bit 0 = 最顶领口扣，1 = 已解开）。
    pub unbuttoned: u8,
    /// 百褶裙长度（厘米，30..=85）。
    pub pleated_length_cm: u32,
    pub tuning: FabricTuning,
}

/// 完整的布形存档记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClothArchiveRecord {
    pub version: u32,
    pub pattern_hash: u64,
    pub options: GarmentOptionsSnapshot,
    pub preset_id: Option<String>,
    pub seat_preset_id: Option<String>,
    pub angles: Vec<f32>,
    pub wind: WindConfig,
    /// 扁平 xyz 粒子位置（长度必须为 `vertex_count * 3`）。
    pub positions: Vec<f32>,
}

/// 存档校验/读写错误。
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ClothArchiveError {
    #[error("存档序列化失败: {0}")]
    Serialize(String),
    #[error("存档反序列化失败: {0}")]
    Deserialize(String),
    #[error("不支持的存档版本: {0}")]
    UnsupportedVersion(u32),
    #[error("版型拓扑哈希不匹配: 期望 0x{expected:016x}, 实际 0x{actual:016x}")]
    PatternHashMismatch { expected: u64, actual: u64 },
    #[error("粒子数量不匹配: 期望 {expected} 个顶点, 实际 {actual} 个浮点值")]
    VertexCountMismatch { expected: usize, actual: usize },
    #[error("关节角度数量不匹配: 期望 {expected}, 实际 {actual}")]
    AngleCountMismatch { expected: usize, actual: usize },
    #[error("存档包含非法浮点数值 (NaN / Inf)")]
    InvalidFloatData,
}

/// 计算 64 位 FNV-1a 哈希，用于锁定服装版型拓扑（顶点数、三角形索引、边与铰链结构、服装款式参数）。
pub fn fnv1a_64_pattern_hash(
    kind: GarmentKind,
    vertex_count: usize,
    indices: &[u32],
    rest_edge_count: usize,
    hinge_count: usize,
    extra_tag: u64,
) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;

    let mut h = FNV_OFFSET;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(FNV_PRIME);
        }
    };

    feed(kind.id().as_bytes());
    feed(&(vertex_count as u64).to_le_bytes());
    feed(&(indices.len() as u64).to_le_bytes());
    feed(&(rest_edge_count as u64).to_le_bytes());
    feed(&(hinge_count as u64).to_le_bytes());
    feed(&extra_tag.to_le_bytes());
    for &idx in indices {
        feed(&idx.to_le_bytes());
    }
    h
}

impl ClothArchiveRecord {
    /// 校验存档自身数据结构合法性（不含 NaN/Inf，角度数量正确，位置为 3 的倍数）。
    pub fn validate_self(&self) -> Result<(), ClothArchiveError> {
        if self.version != CLOTH_ARCHIVE_VERSION {
            return Err(ClothArchiveError::UnsupportedVersion(self.version));
        }
        if self.angles.len() != TORSO_ANGLE_COUNT {
            return Err(ClothArchiveError::AngleCountMismatch {
                expected: TORSO_ANGLE_COUNT,
                actual: self.angles.len(),
            });
        }
        if self.positions.is_empty() || self.positions.len() % 3 != 0 {
            return Err(ClothArchiveError::VertexCountMismatch {
                expected: self.positions.len() / 3,
                actual: self.positions.len(),
            });
        }
        if !self.wind.speed.is_finite()
            || !self.wind.azimuth_deg.is_finite()
            || !self.options.tuning.stiffness.is_finite()
            || !self.options.tuning.sharpness.is_finite()
        {
            return Err(ClothArchiveError::InvalidFloatData);
        }
        if self.angles.iter().any(|v| !v.is_finite())
            || self.positions.iter().any(|v| !v.is_finite())
        {
            return Err(ClothArchiveError::InvalidFloatData);
        }
        Ok(())
    }

    /// 校验存档与目标版型的哈希与顶点数是否匹配。
    pub fn validate_for_pattern(
        &self,
        expected_hash: u64,
        expected_vertex_count: usize,
    ) -> Result<(), ClothArchiveError> {
        self.validate_self()?;
        if self.pattern_hash != expected_hash {
            return Err(ClothArchiveError::PatternHashMismatch {
                expected: expected_hash,
                actual: self.pattern_hash,
            });
        }
        if self.positions.len() != expected_vertex_count * 3 {
            return Err(ClothArchiveError::VertexCountMismatch {
                expected: expected_vertex_count,
                actual: self.positions.len(),
            });
        }
        Ok(())
    }

    /// 序列化为 JSON 字符串。
    pub fn to_json(&self) -> Result<String, ClothArchiveError> {
        self.validate_self()?;
        serde_json::to_string(self).map_err(|e| ClothArchiveError::Serialize(e.to_string()))
    }

    /// 从 JSON 字符串反序列化并执行自校验。
    pub fn from_json(json: &str) -> Result<Self, ClothArchiveError> {
        let rec: Self = serde_json::from_str(json)
            .map_err(|e| ClothArchiveError::Deserialize(e.to_string()))?;
        rec.validate_self()?;
        Ok(rec)
    }
}
