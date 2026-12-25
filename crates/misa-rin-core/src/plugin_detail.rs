//! Plugin Detail Loader: asynchronous README Markdown fetching & block parsing,
//! screenshot/GIF media fetching, multi-frame GIF playback, and protocol state building.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use bern::media::MediaSource;
use misa_rin_formats::export::{DecodedMediaFrame, decode_media_for_preview};
use misa_rin_protocol::misarin::{
    NamedOption, PluginDetailBlockKind, PluginDetailBlockState, PluginDetailMediaState,
    PluginDetailState, PluginMenuEntryState, PluginSource,
};

use crate::mem_images;
use crate::native_bridge;
use crate::plugin_store::{
    self, DEFAULT_STORE_INDEX_URL, PluginMediaManifest, derive_github_tree_url,
    resolve_plugin_asset_url,
};

const DETAIL_MEDIA_GROUP: &str = "plugin_detail";
const MAX_README_BYTES: usize = 512 * 1024; // 512 KiB
const MAX_MEDIA_BYTES: usize = 16 * 1024 * 1024; // 16 MiB
const MAX_PREVIEW_WIDTH: u32 = 1080;
const MAX_PREVIEW_HEIGHT: u32 = 720;
const MAX_GIF_FRAMES: usize = 160;

#[derive(Clone, Debug)]
pub struct DetailFetchRequest {
    pub plugin_id: String,
    pub version: String,
    pub base_url: String,
    pub plugin_path: String,
    pub readme_rel: String,
    pub local_dir: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub bypass_cache: bool,
    pub media: Vec<PluginMediaManifest>,
}

#[derive(Clone, Debug)]
pub struct ParsedDocBlock {
    pub kind: PluginDetailBlockKind,
    pub text: String,
    pub meta: String,
    pub link_url: String,
    pub image_src: String,
    pub is_gif: bool,
}

#[derive(Clone, Debug)]
struct AnimatedAssetSlot {
    frames: Vec<(MediaSource, u32)>,
    current_frame: usize,
    elapsed_ms: u32,
    is_gif: bool,
    loading: bool,
    failed: bool,
}

impl AnimatedAssetSlot {
    fn loading(is_gif: bool) -> Self {
        Self {
            frames: Vec::new(),
            current_frame: 0,
            elapsed_ms: 0,
            is_gif,
            loading: true,
            failed: false,
        }
    }

    fn current_source(&self) -> MediaSource {
        self.frames
            .get(self.current_frame)
            .map(|(s, _)| s.clone())
            .unwrap_or_else(mem_images::blank_placeholder)
    }

    fn frame_count(&self) -> usize {
        self.frames.len()
    }

    fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    fn advance(&mut self, dt_ms: u32) -> bool {
        if self.frames.len() <= 1 || dt_ms == 0 {
            return false;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
        let mut changed = false;
        let mut guard = 0;
        while guard < 8 {
            let delay = self.frames[self.current_frame].1.max(40);
            if self.elapsed_ms < delay {
                break;
            }
            self.elapsed_ms -= delay;
            self.current_frame = (self.current_frame + 1) % self.frames.len();
            changed = true;
            guard += 1;
        }
        changed
    }
}

#[derive(Clone, Debug)]
struct LoadedMediaItem {
    id: String,
    caption: String,
    slot: AnimatedAssetSlot,
}

enum DecodedMediaPayload {
    Frames {
        is_gif: bool,
        frames: Vec<DecodedMediaFrame>,
    },
    #[cfg(target_family = "wasm")]
    RawGif { bytes: Vec<u8> },
}

enum DetailJobEvent {
    ReadmeLoaded {
        generation: u64,
        readme_path: String,
        blocks: Vec<ParsedDocBlock>,
    },
    ReadmeFailed {
        generation: u64,
        error: String,
        missing: bool,
    },
    GalleryMediaReady {
        generation: u64,
        index: usize,
        payload: Result<DecodedMediaPayload, String>,
    },
    InlineImageReady {
        generation: u64,
        src: String,
        payload: Result<DecodedMediaPayload, String>,
    },
}

pub struct PluginDetailLoader {
    pub active_plugin_id: String,
    pub open_revision: i64,
    generation: u64,
    loading_readme: bool,
    readme_error: String,
    readme_path: String,
    blocks: Vec<ParsedDocBlock>,
    gallery: Vec<LoadedMediaItem>,
    inline_assets: HashMap<String, AnimatedAssetSlot>,
    selected_media_index: usize,
    gif_playing: bool,
    last_request: Option<DetailFetchRequest>,
    tx: Sender<DetailJobEvent>,
    rx: Receiver<DetailJobEvent>,
}

impl Default for PluginDetailLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginDetailLoader {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            active_plugin_id: String::new(),
            open_revision: 0,
            generation: 0,
            loading_readme: false,
            readme_error: String::new(),
            readme_path: String::new(),
            blocks: Vec::new(),
            gallery: Vec::new(),
            inline_assets: HashMap::new(),
            selected_media_index: 0,
            gif_playing: true,
            last_request: None,
            tx,
            rx,
        }
    }

    pub fn has_active_jobs(&self) -> bool {
        self.loading_readme
            || self.gallery.iter().any(|m| m.slot.loading)
            || self.inline_assets.values().any(|s| s.loading)
    }

    pub fn open_plugin(&mut self, req: DetailFetchRequest, force_reload: bool) {
        self.open_revision = self.open_revision.saturating_add(1);
        let same_readme = self
            .last_request
            .as_ref()
            .is_some_and(|prev| prev.readme_rel == req.readme_rel);
        if !force_reload
            && self.active_plugin_id == req.plugin_id
            && same_readme
            && (!self.blocks.is_empty() || self.loading_readme || !self.gallery.is_empty())
        {
            return;
        }
        self.start_load(req);
    }

    /// Reload active plugin detail with a new fetch request (e.g. after a UI locale change)
    /// without bumping `open_revision` so a closed detail window is never forcefully reopened.
    pub fn reload_with_request(&mut self, req: DetailFetchRequest) {
        self.start_load(req);
    }

    pub fn reload_current(&mut self) {
        if let Some(mut req) = self.last_request.clone() {
            req.bypass_cache = true;
            self.start_load(req);
        }
    }

    fn start_load(&mut self, req: DetailFetchRequest) {
        mem_images::clear_group(DETAIL_MEDIA_GROUP);
        self.generation = self.generation.saturating_add(1);
        let generation = self.generation;

        self.active_plugin_id = req.plugin_id.clone();
        self.readme_path = if req.readme_rel.trim().is_empty() {
            "README.md".to_string()
        } else {
            req.readme_rel.trim().to_string()
        };
        self.loading_readme = true;
        self.readme_error.clear();
        self.blocks.clear();
        self.inline_assets.clear();
        self.selected_media_index = 0;
        self.gif_playing = true;
        self.gallery = req
            .media
            .iter()
            .enumerate()
            .map(|(idx, m)| LoadedMediaItem {
                id: format!("{}:media:{}", req.plugin_id, idx),
                caption: m.display_caption().to_string(),
                slot: AnimatedAssetSlot::loading(m.looks_like_gif()),
            })
            .collect();
        self.last_request = Some(req.clone());

        spawn_detail_fetch(generation, req, self.tx.clone());
    }

    pub fn select_media(&mut self, index: usize) -> bool {
        if self.gallery.is_empty() {
            return false;
        }
        let clamped = index.min(self.gallery.len() - 1);
        if self.selected_media_index == clamped {
            return false;
        }
        self.selected_media_index = clamped;
        true
    }

    pub fn toggle_gif_playing(&mut self) -> bool {
        self.gif_playing = !self.gif_playing;
        true
    }

    pub fn tick_gif(&mut self, dt_ms: u32) -> bool {
        if !self.gif_playing || dt_ms == 0 {
            return false;
        }
        let mut changed = false;
        if let Some(selected) = self.gallery.get_mut(self.selected_media_index) {
            if selected.slot.advance(dt_ms) {
                changed = true;
            }
        }
        for slot in self.inline_assets.values_mut() {
            if slot.advance(dt_ms) {
                changed = true;
            }
        }
        changed
    }

    pub fn drain_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.rx.try_recv() {
            match event {
                DetailJobEvent::ReadmeLoaded {
                    generation,
                    readme_path,
                    blocks,
                } => {
                    if generation != self.generation {
                        continue;
                    }
                    self.loading_readme = false;
                    self.readme_error.clear();
                    self.readme_path = readme_path;
                    for b in &blocks {
                        if b.kind == PluginDetailBlockKind::Image && !b.image_src.is_empty() {
                            self.inline_assets
                                .entry(b.image_src.clone())
                                .or_insert_with(|| AnimatedAssetSlot::loading(b.is_gif));
                        }
                    }
                    self.blocks = blocks;
                    changed = true;
                }
                DetailJobEvent::ReadmeFailed {
                    generation,
                    error,
                    missing,
                } => {
                    if generation != self.generation {
                        continue;
                    }
                    self.loading_readme = false;
                    self.readme_error = if missing { String::new() } else { error };
                    changed = true;
                }
                DetailJobEvent::GalleryMediaReady {
                    generation,
                    index,
                    payload,
                } => {
                    if generation != self.generation {
                        continue;
                    }
                    if let Some(item) = self.gallery.get_mut(index) {
                        apply_media_payload(
                            &mut item.slot,
                            &format!("g{}/m{}", generation, index),
                            payload,
                        );
                        changed = true;
                    }
                }
                DetailJobEvent::InlineImageReady {
                    generation,
                    src,
                    payload,
                } => {
                    if generation != self.generation {
                        continue;
                    }
                    let slot = self
                        .inline_assets
                        .entry(src.clone())
                        .or_insert_with(|| AnimatedAssetSlot::loading(false));
                    let safe_key: String = src
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                        .take(48)
                        .collect();
                    apply_media_payload(
                        slot,
                        &format!("g{}/inline/{}", generation, safe_key),
                        payload,
                    );
                    changed = true;
                }
            }
        }
        changed
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_state(
        &self,
        title: String,
        version: String,
        installed_version: String,
        author: String,
        description: String,
        kind: String,
        category: String,
        brush_format: String,
        brush_count: i64,
        palette_format: String,
        color_count: i64,
        license: String,
        min_host_version: String,
        size_bytes: i64,
        sha256: String,
        platforms: Vec<String>,
        permissions: Vec<String>,
        repository_url: String,
        homepage_url: String,
        installed: bool,
        enabled: bool,
        installing: bool,
        update_available: bool,
        source: PluginSource,
        has_store_entry: bool,
        error_message: String,
        menus: Vec<PluginMenuEntryState>,
        icon_url: MediaSource,
    ) -> PluginDetailState {
        let media: Vec<PluginDetailMediaState> = self
            .gallery
            .iter()
            .enumerate()
            .map(|(idx, item)| PluginDetailMediaState {
                id: item.id.clone(),
                caption: item.caption.clone(),
                index: idx as i64,
                is_gif: item.slot.is_gif,
                loading: item.slot.loading,
                failed: item.slot.failed,
                frame_count: item.slot.frame_count() as i64,
                image_url: item.slot.current_source(),
            })
            .collect();

        let selected_idx = if media.is_empty() {
            0
        } else {
            self.selected_media_index.min(media.len() - 1)
        };
        let selected_media = media.get(selected_idx);

        let blocks: Vec<PluginDetailBlockState> = self
            .blocks
            .iter()
            .enumerate()
            .map(|(idx, b)| {
                let (image_url, is_gif, image_loading) = if b.kind == PluginDetailBlockKind::Image {
                    if let Some(slot) = self.inline_assets.get(&b.image_src) {
                        (slot.current_source(), slot.is_gif, slot.loading)
                    } else {
                        (mem_images::blank_placeholder(), b.is_gif, false)
                    }
                } else {
                    (mem_images::blank_placeholder(), false, false)
                };
                PluginDetailBlockState {
                    id: format!("blk-{idx}"),
                    kind: b.kind.clone(),
                    text: b.text.clone(),
                    meta: b.meta.clone(),
                    link_url: b.link_url.clone(),
                    image_url,
                    is_gif,
                    image_loading,
                }
            })
            .collect();

        let selected_animating = self
            .gallery
            .get(selected_idx)
            .is_some_and(|m| m.slot.is_animated());
        let inline_animating = self.inline_assets.values().any(|s| s.is_animated());
        let has_playing_gif = self.gif_playing && (selected_animating || inline_animating);

        let size_label = if size_bytes > 0 {
            plugin_store::format_size_label(size_bytes as u64)
        } else {
            String::new()
        };

        let platform_opts: Vec<NamedOption> = platforms
            .into_iter()
            .map(|name| NamedOption { name })
            .collect();
        let permission_opts: Vec<NamedOption> = permissions
            .into_iter()
            .map(|name| NamedOption { name })
            .collect();

        PluginDetailState {
            plugin_id: self.active_plugin_id.clone(),
            title,
            version,
            installed_version,
            author,
            description,
            kind,
            category,
            brush_format,
            brush_count,
            palette_format,
            color_count,
            license,
            min_host_version,
            size_label,
            size_bytes,
            sha256,
            has_platforms: !platform_opts.is_empty(),
            platforms: platform_opts,
            has_permissions: !permission_opts.is_empty(),
            permissions: permission_opts,
            repository_url,
            homepage_url,
            readme_path: self.readme_path.clone(),
            installed,
            enabled,
            installing,
            update_available,
            source,
            has_store_entry,
            error_message,
            has_menus: !menus.is_empty(),
            menus,
            icon_url,
            loading_readme: self.loading_readme,
            readme_error: self.readme_error.clone(),
            has_readme_blocks: !blocks.is_empty(),
            blocks,
            has_media: !media.is_empty(),
            has_multiple_media: media.len() > 1,
            selected_media_index: selected_idx as i64,
            selected_media_url: selected_media
                .map(|m| m.image_url.clone())
                .unwrap_or_else(mem_images::blank_placeholder),
            selected_media_caption: selected_media
                .map(|m| m.caption.clone())
                .unwrap_or_default(),
            selected_media_is_gif: selected_media.is_some_and(|m| m.is_gif),
            selected_media_loading: selected_media.is_some_and(|m| m.loading),
            selected_media_failed: selected_media.is_some_and(|m| m.failed),
            selected_media_frame_count: selected_media.map(|m| m.frame_count).unwrap_or(0),
            gif_playing: self.gif_playing,
            has_playing_gif,
            media,
        }
    }
}

