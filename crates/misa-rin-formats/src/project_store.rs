//! 项目管理、自动保存目录清理与最近项目索引。
//!
//! 对照原 Dart `lib/app/project/project_repository.dart` 与 `recent_projects_index.dart` 实现：
//! - 保存/另存为/读取 `.rin` 工程
//! - 自动保存目录管理、历史根目录 `.rin` 迁移
//! - 按阈值（100–5000 MB，0 表示不限）按修改时间从旧到新自动清理自动保存文件
//! - 列出项目摘要（调用 `rin::decode_summary` 避免全量位图解压）
//! - 单个/批量删除、最近项目索引 (`recent_projects.json`) 读写与失效项清理

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[cfg(not(target_family = "wasm"))]
use crate::FormatError;
use crate::Result;
use crate::rin::{self, ProjectDocument, ProjectSummary};

/// 默认应用目录名。
pub const APP_FOLDER_NAME: &str = "MisaRin";
/// 自动保存子目录名。
pub const AUTOSAVE_FOLDER_NAME: &str = "autosaves";
/// 最近项目索引文件名。
pub const RECENT_INDEX_FILE_NAME: &str = "recent_projects.json";
/// 自动保存清理阈值下限（MB）。
pub const MIN_AUTOSAVE_CLEANUP_THRESHOLD_MB: u32 = 100;
/// 自动保存清理阈值上限（MB）。
pub const MAX_AUTOSAVE_CLEANUP_THRESHOLD_MB: u32 = 5000;

/// 最近项目记录（与 Dart `recent_projects.json` JSON 字段 `path`/`lastOpened` 1:1 兼容）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProjectRecord {
    pub path: String,
    #[serde(rename = "lastOpened")]
    pub last_opened: DateTime<Utc>,
}

/// 最近项目索引 (`recent_projects.json`)。
#[derive(Debug, Clone)]
pub struct RecentProjectsIndex {
    project_root: PathBuf,
    index_file: PathBuf,
}

impl RecentProjectsIndex {
    pub fn new(project_root: impl AsRef<Path>) -> Self {
        let project_root = project_root.as_ref().to_path_buf();
        let index_file = project_root.join(RECENT_INDEX_FILE_NAME);
        Self {
            project_root,
            index_file,
        }
    }

    pub fn index_file_path(&self) -> &Path {
        &self.index_file
    }

    /// 将位于 `project_root` 内部的绝对路径归一化为相对路径（如 `autosaves/xxx.rin`），
    /// 避免 iOS/iPadOS 重装或系统更新导致沙盒容器 UUID 轮换后索引全部失效。
    pub fn normalize_for_storage(&self, project_path: &str) -> String {
        let trimmed = project_path.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        let path = Path::new(trimmed);
        if path.is_relative() {
            return normalize_relative_separators(path);
        }
        if let Some(rel) = strip_root_prefix(path, &self.project_root) {
            return normalize_relative_separators(&rel);
        }
        trimmed.to_string()
    }

