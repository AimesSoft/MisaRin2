//! System font discovery, asset directory resolution, project list scanning, and palette library management.

use super::*;

impl CoreState {
    pub fn refresh_project_lists(&mut self) {
        let (recents, autosaves, total_bytes) = scan_project_lists(&self.project_store);
        if let Some(recents) = recents {
            self.recent_projects = recents;
        }
        if let Some(autosaves) = autosaves {
            self.autosave_projects = autosaves;
        }
        self.cached_autosave_total_bytes = total_bytes;
    }

    /// Re-query `bern::platform::system_fonts()` (merged with `fontdb` fallback)
    /// and update `text_tool.available_fonts`, `cached_font_items`, and `system_font_paths`.
    pub fn refresh_system_fonts(&mut self) {
        let host_fonts = bern::platform::system_fonts().unwrap_or_default();
        self.refresh_system_fonts_with_host(host_fonts);
    }

    /// Apply a pre-fetched platform font list. Callers that already hold the
    /// core lock should fetch `bern::platform::system_fonts()` while unlocked
    /// and call this method, avoiding a UI-thread round trip under the lock.
    pub fn refresh_system_fonts_with_host(&mut self, host_fonts: Vec<bern::platform::SystemFont>) {
        let (families, paths) = merge_system_fonts(&mut self.text_engine, host_fonts);
        self.system_font_paths = paths;
        self.cached_font_items = families
            .iter()
            .cloned()
            .map(|name| NamedOption { name })
            .collect();
        self.text_tool.available_fonts = families;
        self.text_tool.font_items.clear();
        self.fonts_revision = self.fonts_revision.wrapping_add(1);
        if self.text_tool.font_family.is_empty()
            || is_hidden_system_font_family(&self.text_tool.font_family)
        {
            let fallback = pick_default_text_font(&self.text_tool.available_fonts);
            if !fallback.is_empty() {
                self.text_tool.font_family = fallback;
            }
        }
    }

    /// Sync Cube 3D available font list & cached `NamedOption`s from `cube3d_host`.
    pub fn sync_cube3d_fonts(&mut self) {
        let fonts = self.cube3d_host.available_fonts();
        self.cached_cube3d_font_items = fonts
            .iter()
            .cloned()
            .map(|name| NamedOption { name })
            .collect();
        self.cube3d_state.available_fonts = fonts;
        self.cube3d_state.font_items.clear();
        self.fonts_revision = self.fonts_revision.wrapping_add(1);
    }

    /// Resolve a font argument (either a direct local `.ttf`/`.otf` path or a system
    /// font family name returned by `bern::platform::system_fonts()`) into a file path.
    pub fn resolve_system_font_path(&mut self, family_or_path: &str) -> Option<PathBuf> {
        let trimmed = family_or_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(p) = bern::files::file_path(trimmed) {
            if p.is_file() {
                return Some(p);
            }
        }
        let direct = PathBuf::from(trimmed);
        if direct.is_file() {
            return Some(direct);
        }
        if let Some(found) = self
            .system_font_paths
            .get(trimmed)
            .or_else(|| self.system_font_paths.get(&trimmed.to_lowercase()))
        {
            if found.is_file() {
                return Some(found.clone());
            }
        }
        // Retry once against live host `bern::platform::system_fonts()` in case fonts
        // were installed after initialization or services were installed later.
        self.refresh_system_fonts();
        self.system_font_paths
            .get(trimmed)
            .or_else(|| self.system_font_paths.get(&trimmed.to_lowercase()))
            .filter(|p| p.is_file())
            .cloned()
    }

    /// Return all known system fonts paired with their optional local font file paths.
    pub fn system_fonts_with_paths(&mut self) -> Vec<bern::platform::SystemFont> {
        if self.system_font_paths.is_empty() {
            self.refresh_system_fonts();
        }
        self.text_tool
            .available_fonts
            .iter()
            .map(|family| {
                let path = self
                    .system_font_paths
                    .get(family)
                    .or_else(|| self.system_font_paths.get(&family.to_lowercase()))
                    .map(|p| p.to_string_lossy().into_owned());
                bern::platform::SystemFont {
                    family: family.clone(),
                    path,
                }
            })
            .collect()
    }

