use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

// =========================================================================
// 文本排版与栅格化引擎
// =========================================================================

#[derive(Clone)]
pub(super) struct CachedFace {
    pub(super) data: Arc<Vec<u8>>,
    pub(super) index: u32,
    /// 该字体面是否包含 `swash` 可直接解析的标准矢量轮廓（`glyf` / `CFF ` / `CFF2`）。
    /// iOS 18+ / macOS 15+ 的 `PingFangUI.ttc` 等 `hvgl` 字体此项为 `false`，需转交 Apple CoreText。
    pub(super) has_swash_outlines: bool,
}

/// 进程级共享系统字体数据库（避免反复扫描系统目录）。
static SYSTEM_FONT_DB: OnceLock<Arc<fontdb::Database>> = OnceLock::new();

/// 中日韩优先字体家族名（覆盖 macOS / iOS / Windows / Linux / Android 常见系统 UI 字体）。
pub(super) const PREFERRED_CJK_FAMILIES: &[&str] = &[
    "PingFang SC",
    "PingFang TC",
    "PingFang HK",
    "Microsoft YaHei UI",
    "Microsoft YaHei",
    "Hiragino Sans GB",
    "Hiragino Sans",
    "STHeiti",
    "Heiti SC",
    "Songti SC",
    "SimHei",
    "SimSun",
    "Yu Gothic UI",
    "Yu Gothic",
    "Meiryo",
    "Apple SD Gothic Neo",
    "Malgun Gothic",
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "Noto Sans CJK TC",
    "Noto Sans CJK JP",
    "Noto Sans CJK KR",
    "Source Han Sans SC",
    "WenQuanYi Micro Hei",
    "Arial Unicode MS",
];

/// 拉丁优先字体家族名（优先匹配当前操作系统的系统 UI 无衬线字体）。
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) const PREFERRED_LATIN_FAMILIES: &[&str] = &[
    ".SF NS",
    "System Font",
    ".SFUI",
    "SF Pro Text",
    "Helvetica Neue",
    "Helvetica",
    "Arial",
    "Segoe UI",
    "Roboto",
    "Noto Sans",
];

#[cfg(target_os = "windows")]
pub(super) const PREFERRED_LATIN_FAMILIES: &[&str] = &[
    "Segoe UI",
    "Arial",
    "Helvetica Neue",
    "Helvetica",
    "Roboto",
    "Noto Sans",
];

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
pub(super) const PREFERRED_LATIN_FAMILIES: &[&str] = &[
    "Roboto",
    "Inter",
    "Cantarell",
    "Ubuntu",
    "Noto Sans",
    "DejaVu Sans",
    "Liberation Sans",
    "Arial",
    "Helvetica Neue",
];

/// 系统已安装的可用矢量轮廓字体元数据（用于 3D 艺术字按需懒转换）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemOutlineFontInfo {
    pub family: String,
    pub path: Option<std::path::PathBuf>,
    pub face_index: u32,
    pub is_cjk_preferred: bool,
}