fn apply_media_payload(
    slot: &mut AnimatedAssetSlot,
    slot_prefix: &str,
    payload: Result<DecodedMediaPayload, String>,
) {
    slot.loading = false;
    match payload {
        Ok(DecodedMediaPayload::Frames { is_gif, frames }) => {
            slot.failed = false;
            slot.is_gif = is_gif || frames.len() > 1;
            slot.current_frame = 0;
            slot.elapsed_ms = 0;
            slot.frames = frames
                .into_iter()
                .enumerate()
                .map(|(fidx, frame)| {
                    let src = mem_images::put_group_png(
                        DETAIL_MEDIA_GROUP,
                        &format!("{slot_prefix}/f{fidx}"),
                        frame.png_bytes,
                    );
                    (src, frame.delay_ms)
                })
                .collect();
        }
        #[cfg(target_family = "wasm")]
        Ok(DecodedMediaPayload::RawGif { bytes }) => {
            slot.failed = false;
            slot.is_gif = true;
            slot.current_frame = 0;
            slot.elapsed_ms = 0;
            slot.frames = vec![(mem_images::put_group_gif_raw(&bytes), 0)];
        }
        Err(_) => {
            slot.failed = true;
            slot.frames.clear();
        }
    }
}

pub fn resolve_repository_url(
    explicit_repo: Option<&str>,
    base_url: &str,
    plugin_path: &str,
) -> String {
    if let Some(repo) = explicit_repo.map(str::trim).filter(|s| !s.is_empty()) {
        if repo.starts_with("https://") {
            return repo.to_string();
        }
    }
    if let Some(derived) = derive_github_tree_url(base_url, plugin_path) {
        return derived;
    }
    if !plugin_path.trim().is_empty() {
        let official_base = plugin_store::base_url_from_index(DEFAULT_STORE_INDEX_URL);
        if let Some(derived) = derive_github_tree_url(&official_base, plugin_path) {
            return derived;
        }
    }
    String::new()
}

fn wake_ui() {
    if let Some(w) = bern::wake::waker() {
        w.wake();
    }
    native_bridge::wake_ui();
}