    /// Reveal a recent/autosave project or local file path in the OS file manager
    /// via `bern::platform::reveal_in_file_manager`.
    pub fn reveal_project_in_file_manager(&mut self, path_or_id: &str) -> Result<(), CommandError> {
        let trimmed = path_or_id.trim();
        if trimmed.is_empty() {
            return Err(CommandError::invalid_params("项目路径为空"));
        }
        let resolved_raw = self
            .recent_projects
            .iter()
            .chain(self.autosave_projects.iter())
            .find(|rec| rec.id == trimmed || rec.path == trimmed)
            .map(|rec| rec.path.clone())
            .unwrap_or_else(|| trimmed.to_string());
        let resolved_path =
            bern::files::file_path(&resolved_raw).unwrap_or_else(|| PathBuf::from(&resolved_raw));
        let path_str = resolved_path.to_string_lossy().into_owned();
        bern::platform::reveal_in_file_manager(&path_str)?;
        self.status_notice = format!("已在文件管理器中定位: {path_str}");
        Ok(())
    }
}

// =============================================================================
// Asset Discovery & Conversion Helpers
// =============================================================================

/// Returns `true` for internal/hidden system font families that should not be
/// exposed in user font pickers or selected as the default text font (for example
/// macOS dot-prefixed private system fonts like `.ADT Slab Numeric` / `.SF NS`,
/// or `LastResort`).
pub fn is_hidden_system_font_family(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    matches!(lower.as_str(), "lastresort" | "last resort")
}

/// Picks a sensible default UI/CJK-capable text font from the discovered list
/// instead of blindly taking the lexicographically first system family.
pub fn pick_default_text_font(available: &[String]) -> String {
    #[cfg(target_os = "macos")]
    const PREFERRED: &[&str] = &[
        "PingFang SC",
        "Hiragino Sans GB",
        "STHeiti",
        "Songti SC",
        "Helvetica Neue",
        "Helvetica",
        "Arial",
    ];
    #[cfg(target_os = "windows")]
    const PREFERRED: &[&str] = &[
        "Microsoft YaHei",
        "Microsoft YaHei UI",
        "SimHei",
        "Segoe UI",
        "Arial",
    ];
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    const PREFERRED: &[&str] = &[
        "Noto Sans CJK SC",
        "Source Han Sans SC",
        "WenQuanYi Micro Hei",
        "PingFang SC",
        "Noto Sans",
        "DejaVu Sans",
        "Liberation Sans",
        "Arial",
    ];

    for pref in PREFERRED {
        if let Some(found) = available
            .iter()
            .find(|name| name.eq_ignore_ascii_case(pref))
        {
            return found.clone();
        }
    }
    available.first().cloned().unwrap_or_default()
}

pub fn discover_system_fonts(
    text_engine: &mut TextEngine,
) -> (Vec<String>, HashMap<String, PathBuf>) {
    merge_system_fonts(
        text_engine,
        bern::platform::system_fonts().unwrap_or_default(),
    )
}

pub(crate) fn merge_platform_system_fonts(
    text_engine: &mut TextEngine,
    platform_fonts: Vec<bern::platform::SystemFont>,
) -> (Vec<String>, HashMap<String, PathBuf>) {
    merge_system_fonts(text_engine, platform_fonts)
}