    /// 将索引里保存的路径解析为当前磁盘上真实存在的绝对路径；
    /// 兼容相对路径、当前绝对路径以及 iOS/iPadOS 旧沙盒容器 UUID 路径重定位。
    pub fn resolve_entry_path(&self, stored_path: &str) -> Option<PathBuf> {
        let trimmed = stored_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let raw = Path::new(trimmed);
        if raw.is_relative() {
            let candidate = self.project_root.join(raw);
            return candidate.is_file().then_some(candidate);
        }
        if raw.is_file() {
            return Some(raw.to_path_buf());
        }

        // 1. iOS/iPadOS 沙盒容器 UUID 轮换重定位：
        //    /private/var/mobile/Containers/Data/Application/<OLD_UUID>/<tail>
        // -> <current_container_root>/<tail>
        if let Some(tail) = extract_app_container_tail(trimmed) {
            if let Some(container_root) = current_app_container_root(&self.project_root) {
                let candidate = container_root.join(&tail);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }

        // 2. 自动保存目录文件名回退重定位（兼容旧目录或容器迁移后）
        if let Some(autosave_rel) = extract_subpath_after_segment(trimmed, AUTOSAVE_FOLDER_NAME) {
            let candidate = self
                .project_root
                .join(AUTOSAVE_FOLDER_NAME)
                .join(autosave_rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        // 3. 项目根目录子路径回退重定位（兼容大小写 `Projects`/`projects`）
        for seg in ["Projects", "projects"] {
            if let Some(rel) = extract_subpath_after_segment(trimmed, seg) {
                let candidate = self.project_root.join(rel);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }

        None
    }

    fn same_target(&self, a: &str, b: &str) -> bool {
        if a == b {
            return true;
        }
        let na = self.normalize_for_storage(a);
        let nb = self.normalize_for_storage(b);
        if na == nb {
            return true;
        }
        match (self.resolve_entry_path(a), self.resolve_entry_path(b)) {
            (Some(pa), Some(pb)) => paths_equivalent(&pa, &pb),
            _ => false,
        }
    }

    /// 读取所有最近项目记录（若文件不存在或损坏则返回空列表）。
    pub fn entries(&self) -> Vec<RecentProjectRecord> {
        let Ok(content) = fs::read_to_string(&self.index_file) else {
            return Vec::new();
        };
        if content.trim().is_empty() {
            return Vec::new();
        }
        serde_json::from_str::<Vec<RecentProjectRecord>>(&content).unwrap_or_default()
    }

    /// 更新或插入指定路径的打开时间，并按最近打开倒序写回。
    pub fn touch(&self, project_path: &str) -> Result<()> {
        self.touch_at(project_path, Utc::now())
    }

    /// 使用指定时间戳更新或插入指定路径，并按最近打开倒序写回（去重旧绝对路径与相对路径）。
    pub fn touch_at(&self, project_path: &str, opened_at: DateTime<Utc>) -> Result<()> {
        let stored = self.normalize_for_storage(project_path);
        if stored.is_empty() {
            return Ok(());
        }
        let mut entries = self.entries();
        let mut merged_time = opened_at;
        let mut kept = Vec::with_capacity(entries.len() + 1);
        for entry in entries.drain(..) {
            if self.same_target(&entry.path, &stored) || self.same_target(&entry.path, project_path)
            {
                if entry.last_opened > merged_time {
                    merged_time = entry.last_opened;
                }
            } else {
                kept.push(entry);
            }
        }
        kept.push(RecentProjectRecord {
            path: stored,
            last_opened: merged_time,
        });
        kept.sort_by(|a, b| b.last_opened.cmp(&a.last_opened));
        self.write_entries(&kept)
    }

    /// 移除指定路径记录。
    pub fn remove(&self, project_path: &str) -> Result<()> {
        let stored = self.normalize_for_storage(project_path);
        let filtered: Vec<RecentProjectRecord> = self
            .entries()
            .into_iter()
            .filter(|e| {
                !self.same_target(&e.path, &stored) && !self.same_target(&e.path, project_path)
            })
            .collect();
        self.write_entries(&filtered)
    }

    /// 清理所有磁盘上已不存在的失效条目，返回被清理的条数。
    pub fn prune_missing(&self) -> Result<usize> {
        let current = self.entries();
        let before = current.len();
        let kept: Vec<RecentProjectRecord> = current
            .into_iter()
            .filter(|e| self.resolve_entry_path(&e.path).is_some())
            .collect();
        let removed = before - kept.len();
        if removed > 0 {
            self.write_entries(&kept)?;
        }
        Ok(removed)
    }

    fn write_entries(&self, entries: &[RecentProjectRecord]) -> Result<()> {
        if let Some(parent) = self.index_file.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string(entries)?;
        fs::write(&self.index_file, json)?;
        Ok(())
    }
}

/// 自动保存目录中的项目文件信息。
#[derive(Debug, Clone, PartialEq)]
pub struct StoredProjectInfo {
    pub path: PathBuf,
    pub file_name: String,
    pub display_name: String,
    pub file_size: u64,
    pub last_modified_micros: i64,
    pub summary: Option<ProjectSummary>,
}

/// 自动保存按阈值清理的结果报告。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoSaveCleanupReport {
    pub deleted_paths: Vec<PathBuf>,
    pub freed_bytes: u64,
    pub remaining_bytes: u64,
}

/// 项目存储与自动保存管理器。
#[derive(Debug, Clone)]
pub struct ProjectStore {
    project_root: PathBuf,
    autosave_dir: PathBuf,
    recent_index: RecentProjectsIndex,
}

impl ProjectStore {
    /// 使用指定根目录初始化 `ProjectStore`（会自动创建目录与 `autosaves/`，并迁移历史根目录 `.rin`）。
    pub fn new(project_root: impl AsRef<Path>) -> Result<Self> {
        let project_root = project_root.as_ref().to_path_buf();
        let autosave_dir = project_root.join(AUTOSAVE_FOLDER_NAME);
        #[cfg(not(target_family = "wasm"))]
        {
            fs::create_dir_all(&project_root)?;
            fs::create_dir_all(&autosave_dir)?;
        }
        let recent_index = RecentProjectsIndex::new(&project_root);
        let store = Self {
            project_root,
            autosave_dir,
            recent_index,
        };
        #[cfg(not(target_family = "wasm"))]
        store.migrate_legacy_autosaves();
        Ok(store)
    }

    /// 使用默认系统文档目录 `<Documents>/MisaRin` 初始化。
    pub fn default_location() -> Result<Self> {
        #[cfg(not(target_family = "wasm"))]
        let base = dirs::document_dir()
            .or_else(dirs::data_local_dir)
            .ok_or_else(|| FormatError::NotFound("无法定位系统文档目录".into()))?;
        #[cfg(target_family = "wasm")]
        let base = PathBuf::from(".");
        Self::new(base.join(APP_FOLDER_NAME))
    }

    pub fn project_root(&self) -> &Path {
        &self.project_root
    }

    pub fn autosave_dir(&self) -> &Path {
        &self.autosave_dir
    }

    pub fn recent_index(&self) -> &RecentProjectsIndex {
        &self.recent_index
    }

    /// 将旧版本项目根目录（例如 iOS 早期版本写入 `Library/Application Support/.../projects`）
    /// 中的 `.rin` 工程与最近打开时间无损迁移到当前 `project_root`。
    #[cfg(not(target_family = "wasm"))]
    pub fn migrate_legacy_root(&self, legacy_root: impl AsRef<Path>) {
        let legacy_root = legacy_root.as_ref();
        if !legacy_root.exists() || paths_equivalent(legacy_root, &self.project_root) {
            return;
        }
        let _ = fs::create_dir_all(&self.autosave_dir);

        // 先读取旧索引中的最后打开时间（按文件名索引，迁移后保留原时间戳）
        let legacy_index = RecentProjectsIndex::new(legacy_root);
        let mut legacy_times_by_name: std::collections::HashMap<String, DateTime<Utc>> =
            std::collections::HashMap::new();
        for rec in legacy_index.entries() {
            if let Some(file_name) = Path::new(&rec.path).file_name().and_then(|n| n.to_str()) {
                legacy_times_by_name
                    .entry(file_name.to_string())
                    .and_modify(|t| {
                        if rec.last_opened > *t {
                            *t = rec.last_opened;
                        }
                    })
                    .or_insert(rec.last_opened);
            }
        }

        let source_dirs = [
            legacy_root.join(AUTOSAVE_FOLDER_NAME),
            legacy_root.to_path_buf(),
        ];
        for dir in source_dirs {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let src = entry.path();
                if !src.is_file() || !is_rin_file(&src) {
                    continue;
                }
                let Some(file_name) = src.file_name() else {
                    continue;
                };
                let dest = self.autosave_dir.join(file_name);
                if dest.exists() {
                    continue;
                }
                if fs::rename(&src, &dest).is_err() {
                    if fs::copy(&src, &dest).is_ok() {
                        let _ = fs::remove_file(&src);
                    } else {
                        continue;
                    }
                }
                let opened_at = file_name
                    .to_str()
                    .and_then(|n| legacy_times_by_name.get(n).copied())
                    .or_else(|| file_modified_utc(&dest))
                    .unwrap_or_else(Utc::now);
                if let Some(dest_str) = dest.to_str() {
                    let _ = self.recent_index.touch_at(dest_str, opened_at);
                }
            }
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn migrate_legacy_autosaves(&self) {
        let Ok(entries) = fs::read_dir(&self.project_root) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || !is_rin_file(&path) {
                continue;
            }
            let Some(file_name) = path.file_name() else {
                continue;
            };
            let dest = self.autosave_dir.join(file_name);
            if path == dest {
                continue;
            }
            if fs::rename(&path, &dest).is_err() {
                if fs::copy(&path, &dest).is_ok() {
                    let _ = fs::remove_file(&path);
                } else {
                    continue;
                }
            }
            if let Some(dest_str) = dest.to_str() {
                let _ = self.recent_index.touch(dest_str);
            }
        }
    }

    /// 保存文档到自动保存目录（更新 `path`、`updated_at_micros` 与最近项目索引）。
    pub fn save_document(&self, document: &ProjectDocument) -> Result<ProjectDocument> {
        fs::create_dir_all(&self.autosave_dir)?;
        let target_path = self.resolve_autosave_target_path(document);
        self.save_document_as(document, &target_path)
    }

    fn resolve_autosave_target_path(&self, document: &ProjectDocument) -> PathBuf {
        if let Some(existing_raw) = document.path.as_deref() {
            let existing = Path::new(existing_raw);
            if let Some(file_name) = existing.file_name().and_then(|n| n.to_str()) {
                let candidate = self.autosave_dir.join(file_name);
                // 若文档本身就位于 `autosaves/` 内，直接原位更新避免产生重复副本。
                if paths_equivalent(&candidate, existing) {
                    return candidate;
                }
                let raw_stem = Path::new(file_name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                let base_stem = suggest_document_stem(
                    &document.name,
                    Some(raw_stem),
                    effective_doc_timestamp_micros(document),
                );
                return self.unique_autosave_path(&document.id, &base_stem);
            }
        }
        let base_stem = build_rin_stem(document);
        self.unique_autosave_path(&document.id, &base_stem)
    }

    fn unique_autosave_path(&self, doc_id: &str, base_stem: &str) -> PathBuf {
        let mut seq: usize = 1;
        loop {
            let file_name = if seq == 1 {
                format!("{base_stem}.rin")
            } else {
                format!("{base_stem}_{seq}.rin")
            };
            let candidate = self.autosave_dir.join(&file_name);
            if !candidate.exists() {
                return candidate;
            }
            if existing_rin_belongs_to_doc(&candidate, doc_id) {
                return candidate;
            }
            seq += 1;
        }
    }

    /// 另存文档到指定绝对路径，并更新最近项目索引。
    pub fn save_document_as(
        &self,
        document: &ProjectDocument,
        path: impl AsRef<Path>,
    ) -> Result<ProjectDocument> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut resolved = document.clone();
        resolved.path = Some(path.to_string_lossy().into_owned());
        resolved.updated_at_micros = rin::now_micros();

        let bytes = rin::encode(&resolved)?;
        fs::write(path, bytes)?;
        let _ = self.recent_index.touch(&path.to_string_lossy());
        Ok(resolved)
    }

    /// 从磁盘读取 `.rin` 工程，并刷新最近项目索引。
    pub fn load_document(&self, path: impl AsRef<Path>) -> Result<ProjectDocument> {
        let path = path.as_ref();
        let bytes = fs::read(path)?;
        let path_str = path.to_string_lossy().into_owned();
        let doc = rin::decode(&bytes, Some(path_str.clone()))?;
        let _ = self.recent_index.touch(&path_str);
        Ok(doc)
    }

    /// 列出所有有效最近项目摘要（自动重定位 iOS/iPadOS 沙盒容器变化后的路径、
    /// 清理真正不存在的失效条目，并自动回填 `autosaves/` 及项目根目录中尚未入索引的 `.rin` 工程，
    /// 按最近打开/修改时间倒序）。
    pub fn list_recent_projects(&self) -> Result<Vec<ProjectSummary>> {
        let original_records = self.recent_index.entries();
        let mut records = original_records.clone();
        records.sort_by(|a, b| b.last_opened.cmp(&a.last_opened));

        let mut summaries = Vec::new();
        let mut updated_records: Vec<RecentProjectRecord> = Vec::new();
        let mut seen_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut index_changed = false;

        for rec in records {
            let Some(resolved_path) = self.recent_index.resolve_entry_path(&rec.path) else {
                index_changed = true;
                continue;
            };
            let abs_str = resolved_path.to_string_lossy().into_owned();
            let norm_key = self.recent_index.normalize_for_storage(&abs_str);
            if !seen_keys.insert(norm_key.clone()) {
                index_changed = true;
                continue;
            }
            if rec.path != norm_key {
                index_changed = true;
            }
            if let Ok(bytes) = fs::read(&resolved_path) {
                let last_opened_micros = rec.last_opened.timestamp_micros();
                if let Ok(summary) = rin::decode_summary(&bytes, &abs_str, Some(last_opened_micros))
                {
                    summaries.push(summary);
                    updated_records.push(RecentProjectRecord {
                        path: norm_key,
                        last_opened: rec.last_opened,
                    });
                    continue;
                }
            }
            // 保留无法临时解码但仍存在的有效记录或丢弃损坏项：此处若文件存在但解码失败不强删用户记录
            updated_records.push(RecentProjectRecord {
                path: norm_key,
                last_opened: rec.last_opened,
            });
        }

        // 回填磁盘上已存在但尚未进入 `recent_projects.json` 的 `.rin` 工程
        // （例如此前因 iOS 沙盒容器 UUID 轮换被误清空的自动保存工程，或通过系统「文件」App 放入的 `.rin`）
        let scan_dirs = [self.autosave_dir.as_path(), self.project_root.as_path()];
        for dir in scan_dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() || !is_rin_file(&path) {
                    continue;
                }
                let abs_str = path.to_string_lossy().into_owned();
                let norm_key = self.recent_index.normalize_for_storage(&abs_str);
                if !seen_keys.insert(norm_key.clone()) {
                    continue;
                }
                let Ok(bytes) = fs::read(&path) else {
                    continue;
                };
                let modified_utc = file_modified_utc(&path).unwrap_or_else(Utc::now);
                let modified_micros = modified_utc.timestamp_micros();
                if let Ok(summary) = rin::decode_summary(&bytes, &abs_str, Some(modified_micros)) {
                    summaries.push(summary);
                    updated_records.push(RecentProjectRecord {
                        path: norm_key,
                        last_opened: modified_utc,
                    });
                    index_changed = true;
                }
            }
        }

        summaries.sort_by(|a, b| b.updated_at_micros.cmp(&a.updated_at_micros));
        updated_records.sort_by(|a, b| b.last_opened.cmp(&a.last_opened));

        if index_changed || updated_records != original_records {
            let _ = self.recent_index.write_entries(&updated_records);
        }

        Ok(summaries)
    }

    /// 列出自动保存目录中的所有 `.rin` 项目信息与摘要（按最后修改时间倒序）。
    pub fn list_stored_projects(&self) -> Result<Vec<StoredProjectInfo>> {
        if !self.autosave_dir.exists() {
            return Ok(Vec::new());
        }
        let mut items = Vec::new();
        for entry in fs::read_dir(&self.autosave_dir)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() || !is_rin_file(&path) {
                continue;
            }
            let meta = entry.metadata()?;
            let file_size = meta.len();
            let last_modified_micros = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_micros() as i64)
                .unwrap_or(0);
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("project.rin")
                .to_string();

            let mut display_name = file_name.clone();
            let mut summary = None;
            if let Ok(bytes) = fs::read(&path) {
                if let Ok(s) = rin::decode_summary(
                    &bytes,
                    path.to_string_lossy().into_owned(),
                    Some(last_modified_micros),
                ) {
                    display_name = s.name.clone();
                    summary = Some(s);
                }
            }
            items.push(StoredProjectInfo {
                path,
                file_name,
                display_name,
                file_size,
                last_modified_micros,
                summary,
            });
        }
        items.sort_by(|a, b| b.last_modified_micros.cmp(&a.last_modified_micros));
        Ok(items)
    }

    /// 统计自动保存目录中所有 `.rin` 文件总大小（字节）。
    pub fn autosave_directory_size_bytes(&self) -> u64 {
        let Ok(entries) = fs::read_dir(&self.autosave_dir) else {
            return 0;
        };
        let mut total = 0u64;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || !is_rin_file(&path) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
        total
    }

    /// 删除单个项目文件并同步从最近项目索引移除。
    pub fn delete_project(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if path.exists() {
            fs::remove_file(path)?;
        }
        let _ = self.recent_index.remove(&path.to_string_lossy());
        Ok(())
    }

    /// 批量删除多个项目文件并清理最近项目索引，返回成功删除的数量。
    pub fn delete_projects<P: AsRef<Path>>(&self, paths: &[P]) -> Result<usize> {
        let mut deleted = 0usize;
        for path in paths {
            let p = path.as_ref();
            if p.exists() {
                fs::remove_file(p)?;
                deleted += 1;
            }
            let _ = self.recent_index.remove(&p.to_string_lossy());
        }
        Ok(deleted)
    }

    /// 清空自动保存目录中的所有 `.rin` 项目，返回删除数量。
    pub fn delete_all_autosaved_projects(&self) -> Result<usize> {
        let stored = self.list_stored_projects()?;
        let paths: Vec<PathBuf> = stored.into_iter().map(|s| s.path).collect();
        self.delete_projects(&paths)
    }

    /// 按 MB 阈值（100–5000 MB，0 表示禁用清理）自动清理最旧的自动保存文件。
    pub fn cleanup_autosaves_by_threshold_mb(
        &self,
        threshold_mb: u32,
        protected_paths: &[&Path],
    ) -> Result<AutoSaveCleanupReport> {
        if threshold_mb == 0 {
            let remaining = self.autosave_directory_size_bytes();
            return Ok(AutoSaveCleanupReport {
                deleted_paths: Vec::new(),
                freed_bytes: 0,
                remaining_bytes: remaining,
            });
        }
        let clamped_mb = threshold_mb.clamp(
            MIN_AUTOSAVE_CLEANUP_THRESHOLD_MB,
            MAX_AUTOSAVE_CLEANUP_THRESHOLD_MB,
        );
        let threshold_bytes = (clamped_mb as u64) * 1024 * 1024;
        self.cleanup_autosaves_by_threshold_bytes(threshold_bytes, protected_paths)
    }

    /// 按字节阈值从最旧自动保存开始清理，直至总占用不超过阈值（同时跳过 `protected_paths`）。
    pub fn cleanup_autosaves_by_threshold_bytes(
        &self,
        threshold_bytes: u64,
        protected_paths: &[&Path],
    ) -> Result<AutoSaveCleanupReport> {
        let mut stored = self.list_stored_projects()?;
        let mut total_bytes: u64 = stored.iter().map(|s| s.file_size).sum();
        if total_bytes <= threshold_bytes {
            return Ok(AutoSaveCleanupReport {
                deleted_paths: Vec::new(),
                freed_bytes: 0,
                remaining_bytes: total_bytes,
            });
        }

        // 按修改时间升序（最旧在前）清理
        stored.sort_by_key(|s| (s.last_modified_micros, s.file_name.clone()));

        let mut deleted_paths = Vec::new();
        let mut freed_bytes = 0u64;

        for item in stored {
            if total_bytes <= threshold_bytes {
                break;
            }
            if protected_paths.iter().any(|p| *p == item.path.as_path()) {
                continue;
            }
            if self.delete_project(&item.path).is_ok() {
                total_bytes = total_bytes.saturating_sub(item.file_size);
                freed_bytes = freed_bytes.saturating_add(item.file_size);
                deleted_paths.push(item.path);
            }
        }

        Ok(AutoSaveCleanupReport {
            deleted_paths,
            freed_bytes,
            remaining_bytes: total_bytes,
        })
    }
}