#[cfg(not(target_family = "wasm"))]
fn sanitize_cache_segment(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() || trimmed.contains("..") {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(not(target_family = "wasm"))]
fn detail_cache_file_path(req: &DetailFetchRequest, rel_or_url: &str) -> Option<PathBuf> {
    let root = req.cache_dir.as_ref()?;
    let safe_id = sanitize_cache_segment(&req.plugin_id, "unknown");
    let safe_ver = if req.version.trim().is_empty() {
        "latest".to_string()
    } else {
        sanitize_cache_segment(&req.version, "latest")
    };
    let hash = plugin_store::sha256_hex(rel_or_url.trim().as_bytes());
    let basename = rel_or_url
        .trim()
        .rsplit('/')
        .next()
        .map(|s| sanitize_cache_segment(s, "asset"))
        .unwrap_or_else(|| "asset".to_string());
    let filename = format!("{}_{}", &hash[..16], basename);
    Some(root.join(safe_id).join(safe_ver).join(filename))
}

#[cfg(not(target_family = "wasm"))]
fn write_detail_cache_atomic(path: &std::path::Path, bytes: &[u8]) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("tmp.{}.{seq}", std::process::id()));
    if std::fs::write(&tmp, bytes).is_ok() {
        if std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::write(path, bytes);
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn fetch_asset_local_or_remote(
    req: &DetailFetchRequest,
    rel_or_url: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let trimmed = rel_or_url.trim();
    if trimmed.is_empty() {
        return Err("路径为空".to_string());
    }

    // 1. Prefer installed local plugin files first (0 ms, zero network I/O).
    let local_candidate = req.local_dir.as_ref().and_then(|dir| {
        if trimmed.starts_with("https://")
            || trimmed.starts_with("http://")
            || trimmed.starts_with('/')
            || trimmed.contains("..")
        {
            return None;
        }
        let clean = trimmed.trim_start_matches("./");
        let path = dir.join(clean);
        path.is_file().then_some(path)
    });

    if let Some(ref local_path) = local_candidate {
        if let Ok(bytes) = std::fs::read(local_path) {
            if !bytes.is_empty() && bytes.len() <= max_bytes {
                return Ok(bytes);
            }
        }
    }

    // 2. Check persisted detail disk cache (`store_cache/detail/<plugin_id>/<version>/`).
    let cache_path = detail_cache_file_path(req, trimmed);
    if !req.bypass_cache {
        if let Some(ref cp) = cache_path {
            if cp.is_file() {
                if let Ok(bytes) = std::fs::read(cp) {
                    if !bytes.is_empty() && bytes.len() <= max_bytes {
                        return Ok(bytes);
                    }
                }
            }
        }
    }

    // 3. Fall back to network via shared `ureq::Agent` + Sticky healthy mirror.
    let remote_url = if !req.base_url.is_empty() {
        resolve_plugin_asset_url(&req.base_url, &req.plugin_path, trimmed)
    } else if trimmed.starts_with("https://") {
        Some(trimmed.to_string())
    } else {
        None
    };

    if let Some(url) = remote_url {
        let bytes = plugin_store::fetch_store_asset_bytes(&url, 15, max_bytes)?;
        if let Some(ref cp) = cache_path {
            if !bytes.is_empty() {
                write_detail_cache_atomic(cp, &bytes);
            }
        }
        return Ok(bytes);
    }

    if let Some(local_path) = local_candidate {
        let bytes = std::fs::read(&local_path)
            .map_err(|e| format!("读取本地文件失败 {}: {e}", local_path.display()))?;
        if bytes.len() > max_bytes {
            return Err(format!("文件超出上限 ({max_bytes} bytes)"));
        }
        return Ok(bytes);
    }

    Err("未找到可用资源路径".to_string())
}

fn readme_fetch_candidates(primary: &str) -> Vec<String> {
    let trimmed = primary.trim();
    let effective = if trimmed.is_empty() {
        "README.md"
    } else {
        trimmed
    };
    let mut out = vec![effective.to_string()];
    if let Some((dir, fname)) = effective.rsplit_once('/') {
        if !dir.is_empty() && fname != "README.md" {
            let sibling = format!("{dir}/README.md");
            if !out.contains(&sibling) {
                out.push(sibling);
            }
        }
    }
    if !out.iter().any(|c| c == "README.md") {
        out.push("README.md".to_string());
    }
    out
}

#[cfg(not(target_family = "wasm"))]
fn spawn_detail_fetch(generation: u64, req: DetailFetchRequest, tx: Sender<DetailJobEvent>) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    std::thread::Builder::new()
        .name("misarin-plugin-detail".into())
        .spawn(move || {
            let req_ref = &req;
            let tx_ref = &tx;
            let next_media = AtomicUsize::new(0);

            // Run README (+ inline images) and gallery screenshots/GIFs concurrently!
            std::thread::scope(|s| {
                // Worker A: README + concurrent inline Markdown images/GIFs.
                s.spawn(move || {
                    let candidates = readme_fetch_candidates(&req_ref.readme_rel);
                    let mut inline_image_srcs: Vec<String> = Vec::new();
                    let mut loaded_readme: Option<(String, Vec<u8>)> = None;
                    let mut last_err = String::new();
                    for cand in &candidates {
                        match fetch_asset_local_or_remote(req_ref, cand, MAX_README_BYTES) {
                            Ok(bytes) => {
                                loaded_readme = Some((cand.clone(), bytes));
                                break;
                            }
                            Err(err) => {
                                last_err = err;
                            }
                        }
                    }
                    match loaded_readme {
                        Some((readme_path, bytes)) => {
                            let text = String::from_utf8_lossy(&bytes).into_owned();
                            let blocks = parse_markdown_blocks(&text);
                            for b in &blocks {
                                if b.kind == PluginDetailBlockKind::Image
                                    && !b.image_src.is_empty()
                                    && !inline_image_srcs.contains(&b.image_src)
                                {
                                    inline_image_srcs.push(b.image_src.clone());
                                }
                            }
                            let _ = tx_ref.send(DetailJobEvent::ReadmeLoaded {
                                generation,
                                readme_path,
                                blocks,
                            });
                            wake_ui();
                        }
                        None => {
                            let missing = last_err.contains("HTTP 404")
                                || last_err.contains("未找到可用资源路径");
                            let _ = tx_ref.send(DetailJobEvent::ReadmeFailed {
                                generation,
                                error: last_err,
                                missing,
                            });
                            wake_ui();
                        }
                    }

                    // Fetch inline Markdown images/GIFs concurrently (up to 4 workers).
                    if !inline_image_srcs.is_empty() {
                        let next_inline = AtomicUsize::new(0);
                        let inline_workers = inline_image_srcs.len().min(4);
                        std::thread::scope(|inner| {
                            for _ in 0..inline_workers {
                                let srcs = &inline_image_srcs;
                                let next_ref = &next_inline;
                                inner.spawn(move || {
                                    loop {
                                        let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                                        let Some(src) = srcs.get(idx) else {
                                            break;
                                        };
                                        let payload = fetch_asset_local_or_remote(
                                            req_ref,
                                            src,
                                            MAX_MEDIA_BYTES,
                                        )
                                        .and_then(|bytes| {
                                            decode_media_for_preview(
                                                &bytes,
                                                MAX_PREVIEW_WIDTH,
                                                MAX_PREVIEW_HEIGHT,
                                                MAX_GIF_FRAMES,
                                            )
                                            .map(|decoded| DecodedMediaPayload::Frames {
                                                is_gif: decoded.is_gif,
                                                frames: decoded.frames,
                                            })
                                            .map_err(|e| e.to_string())
                                        });
                                        if tx_ref
                                            .send(DetailJobEvent::InlineImageReady {
                                                generation,
                                                src: src.clone(),
                                                payload,
                                            })
                                            .is_err()
                                        {
                                            return;
                                        }
                                        wake_ui();
                                    }
                                });
                            }
                        });
                    }
                });

                // Worker B: Gallery screenshots & GIFs fetched concurrently (up to 4 workers).
                if !req_ref.media.is_empty() {
                    let media_workers = req_ref.media.len().min(4);
                    for _ in 0..media_workers {
                        let next_ref = &next_media;
                        s.spawn(move || {
                            loop {
                                let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                                let Some(item) = req_ref.media.get(idx) else {
                                    break;
                                };
                                let payload = fetch_asset_local_or_remote(
                                    req_ref,
                                    &item.src,
                                    MAX_MEDIA_BYTES,
                                )
                                .and_then(|bytes| {
                                    decode_media_for_preview(
                                        &bytes,
                                        MAX_PREVIEW_WIDTH,
                                        MAX_PREVIEW_HEIGHT,
                                        MAX_GIF_FRAMES,
                                    )
                                    .map(|decoded| DecodedMediaPayload::Frames {
                                        is_gif: decoded.is_gif,
                                        frames: decoded.frames,
                                    })
                                    .map_err(|e| e.to_string())
                                });
                                if tx_ref
                                    .send(DetailJobEvent::GalleryMediaReady {
                                        generation,
                                        index: idx,
                                        payload,
                                    })
                                    .is_err()
                                {
                                    return;
                                }
                                wake_ui();
                            }
                        });
                    }
                }
            });
        })
        .ok();
}

