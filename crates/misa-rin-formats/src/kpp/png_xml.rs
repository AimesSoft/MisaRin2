use std::collections::HashMap;
use std::io::Read;

use flate2::read::ZlibDecoder;

pub(super) const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// 从 `.kpp` PNG 字节流中提取 `"preset"` 文本块 XML 字符串（支持 `tEXt`/`zTXt`/`iTXt`）。
pub fn extract_kpp_preset_xml(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() < PNG_SIGNATURE.len() || bytes[..8] != PNG_SIGNATURE {
        return Err("无效的 .kpp 文件：缺少 PNG 文件头".to_string());
    }

    let mut offset = 8usize;
    while offset + 12 <= bytes.len() {
        let len = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let chunk_type = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or_else(|| "PNG 块长度溢出".to_string())?;
        if data_end + 4 > bytes.len() {
            return Err("PNG 数据块截断".to_string());
        }
        let data = &bytes[data_start..data_end];
        offset = data_end + 4; // skip CRC

        match chunk_type {
            b"tEXt" => {
                if let Some((kw, text)) = parse_png_text_chunk(data) {
                    if kw.eq_ignore_ascii_case("preset") {
                        return Ok(text);
                    }
                }
            }
            b"zTXt" => {
                if let Some((kw, text)) = parse_png_ztxt_chunk(data)? {
                    if kw.eq_ignore_ascii_case("preset") {
                        return Ok(text);
                    }
                }
            }
            b"iTXt" => {
                if let Some((kw, text)) = parse_png_itxt_chunk(data)? {
                    if kw.eq_ignore_ascii_case("preset") {
                        return Ok(text);
                    }
                }
            }
            b"IEND" => break,
            _ => {}
        }
    }

    Err("在 .kpp PNG 中未找到 'preset' 元数据块".to_string())
}

fn parse_png_text_chunk(data: &[u8]) -> Option<(String, String)> {
    let nul = data.iter().position(|&b| b == 0)?;
    let kw = String::from_utf8_lossy(&data[..nul]).into_owned();
    let text = decode_text_bytes(&data[nul + 1..]);
    Some((kw, text))
}

fn parse_png_ztxt_chunk(data: &[u8]) -> Result<Option<(String, String)>, String> {
    let Some(nul) = data.iter().position(|&b| b == 0) else {
        return Ok(None);
    };
    if nul + 2 > data.len() {
        return Ok(None);
    }
    let kw = String::from_utf8_lossy(&data[..nul]).into_owned();
    let method = data[nul + 1];
    if method != 0 {
        return Err(format!("不支持的 PNG zTXt 压缩方法: {method}"));
    }
    let mut decoder = ZlibDecoder::new(&data[nul + 2..]);
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|e| format!("解压 PNG zTXt preset 失败: {e}"))?;
    Ok(Some((kw, decode_text_bytes(&out))))
}

fn parse_png_itxt_chunk(data: &[u8]) -> Result<Option<(String, String)>, String> {
    let Some(nul1) = data.iter().position(|&b| b == 0) else {
        return Ok(None);
    };
    if nul1 + 3 > data.len() {
        return Ok(None);
    }
    let kw = String::from_utf8_lossy(&data[..nul1]).into_owned();
    let comp_flag = data[nul1 + 1];
    let comp_method = data[nul1 + 2];
    let rest = &data[nul1 + 3..];
    let Some(nul2) = rest.iter().position(|&b| b == 0) else {
        return Ok(None);
    };
    let rest2 = &rest[nul2 + 1..];
    let Some(nul3) = rest2.iter().position(|&b| b == 0) else {
        return Ok(None);
    };
    let text_bytes = &rest2[nul3 + 1..];
    let text = if comp_flag == 1 {
        if comp_method != 0 {
            return Err(format!("不支持的 PNG iTXt 压缩方法: {comp_method}"));
        }
        let mut decoder = ZlibDecoder::new(text_bytes);
        let mut out = Vec::new();
        decoder
            .read_to_end(&mut out)
            .map_err(|e| format!("解压 PNG iTXt preset 失败: {e}"))?;
        decode_text_bytes(&out)
    } else {
        decode_text_bytes(text_bytes)
    };
    Ok(Some((kw, text)))
}