fn is_rin_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("rin"))
        .unwrap_or(false)
}

fn file_modified_utc(path: &Path) -> Option<DateTime<Utc>> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(DateTime::<Utc>::from(modified))
}

fn normalize_relative_separators(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn strip_private_prefix(path: &Path) -> PathBuf {
    if let Ok(stripped) = path.strip_prefix("/private") {
        PathBuf::from("/").join(stripped)
    } else {
        path.to_path_buf()
    }
}

fn paths_equivalent(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if strip_private_prefix(a) == strip_private_prefix(b) {
        return true;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn strip_root_prefix(path: &Path, root: &Path) -> Option<PathBuf> {
    if let Ok(rel) = path.strip_prefix(root) {
        return Some(rel.to_path_buf());
    }
    let pa = strip_private_prefix(path);
    let pr = strip_private_prefix(root);
    if let Ok(rel) = pa.strip_prefix(&pr) {
        return Some(rel.to_path_buf());
    }
    if let (Ok(cp), Ok(cr)) = (fs::canonicalize(path), fs::canonicalize(root)) {
        if let Ok(rel) = cp.strip_prefix(&cr) {
            return Some(rel.to_path_buf());
        }
    }
    None
}

/// 从 iOS/iPadOS 应用数据容器路径中提取 UUID 之后的相对尾路径：
/// `/private/var/mobile/Containers/Data/Application/<UUID>/<tail>` -> `<tail>`
fn extract_app_container_tail(raw: &str) -> Option<PathBuf> {
    const MARKER: &str = "/Containers/Data/Application/";
    let idx = raw.find(MARKER)?;
    let after_marker = &raw[idx + MARKER.len()..];
    let slash = after_marker.find('/')?;
    let tail = &after_marker[slash + 1..];
    if tail.is_empty() {
        None
    } else {
        Some(PathBuf::from(tail))
    }
}

/// 定位当前运行环境的 iOS/iPadOS 应用数据容器根目录。
fn current_app_container_root(project_root: &Path) -> Option<PathBuf> {
    const MARKER: &str = "/Containers/Data/Application/";
    let root_str = project_root.to_string_lossy();
    if let Some(idx) = root_str.find(MARKER) {
        let after_marker = &root_str[idx + MARKER.len()..];
        let uuid_end = after_marker.find('/').unwrap_or(after_marker.len());
        let prefix = &root_str[..idx + MARKER.len() + uuid_end];
        return Some(PathBuf::from(prefix));
    }
    #[cfg(target_os = "ios")]
    if let Some(home) = std::env::var_os("HOME") {
        return Some(PathBuf::from(home));
    }
    None
}

/// 从路径中提取指定目录段（例如 `autosaves`、`Projects`）之后的相对子路径。
fn extract_subpath_after_segment(raw: &str, segment: &str) -> Option<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let needle = format!("/{segment}/");
    let idx = normalized.rfind(&needle)?;
    let tail = &normalized[idx + needle.len()..];
    if tail.is_empty() {
        None
    } else {
        Some(PathBuf::from(tail))
    }
}

const MAX_FILE_STEM_CHARS: usize = 80;

const DEFAULT_UNTITLED_PREFIXES: &[&str] = &[
    "未命名画布",
    "未命名畫布",
    "未命名",
    "untitled canvas",
    "untitled",
    "名称未設定キャンバス",
    "名称未設定",
    "제목 없는 캔버스",
    "제목 없음",
    "剪贴板画布",
    "剪貼簿畫布",
    "clipboard canvas",
    "クリップボードキャンバス",
    "클립보드 캔버스",
    "导入图像",
    "匯入影像",
    "imported image",
    "読み込み画像",
    "가져온 이미지",
    "psd 项目",
    "sai2 项目",
    "svg 图像",
];

const WINDOWS_RESERVED_STEMS: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// 清理文件名主干（不含扩展名）：保留中/日/韩等 UTF-8 原文字符，仅过滤系统非法字符、控制字符、
/// 首尾空白与点号，并规避 Windows 保留设备名及过长路径。
pub fn sanitize_file_stem(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    let mut prev_replaced_underscore = false;

    for ch in raw.chars() {
        if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            if !prev_replaced_underscore && !out.ends_with('_') {
                out.push('_');
            }
            prev_replaced_underscore = true;
            prev_space = false;
        } else if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
            prev_replaced_underscore = false;
        } else {
            out.push(ch);
            prev_space = false;
            prev_replaced_underscore = false;
        }
    }

    let mut trimmed = out.trim().trim_matches('.').trim().to_string();
    if trimmed.chars().count() > MAX_FILE_STEM_CHARS {
        trimmed = trimmed
            .chars()
            .take(MAX_FILE_STEM_CHARS)
            .collect::<String>()
            .trim()
            .trim_end_matches(['.', '_'])
            .trim()
            .to_string();
    }
    if trimmed.is_empty() || trimmed.chars().all(|c| c == '_') {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    if WINDOWS_RESERVED_STEMS.contains(&lower.as_str()) {
        trimmed.push_str("_file");
    }
    trimmed
}

/// 去除尾部 `.rin` 扩展名（不区分大小写，UTF-8 安全）。
fn strip_rin_extension(raw: &str) -> &str {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() > 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".rin") {
        &trimmed[..bytes.len() - 4]
    } else {
        trimmed
    }
}

