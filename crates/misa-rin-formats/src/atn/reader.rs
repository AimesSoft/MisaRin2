use crate::{FormatError, Result};

/// 最大 Descriptor 递归嵌套深度，防止恶意/损坏文件导致栈溢出。
pub(super) const MAX_DESCRIPTOR_DEPTH: usize = 64;
/// 单次容器预分配上限，防止损坏的超大计数导致 OOM。
pub(super) const MAX_PREALLOC: usize = 4096;

/// Photoshop `.atn` 大端二进制游标读取器。
pub(super) struct AtnReader<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> AtnReader<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    pub(super) fn position(&self) -> usize {
        self.offset
    }

    pub(super) fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    pub(super) fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self.offset.checked_add(len).ok_or_else(|| {
            FormatError::InvalidData(format!("ATN 读取偏移溢出 (pos={}, len={len})", self.offset))
        })?;
        if end > self.data.len() {
            return Err(FormatError::InvalidData(format!(
                "ATN 数据意外结束：在偏移 {} 处需要 {} 字节，仅剩 {} 字节",
                self.offset,
                len,
                self.remaining()
            )));
        }
        let slice = &self.data[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    pub(super) fn skip(&mut self, len: usize) -> Result<()> {
        let _ = self.read_bytes(len)?;
        Ok(())
    }

    pub(super) fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    pub(super) fn read_bool(&mut self) -> Result<bool> {
        Ok(self.read_u8()? != 0)
    }

    pub(super) fn read_u16(&mut self) -> Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    #[allow(dead_code)]
    pub(super) fn read_i16(&mut self) -> Result<i16> {
        let b = self.read_bytes(2)?;
        Ok(i16::from_be_bytes([b[0], b[1]]))
    }

    pub(super) fn read_u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(super) fn read_i32(&mut self) -> Result<i32> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(super) fn read_i64(&mut self) -> Result<i64> {
        let b = self.read_bytes(8)?;
        Ok(i64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub(super) fn read_f64(&mut self) -> Result<f64> {
        let b = self.read_bytes(8)?;
        Ok(f64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub(super) fn read_4(&mut self) -> Result<[u8; 4]> {
        let b = self.read_bytes(4)?;
        Ok([b[0], b[1], b[2], b[3]])
    }

    /// 读取 Photoshop UCS-2 / UTF-16BE 字符串（`u32` 码元数 + `count * 2` 字节）。
    pub(super) fn read_unicode_string(&mut self) -> Result<String> {
        let char_count = self.read_u32()? as usize;
        let byte_len = char_count.checked_mul(2).ok_or_else(|| {
            FormatError::InvalidData(format!("ATN Unicode 字符串长度溢出: {char_count}"))
        })?;
        let raw = self.read_bytes(byte_len)?;
        let mut units = Vec::with_capacity(char_count.min(MAX_PREALLOC));
        for chunk in raw.chunks_exact(2) {
            units.push(u16::from_be_bytes([chunk[0], chunk[1]]));
        }
        while units.last() == Some(&0) {
            units.pop();
        }
        Ok(String::from_utf16_lossy(&units))
    }

    /// 读取 4 字节长度前缀的 ASCII/字节字符串（Photoshop `.atn` 用于 `TEXT` 事件 ID 与显示名）。
    pub(super) fn read_len_prefixed_ascii(&mut self) -> Result<String> {
        let len = self.read_u32()? as usize;
        let raw = self.read_bytes(len)?;
        let trimmed = strip_trailing_nul(raw);
        Ok(decode_ascii_or_utf8(trimmed))
    }

    /// 读取 Photoshop 1 字节 Pascal 字符串（用于兼容旧版头字段）。
    #[allow(dead_code)]
    pub(super) fn read_pascal_string(&mut self) -> Result<String> {
        let len = self.read_u8()? as usize;
        let raw = self.read_bytes(len)?;
        Ok(decode_ascii_or_utf8(strip_trailing_nul(raw)))
    }

    /// 读取 Photoshop Descriptor ClassID / Key（4 字节长度；若为 `0` 则读取 4 字节 FourCC）。
    pub(super) fn read_string_id(&mut self) -> Result<String> {
        let len = self.read_u32()? as usize;
        let actual_len = if len == 0 { 4 } else { len };
        let raw = self.read_bytes(actual_len)?;
        Ok(decode_ascii_or_utf8(raw))
    }

    /// 按版本读取动作集名或动作名（v16 使用 UCS-2，v12 兼容使用长度前缀 ASCII）。
    pub(super) fn read_header_name(&mut self, version: u32) -> Result<String> {
        if version <= 12 {
            self.read_len_prefixed_ascii()
        } else {
            self.read_unicode_string()
        }
    }
}

pub(super) fn strip_trailing_nul(mut bytes: &[u8]) -> &[u8] {
    while let Some((&0, rest)) = bytes.split_last() {
        bytes = rest;
    }
    bytes
}

pub(super) fn decode_ascii_or_utf8(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

pub(super) fn fourcc_to_string(tag: [u8; 4]) -> String {
    decode_ascii_or_utf8(&tag)
}