pub(super) fn merge_system_fonts(
    text_engine: &mut TextEngine,
    platform_fonts: Vec<bern::platform::SystemFont>,
) -> (Vec<String>, HashMap<String, PathBuf>) {
    let mut by_key: BTreeMap<String, String> = BTreeMap::new();
    let mut font_paths: HashMap<String, PathBuf> = HashMap::new();
    let mut fontdb_lower = std::collections::HashSet::new();

    for family in text_engine.available_families() {
        let trimmed = family.trim();
        if is_hidden_system_font_family(trimmed) {
            continue;
        }
        let key = trimmed.to_lowercase();
        fontdb_lower.insert(key.clone());
        by_key.entry(key).or_insert_with(|| trimmed.to_string());
    }

    let mut seen_paths = std::collections::HashSet::new();
    let mut priority_paths: Vec<PathBuf> = Vec::new();
    let mut regular_paths: Vec<PathBuf> = Vec::new();

    for sf in platform_fonts {
        let trimmed = sf.family.trim();
        if is_hidden_system_font_family(trimmed) {
            continue;
        }
        let key = trimmed.to_lowercase();
        by_key
            .entry(key.clone())
            .or_insert_with(|| trimmed.to_string());
        if let Some(raw_path) = sf.path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
            let pb = PathBuf::from(raw_path);
            let should_store = !font_paths.contains_key(&key) || pb.is_file();
            if should_store {
                font_paths.insert(trimmed.to_string(), pb.clone());
                font_paths.insert(key.clone(), pb.clone());
            }
            if !fontdb_lower.contains(&key) && pb.is_file() {
                fontdb_lower.insert(key.clone());
                if seen_paths.insert(pb.clone()) {
                    let is_priority = key.contains("pingfang")
                        || key.contains("hiragino")
                        || key.contains("heiti")
                        || key.contains("yahei")
                        || key.contains("noto sans")
                        || key.contains("source han")
                        || key.contains("segoe ui")
                        || key.contains("helvetica")
                        || key.contains("apple sd gothic");
                    if is_priority {
                        priority_paths.push(pb);
                    } else if regular_paths.len() < 64 {
                        regular_paths.push(pb);
                    }
                }
            }
        }
    }

    priority_paths.extend(regular_paths);
    #[cfg(not(target_family = "wasm"))]
    text_engine.add_font_files(priority_paths);
    #[cfg(target_family = "wasm")]
    {
        let extras = priority_paths
            .into_iter()
            .filter_map(|pb| std::fs::read(&pb).ok());
        text_engine.add_font_batch(extras);
    }

    (by_key.into_values().collect(), font_paths)
}

pub fn discover_assets_dir() -> PathBuf {
    #[cfg(not(target_family = "wasm"))]
    if let Some(root) = Resources::host().root() {
        let bundled = root.join("assets");
        if bundled.is_dir() {
            return bundled;
        }
    }
    let manifest_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("assets"));
    if let Some(ref p) = manifest_root {
        if p.is_dir() {
            return p.clone();
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("assets"),
                dir.join("../Resources/assets"),
                dir.join("../../assets"),
            ] {
                if candidate.is_dir() {
                    return candidate;
                }
            }
        }
    }
    PathBuf::from("assets")
}

/// Scan recent projects, stored autosave projects, and total autosave byte size off-lock.
pub fn scan_project_lists(
    store: &ProjectStore,
) -> (
    Option<Vec<ProjectRecordInfo>>,
    Option<Vec<ProjectRecordInfo>>,
    u64,
) {
    #[cfg(target_family = "wasm")]
    {
        let _ = store;
        (Some(Vec::new()), Some(Vec::new()), 0)
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let recents = store.list_recent_projects().ok().map(|list| {
            list.into_iter()
                .map(|s| summary_to_record(s, 0, "recent"))
                .collect()
        });
        let autosaves = store.list_stored_projects().ok().map(|list| {
            list.into_iter()
                .map(|info| {
                    if let Some(summary) = info.summary {
                        summary_to_record(summary, info.file_size, "autosave")
                    } else {
                        ProjectRecordInfo {
                            id: info.file_name.clone(),
                            name: info.display_name,
                            path: info.path.to_string_lossy().into_owned(),
                            width: 0,
                            height: 0,
                            file_size_bytes: info.file_size as i64,
                            updated_at_micros: info.last_modified_micros,
                            preview_url: mem_images::blank_placeholder(),
                        }
                    }
                })
                .collect()
        });
        let total_bytes = store.autosave_directory_size_bytes();
        (recents, autosaves, total_bytes)
    }
}