/// 判断文档标题是否为系统自动生成的默认未改名标题（覆盖 5 语未命名画布、剪贴板画布与通用导入占位名）。
pub fn is_default_untitled_title(title: &str) -> bool {
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("project") {
        return true;
    }
    let lower = trimmed.to_lowercase();
    for prefix in DEFAULT_UNTITLED_PREFIXES {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let tail = rest.trim();
            if tail.is_empty()
                || tail
                    .chars()
                    .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '_' | '-' | '#'))
            {
                return true;
            }
        }
    }
    false
}

/// 判断文件名主干是否为旧版 `build_rin_file_name` 生成的十六进制 ID 乱码名
/// （形如 `648b7c12a9e04-71f3a2c9__1`、`648b7c12a9e04-71f3a2c9__`、`648b7c12a9e04-71f3a2c9_project`）。
pub fn is_legacy_gibberish_rin_stem(stem: &str) -> bool {
    let trimmed = strip_rin_extension(stem).trim();
    if trimmed.is_empty() {
        return false;
    }
    let id_part = trimmed.split('_').next().unwrap_or(trimmed);
    let mut dash_parts = id_part.split('-');
    let Some(hex_ts) = dash_parts.next() else {
        return false;
    };
    let Some(hex_mix) = dash_parts.next() else {
        return false;
    };
    if dash_parts.next().is_some() {
        return false;
    }
    (10..=20).contains(&hex_ts.len())
        && hex_ts.chars().all(|c| c.is_ascii_hexdigit())
        && (1..=8).contains(&hex_mix.len())
        && hex_mix.chars().all(|c| c.is_ascii_hexdigit())
}