// Keep the same root, directory and face order as fontdb 0.23. Font
// selection breaks ties by insertion order. Fall back for linked trees.
#[cfg(any(windows, target_os = "macos"))]
fn load_system_fonts_parallel() -> Option<fontdb::Database> {
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    fn collect(dir: &Path, paths: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>) -> Option<()> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Some(());
        };
        for entry in entries.flatten() {
            let kind = entry.file_type().ok()?;
            let mut path = entry.path();
            if kind.is_symlink() {
                path = path.canonicalize().ok()?;
                if !path.is_file() {
                    return None;
                }
                if !seen.insert(path.clone()) {
                    continue;
                }
            } else if !seen.is_empty() && !seen.insert(path.clone()) {
                continue;
            }
            if kind.is_dir() {
                collect(&path, paths, seen)?;
            } else if (kind.is_file() || kind.is_symlink())
                && matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("ttf" | "TTF" | "ttc" | "TTC" | "otf" | "OTF" | "otc" | "OTC")
                )
            {
                paths.push(path);
            }
        }
        Some(())
    }

    #[cfg(windows)]
    let dirs = {
        let system = std::env::var_os("SYSTEMROOT").unwrap_or_else(|| r"C:\Windows".into());
        let mut dirs = vec![PathBuf::from(system).join("Fonts")];
        if let Ok(profile) = std::env::var("USERPROFILE") {
            for area in ["Local", "Roaming"] {
                dirs.push(
                    PathBuf::from(&profile)
                        .join("AppData")
                        .join(area)
                        .join(r"Microsoft\Windows\Fonts"),
                );
            }
        }
        dirs
    };
    #[cfg(target_os = "macos")]
    let dirs = {
        let mut dirs = vec![
            PathBuf::from("/Library/Fonts"),
            PathBuf::from("/System/Library/Fonts"),
        ];
        if let Ok(entries) = std::fs::read_dir("/System/Library/AssetsV2") {
            for entry in entries.flatten() {
                if entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("com_apple_MobileAsset_Font")
                {
                    dirs.push(entry.path());
                }
            }
        }
        dirs.push(PathBuf::from("/Network/Library/Fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
        dirs
    };

    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        collect(&dir, &mut paths, &mut seen)?;
    }
    // Use a bounded set of scoped workers. The shared OnceLock may also be
    // requested by a Rayon worker, so it must never wait on that pool.
    let workers = std::thread::available_parallelism()
        .ok()?
        .get()
        .min(8)
        .min(paths.len().div_ceil(32));
    if workers < 2 || paths.len() < 64 {
        return None;
    }
    // A collection can cost much more than a single face. Hand out short
    // batches, then insert them in directory order, regardless of completion.
    let batch = paths.len().div_ceil(workers * 8).max(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let scan = || {
        let mut groups = Vec::new();
        loop {
            let start = next.fetch_add(batch, std::sync::atomic::Ordering::Relaxed);
            if start >= paths.len() {
                break;
            }
            let mut db = fontdb::Database::new();
            for path in &paths[start..(start + batch).min(paths.len())] {
                if let Err(e) = db.load_font_file(path) {
                    log::warn!("Failed to load font {}: {e}", path.display());
                }
            }
            groups.push((start, db));
        }
        groups
    };
    std::thread::scope(|scope| {
        let helpers: Vec<_> = (1..workers)
            .filter_map(|_| std::thread::Builder::new().spawn_scoped(scope, scan).ok())
            .collect();
        let mut groups = scan();
        for helper in helpers {
            groups.extend(helper.join().ok()?);
        }
        groups.sort_unstable_by_key(|part| part.0);
        let mut db = fontdb::Database::new();
        for (_, group) in groups {
            for face in group.faces() {
                db.push_face_info(face.clone());
            }
        }
        Some(db)
    })
}

#[cfg(all(any(windows, target_os = "macos"), test))]
#[test]
fn parallel_scan_preserves_the_system_font_database() {
    let Some(actual) = load_system_fonts_parallel() else {
        return;
    };
    let mut expected = fontdb::Database::new();
    expected.load_system_fonts();
    assert_eq!(actual.faces().count(), expected.faces().count());
    for (a, b) in actual.faces().zip(expected.faces()) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.index, b.index);
        assert_eq!(a.families, b.families);
        assert_eq!(a.post_script_name, b.post_script_name);
        assert_eq!(
            (a.style, a.weight, a.stretch, a.monospaced),
            (b.style, b.weight, b.stretch, b.monospaced)
        );
        let (fontdb::Source::File(first), fontdb::Source::File(second)) = (&a.source, &b.source)
        else {
            panic!("expected system font files");
        };
        assert_eq!(first, second);
    }
}