/// Compare two project record lists by metadata (ignoring ephemeral versioned preview URLs).
pub fn project_lists_metadata_equal(a: &[ProjectRecordInfo], b: &[ProjectRecordInfo]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(x, y)| {
            x.id == y.id
                && x.name == y.name
                && x.path == y.path
                && x.width == y.width
                && x.height == y.height
                && x.file_size_bytes == y.file_size_bytes
                && x.updated_at_micros == y.updated_at_micros
        })
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn summary_to_record(
    summary: ProjectSummary,
    file_size: u64,
    bucket: &str,
) -> ProjectRecordInfo {
    let slot = format!("project/{bucket}/{}", summary.id);
    let settings_w = summary.settings.width.round().max(0.0) as u32;
    let settings_h = summary.settings.height.round().max(0.0) as u32;
    let preview_url = summary
        .preview_bytes
        .filter(|b| !b.is_empty())
        .map(|bytes| {
            if let Ok(decoded) = misa_rin_formats::export::decode_bitmap_image(&bytes) {
                let raw_max_side = if settings_w > 0
                    && settings_h > 0
                    && settings_w < decoded.width
                    && settings_h < decoded.height
                    && decoded.width % settings_w == 0
                    && decoded.height % settings_h == 0
                    && (decoded.width / settings_w) == (decoded.height / settings_h)
                {
                    settings_w.max(settings_h)
                } else {
                    crate::document::PROJECT_PREVIEW_MAX_SIDE
                };
                let (raw_w, raw_h, raw_rgba) = sample_rgba_raw_nearest(
                    &decoded.rgba,
                    decoded.width,
                    decoded.height,
                    raw_max_side,
                );
                mem_images::put_pixel_thumbnail(
                    &slot,
                    &raw_rgba,
                    raw_w,
                    raw_h,
                    &decoded.rgba,
                    decoded.width,
                    decoded.height,
                )
            } else {
                mem_images::put_png(&slot, bytes)
            }
        })
        .unwrap_or_else(mem_images::blank_placeholder);
    ProjectRecordInfo {
        id: summary.id,
        name: summary.name,
        path: summary.path,
        width: summary.settings.width.round() as i64,
        height: summary.settings.height.round() as i64,
        file_size_bytes: file_size as i64,
        updated_at_micros: summary.updated_at_micros,
        preview_url,
    }
}

#[cfg(target_family = "wasm")]
pub(super) const WASM_PALETTE_LIBRARY_STORAGE_KEY: &str = "palettes_library.json";
#[cfg(target_family = "wasm")]
pub(super) const WASM_BRUSH_LIBRARY_STORAGE_KEY: &str = "brush_library.json";

/// Build a single `PaletteSwatchInfo` with a deterministic permanently cached swatch PNG URL.
pub fn build_palette_swatch(
    prefix: &str,
    index: usize,
    argb: u32,
    name: String,
) -> PaletteSwatchInfo {
    let hex = argb_to_hex(argb);
    let trimmed_name = name.trim().to_string();
    let tooltip = if trimmed_name.is_empty() {
        hex.clone()
    } else {
        format!("{trimmed_name} · {hex}")
    };
    PaletteSwatchInfo {
        id: format!("{prefix}:{index}:{argb:08X}"),
        index: index as i64,
        argb: argb as i64,
        hex,
        name: trimmed_name,
        category: String::new(),
        group: String::new(),
        tone: String::new(),
        tone_label: String::new(),
        tooltip,
        image_url: mem_images::put_or_get_swatch_png(argb),
    }
}

pub(super) fn palette_card_pack_sub_key<'a>(card_id: &'a str, pack_id: &str) -> &'a str {
    let Some(rest) = card_id.strip_prefix("pack:") else {
        return "default";
    };
    let Some(after_pack) = rest.strip_prefix(pack_id) else {
        return "default";
    };
    after_pack
        .strip_prefix(':')
        .filter(|s| !s.is_empty())
        .unwrap_or("default")
}

/// Construct a `PaletteCardInfo` from explicit `(argb, name)` entries.
pub fn create_palette_card_with_entries(
    id: String,
    name: impl Into<String>,
    is_builtin: bool,
    entries: &[(u32, String)],
    pos_x: f64,
    pos_y: f64,
) -> PaletteCardInfo {
    create_palette_card_with_entries_and_pack(
        id,
        name,
        is_builtin,
        String::new(),
        entries,
        pos_x,
        pos_y,
    )
}