/// 紧凑化默认未命名标题中 CJK 文字与末尾序号之间的多余空格（例如 `未命名画布 1` -> `未命名画布1`），
/// 同时保留英文词间空格（如 `Untitled Canvas 1`）。
fn compact_default_untitled_stem(sanitized: &str) -> String {
    let chars: Vec<char> = sanitized.chars().collect();
    let mut out = String::with_capacity(sanitized.len());
    for (idx, &ch) in chars.iter().enumerate() {
        if ch == ' '
            && idx > 0
            && idx + 1 < chars.len()
            && !chars[idx - 1].is_ascii()
            && chars[idx + 1].is_ascii_digit()
        {
            continue;
        }
        out.push(ch);
    }
    out
}

/// 将微秒时间戳格式化为本地时间的 `YYYYMMDD_HHMM`（WASM 端使用 UTC）。
pub fn format_timestamp_yyyymmdd_hhmm(timestamp_micros: i64) -> String {
    let utc = if timestamp_micros > 0 {
        DateTime::<Utc>::from_timestamp_micros(timestamp_micros).unwrap_or_else(Utc::now)
    } else {
        Utc::now()
    };
    #[cfg(not(target_family = "wasm"))]
    {
        utc.with_timezone(&chrono::Local)
            .format("%Y%m%d_%H%M")
            .to_string()
    }
    #[cfg(target_family = "wasm")]
    {
        utc.format("%Y%m%d_%H%M").to_string()
    }
}