pub(super) fn shared_system_font_db() -> Arc<fontdb::Database> {
    SYSTEM_FONT_DB
        .get_or_init(|| {
            #[cfg(any(windows, target_os = "macos"))]
            if let Some(db) = load_system_fonts_parallel() {
                return Arc::new(db);
            }
            #[cfg(not(target_family = "wasm"))]
            let db = {
                let mut db = fontdb::Database::new();
                db.load_system_fonts();
                #[cfg(target_os = "ios")]
                {
                    for dir in [
                        "/System/Library/Fonts/Core",
                        "/System/Library/Fonts/CoreUI",
                        "/System/Library/Fonts/CoreAddition",
                        "/System/Library/Fonts/LanguageSupport",
                        "/System/Library/PrivateFrameworks/FontServices.framework/CorePrivate",
                    ] {
                        db.load_fonts_dir(dir);
                    }
                    // 若真机沙盒限制目录遍历但允许按已知路径读取系统字体，补载 PingFang 主字体文件。
                    let has_pingfang = db.faces().any(|f| {
                        f.families
                            .iter()
                            .any(|(n, _)| n.eq_ignore_ascii_case("PingFang SC"))
                    });
                    if !has_pingfang {
                        for path in [
                            "/System/Library/PrivateFrameworks/FontServices.framework/CorePrivate/PingFangUI.ttc",
                            "/System/Library/Fonts/LanguageSupport/PingFang.ttc",
                        ] {
                            let _ = db.load_font_file(path);
                        }
                    }
                }
                db
            };
            #[cfg(target_family = "wasm")]
            let db = fontdb::Database::new();
            Arc::new(db)
        })
        .clone()
}

pub(super) fn is_cjk_family_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if PREFERRED_CJK_FAMILIES
        .iter()
        .any(|f| f.eq_ignore_ascii_case(name))
    {
        return true;
    }
    const KEYWORDS: &[&str] = &[
        "pingfang",
        "songti",
        "heiti",
        "kaiti",
        "fangsong",
        "yahei",
        "simsun",
        "simhei",
        "nsimsun",
        "dengxian",
        "youyuan",
        "lishu",
        "hiragino",
        "noto sans cjk",
        "noto serif cjk",
        "noto sans sc",
        "noto serif sc",
        "source han",
        "wenquanyi",
        "yu gothic",
        "meiryo",
        "malgun",
        "jhenghei",
        "cjk",
        "sc",
    ];
    if KEYWORDS.iter().any(|kw| {
        if *kw == "sc" {
            lower.ends_with(" sc")
        } else {
            lower.contains(kw)
        }
    }) {
        return true;
    }
    // 包含中文/日文假名/韩文字母的家族名本身通常即 CJK 字体
    name.chars().any(|ch| {
        ('\u{4E00}'..='\u{9FFF}').contains(&ch)
            || ('\u{3400}'..='\u{4DBF}').contains(&ch)
            || ('\u{3040}'..='\u{30FF}').contains(&ch)
            || ('\u{AC00}'..='\u{D7AF}').contains(&ch)
    })
}

fn is_skipped_outline_font(name: &str, path: Option<&std::path::Path>) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const BLOCKED_SUBSTRINGS: &[&str] = &[
        "emoji",
        "lastresort",
        "last resort",
        "apple braille",
        "keyboard",
        "webdings",
        "wingdings",
        "zapf dingbats",
    ];
    if BLOCKED_SUBSTRINGS.iter().any(|s| lower.contains(s)) {
        return true;
    }
    if let Some(p) = path {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        match ext.as_deref() {
            Some("ttf" | "otf" | "ttc" | "otc") => {}
            _ => return true,
        }
    }
    false
}

fn outline_face_preference_score(face: &fontdb::FaceInfo) -> i32 {
    let mut score = 0i32;
    if face.style == fontdb::Style::Normal {
        score += 40;
    }
    if face.stretch == fontdb::Stretch::Normal {
        score += 20;
    }
    let weight_diff = (i32::from(face.weight.0) - 400).abs();
    score -= weight_diff / 25;
    #[cfg(not(target_family = "wasm"))]
    if let fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) = &face.source {
        if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf") {
                score += 4;
            }
        }
    }
    score
}