#[cfg(target_family = "wasm")]
fn wasm_asset_candidates(req: &DetailFetchRequest, rel_or_url: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let official_base = plugin_store::base_url_from_index(DEFAULT_STORE_INDEX_URL);
    if !req.base_url.is_empty() {
        if let Some(primary) = resolve_plugin_asset_url(&req.base_url, &req.plugin_path, rel_or_url)
        {
            for u in plugin_store::mirror_candidates(&primary) {
                if !u.starts_with("http://") && !urls.contains(&u) {
                    urls.push(u);
                }
            }
        }
    }
    if let Some(official) = resolve_plugin_asset_url(&official_base, &req.plugin_path, rel_or_url) {
        for u in plugin_store::mirror_candidates(&official) {
            if !u.starts_with("http://") && !urls.contains(&u) {
                urls.push(u);
            }
        }
    }
    urls
}

#[cfg(target_family = "wasm")]
fn decode_media_wasm(bytes: Vec<u8>) -> Result<DecodedMediaPayload, String> {
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Ok(DecodedMediaPayload::RawGif { bytes });
    }
    decode_media_for_preview(&bytes, MAX_PREVIEW_WIDTH, MAX_PREVIEW_HEIGHT, 1)
        .map(|decoded| DecodedMediaPayload::Frames {
            is_gif: false,
            frames: decoded.frames,
        })
        .map_err(|e| e.to_string())
}

