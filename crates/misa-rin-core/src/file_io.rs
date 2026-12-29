//! 跨平台文件 I/O 适配层：统一封装 `bern::files`（`blob:` / `file:` / `content:` / `save:` / `download:`）
//! 与桌面本地路径读写、真实文件名解析及浏览器下载扩展名规范化。

use std::path::Path;

use bern::CommandError;

/// 判断目标字符串是否为 URL（例如 `blob:` / `file:` / `content:` / `save:` / `download:`），
/// 同时排除 Windows 单字母盘符路径（如 `C:\...` / `D:/...`）。
pub fn is_url_target(raw: &str) -> bool {
    let trimmed = raw.trim();
    let Some((scheme, _)) = trimmed.split_once(':') else {
        return false;
    };
    if scheme.len() < 2 {
        return false;
    }
    let mut chars = scheme.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// 解析用户可见文件名：优先使用 `bern::files::name`（支持 `blob:` / `save:page/...` / `download:...` / `file:`），
/// 其次尝试解码 `download:` 目标或提取路径 `file_name()`，最终回退原字符串。
pub fn display_name(raw: &str) -> String {
    if let Some(name) = bern::files::name(raw) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(rest) = strip_download_scheme(raw) {
        let decoded = percent_decode_utf8(rest);
        let trimmed = decoded.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(name) = Path::new(raw).file_name().and_then(|n| n.to_str()) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    raw.to_string()
}

/// 从本地路径或可读文件 URL 中提取文件名主干（不含扩展名）。
/// 对于没有可读文件名的不透明平台句柄（如无 `files::name` 的 `save:` / `content:` URL）返回 `None`。
pub fn readable_file_stem(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let file_name = if let Some(local) = bern::files::file_path(trimmed) {
        local.file_name().and_then(|n| n.to_str())?.to_string()
    } else if let Some(name) = bern::files::name(trimmed) {
        name
    } else if let Some(rest) = strip_download_scheme(trimmed) {
        percent_decode_utf8(rest)
    } else if !is_url_target(trimmed) {
        Path::new(trimmed)
            .file_name()
            .and_then(|n| n.to_str())?
            .to_string()
    } else {
        return None;
    };
    let stem = Path::new(file_name.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    Some(stem.to_string())
}

/// 基于 `display_name(raw)` 提取小写扩展名（不含 `.`）。
pub fn extension_lower(raw: &str) -> String {
    let name = display_name(raw);
    Path::new(&name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// 跨平台读取文件完整字节流：URL 统一走 `bern::files::read`；
/// 非 URL 在桌面/移动端走 `std::fs::read`，在 WASM 下走 `bern::files::read`。
pub fn read_bytes(source: &str) -> Result<Vec<u8>, CommandError> {
    if is_url_target(source) {
        return bern::files::read(source);
    }
    #[cfg(not(target_family = "wasm"))]
    {
        std::fs::read(source).map_err(|e| CommandError::new("io_error", e.to_string()))
    }
    #[cfg(target_family = "wasm")]
    {
        bern::files::read(source)
    }
}

/// 跨平台读取 UTF-8 文本文件。
pub fn read_string(source: &str) -> Result<String, CommandError> {
    let bytes = read_bytes(source)?;
    String::from_utf8(bytes).map_err(|e| CommandError::new("invalid_utf8", e.to_string()))
}

/// 跨平台写入字节流：统一委托 `bern::files::write`，返回可读文件名。
pub fn write_bytes(target: &str, bytes: &[u8]) -> Result<String, CommandError> {
    bern::files::write(target, bytes)?;
    Ok(display_name(target))
}

/// 规范化浏览器默认下载目标（`download:<percent-encoded-name>`）的扩展名：
/// - 若以 `download:` 开头且扩展名（不区分大小写）不等于 `expected_ext`（不含 `.`），
///   则替换/追加为 `.<expected_ext>` 并重新 percent-encode 拼回 `download:...`；
/// - 对 `save:` / `file:` / 本地路径原样返回，避免覆盖用户显式选择的路径。
pub fn normalize_download_ext(target: &str, expected_ext: &str) -> String {
    let ext = expected_ext
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    if ext.is_empty() {
        return target.to_string();
    }
    let Some(rest) = strip_download_scheme(target) else {
        return target.to_string();
    };
    let decoded = percent_decode_utf8(rest);
    let trimmed = decoded.trim();
    let base_name = if trimmed.is_empty() {
        "untitled"
    } else {
        trimmed
    };

    let current_ext = Path::new(base_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if current_ext.eq_ignore_ascii_case(&ext) {
        return target.to_string();
    }

    let normalized = if let Some(stripped) = base_name.strip_suffix('.') {
        let stem = stripped.trim_end_matches('.');
        if stem.is_empty() {
            format!("untitled.{ext}")
        } else {
            format!("{stem}.{ext}")
        }
    } else {
        Path::new(base_name)
            .with_extension(&ext)
            .to_string_lossy()
            .into_owned()
    };

    format!("download:{}", percent_encode(&normalized))
}

/// 规范化任意导出目标的扩展名（同时覆盖 Web `download:` 与桌面本地路径）：
/// - `download:...` 走 `normalize_download_ext`；
/// - 非 URL 的本地文件路径若扩展名与 `expected_ext`（不含 `.`，不区分大小写）不一致，
///   则替换为 `.<expected_ext>`，防止把 `.ase` / `.aseprite` / `.json` 内容错误写入 `.gpl` 文件；
/// - `save:` / `content:` 等不透明平台句柄 URL 原样返回。
pub fn normalize_export_path_ext(target: &str, expected_ext: &str) -> String {
    let ext = expected_ext
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    if ext.is_empty() {
        return target.to_string();
    }
    if strip_download_scheme(target).is_some() {
        return normalize_download_ext(target, &ext);
    }
    if is_url_target(target) {
        return target.to_string();
    }
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return target.to_string();
    }
    let path = Path::new(trimmed);
    let current_ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if current_ext.eq_ignore_ascii_case(&ext) {
        return trimmed.to_string();
    }
    if let Some(stripped) = trimmed.strip_suffix('.') {
        let stem = stripped.trim_end_matches('.');
        if stem.is_empty() {
            format!("palette.{ext}")
        } else {
            format!("{stem}.{ext}")
        }
    } else {
        path.with_extension(&ext).to_string_lossy().into_owned()
    }
}

/// 生成浏览器下载目标 `download:<percent-encoded-stem>.<ext>`（自动清理文件名非法字符）。
pub fn download_target(stem: &str, ext: &str) -> String {
    let clean_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let mut cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    if cleaned.is_empty() {
        cleaned = "untitled".to_string();
    }

    let file_name = if clean_ext.is_empty() {
        cleaned
    } else {
        let suffix = format!(".{clean_ext}");
        let suffix_bytes = suffix.as_bytes();
        let cleaned_bytes = cleaned.as_bytes();
        if cleaned_bytes.len() > suffix_bytes.len()
            && cleaned_bytes[cleaned_bytes.len() - suffix_bytes.len()..]
                .eq_ignore_ascii_case(suffix_bytes)
        {
            cleaned
        } else {
            format!("{cleaned}.{clean_ext}")
        }
    };

    format!("download:{}", percent_encode(&file_name))
}

fn strip_download_scheme(raw: &str) -> Option<&str> {
    const PREFIX: &[u8] = b"download:";
    if raw
        .as_bytes()
        .get(..PREFIX.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(PREFIX))
    {
        Some(&raw[PREFIX.len()..])
    } else {
        None
    }
}

fn percent_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_detection_distinguishes_windows_drive_letters() {
        assert!(is_url_target("blob:https://example.com/1234"));
        assert!(is_url_target("file:///tmp/demo.rin"));
        assert!(is_url_target("content://com.android.providers/doc/1"));
        assert!(is_url_target("save:page/handle-1"));
        assert!(is_url_target("download:artwork.png"));
        assert!(!is_url_target(r"C:\Users\Alice\demo.rin"));
        assert!(!is_url_target("D:/Projects/demo.rin"));
        assert!(!is_url_target("/Users/alice/demo.rin"));
        assert!(!is_url_target("relative/path/file:1.rin"));
    }

    #[test]
    fn normalize_download_ext_only_rewrites_download_scheme() {
        assert_eq!(
            normalize_download_ext("download:artwork.png", "webp"),
            "download:artwork.webp"
        );
        assert_eq!(
            normalize_download_ext("download:artwork.PNG", "png"),
            "download:artwork.PNG"
        );
        assert_eq!(
            normalize_download_ext("download:artwork", "svg"),
            "download:artwork.svg"
        );
        assert_eq!(
            normalize_download_ext("download:%E6%9C%AA%E5%91%BD%E5%90%8D.png", "webp"),
            "download:%E6%9C%AA%E5%91%BD%E5%90%8D.webp"
        );
        assert_eq!(normalize_download_ext("save:page/1", "rin"), "save:page/1");
        assert_eq!(
            normalize_download_ext("/tmp/my_file.png", "webp"),
            "/tmp/my_file.png"
        );
    }

    #[test]
    fn normalize_export_path_ext_fixes_local_and_download_extensions() {
        assert_eq!(
            normalize_export_path_ext("/tmp/palette.gpl", "ase"),
            "/tmp/palette.ase"
        );
        assert_eq!(
            normalize_export_path_ext("/tmp/palette.gpl", "aseprite"),
            "/tmp/palette.aseprite"
        );
        assert_eq!(
            normalize_export_path_ext("/tmp/palette", "json"),
            "/tmp/palette.json"
        );
        assert_eq!(
            normalize_export_path_ext("/tmp/palette.JSON", "json"),
            "/tmp/palette.JSON"
        );
        assert_eq!(
            normalize_export_path_ext("download:palette.gpl", "aseprite"),
            "download:palette.aseprite"
        );
        assert_eq!(
            normalize_export_path_ext("save:page/handle-1", "json"),
            "save:page/handle-1"
        );
    }

    #[test]
    fn download_target_sanitizes_and_encodes() {
        assert_eq!(download_target("my/art:1", "rin"), "download:my_art_1.rin");
        assert_eq!(
            download_target("project.rin", "rin"),
            "download:project.rin"
        );
        assert_eq!(download_target("   ", "rin"), "download:untitled.rin");
        assert_eq!(
            download_target("未命名画布 1", "rin"),
            "download:%E6%9C%AA%E5%91%BD%E5%90%8D%E7%94%BB%E5%B8%83%201.rin"
        );
    }
}