fn effective_doc_timestamp_micros(document: &ProjectDocument) -> i64 {
    if document.created_at_micros > 0 {
        document.created_at_micros
    } else if document.updated_at_micros > 0 {
        document.updated_at_micros
    } else {
        rin::now_micros()
    }
}

/// 计算文档的统一建议文件名主干（不含扩展名）：
/// 1. 若已有可读路径文件名且不是旧版十六进制乱码或硬编码 `project`，优先沿用该文件名主干；
/// 2. 否则若用户已自定义文档标题（或源自导入文件），直接保留清理后的原语言标题；
/// 3. 否则（默认未命名画布 / 空标题 / 旧乱码工程）生成 `{紧凑标题}_{YYYYMMDD_HHMM}`。
pub fn suggest_document_stem(
    title: &str,
    existing_file_stem: Option<&str>,
    created_at_micros: i64,
) -> String {
    if let Some(raw_existing) = existing_file_stem {
        let stripped = strip_rin_extension(raw_existing);
        let cleaned = sanitize_file_stem(stripped);
        if !cleaned.is_empty()
            && !is_legacy_gibberish_rin_stem(&cleaned)
            && !cleaned.eq_ignore_ascii_case("project")
        {
            return cleaned;
        }
    }

    let cleaned_title = sanitize_file_stem(strip_rin_extension(title));
    if !cleaned_title.is_empty() && !is_default_untitled_title(&cleaned_title) {
        return cleaned_title;
    }

    let base = if cleaned_title.is_empty() || cleaned_title.eq_ignore_ascii_case("project") {
        "MisaRin".to_string()
    } else {
        compact_default_untitled_stem(&cleaned_title)
    };
    let stamp = format_timestamp_yyyymmdd_hhmm(created_at_micros);
    format!("{base}_{stamp}")
}

/// 生成带指定扩展名的文档建议文件名（例如 `角色草稿.rin` / `未命名画布1_20261229_0804.png`）。
pub fn suggest_document_file_name(
    title: &str,
    existing_file_stem: Option<&str>,
    created_at_micros: i64,
    ext: &str,
) -> String {
    let stem = suggest_document_stem(title, existing_file_stem, created_at_micros);
    let clean_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if clean_ext.is_empty() {
        stem
    } else {
        format!("{stem}.{clean_ext}")
    }
}

fn build_rin_stem(document: &ProjectDocument) -> String {
    suggest_document_stem(
        &document.name,
        None,
        effective_doc_timestamp_micros(document),
    )
}

fn existing_rin_belongs_to_doc(path: &Path, doc_id: &str) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let path_str = path.to_string_lossy().into_owned();
    rin::decode_summary(&bytes, path_str, None)
        .map(|s| s.id == doc_id)
        .unwrap_or(false)
}