#[cfg(target_family = "wasm")]
fn spawn_detail_fetch(generation: u64, req: DetailFetchRequest, tx: Sender<DetailJobEvent>) {
    let candidates = readme_fetch_candidates(&req.readme_rel);
    let mut readme_urls: Vec<String> = Vec::new();
    for cand in &candidates {
        for u in wasm_asset_candidates(&req, cand) {
            if !readme_urls.contains(&u) {
                readme_urls.push(u);
            }
        }
    }
    let fallback_label = candidates
        .first()
        .cloned()
        .unwrap_or_else(|| "README.md".to_string());
    if readme_urls.is_empty() {
        let _ = tx.send(DetailJobEvent::ReadmeFailed {
            generation,
            error: String::new(),
            missing: true,
        });
        wake_ui();
    } else {
        let tx_md = tx.clone();
        let req_md = req.clone();
        crate::web_plugin_bridge::fetch_first_ok(
            &readme_urls,
            MAX_README_BYTES,
            12_000,
            move |res| match res {
                Ok((bytes, matched_url)) => {
                    let matched_path = matched_url
                        .rsplit('/')
                        .next()
                        .filter(|s| s.ends_with(".md"))
                        .map(ToString::to_string)
                        .unwrap_or(fallback_label);
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    let blocks = parse_markdown_blocks(&text);
                    let mut inline_srcs: Vec<String> = Vec::new();
                    for b in &blocks {
                        if b.kind == PluginDetailBlockKind::Image
                            && !b.image_src.is_empty()
                            && !inline_srcs.contains(&b.image_src)
                        {
                            inline_srcs.push(b.image_src.clone());
                        }
                    }
                    let _ = tx_md.send(DetailJobEvent::ReadmeLoaded {
                        generation,
                        readme_path: matched_path,
                        blocks,
                    });
                    wake_ui();
                    for src in inline_srcs {
                        let urls = wasm_asset_candidates(&req_md, &src);
                        let tx_img = tx_md.clone();
                        let src_clone = src.clone();
                        crate::web_plugin_bridge::fetch_first_ok(
                            &urls,
                            MAX_MEDIA_BYTES,
                            20_000,
                            move |img_res| {
                                let payload = img_res.and_then(|(b, _)| decode_media_wasm(b));
                                let _ = tx_img.send(DetailJobEvent::InlineImageReady {
                                    generation,
                                    src: src_clone,
                                    payload,
                                });
                                wake_ui();
                            },
                        );
                    }
                }
                Err(err) => {
                    let missing = err.contains("HTTP 404");
                    let _ = tx_md.send(DetailJobEvent::ReadmeFailed {
                        generation,
                        error: err,
                        missing,
                    });
                    wake_ui();
                }
            },
        );
    }

    for (idx, item) in req.media.iter().enumerate() {
        let urls = wasm_asset_candidates(&req, &item.src);
        let tx_m = tx.clone();
        crate::web_plugin_bridge::fetch_first_ok(&urls, MAX_MEDIA_BYTES, 20_000, move |res| {
            let payload = res.and_then(|(b, _)| decode_media_wasm(b));
            let _ = tx_m.send(DetailJobEvent::GalleryMediaReady {
                generation,
                index: idx,
                payload,
            });
            wake_ui();
        });
    }
}