fn decode_text_bytes(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

// ============================================================================
// Param Map Helpers
// ============================================================================

pub(super) fn collect_param_map(root: &XmlElement) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for child in &root.children {
        if child.tag.eq_ignore_ascii_case("param") {
            if let Some(name) = child.attr("name") {
                map.insert(name.to_string(), child.text.clone());
            }
        }
    }
    map
}

pub(super) fn param_str<'a>(params: &'a HashMap<String, String>, keys: &[&str]) -> Option<&'a str> {
    for &k in keys {
        if let Some(v) = params.get(k) {
            return Some(v.as_str());
        }
    }
    // 大小写不敏感兜底
    for &k in keys {
        for (pk, pv) in params {
            if pk.eq_ignore_ascii_case(k) {
                return Some(pv.as_str());
            }
        }
    }
    None
}

pub(super) fn param_str_by_suffix<'a>(
    params: &'a HashMap<String, String>,
    suffix_lower: &str,
) -> Option<&'a str> {
    for (pk, pv) in params {
        if pk.to_ascii_lowercase().ends_with(suffix_lower) {
            return Some(pv.as_str());
        }
    }
    None
}

pub(super) fn param_bool(params: &HashMap<String, String>, keys: &[&str]) -> Option<bool> {
    let raw = param_str(params, keys)?.trim();
    parse_bool_loose(raw)
}