/// Construct a `PaletteCardInfo` from explicit `(argb, name)` entries tagged with an optional store `pack_id`.
pub fn create_palette_card_with_entries_and_pack(
    id: String,
    name: impl Into<String>,
    is_builtin: bool,
    pack_id: String,
    entries: &[(u32, String)],
    pos_x: f64,
    pos_y: f64,
) -> PaletteCardInfo {
    let colors_argb: Vec<i64> = entries.iter().map(|(c, _)| *c as i64).collect();
    let colors_hex: Vec<String> = entries.iter().map(|(c, _)| argb_to_hex(*c)).collect();
    let swatches: Vec<PaletteSwatchInfo> = entries
        .iter()
        .enumerate()
        .map(|(idx, (c, swatch_name))| build_palette_swatch(&id, idx, *c, swatch_name.clone()))
        .collect();
    PaletteCardInfo {
        id,
        name: name.into(),
        is_builtin,
        pack_id,
        color_count: swatches.len() as i64,
        colors_argb,
        colors_hex,
        swatches,
        has_groups: false,
        categories: Vec::new(),
        selected_category: String::new(),
        groups: Vec::new(),
        show_tone_header: false,
        editing_swatch: None,
        pos_x,
        pos_y,
    }
}

pub fn create_palette_card_from_data(
    pal: &misa_rin_formats::palette::PaletteData,
    count_existing: usize,
) -> PaletteCardInfo {
    let id = format!("pal_{}", generate_project_id());
    let entries = pal.entries();
    let mut card = create_palette_card_with_entries(
        id,
        pal.name.clone(),
        false,
        &entries,
        32.0 + (count_existing as f64 * 24.0),
        80.0 + (count_existing as f64 * 24.0),
    );
    crate::palette_groups::apply(&mut card, &pal.groupings);
    card
}

pub fn create_palette_card(
    name: impl Into<String>,
    colors: &[PaletteColor],
    count_existing: usize,
) -> PaletteCardInfo {
    let id = format!("pal_{}", generate_project_id());
    let entries: Vec<(u32, String)> = colors
        .iter()
        .map(|c| (c.to_argb32(), String::new()))
        .collect();
    create_palette_card_with_entries(
        id,
        name,
        false,
        &entries,
        32.0 + (count_existing as f64 * 24.0),
        80.0 + (count_existing as f64 * 24.0),
    )
}

/// Synchronize `colors_argb`, `colors_hex`, `color_count`, and re-indexed `swatches` on a card.
pub fn rebuild_palette_card_swatches(card: &mut PaletteCardInfo) {
    card.editing_swatch = None;
    for (index, swatch) in card.swatches.iter_mut().enumerate() {
        swatch.index = index as i64;
        swatch.id = format!("{}:{index}:{:08X}", card.id, swatch.argb);
    }
    card.colors_argb = card.swatches.iter().map(|s| s.argb).collect();
    card.colors_hex = card.swatches.iter().map(|s| s.hex.clone()).collect();
    card.color_count = card.swatches.len() as i64;
}

pub(super) fn palette_library_to_cards(lib: PaletteLibrary) -> (Vec<PaletteCardInfo>, String) {
    let cards: Vec<PaletteCardInfo> = lib
        .cards
        .into_iter()
        .enumerate()
        .map(|(i, stored)| {
            let id = if stored.id.trim().is_empty() {
                format!("pal_{}", generate_project_id())
            } else {
                stored.id
            };
            let entries: Vec<(u32, String)> = stored
                .swatches
                .iter()
                .map(|s| (s.argb, s.name.clone()))
                .collect();
            let pos_x = if stored.pos_x.is_finite() && stored.pos_x != 0.0 {
                stored.pos_x
            } else {
                32.0 + (i as f64 * 24.0)
            };
            let pos_y = if stored.pos_y.is_finite() && stored.pos_y != 0.0 {
                stored.pos_y
            } else {
                80.0 + (i as f64 * 24.0)
            };
            let pack_id = stored.pack_id.unwrap_or_else(|| {
                id.strip_prefix("pack:")
                    .map(|rest| rest.split(':').next().unwrap_or("").to_string())
                    .unwrap_or_default()
            });
            let mut card = create_palette_card_with_entries_and_pack(
                id,
                stored.name,
                stored.is_builtin,
                pack_id,
                &entries,
                pos_x,
                pos_y,
            );
            for (swatch, saved) in card.swatches.iter_mut().zip(stored.swatches) {
                swatch.category = saved.category;
                swatch.group = saved.group;
                swatch.tone = saved.tone;
            }
            card
        })
        .collect();
    let active_id = if cards.iter().any(|c| c.id == lib.active_palette_id) {
        lib.active_palette_id
    } else {
        cards.first().map(|c| c.id.clone()).unwrap_or_default()
    };
    (cards, active_id)
}