/// Parse a GitHub-flavored Markdown document into structured UI blocks suitable for cross-platform
/// rendering (headings, paragraphs, lists, quotes, code fences, inline images/GIFs, links, dividers).
pub fn parse_markdown_blocks(md: &str) -> Vec<ParsedDocBlock> {
    let mut blocks = Vec::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_lines: Vec<String> = Vec::new();
    let mut para_lines: Vec<String> = Vec::new();
    let mut in_html_comment = false;

    let flush_para = |para_lines: &mut Vec<String>, blocks: &mut Vec<ParsedDocBlock>| {
        if para_lines.is_empty() {
            return;
        }
        let joined = para_lines.join(" ").trim().to_string();
        para_lines.clear();
        if joined.is_empty() {
            return;
        }
        let first_link = extract_first_https_link(&joined);
        blocks.push(ParsedDocBlock {
            kind: PluginDetailBlockKind::Paragraph,
            text: joined,
            meta: first_link
                .as_ref()
                .map(|(label, _)| label.clone())
                .unwrap_or_default(),
            link_url: first_link.map(|(_, url)| url).unwrap_or_default(),
            image_src: String::new(),
            is_gif: false,
        });
    };

    for raw_line in md.lines() {
        let trimmed_end = raw_line.trim_end();
        let trimmed = trimmed_end.trim();

        if in_html_comment {
            if trimmed.contains("-->") {
                in_html_comment = false;
            }
            continue;
        }
        if trimmed.starts_with("<!--") {
            if !trimmed.contains("-->") {
                in_html_comment = true;
            }
            continue;
        }

        if in_code {
            if trimmed.starts_with("```") {
                blocks.push(ParsedDocBlock {
                    kind: PluginDetailBlockKind::Code,
                    text: code_lines.join("\n"),
                    meta: code_lang.clone(),
                    link_url: String::new(),
                    image_src: String::new(),
                    is_gif: false,
                });
                code_lines.clear();
                code_lang.clear();
                in_code = false;
            } else {
                code_lines.push(trimmed_end.to_string());
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("```") {
            flush_para(&mut para_lines, &mut blocks);
            in_code = true;
            code_lang = rest.trim().to_string();
            continue;
        }

        if trimmed.is_empty() {
            flush_para(&mut para_lines, &mut blocks);
            continue;
        }

        if is_horizontal_rule(trimmed) {
            flush_para(&mut para_lines, &mut blocks);
            blocks.push(ParsedDocBlock {
                kind: PluginDetailBlockKind::Divider,
                text: String::new(),
                meta: String::new(),
                link_url: String::new(),
                image_src: String::new(),
                is_gif: false,
            });
            continue;
        }

        // ATX headings (#, ##, ###, ...)
        if let Some((level, heading_text)) = parse_heading(trimmed) {
            flush_para(&mut para_lines, &mut blocks);
            let kind = match level {
                1 => PluginDetailBlockKind::Heading1,
                2 => PluginDetailBlockKind::Heading2,
                _ => PluginDetailBlockKind::Heading3,
            };
            blocks.push(ParsedDocBlock {
                kind,
                text: heading_text,
                meta: String::new(),
                link_url: String::new(),
                image_src: String::new(),
                is_gif: false,
            });
            continue;
        }

        // Standalone Markdown image: `![alt](src)` or linked `[![alt](src)](href)`
        if let Some((alt, src, href)) = parse_standalone_image(trimmed) {
            flush_para(&mut para_lines, &mut blocks);
            let is_gif = src.to_ascii_lowercase().ends_with(".gif");
            blocks.push(ParsedDocBlock {
                kind: PluginDetailBlockKind::Image,
                text: alt,
                meta: src.clone(),
                link_url: href,
                image_src: src,
                is_gif,
            });
            continue;
        }

        // Standalone Markdown link: `[label](https://...)`
        if let Some((label, url)) = parse_standalone_link(trimmed) {
            flush_para(&mut para_lines, &mut blocks);
            blocks.push(ParsedDocBlock {
                kind: PluginDetailBlockKind::Link,
                text: label,
                meta: url.clone(),
                link_url: url,
                image_src: String::new(),
                is_gif: false,
            });
            continue;
        }

        // Blockquote `> ...`
        if let Some(rest) = trimmed.strip_prefix('>') {
            flush_para(&mut para_lines, &mut blocks);
            let body = rest.trim().to_string();
            if !body.is_empty() {
                let first_link = extract_first_https_link(&body);
                blocks.push(ParsedDocBlock {
                    kind: PluginDetailBlockKind::Quote,
                    text: body,
                    meta: first_link
                        .as_ref()
                        .map(|(l, _)| l.clone())
                        .unwrap_or_default(),
                    link_url: first_link.map(|(_, u)| u).unwrap_or_default(),
                    image_src: String::new(),
                    is_gif: false,
                });
            }
            continue;
        }

        // Unordered list `- `, `* `, `+ `
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            flush_para(&mut para_lines, &mut blocks);
            let body = rest.trim().to_string();
            let first_link = extract_first_https_link(&body);
            blocks.push(ParsedDocBlock {
                kind: PluginDetailBlockKind::Bullet,
                text: body,
                meta: first_link
                    .as_ref()
                    .map(|(l, _)| l.clone())
                    .unwrap_or_default(),
                link_url: first_link.map(|(_, u)| u).unwrap_or_default(),
                image_src: String::new(),
                is_gif: false,
            });
            continue;
        }

        // Ordered list `1. ...`
        if let Some((marker, body)) = parse_ordered_item(trimmed) {
            flush_para(&mut para_lines, &mut blocks);
            let first_link = extract_first_https_link(&body);
            blocks.push(ParsedDocBlock {
                kind: PluginDetailBlockKind::Ordered,
                text: body,
                meta: marker,
                link_url: first_link.map(|(_, u)| u).unwrap_or_default(),
                image_src: String::new(),
                is_gif: false,
            });
            continue;
        }

        // Markdown table row: skip separator `|---|---|`, format cells cleanly as bullet
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            flush_para(&mut para_lines, &mut blocks);
            if is_table_separator(trimmed) {
                continue;
            }
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .collect();
            if !cells.is_empty() {
                blocks.push(ParsedDocBlock {
                    kind: PluginDetailBlockKind::Bullet,
                    text: cells.join("  ·  "),
                    meta: String::new(),
                    link_url: String::new(),
                    image_src: String::new(),
                    is_gif: false,
                });
            }
            continue;
        }

        para_lines.push(trimmed.to_string());
    }

    if in_code && !code_lines.is_empty() {
        blocks.push(ParsedDocBlock {
            kind: PluginDetailBlockKind::Code,
            text: code_lines.join("\n"),
            meta: code_lang,
            link_url: String::new(),
            image_src: String::new(),
            is_gif: false,
        });
    }
    flush_para(&mut para_lines, &mut blocks);
    blocks
}

fn is_horizontal_rule(s: &str) -> bool {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3
        && (compact.chars().all(|c| c == '-')
            || compact.chars().all(|c| c == '*')
            || compact.chars().all(|c| c == '_'))
}

fn is_table_separator(s: &str) -> bool {
    s.trim_matches('|').split('|').all(|cell| {
        let t = cell.trim();
        !t.is_empty() && t.chars().all(|c| c == '-' || c == ':')
    })
}

fn parse_heading(s: &str) -> Option<(usize, String)> {
    let hashes = s.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = s[hashes..].strip_prefix(' ')?;
    let text = rest.trim().trim_end_matches('#').trim();
    if text.is_empty() {
        return None;
    }
    Some((hashes, text.to_string()))
}

fn parse_ordered_item(s: &str) -> Option<(String, String)> {
    let digits = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let rest = s[digits..].strip_prefix(". ")?;
    let body = rest.trim();
    if body.is_empty() {
        return None;
    }
    Some((format!("{}.", &s[..digits]), body.to_string()))
}

fn parse_standalone_image(s: &str) -> Option<(String, String, String)> {
    // Linked image: `[![alt](src)](https://...)`
    if let Some(inner) = s.strip_prefix("[![") {
        let mid = inner.find("](")?;
        let alt = inner[..mid].trim().to_string();
        let after_mid = &inner[mid + 2..];
        let close_img = after_mid.find(")](")?;
        let raw_src = after_mid[..close_img].trim();
        let after_href = &after_mid[close_img + 3..];
        let href = after_href.strip_suffix(')')?.trim();
        let src = strip_markdown_url_title(raw_src);
        let safe_href = if href.starts_with("https://") {
            href.to_string()
        } else {
            String::new()
        };
        if !src.is_empty() {
            return Some((alt, src, safe_href));
        }
    }
    // Plain image: `![alt](src)`
    let inner = s.strip_prefix("![")?;
    let mid = inner.find("](")?;
    let alt = inner[..mid].trim().to_string();
    let after = &inner[mid + 2..];
    let raw_src = after.strip_suffix(')')?.trim();
    if raw_src.contains(')') {
        return None;
    }
    let src = strip_markdown_url_title(raw_src);
    if src.is_empty() {
        return None;
    }
    Some((alt, src, String::new()))
}