pub(super) fn param_f64(params: &HashMap<String, String>, keys: &[&str]) -> Option<f64> {
    let raw = param_str(params, keys)?.trim();
    raw.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub(super) fn parse_bool_loose(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

// ============================================================================
// Lightweight Pure-Rust XML Parser (CDATA + Entity Unescaping)
// ============================================================================

#[derive(Debug, Clone)]
pub(super) struct XmlElement {
    pub(super) tag: String,
    pub(super) attrs: HashMap<String, String>,
    pub(super) text: String,
    pub(super) children: Vec<XmlElement>,
}

impl XmlElement {
    pub(super) fn attr(&self, name: &str) -> Option<&str> {
        if let Some(v) = self.attrs.get(name) {
            return Some(v.as_str());
        }
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub(super) fn attr_f64(&self, name: &str) -> Option<f64> {
        self.attr(name)?
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    }

    pub(super) fn attr_u32(&self, name: &str) -> Option<u32> {
        self.attr(name)?.trim().parse::<u32>().ok()
    }

    pub(super) fn attr_bool(&self, name: &str) -> Option<bool> {
        parse_bool_loose(self.attr(name)?)
    }

    pub(super) fn find_child(&self, tag: &str) -> Option<&XmlElement> {
        self.children
            .iter()
            .find(|c| c.tag.eq_ignore_ascii_case(tag))
    }
}

struct XmlCursor<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> XmlCursor<'a> {
    fn new(src: &'a str) -> Self {
        let pos = if src.starts_with('\u{feff}') { 3 } else { 0 };
        Self { src, pos }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.rest().chars().next() {
            if c.is_whitespace() {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
    }

    fn starts_with(&self, s: &str) -> bool {
        self.rest().starts_with(s)
    }

    fn advance(&mut self, n: usize) {
        self.pos = (self.pos + n).min(self.src.len());
    }

    fn skip_prolog_and_comments(&mut self) {
        loop {
            self.skip_ws();
            if self.starts_with("<?") {
                if let Some(end) = self.rest().find("?>") {
                    self.advance(end + 2);
                    continue;
                }
            }
            if self.starts_with("<!--") {
                if let Some(end) = self.rest().find("-->") {
                    self.advance(end + 3);
                    continue;
                }
            }
            if self.starts_with("<!DOCTYPE") || self.starts_with("<!doctype") {
                if let Some(end) = self.rest().find('>') {
                    self.advance(end + 1);
                    continue;
                }
            }
            break;
        }
    }

    fn read_name(&mut self) -> String {
        let start = self.pos;
        while let Some(c) = self.rest().chars().next() {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.' | '/') {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        self.src[start..self.pos].to_string()
    }

    fn parse_element(&mut self) -> Result<XmlElement, String> {
        self.skip_prolog_and_comments();
        if !self.starts_with("<") {
            return Err("XML 解析错误：缺少起始 '<'".to_string());
        }
        self.advance(1);
        let tag = self.read_name();
        if tag.is_empty() {
            return Err("XML 解析错误：标签名为空".to_string());
        }

        let mut attrs = HashMap::new();
        let mut self_closing = false;

        loop {
            self.skip_ws();
            if self.is_eof() {
                return Err(format!("XML 解析错误：标签 <{tag}> 未闭合"));
            }
            if self.starts_with("/>") {
                self.advance(2);
                self_closing = true;
                break;
            }
            if self.starts_with(">") {
                self.advance(1);
                break;
            }
            let attr_name = self.read_name();
            if attr_name.is_empty() {
                if let Some(c) = self.rest().chars().next() {
                    self.advance(c.len_utf8());
                }
                continue;
            }
            self.skip_ws();
            let val = if self.starts_with("=") {
                self.advance(1);
                self.skip_ws();
                self.read_attr_value()?
            } else {
                String::new()
            };
            attrs.insert(attr_name, val);
        }

        let mut text = String::new();
        let mut children = Vec::new();

        if !self_closing {
            loop {
                if self.is_eof() {
                    break;
                }
                if self.starts_with("</") {
                    self.advance(2);
                    let _close_tag = self.read_name();
                    if let Some(gt) = self.rest().find('>') {
                        self.advance(gt + 1);
                    }
                    break;
                }
                if self.starts_with("<![CDATA[") {
                    self.advance(9);
                    if let Some(end) = self.rest().find("]]>") {
                        text.push_str(&self.rest()[..end]);
                        self.advance(end + 3);
                    } else {
                        text.push_str(self.rest());
                        self.pos = self.src.len();
                    }
                    continue;
                }
                if self.starts_with("<!--") {
                    if let Some(end) = self.rest().find("-->") {
                        self.advance(end + 3);
                        continue;
                    }
                }
                if self.starts_with("<?") {
                    if let Some(end) = self.rest().find("?>") {
                        self.advance(end + 2);
                        continue;
                    }
                }
                if self.starts_with("<") {
                    let child = self.parse_element()?;
                    children.push(child);
                    continue;
                }
                let next_lt = self.rest().find('<').unwrap_or(self.rest().len());
                let raw_text = &self.rest()[..next_lt];
                text.push_str(&unescape_xml_entities(raw_text));
                self.advance(next_lt);
            }
        }

        Ok(XmlElement {
            tag,
            attrs,
            text,
            children,
        })
    }

    fn read_attr_value(&mut self) -> Result<String, String> {
        let quote = self
            .rest()
            .chars()
            .next()
            .ok_or_else(|| "XML 属性值意外结束".to_string())?;
        if quote == '"' || quote == '\'' {
            self.advance(1);
            let start = self.pos;
            if let Some(end) = self.rest().find(quote) {
                let raw = &self.src[start..start + end];
                self.advance(end + 1);
                Ok(unescape_xml_entities(raw))
            } else {
                Err("XML 属性值引号未闭合".to_string())
            }
        } else {
            let start = self.pos;
            while let Some(c) = self.rest().chars().next() {
                if c.is_whitespace() || c == '>' || c == '/' {
                    break;
                }
                self.pos += c.len_utf8();
            }
            Ok(unescape_xml_entities(&self.src[start..self.pos]))
        }
    }
}

pub(super) fn parse_xml(input: &str) -> Result<XmlElement, String> {
    let mut cursor = XmlCursor::new(input);
    cursor.parse_element()
}

pub(super) fn unescape_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi_rel) = input[i..].find(';') {
                let entity = &input[i + 1..i + semi_rel];
                let decoded = match entity {
                    "lt" => Some("<".to_string()),
                    "gt" => Some(">".to_string()),
                    "amp" => Some("&".to_string()),
                    "quot" => Some("\"".to_string()),
                    "apos" => Some("'".to_string()),
                    s if s.starts_with("#x") || s.starts_with("#X") => {
                        u32::from_str_radix(&s[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    }
                    s if s.starts_with('#') => s[1..]
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string()),
                    _ => None,
                };
                if let Some(rep) = decoded {
                    out.push_str(&rep);
                    i += semi_rel + 1;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}
