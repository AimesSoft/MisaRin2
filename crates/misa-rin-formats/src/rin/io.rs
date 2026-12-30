use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::{FormatError, Result};

use super::{RIN_CURRENT_VERSION, RIN_MIN_VERSION};

const COMPRESSION_RAW: u8 = 0;
const COMPRESSION_ZLIB: u8 = 1;

pub(super) fn ensure_supported_version(version: u16) -> Result<()> {
    if !(RIN_MIN_VERSION..=RIN_CURRENT_VERSION).contains(&version) {
        return Err(FormatError::Unsupported(format!(
            "不支持的项目文件版本：{version}"
        )));
    }
    Ok(())
}

pub(super) fn write_maybe_zlib(writer: &mut BigEndianWriter, raw: &[u8]) -> Result<()> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(raw)?;
    let compressed = encoder.finish()?;
    if compressed.len() < raw.len() {
        writer.write_u8(COMPRESSION_ZLIB);
        let len = u32::try_from(compressed.len())
            .map_err(|_| FormatError::InvalidData("压缩数据超出 u32 范围".into()))?;
        writer.write_u32(len);
        writer.write_bytes(&compressed);
    } else {
        writer.write_u8(COMPRESSION_RAW);
        let len = u32::try_from(raw.len())
            .map_err(|_| FormatError::InvalidData("原始数据超出 u32 范围".into()))?;
        writer.write_u32(len);
        writer.write_bytes(raw);
    }
    Ok(())
}

pub(super) fn read_maybe_zlib(reader: &mut BigEndianReader<'_>) -> Result<Vec<u8>> {
    read_limited_block(reader, u64::MAX)
}

pub(super) fn read_limited_block(reader: &mut BigEndianReader<'_>, limit: u64) -> Result<Vec<u8>> {
    let compression = reader.read_u8()?;
    let data_len = reader.read_u32()? as usize;
    let encoded = reader.read_bytes(data_len)?;
    match compression {
        COMPRESSION_ZLIB => {
            let mut decoder = ZlibDecoder::new(encoded).take(limit);
            let mut out = Vec::new();
            decoder
                .read_to_end(&mut out)
                .map_err(|e| FormatError::InvalidData(format!("zlib 解压失败: {e}")))?;
            Ok(out)
        }
        COMPRESSION_RAW => Ok(encoded.to_vec()),
        other => Err(FormatError::Unsupported(format!(
            "未知的 .rin 压缩方式: {other}"
        ))),
    }
}

pub(super) fn write_opt_string(writer: &mut BigEndianWriter, value: Option<&str>) -> Result<()> {
    match value {
        Some(s) => {
            writer.write_bool(true);
            writer.write_string(s)?;
        }
        None => {
            writer.write_bool(false);
        }
    }
    Ok(())
}

pub(super) fn read_opt_string(reader: &mut BigEndianReader<'_>) -> Result<Option<String>> {
    if reader.read_bool()? {
        Ok(Some(reader.read_string()?))
    } else {
        Ok(None)
    }
}

pub(super) fn write_opt_maybe_zlib(
    writer: &mut BigEndianWriter,
    value: Option<&[u8]>,
) -> Result<()> {
    match value {
        Some(bytes) => {
            writer.write_bool(true);
            write_maybe_zlib(writer, bytes)?;
        }
        None => {
            writer.write_bool(false);
        }
    }
    Ok(())
}

pub(super) fn read_opt_maybe_zlib(reader: &mut BigEndianReader<'_>) -> Result<Option<Vec<u8>>> {
    if reader.read_bool()? {
        Ok(Some(read_maybe_zlib(reader)?))
    } else {
        Ok(None)
    }
}

pub(super) struct BigEndianWriter {
    pub(super) buf: Vec<u8>,
}

impl BigEndianWriter {
    pub(super) fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub(super) fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub(super) fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub(super) fn write_bool(&mut self, v: bool) {
        self.write_u8(if v { 1 } else { 0 });
    }

    pub(super) fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub(super) fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub(super) fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub(super) fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub(super) fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub(super) fn write_string(&mut self, s: &str) -> Result<()> {
        let bytes = s.as_bytes();
        let len = u32::try_from(bytes.len())
            .map_err(|_| FormatError::InvalidData("字符串长度超出 u32 范围".into()))?;
        self.write_u32(len);
        self.write_bytes(bytes);
        Ok(())
    }

    pub(super) fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

pub(super) struct BigEndianReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> BigEndianReader<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    pub(super) fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.offset)
    }

    pub(super) fn peek_bytes(&self, len: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(len)?;
        if end <= self.bytes.len() {
            Some(&self.bytes[self.offset..end])
        } else {
            None
        }
    }

    pub(super) fn expect_magic(&mut self, expected: &[u8]) -> Result<()> {
        let actual = self
            .read_bytes(expected.len())
            .map_err(|_| FormatError::InvalidData("项目文件头部损坏".into()))?;
        if actual != expected {
            return Err(FormatError::InvalidData("项目文件头部不匹配".into()));
        }
        Ok(())
    }

    pub(super) fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| FormatError::InvalidData("项目文件长度溢出".into()))?;
        if end > self.bytes.len() {
            return Err(FormatError::InvalidData("项目文件结构不完整".into()));
        }
        let slice = &self.bytes[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    pub(super) fn skip(&mut self, len: usize) -> Result<()> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| FormatError::InvalidData("项目文件长度溢出".into()))?;
        if end > self.bytes.len() {
            return Err(FormatError::InvalidData("项目文件结构不完整".into()));
        }
        self.offset = end;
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

    pub(super) fn read_f32(&mut self) -> Result<f32> {
        let b = self.read_bytes(4)?;
        Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(super) fn read_string(&mut self) -> Result<String> {
        let len = self.read_u32()? as usize;
        if len == 0 {
            return Ok(String::new());
        }
        let b = self.read_bytes(len)?;
        String::from_utf8(b.to_vec())
            .map_err(|e| FormatError::InvalidData(format!("无效的 UTF-8 字符串: {e}")))
    }

    pub(super) fn skip_string(&mut self) -> Result<()> {
        let len = self.read_u32()? as usize;
        self.skip(len)
    }
}