fn parse_standalone_link(s: &str) -> Option<(String, String)> {
    if s.starts_with("![") {
        return None;
    }
    let inner = s.strip_prefix('[')?;
    let mid = inner.find("](")?;
    let label = inner[..mid].trim();
    let after = &inner[mid + 2..];
    let raw_url = after.strip_suffix(')')?.trim();
    if raw_url.contains(')') || !raw_url.starts_with("https://") {
        return None;
    }
    let url = strip_markdown_url_title(raw_url);
    if label.is_empty() || url.is_empty() {
        return None;
    }
    Some((label.to_string(), url))
}

fn strip_markdown_url_title(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('<').trim_end_matches('>');
    trimmed.split_whitespace().next().unwrap_or("").to_string()
}

fn extract_first_https_link(s: &str) -> Option<(String, String)> {
    let mut cursor = s;
    while let Some(open) = cursor.find('[') {
        let after_open = &cursor[open + 1..];
        let is_image = open > 0 && cursor.as_bytes()[open - 1] == b'!';
        if let Some(mid) = after_open.find("](") {
            let label = after_open[..mid].trim();
            let after_mid = &after_open[mid + 2..];
            if let Some(close) = after_mid.find(')') {
                let url = strip_markdown_url_title(&after_mid[..close]);
                if !is_image && url.starts_with("https://") && !label.is_empty() {
                    return Some((label.to_string(), url));
                }
                cursor = &after_mid[close + 1..];
                continue;
            }
        }
        cursor = after_open;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_lists_code_images_and_links() {
        let md = r#"
# 插件标题

这是一段包含 [GitHub 仓库](https://github.com/AimesSoft/misarin2_plugin) 的说明。

![演示动画](media/demo.gif)

## 核心功能

- 支持实时旋转
- 支持光影烘焙

1. 打开插件
2. 调整姿势

> 提示：支持透明背景导出。

```json
{"id": "demo"}
```

[访问文档](https://github.com/AimesSoft/misarin2_plugin/tree/main/plugins/anime-pose-3d)
"#;
        let blocks = parse_markdown_blocks(md);
        assert_eq!(blocks[0].kind, PluginDetailBlockKind::Heading1);
        assert_eq!(blocks[0].text, "插件标题");
        assert_eq!(blocks[1].kind, PluginDetailBlockKind::Paragraph);
        assert_eq!(
            blocks[1].link_url,
            "https://github.com/AimesSoft/misarin2_plugin"
        );
        assert_eq!(blocks[2].kind, PluginDetailBlockKind::Image);
        assert_eq!(blocks[2].image_src, "media/demo.gif");
        assert!(blocks[2].is_gif);
        assert_eq!(blocks[3].kind, PluginDetailBlockKind::Heading2);
        assert_eq!(blocks[4].kind, PluginDetailBlockKind::Bullet);
        assert_eq!(blocks[6].kind, PluginDetailBlockKind::Ordered);
        assert_eq!(blocks[6].meta, "1.");
        assert_eq!(blocks[8].kind, PluginDetailBlockKind::Quote);
        assert_eq!(blocks[9].kind, PluginDetailBlockKind::Code);
        assert_eq!(blocks[9].meta, "json");
        assert_eq!(blocks[10].kind, PluginDetailBlockKind::Link);
        assert!(blocks[10].link_url.starts_with("https://github.com/"));
    }

    #[test]
    fn derives_github_tree_url_from_raw_base() {
        let url = resolve_repository_url(
            None,
            "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/",
            "plugins/anime-pose-3d",
        );
        assert_eq!(
            url,
            "https://github.com/AimesSoft/misarin2_plugin/tree/main/plugins/anime-pose-3d"
        );
    }

    #[test]
    fn readme_fetch_candidates_always_falls_back_to_default_readme() {
        assert_eq!(
            readme_fetch_candidates("README.en.md"),
            vec!["README.en.md".to_string(), "README.md".to_string()]
        );
        assert_eq!(
            readme_fetch_candidates("docs/README.ja.md"),
            vec![
                "docs/README.ja.md".to_string(),
                "docs/README.md".to_string(),
                "README.md".to_string()
            ]
        );
        assert_eq!(
            readme_fetch_candidates("README.md"),
            vec!["README.md".to_string()]
        );
        assert_eq!(readme_fetch_candidates(""), vec!["README.md".to_string()]);
    }

    #[test]
    fn missing_localized_readme_falls_back_to_default_readme_without_error() {
        let dir = std::env::temp_dir().join(format!(
            "misarin_detail_fallback_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("README.md"),
            "# Default Fallback Readme\n\nBody text.",
        )
        .unwrap();

        let mut loader = PluginDetailLoader::new();
        loader.open_plugin(
            DetailFetchRequest {
                plugin_id: "demo-fallback".to_string(),
                version: "1.0.0".to_string(),
                base_url: String::new(),
                plugin_path: String::new(),
                readme_rel: "README.ko.md".to_string(),
                local_dir: Some(dir.clone()),
                cache_dir: None,
                bypass_cache: false,
                media: Vec::new(),
            },
            true,
        );

        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(3) {
            loader.drain_events();
            if !loader.loading_readme {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert!(!loader.loading_readme);
        assert!(
            loader.readme_error.is_empty(),
            "should not error on fallback"
        );
        assert_eq!(loader.readme_path, "README.md");
        assert_eq!(loader.blocks.len(), 2);
        assert_eq!(loader.blocks[0].text, "Default Fallback Readme");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