/// 枚举系统已安装的可用矢量轮廓字体（去重、跳过隐藏/非轮廓字体，常用中文字体排在最前）。
pub fn list_system_outline_fonts() -> Vec<SystemOutlineFontInfo> {
    let db = shared_system_font_db();
    let mut best_by_key: HashMap<String, (i32, SystemOutlineFontInfo)> = HashMap::new();

    for face in db.faces() {
        let path: Option<std::path::PathBuf> = match &face.source {
            #[cfg(not(target_family = "wasm"))]
            fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) => Some(p.clone()),
            fontdb::Source::Binary(_) => None,
        };
        let Some(family) = face
            .families
            .iter()
            .find(|(n, _)| !n.trim().is_empty() && n.is_ascii())
            .or_else(|| face.families.iter().find(|(n, _)| !n.trim().is_empty()))
            .map(|(n, _)| n.trim().to_string())
        else {
            continue;
        };
        if is_skipped_outline_font(&family, path.as_deref()) {
            continue;
        }
        let key = family.to_ascii_lowercase();
        let score = outline_face_preference_score(face);
        let replace = best_by_key
            .get(&key)
            .map(|(prev_score, _)| score > *prev_score)
            .unwrap_or(true);
        if replace {
            let is_cjk = is_cjk_family_name(&family);
            best_by_key.insert(
                key,
                (
                    score,
                    SystemOutlineFontInfo {
                        family,
                        path,
                        face_index: face.index,
                        is_cjk_preferred: is_cjk,
                    },
                ),
            );
        }
    }

    let mut list: Vec<SystemOutlineFontInfo> =
        best_by_key.into_values().map(|(_, info)| info).collect();

    let rank = |info: &SystemOutlineFontInfo| -> (u8, usize, String) {
        if let Some(pos) = PREFERRED_CJK_FAMILIES
            .iter()
            .position(|f| f.eq_ignore_ascii_case(&info.family))
        {
            (0, pos, info.family.to_ascii_lowercase())
        } else if info.is_cjk_preferred {
            (1, 0, info.family.to_ascii_lowercase())
        } else if let Some(pos) = PREFERRED_LATIN_FAMILIES
            .iter()
            .position(|f| f.eq_ignore_ascii_case(&info.family))
        {
            (2, pos, info.family.to_ascii_lowercase())
        } else {
            (3, 0, info.family.to_ascii_lowercase())
        }
    };
    list.sort_by_cached_key(rank);
    list
}

/// 按家族名（及可选 `preferred_face_index`）从共享系统字体库读取原始 TTF/OTF/TTC 字节与面索引。
pub fn read_system_font_face_bytes(
    family: &str,
    preferred_face_index: Option<u32>,
) -> Option<(Vec<u8>, u32)> {
    with_system_font_face(family, preferred_face_index, |bytes, index| {
        (bytes.to_vec(), index)
    })
}

/// 借用指定字体及其面索引，探测单个字形时无需复制整个字体集。
pub fn with_system_font_face<T>(
    family: &str,
    preferred_face_index: Option<u32>,
    read: impl FnOnce(&[u8], u32) -> T,
) -> Option<T> {
    let trimmed = family.trim();
    if trimmed.is_empty() {
        return None;
    }
    let db = shared_system_font_db();
    let mut best: Option<(i32, fontdb::ID)> = None;
    for face in db.faces() {
        let matches = face
            .families
            .iter()
            .any(|(n, _)| n.trim().eq_ignore_ascii_case(trimmed));
        if !matches {
            continue;
        }
        let mut score = outline_face_preference_score(face);
        if preferred_face_index == Some(face.index) {
            score += 100;
        }
        if best.map(|(s, _)| score > s).unwrap_or(true) {
            best = Some((score, face.id));
        }
    }
    let (_, id) = best?;
    db.with_face_data(id, read)
}

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn font_probe_matches_owned_face_data() {
    assert_eq!(with_system_font_face("", None, |_, _| true), None);
    let db = shared_system_font_db();
    let mut checked = false;
    for face in db
        .faces()
        .filter(|face| face.index != 0)
        .take(1)
        .chain(db.faces().take(1))
    {
        let Some((family, _)) = face.families.first() else {
            continue;
        };
        let Some((owned, index)) = read_system_font_face_bytes(family, Some(face.index)) else {
            continue;
        };
        assert_eq!(index, face.index);
        let same = with_system_font_face(family, Some(face.index), |bytes, selected| {
            selected == index && bytes == owned.as_slice()
        });
        assert_eq!(same, Some(true));
        checked = true;
    }
    assert!(checked || db.faces().next().is_none());
}
