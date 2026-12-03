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

use crate::rin::{self, ProjectDocument, ProjectSummary};
#[cfg(not(target_family = "wasm"))]
use crate::FormatError;
use crate::Result;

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
    index_file: PathBuf,
}

impl RecentProjectsIndex {
    pub fn new(project_root: impl AsRef<Path>) -> Self {
        Self {
            index_file: project_root.as_ref().join(RECENT_INDEX_FILE_NAME),
        }
    }

    pub fn index_file_path(&self) -> &Path {
        &self.index_file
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
        let now = Utc::now();
        let mut entries = self.entries();
        let mut found = false;
        for entry in &mut entries {
            if entry.path == project_path {
                entry.last_opened = now;
                found = true;
            }
        }
        if !found {
            entries.push(RecentProjectRecord {
                path: project_path.to_string(),
                last_opened: now,
            });
        }
        entries.sort_by(|a, b| b.last_opened.cmp(&a.last_opened));
        self.write_entries(&entries)
    }

    /// 移除指定路径记录。
    pub fn remove(&self, project_path: &str) -> Result<()> {
        let filtered: Vec<RecentProjectRecord> = self
            .entries()
            .into_iter()
            .filter(|e| e.path != project_path)
            .collect();
        self.write_entries(&filtered)
    }

    /// 清理所有磁盘上已不存在的失效条目，返回被清理的条数。
    pub fn prune_missing(&self) -> Result<usize> {
        let current = self.entries();
        let before = current.len();
        let kept: Vec<RecentProjectRecord> = current
            .into_iter()
            .filter(|e| Path::new(&e.path).exists())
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
        let file_name = match document.path.as_deref() {
            Some(p) => Path::new(p)
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| build_rin_file_name(document)),
            None => build_rin_file_name(document),
        };
        let target_path = self.autosave_dir.join(file_name);
        self.save_document_as(document, &target_path)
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

    /// 列出所有有效最近项目摘要（自动清理不存在的失效条目，按最近打开时间倒序）。
    pub fn list_recent_projects(&self) -> Result<Vec<ProjectSummary>> {
        let mut records = self.recent_index.entries();
        records.sort_by(|a, b| b.last_opened.cmp(&a.last_opened));

        let mut summaries = Vec::new();
        let mut missing_paths = Vec::new();

        for rec in records {
            let path = Path::new(&rec.path);
            if !path.is_file() {
                missing_paths.push(rec.path);
                continue;
            }
            if let Ok(bytes) = fs::read(path) {
                let last_opened_micros = rec.last_opened.timestamp_micros();
                if let Ok(summary) =
                    rin::decode_summary(&bytes, &rec.path, Some(last_opened_micros))
                {
                    summaries.push(summary);
                }
            }
        }

        for missing in missing_paths {
            let _ = self.recent_index.remove(&missing);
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

fn build_rin_file_name(document: &ProjectDocument) -> String {
    let mut sanitized = String::new();
    let mut prev_underscore = false;
    for ch in document.name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            if ch == '_' {
                if !prev_underscore {
                    sanitized.push('_');
                    prev_underscore = true;
                }
            } else {
                sanitized.push(ch);
                prev_underscore = false;
            }
        } else if !prev_underscore {
            sanitized.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = sanitized.trim();
    let name_part = if trimmed.is_empty() {
        "project"
    } else {
        trimmed
    };
    format!("{}_{}.rin", document.id, name_part)
}