pub(super) fn load_palette_library_cards(storage_path: &Path) -> (Vec<PaletteCardInfo>, String) {
    #[cfg(not(target_family = "wasm"))]
    {
        if let Ok(bytes) = std::fs::read(storage_path) {
            if !bytes.iter().all(|b| b.is_ascii_whitespace()) {
                if let Ok(lib) = parse_palette_library_json(&bytes) {
                    return palette_library_to_cards(lib);
                }
            }
        }
        palette_library_to_cards(default_builtin_palette_library())
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = storage_path;
        let store = bern::storage::Store::host();
        if let Ok(Some(bytes)) = store.read(WASM_PALETTE_LIBRARY_STORAGE_KEY) {
            if !bytes.iter().all(|b| b.is_ascii_whitespace()) {
                if let Ok(lib) = parse_palette_library_json(&bytes) {
                    return palette_library_to_cards(lib);
                }
            }
        }
        palette_library_to_cards(default_builtin_palette_library())
    }
}

impl CoreState {
    pub fn ensure_valid_active_palette(&mut self) {
        if self.palette_cards.is_empty() {
            self.active_palette_id.clear();
        } else if !self
            .palette_cards
            .iter()
            .any(|c| c.id == self.active_palette_id)
        {
            self.active_palette_id = self.palette_cards[0].id.clone();
        }
    }

    pub fn bump_palette_open_revision(&mut self) {
        self.panels.palette_open_revision = self.panels.palette_open_revision.saturating_add(1);
    }

    pub fn save_palette_library(&mut self) {
        self.palette_revision += 1;
        let lib = PaletteLibrary {
            version: PALETTE_LIBRARY_VERSION,
            active_palette_id: self.active_palette_id.clone(),
            cards: self
                .palette_cards
                .iter()
                .map(|card| StoredPaletteCard {
                    id: card.id.clone(),
                    name: card.name.clone(),
                    is_builtin: card.is_builtin,
                    pack_id: (!card.pack_id.trim().is_empty()).then(|| card.pack_id.clone()),
                    swatches: card
                        .swatches
                        .iter()
                        .map(|s| StoredPaletteSwatch {
                            argb: s.argb as u32,
                            name: s.name.clone(),
                            category: s.category.clone(),
                            group: s.group.clone(),
                            tone: s.tone.clone(),
                        })
                        .collect(),
                    pos_x: card.pos_x,
                    pos_y: card.pos_y,
                })
                .collect(),
        };
        let Ok(bytes) = serialize_palette_library_json(&lib) else {
            return;
        };
        #[cfg(not(target_family = "wasm"))]
        {
            if let Some(parent) = self.palette_library_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&self.palette_library_path, &bytes);
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = bern::storage::Store::host().write(WASM_PALETTE_LIBRARY_STORAGE_KEY, &bytes);
        }
    }

    pub fn resolve_palette_card_index(&self, card_id: &str) -> Option<usize> {
        let target_id = if card_id.trim().is_empty() {
            self.active_palette_id.as_str()
        } else {
            card_id.trim()
        };
        if target_id.is_empty() {
            return None;
        }
        self.palette_cards.iter().position(|c| c.id == target_id)
    }

    pub fn add_palette_card_and_activate(&mut self, card: PaletteCardInfo, open_window: bool) {
        let id = card.id.clone();
        self.palette_cards.push(card);
        self.active_palette_id = id;
        self.save_palette_library();
        if open_window {
            self.bump_palette_open_revision();
        }
    }
}
