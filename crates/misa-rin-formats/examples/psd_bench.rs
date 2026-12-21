//! 自动化 PSD 解析与自渲染跑分基准工具。
//!
//! 特点：
//! - 零新增依赖，复用 `misa-rin-formats` 已有依赖（`serde`、`serde_json`、`image`、`rayon`、`chrono`）；
//! - 严格自渲染（`import_psd_bytes` -> `composite_layers_argb`），不使用 PSD 内嵌合成预览图；
//! - 支持预乘 RGBA / 白底合成对比、Round-Trip 往返自检、错误与 Panic 聚类、Top 20 三联对比图导出。

#[cfg(target_family = "wasm")]
fn main() {}

#[cfg(not(target_family = "wasm"))]
fn main() {
    if let Err(err) = native::run() {
        eprintln!("[psd_bench] 错误: {err}");
        std::process::exit(1);
    }
}

#[cfg(not(target_family = "wasm"))]
mod native {
    use std::any::Any;
    use std::collections::BTreeMap;
    use std::fs;
    use std::panic::{self, AssertUnwindSafe};
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    use chrono::Utc;
    use image::imageops::{FilterType, resize};
    use image::{Rgba, RgbaImage};
    use misa_rin_formats::blend::{argb_to_rgba, composite_layers_argb};
    use misa_rin_formats::psd_export::{export_psd_bytes, import_psd_bytes};
    use rayon::prelude::*;
    use serde::{Deserialize, Deserializer, Serialize};

    fn default_manifest_path() -> PathBuf {
        if let Ok(path) = std::env::var("MISARIN_PSD_MANIFEST") {
            let trimmed = path.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            if !home.is_empty() {
                return PathBuf::from(home)
                    .join(".cache")
                    .join("misarin2-psd-corpus")
                    .join("manifest.json");
            }
        }
        PathBuf::from("manifest.json")
    }
    const DIFF_PIXEL_THRESHOLD: f64 = 8.0;
    const WITHIN_10PCT_RATIO_LIMIT: f64 = 0.10;
    const WITHIN_10PCT_MAE_LIMIT: f64 = 25.5;
    const EXACT_OR_NEAR_MAE_LIMIT: f64 = 1.5;
    const MAX_DIFF_EXPORTS: usize = 20;
    const MAX_DIFF_PANEL_EDGE: u32 = 1024;
    const TOP_N_WORST: usize = 25;

    #[derive(Debug, Clone)]
    struct CliConfig {
        manifest: PathBuf,
        out_json: Option<PathBuf>,
        out_md: Option<PathBuf>,
        diff_dir: Option<PathBuf>,
        export_rt_dir: Option<PathBuf>,
        bucket: Option<String>,
        ids: Option<Vec<String>>,
        roundtrip: bool,
    }

    impl CliConfig {
        fn parse() -> Result<Option<Self>, String> {
            let mut cfg = Self {
                manifest: default_manifest_path(),
                out_json: None,
                out_md: None,
                diff_dir: None,
                export_rt_dir: None,
                bucket: None,
                ids: None,
                roundtrip: true,
            };

            let args: Vec<String> = std::env::args().skip(1).collect();
            let mut i = 0;
            while i < args.len() {
                let arg = args[i].as_str();
                match arg {
                    "-h" | "--help" => {
                        print_usage();
                        return Ok(None);
                    }
                    "--manifest" => {
                        i += 1;
                        let val = args
                            .get(i)
                            .ok_or_else(|| "缺少 --manifest 参数值".to_string())?;
                        cfg.manifest = PathBuf::from(val);
                    }
                    "--out-json" => {
                        i += 1;
                        let val = args
                            .get(i)
                            .ok_or_else(|| "缺少 --out-json 参数值".to_string())?;
                        cfg.out_json = Some(PathBuf::from(val));
                    }
                    "--out-md" => {
                        i += 1;
                        let val = args
                            .get(i)
                            .ok_or_else(|| "缺少 --out-md 参数值".to_string())?;
                        cfg.out_md = Some(PathBuf::from(val));
                    }
                    "--diff-dir" => {
                        i += 1;
                        let val = args
                            .get(i)
                            .ok_or_else(|| "缺少 --diff-dir 参数值".to_string())?;
                        cfg.diff_dir = Some(PathBuf::from(val));
                    }
                    "--export-rt-dir" => {
                        i += 1;
                        let val = args
                            .get(i)
                            .ok_or_else(|| "缺少 --export-rt-dir 参数值".to_string())?;
                        cfg.export_rt_dir = Some(PathBuf::from(val));
                    }
                    "--bucket" => {
                        i += 1;
                        let val = args
                            .get(i)
                            .ok_or_else(|| "缺少 --bucket 参数值".to_string())?;
                        cfg.bucket = Some(val.clone());
                    }
                    "--ids" => {
                        i += 1;
                        let val = args.get(i).ok_or_else(|| "缺少 --ids 参数值".to_string())?;
                        let list: Vec<String> = val
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        cfg.ids = Some(list);
                    }
                    "--roundtrip" => {
                        if let Some(next) = args.get(i + 1) {
                            if next == "true" || next == "1" {
                                cfg.roundtrip = true;
                                i += 1;
                            } else if next == "false" || next == "0" {
                                cfg.roundtrip = false;
                                i += 1;
                            } else {
                                cfg.roundtrip = true;
                            }
                        } else {
                            cfg.roundtrip = true;
                        }
                    }
                    "--no-roundtrip" => {
                        cfg.roundtrip = false;
                    }
                    _ if arg.starts_with("--manifest=") => {
                        cfg.manifest = PathBuf::from(&arg["--manifest=".len()..]);
                    }
                    _ if arg.starts_with("--out-json=") => {
                        cfg.out_json = Some(PathBuf::from(&arg["--out-json=".len()..]));
                    }
                    _ if arg.starts_with("--out-md=") => {
                        cfg.out_md = Some(PathBuf::from(&arg["--out-md=".len()..]));
                    }
                    _ if arg.starts_with("--diff-dir=") => {
                        cfg.diff_dir = Some(PathBuf::from(&arg["--diff-dir=".len()..]));
                    }
                    _ if arg.starts_with("--export-rt-dir=") => {
                        cfg.export_rt_dir = Some(PathBuf::from(&arg["--export-rt-dir=".len()..]));
                    }
                    _ if arg.starts_with("--bucket=") => {
                        cfg.bucket = Some(arg["--bucket=".len()..].to_string());
                    }
                    _ if arg.starts_with("--ids=") => {
                        let list: Vec<String> = arg["--ids=".len()..]
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        cfg.ids = Some(list);
                    }
                    _ if arg.starts_with("--roundtrip=") => {
                        let v = &arg["--roundtrip=".len()..];
                        cfg.roundtrip = match v {
                            "true" | "1" | "yes" | "on" => true,
                            "false" | "0" | "no" | "off" => false,
                            _ => return Err(format!("无效的 --roundtrip 取值: {v}")),
                        };
                    }
                    other => {
                        return Err(format!("未知参数: {other}（使用 --help 查看用法）"));
                    }
                }
                i += 1;
            }

            Ok(Some(cfg))
        }
    }

    fn print_usage() {
        println!(
            "\
用法:
  cargo run --release -p misa-rin-formats --example psd_bench -- [选项]

选项:
  --manifest <path>       语料清单路径（默认读取 $MISARIN_PSD_MANIFEST 或 ~/.cache/misarin2-psd-corpus/manifest.json）
  --out-json <path>       输出完整结构化 JSON 跑分报告
  --out-md <path>         输出中文 Markdown 跑分报告
  --diff-dir <dir>        导出误差最大的前 {MAX_DIFF_EXPORTS} 个样本的 3 联对比图 (GT | MisaRin | DiffHeatmap)
  --export-rt-dir <dir>   导出每个样本的 Round-Trip PSD、首次渲染 PNG 与图层元数据 JSON（供第三方交叉验证）
  --bucket <name>         仅评测指定 bucket（例如 rgb8_core）
  --ids <id1,id2,...>     仅评测指定样本 ID 列表（逗号分隔）
  --roundtrip             开启 export -> import 往返自检（默认开启；支持 --roundtrip=false 或 --no-roundtrip）
  -h, --help              显示帮助信息"
        );
    }

    fn deserialize_string_or_number<'de, D>(deserializer: D) -> Result<String, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Option::<serde_json::Value>::deserialize(deserializer)?;
        Ok(match value {
            None | Some(serde_json::Value::Null) => String::new(),
            Some(serde_json::Value::String(s)) => s,
            Some(serde_json::Value::Number(n)) => n.to_string(),
            Some(other) => other.to_string(),
        })
    }

    fn deserialize_bool_or_null<'de, D>(deserializer: D) -> Result<bool, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or(false))
    }

    #[derive(Debug, Clone, Deserialize)]
    struct ManifestEntry {
        id: String,
        abs_path: String,
        #[serde(default)]
        ext: String,
        #[serde(default)]
        width: u32,
        #[serde(default)]
        height: u32,
        #[serde(default)]
        depth: u16,
        #[serde(default, deserialize_with = "deserialize_string_or_number")]
        color_mode: String,
        #[serde(default)]
        layer_count: usize,
        #[serde(default)]
        bucket: String,
        #[serde(default)]
        gt_png: Option<String>,
        #[serde(default)]
        gt_source: String,
        #[serde(default, deserialize_with = "deserialize_bool_or_null")]
        gt_has_transparency: bool,
        #[serde(default)]
        has_groups: bool,
        #[serde(default)]
        has_masks: bool,
        #[serde(default)]
        has_clipping: bool,
        #[serde(default)]
        has_adjustments: bool,
        #[serde(default)]
        has_fill_layers: bool,
        #[serde(default)]
        has_effects: bool,
        #[serde(default)]
        has_smart_objects: bool,
        #[serde(default)]
        has_text: bool,
        #[serde(default)]
        has_zip_compression: bool,
    }

    impl ManifestEntry {
        fn resolved_ext(&self) -> String {
            let trimmed = self.ext.trim().trim_start_matches('.');
            if !trimmed.is_empty() {
                return trimmed.to_ascii_lowercase();
            }
            Path::new(&self.abs_path)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
        }

        fn feature_tags(&self) -> Vec<String> {
            let mut tags = Vec::new();
            if self.has_groups {
                tags.push("groups".to_string());
            }
            if self.has_masks {
                tags.push("masks".to_string());
            }
            if self.has_clipping {
                tags.push("clipping".to_string());
            }
            if self.has_adjustments {
                tags.push("adjustments".to_string());
            }
            if self.has_fill_layers {
                tags.push("fill_layers".to_string());
            }
            if self.has_effects {
                tags.push("effects".to_string());
            }
            if self.has_smart_objects {
                tags.push("smart_objects".to_string());
            }
            if self.has_text {
                tags.push("text".to_string());
            }
            if self.has_zip_compression {
                tags.push("zip".to_string());
            }
            tags
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "lowercase")]
    enum OpenStatus {
        Ok,
        Err,
        Panic,
    }

    impl OpenStatus {
        fn as_str(self) -> &'static str {
            match self {
                Self::Ok => "ok",
                Self::Err => "err",
                Self::Panic => "panic",
            }
        }
    }

    #[derive(Debug, Clone, Serialize)]
    struct PixelMetrics {
        mae: f64,
        rmse: f64,
        psnr: f64,
        diff_pixel_ratio: f64,
        match_score: f64,
        within_10pct: bool,
        exact_or_near: bool,
    }

    #[derive(Debug, Clone, Serialize)]
    struct SampleResult {
        id: String,
        abs_path: String,
        ext: String,
        bucket: String,
        width: u32,
        height: u32,
        depth: u16,
        color_mode: String,
        layer_count: usize,
        imported_width: Option<u32>,
        imported_height: Option<u32>,
        imported_layer_count: Option<usize>,
        gt_png: Option<String>,
        gt_source: String,
        gt_has_transparency: bool,
        feature_tags: Vec<String>,
        status: OpenStatus,
        error: Option<String>,
        gt_evaluated: bool,
        gt_error: Option<String>,
        mae: Option<f64>,
        rmse: Option<f64>,
        psnr: Option<f64>,
        diff_pixel_ratio: Option<f64>,
        match_score: Option<f64>,
        within_10pct: Option<bool>,
        exact_or_near: Option<bool>,
        rt_ok: Option<bool>,
        rt_mae: Option<f64>,
        rt_exact: Option<bool>,
        rt_error: Option<String>,
        elapsed_ms: u64,
    }

    #[derive(Debug, Clone, Serialize)]
    struct GroupSummary {
        name: String,
        total: usize,
        open_ok: usize,
        open_ok_rate: f64,
        err_count: usize,
        panic_count: usize,
        gt_total: usize,
        gt_evaluated: usize,
        avg_match_score: Option<f64>,
        median_match_score: Option<f64>,
        avg_mae: Option<f64>,
        within_10pct_count: usize,
        within_10pct_rate_of_eval: f64,
        within_10pct_rate_of_gt_total: f64,
        exact_or_near_count: usize,
        exact_or_near_rate_of_eval: f64,
        rt_attempted: usize,
        rt_ok: usize,
        rt_ok_rate: f64,
        rt_exact_count: usize,
        rt_avg_mae: Option<f64>,
    }

    #[derive(Debug, Clone, Serialize)]
    struct ErrorCluster {
        key: String,
        kind: String,
        count: usize,
        buckets: BTreeMap<String, usize>,
        sample_ids: Vec<String>,
        example_message: String,
    }

    #[derive(Debug, Clone, Serialize)]
    struct TopSampleRow {
        id: String,
        bucket: String,
        ext: String,
        dimensions: String,
        depth: u16,
        color_mode: String,
        layer_count: usize,
        status: OpenStatus,
        mae: Option<f64>,
        match_score: Option<f64>,
        diff_pixel_ratio: Option<f64>,
        psnr: Option<f64>,
        rt_mae: Option<f64>,
        feature_tags: Vec<String>,
        error: Option<String>,
    }

    #[derive(Debug, Clone, Serialize)]
    struct DiffExportEntry {
        rank: usize,
        id: String,
        bucket: String,
        mae: f64,
        match_score: f64,
        diff_png: String,
    }

    #[derive(Debug, Clone, Serialize)]
    struct SummarySection {
        all: GroupSummary,
        all_psd: GroupSummary,
        by_bucket: Vec<GroupSummary>,
        by_feature: Vec<GroupSummary>,
    }

    #[derive(Debug, Clone, Serialize)]
    struct BenchReport {
        generated_at_utc: String,
        manifest_path: String,
        bucket_filter: Option<String>,
        roundtrip_enabled: bool,
        elapsed_ms: u64,
        summary: SummarySection,
        error_clusters: Vec<ErrorCluster>,
        rgb8_core_top25_mae: Vec<TopSampleRow>,
        rgb8_core_failures: Vec<TopSampleRow>,
        all_top25_mae: Vec<TopSampleRow>,
        all_top25_failures: Vec<TopSampleRow>,
        diff_exports: Vec<DiffExportEntry>,
        samples: Vec<SampleResult>,
    }

    pub fn run() -> Result<(), String> {
        let Some(cfg) = CliConfig::parse()? else {
            return Ok(());
        };

        let start = Instant::now();
        let manifest_dir = cfg
            .manifest
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();

        let mut entries = load_manifest(&cfg.manifest)?;
        if let Some(bucket_filter) = &cfg.bucket {
            entries.retain(|e| e.bucket == *bucket_filter);
        }
        if let Some(id_filter) = &cfg.ids {
            entries.retain(|e| id_filter.iter().any(|id| id == &e.id));
        }
        entries.sort_by(|a, b| a.id.cmp(&b.id));

        if let Some(export_dir) = &cfg.export_rt_dir {
            fs::create_dir_all(export_dir)
                .map_err(|e| format!("无法创建 --export-rt-dir ({}): {e}", export_dir.display()))?;
        }

        eprintln!(
            "[psd_bench] 已加载 {} 条语料（manifest: {}，roundtrip: {}）",
            entries.len(),
            cfg.manifest.display(),
            if cfg.roundtrip { "开启" } else { "关闭" }
        );

        // 抑制并发 catch_unwind 期间的默认 stderr panic 堆栈刷屏
        let prev_hook = panic::take_hook();
        panic::set_hook(Box::new(|_| {}));

        let export_rt_dir_ref = cfg.export_rt_dir.as_deref();
        let mut samples: Vec<SampleResult> = entries
            .par_iter()
            .map(|entry| evaluate_sample(entry, &manifest_dir, cfg.roundtrip, export_rt_dir_ref))
            .collect();

        panic::set_hook(prev_hook);

        // 确定性按 id 排序
        samples.sort_by(|a, b| a.id.cmp(&b.id));

        let diff_exports = if let Some(diff_dir) = &cfg.diff_dir {
            export_top_diffs(&samples, &entries, &manifest_dir, diff_dir)?
        } else {
            Vec::new()
        };

        let elapsed_ms = start.elapsed().as_millis() as u64;
        let report = build_report(&cfg, elapsed_ms, samples, diff_exports);

        if let Some(out_json) = &cfg.out_json {
            write_json_report(out_json, &report)?;
            eprintln!("[psd_bench] 已写出 JSON 报告: {}", out_json.display());
        }
        if let Some(out_md) = &cfg.out_md {
            let md = render_markdown_report(&report);
            write_text_file(out_md, &md)?;
            eprintln!("[psd_bench] 已写出 Markdown 报告: {}", out_md.display());
        }

        print_console_summary(&report);
        Ok(())
    }

    fn load_manifest(path: &Path) -> Result<Vec<ManifestEntry>, String> {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("无法读取 manifest ({}): {e}", path.display()))?;
        let value: serde_json::Value = serde_json::from_str(&content)
            .map_err(|e| format!("解析 manifest JSON 失败 ({}): {e}", path.display()))?;

        match value {
            serde_json::Value::Array(_) => serde_json::from_value(value)
                .map_err(|e| format!("反序列化 manifest 数组失败: {e}")),
            serde_json::Value::Object(mut map) => {
                for key in ["entries", "samples", "files", "items"] {
                    if let Some(arr) = map.remove(key) {
                        return serde_json::from_value(arr)
                            .map_err(|e| format!("反序列化 manifest.{key} 失败: {e}"));
                    }
                }
                Err("manifest 顶层对象中未找到 entries/samples/files/items 数组".to_string())
            }
            _ => Err("manifest 顶层必须是 JSON 数组或包含 entries 数组的对象".to_string()),
        }
    }

    fn resolve_path(raw: &str, base_dir: &Path) -> PathBuf {
        let p = Path::new(raw);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            base_dir.join(p)
        }
    }

    fn panic_payload_to_string(payload: Box<dyn Any + Send>) -> String {
        if let Some(s) = payload.downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = payload.downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        }
    }

    fn evaluate_sample(
        entry: &ManifestEntry,
        manifest_dir: &Path,
        roundtrip: bool,
        export_rt_dir: Option<&Path>,
    ) -> SampleResult {
        let t0 = Instant::now();
        let ext = entry.resolved_ext();
        let feature_tags = entry.feature_tags();
        let psd_path = resolve_path(&entry.abs_path, manifest_dir);

        let mut result = SampleResult {
            id: entry.id.clone(),
            abs_path: entry.abs_path.clone(),
            ext,
            bucket: entry.bucket.clone(),
            width: entry.width,
            height: entry.height,
            depth: entry.depth,
            color_mode: entry.color_mode.clone(),
            layer_count: entry.layer_count,
            imported_width: None,
            imported_height: None,
            imported_layer_count: None,
            gt_png: entry.gt_png.clone(),
            gt_source: entry.gt_source.clone(),
            gt_has_transparency: entry.gt_has_transparency,
            feature_tags,
            status: OpenStatus::Err,
            error: None,
            gt_evaluated: false,
            gt_error: None,
            mae: None,
            rmse: None,
            psnr: None,
            diff_pixel_ratio: None,
            match_score: None,
            within_10pct: None,
            exact_or_near: None,
            rt_ok: None,
            rt_mae: None,
            rt_exact: None,
            rt_error: None,
            elapsed_ms: 0,
        };

        let bytes = match fs::read(&psd_path) {
            Ok(b) => b,
            Err(e) => {
                result.status = OpenStatus::Err;
                result.error = Some(format!("读取 PSD 失败 ({}): {e}", psd_path.display()));
                result.elapsed_ms = t0.elapsed().as_millis() as u64;
                return result;
            }
        };

        let import_outcome = panic::catch_unwind(AssertUnwindSafe(|| {
            import_psd_bytes(&bytes, Some(&entry.id))
        }));
        drop(bytes);

        let doc = match import_outcome {
            Ok(Ok(doc)) => doc,
            Ok(Err(e)) => {
                result.status = OpenStatus::Err;
                result.error = Some(e.to_string());
                result.elapsed_ms = t0.elapsed().as_millis() as u64;
                return result;
            }
            Err(payload) => {
                result.status = OpenStatus::Panic;
                result.error = Some(panic_payload_to_string(payload));
                result.elapsed_ms = t0.elapsed().as_millis() as u64;
                return result;
            }
        };

        let doc_w = doc.settings.width.round().max(1.0) as u32;
        let doc_h = doc.settings.height.round().max(1.0) as u32;
        result.imported_width = Some(doc_w);
        result.imported_height = Some(doc_h);
        result.imported_layer_count = Some(doc.layers.len());

        // 严格自渲染（不抄内嵌合成图）
        let composite_outcome = panic::catch_unwind(AssertUnwindSafe(|| {
            composite_layers_argb(doc_w as usize, doc_h as usize, &doc.layers)
        }));

        let first_rgba = match composite_outcome {
            Ok(argb) => argb_to_rgba(&argb),
            Err(payload) => {
                result.status = OpenStatus::Panic;
                result.error = Some(format!(
                    "composite_layers_argb panic: {}",
                    panic_payload_to_string(payload)
                ));
                result.elapsed_ms = t0.elapsed().as_millis() as u64;
                return result;
            }
        };

        result.status = OpenStatus::Ok;

        // 与 Ground Truth PNG 逐像素对比
        if let Some(gt_rel) = entry.gt_png.as_deref().filter(|s| !s.trim().is_empty()) {
            let gt_path = resolve_path(gt_rel, manifest_dir);
            match image::open(&gt_path) {
                Ok(img) => {
                    let gt_rgba_img = img.to_rgba8();
                    let (gt_w, gt_h) = gt_rgba_img.dimensions();
                    if gt_w != doc_w || gt_h != doc_h {
                        result.gt_evaluated = true;
                        result.gt_error = Some(format!(
                            "尺寸不匹配: imported={doc_w}x{doc_h}, gt={gt_w}x{gt_h}"
                        ));
                        result.mae = Some(255.0);
                        result.rmse = Some(255.0);
                        result.psnr = Some(0.0);
                        result.diff_pixel_ratio = Some(1.0);
                        result.match_score = Some(0.0);
                        result.within_10pct = Some(false);
                        result.exact_or_near = Some(false);
                    } else {
                        let metrics = compute_pixel_metrics(
                            &first_rgba,
                            gt_rgba_img.as_raw(),
                            entry.gt_has_transparency,
                        );
                        result.gt_evaluated = true;
                        result.mae = Some(metrics.mae);
                        result.rmse = Some(metrics.rmse);
                        result.psnr = Some(metrics.psnr);
                        result.diff_pixel_ratio = Some(metrics.diff_pixel_ratio);
                        result.match_score = Some(metrics.match_score);
                        result.within_10pct = Some(metrics.within_10pct);
                        result.exact_or_near = Some(metrics.exact_or_near);
                    }
                }
                Err(e) => {
                    result.gt_error =
                        Some(format!("读取 GT PNG 失败 ({}): {e}", gt_path.display()));
                }
            }
        }

        // Round-Trip 往返自检: export_psd_bytes -> import_psd_bytes -> 二次合成
        if roundtrip || export_rt_dir.is_some() {
            let (rt_ok, rt_mae, rt_error) = run_roundtrip_check(
                &doc,
                &entry.id,
                doc_w,
                doc_h,
                &first_rgba,
                roundtrip,
                export_rt_dir,
            );
            if roundtrip {
                result.rt_ok = Some(rt_ok);
                result.rt_mae = rt_mae;
                result.rt_exact = rt_mae.map(|m| m <= EXACT_OR_NEAR_MAE_LIMIT);
                result.rt_error = rt_error;
            }
        }

        result.elapsed_ms = t0.elapsed().as_millis() as u64;
        result
    }

    #[derive(Debug, Serialize)]
    struct ExportedLayerMeta {
        name: String,
        visible: bool,
        opacity_u8: u8,
        blend_mode_psd_key: String,
        clipping_mask: bool,
    }

    #[derive(Debug, Serialize)]
    struct ExportedSampleMeta {
        id: String,
        width: u32,
        height: u32,
        layer_count: usize,
        layers: Vec<ExportedLayerMeta>,
    }

    fn run_roundtrip_check(
        doc: &misa_rin_formats::rin::ProjectDocument,
        id: &str,
        expected_w: u32,
        expected_h: u32,
        first_rgba: &[u8],
        do_reimport: bool,
        export_rt_dir: Option<&Path>,
    ) -> (bool, Option<f64>, Option<String>) {
        let exported = match panic::catch_unwind(AssertUnwindSafe(|| export_psd_bytes(doc))) {
            Ok(Ok(bytes)) => bytes,
            Ok(Err(e)) => return (false, None, Some(format!("export err: {e}"))),
            Err(p) => {
                return (
                    false,
                    None,
                    Some(format!("export panic: {}", panic_payload_to_string(p))),
                );
            }
        };

        if let Some(dir) = export_rt_dir {
            let safe_id = sanitize_filename(id);
            let psd_out = dir.join(format!("{safe_id}.psd"));
            let _ = fs::write(&psd_out, &exported);

            if let Some(img) = RgbaImage::from_raw(expected_w, expected_h, first_rgba.to_vec()) {
                let png_out = dir.join(format!("{safe_id}.first_render.png"));
                let _ = img.save(&png_out);
            }

            let meta = ExportedSampleMeta {
                id: id.to_string(),
                width: expected_w,
                height: expected_h,
                layer_count: doc.layers.len(),
                layers: doc
                    .layers
                    .iter()
                    .map(|l| ExportedLayerMeta {
                        name: l.name.clone(),
                        visible: l.visible,
                        opacity_u8: (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
                        blend_mode_psd_key: l.blend_mode.psd_key().to_string(),
                        clipping_mask: l.clipping_mask,
                    })
                    .collect(),
            };
            if let Ok(json_str) = serde_json::to_string_pretty(&meta) {
                let meta_out = dir.join(format!("{safe_id}.meta.json"));
                let _ = fs::write(&meta_out, json_str);
            }
        }

        if !do_reimport {
            return (true, None, None);
        }

        let reimported =
            match panic::catch_unwind(AssertUnwindSafe(|| import_psd_bytes(&exported, Some(id)))) {
                Ok(Ok(d)) => d,
                Ok(Err(e)) => return (false, None, Some(format!("re-import err: {e}"))),
                Err(p) => {
                    return (
                        false,
                        None,
                        Some(format!("re-import panic: {}", panic_payload_to_string(p))),
                    );
                }
            };
        drop(exported);

        let rt_w = reimported.settings.width.round().max(1.0) as u32;
        let rt_h = reimported.settings.height.round().max(1.0) as u32;
        if rt_w != expected_w || rt_h != expected_h {
            return (
                false,
                None,
                Some(format!(
                    "roundtrip 尺寸变化: {expected_w}x{expected_h} -> {rt_w}x{rt_h}"
                )),
            );
        }

        let rt_rgba = match panic::catch_unwind(AssertUnwindSafe(|| {
            composite_layers_argb(rt_w as usize, rt_h as usize, &reimported.layers)
        })) {
            Ok(argb) => argb_to_rgba(&argb),
            Err(p) => {
                return (
                    false,
                    None,
                    Some(format!(
                        "re-composite panic: {}",
                        panic_payload_to_string(p)
                    )),
                );
            }
        };

        // 往返对比使用 4 通道预乘 RGBA（同时校验颜色与透明通道保真度）
        let metrics = compute_pixel_metrics(&rt_rgba, first_rgba, true);
        (true, Some(metrics.mae), None)
    }

    /// 逐像素对比指标：
    /// - `has_transparency == true`: 在透明底上用 4 通道预乘 RGBA 对比，避免 alpha=0 处未定义 RGB 干扰；
    /// - `has_transparency == false`: 将合成结果与 GT 均叠在纯白底 `(255,255,255)` 上，对比 3 通道 RGB。
    fn compute_pixel_metrics(
        actual_rgba: &[u8],
        gt_rgba: &[u8],
        has_transparency: bool,
    ) -> PixelMetrics {
        let pixel_count = (actual_rgba.len().min(gt_rgba.len())) / 4;
        if pixel_count == 0 {
            return PixelMetrics {
                mae: 0.0,
                rmse: 0.0,
                psnr: 99.99,
                diff_pixel_ratio: 0.0,
                match_score: 100.0,
                within_10pct: true,
                exact_or_near: true,
            };
        }

        let mut sum_abs = 0.0f64;
        let mut sum_sq = 0.0f64;
        let mut diff_pixels = 0usize;

        if has_transparency {
            for (a_px, g_px) in actual_rgba
                .chunks_exact(4)
                .zip(gt_rgba.chunks_exact(4))
                .take(pixel_count)
            {
                let aa = a_px[3] as f64;
                let ga = g_px[3] as f64;
                let af = aa / 255.0;
                let gf = ga / 255.0;

                let dr = (a_px[0] as f64 * af - g_px[0] as f64 * gf).abs();
                let dg = (a_px[1] as f64 * af - g_px[1] as f64 * gf).abs();
                let db = (a_px[2] as f64 * af - g_px[2] as f64 * gf).abs();
                let da = (aa - ga).abs();

                sum_abs += dr + dg + db + da;
                sum_sq += dr * dr + dg * dg + db * db + da * da;

                if dr > DIFF_PIXEL_THRESHOLD
                    || dg > DIFF_PIXEL_THRESHOLD
                    || db > DIFF_PIXEL_THRESHOLD
                    || da > DIFF_PIXEL_THRESHOLD
                {
                    diff_pixels += 1;
                }
            }
        } else {
            for (a_px, g_px) in actual_rgba
                .chunks_exact(4)
                .zip(gt_rgba.chunks_exact(4))
                .take(pixel_count)
            {
                let (ar, ag, ab) = blend_over_white_f64(a_px);
                let (gr, gg, gb) = blend_over_white_f64(g_px);

                let dr = (ar - gr).abs();
                let dg = (ag - gg).abs();
                let db = (ab - gb).abs();

                sum_abs += dr + dg + db;
                sum_sq += dr * dr + dg * dg + db * db;

                if dr > DIFF_PIXEL_THRESHOLD
                    || dg > DIFF_PIXEL_THRESHOLD
                    || db > DIFF_PIXEL_THRESHOLD
                {
                    diff_pixels += 1;
                }
            }
        }

        let channels = if has_transparency { 4.0 } else { 3.0 };
        let denom = pixel_count as f64 * channels;
        let mae = sum_abs / denom;
        let mse = sum_sq / denom;
        let rmse = mse.sqrt();
        let psnr = if rmse <= 1e-12 {
            99.99
        } else {
            (20.0 * (255.0 / rmse).log10()).min(99.99)
        };
        let diff_pixel_ratio = diff_pixels as f64 / pixel_count as f64;
        let match_score = round2((100.0 * (1.0 - mae / 255.0)).clamp(0.0, 100.0));
        let within_10pct =
            diff_pixel_ratio <= WITHIN_10PCT_RATIO_LIMIT && mae <= WITHIN_10PCT_MAE_LIMIT;
        let exact_or_near = mae <= EXACT_OR_NEAR_MAE_LIMIT;

        PixelMetrics {
            mae: round4(mae),
            rmse: round4(rmse),
            psnr: round2(psnr),
            diff_pixel_ratio: round6(diff_pixel_ratio),
            match_score,
            within_10pct,
            exact_or_near,
        }
    }

    #[inline]
    fn blend_over_white_f64(px: &[u8]) -> (f64, f64, f64) {
        let a = px[3] as f64 / 255.0;
        let inv = 1.0 - a;
        (
            px[0] as f64 * a + 255.0 * inv,
            px[1] as f64 * a + 255.0 * inv,
            px[2] as f64 * a + 255.0 * inv,
        )
    }

    fn export_top_diffs(
        samples: &[SampleResult],
        entries: &[ManifestEntry],
        manifest_dir: &Path,
        diff_dir: &Path,
    ) -> Result<Vec<DiffExportEntry>, String> {
        fs::create_dir_all(diff_dir)
            .map_err(|e| format!("无法创建 diff 输出目录 ({}): {e}", diff_dir.display()))?;

        let entry_map: BTreeMap<&str, &ManifestEntry> =
            entries.iter().map(|e| (e.id.as_str(), e)).collect();

        let mut ranked: Vec<&SampleResult> = samples
            .iter()
            .filter(|s| s.status == OpenStatus::Ok && s.gt_evaluated && s.mae.unwrap_or(0.0) > 0.0)
            .collect();
        ranked.sort_by(|a, b| {
            b.mae
                .unwrap_or(0.0)
                .total_cmp(&a.mae.unwrap_or(0.0))
                .then_with(|| a.id.cmp(&b.id))
        });
        ranked.truncate(MAX_DIFF_EXPORTS);

        let mut exports = Vec::with_capacity(ranked.len());
        for (idx, sample) in ranked.iter().enumerate() {
            let Some(entry) = entry_map.get(sample.id.as_str()) else {
                continue;
            };
            let Some(gt_rel) = entry.gt_png.as_deref() else {
                continue;
            };

            let psd_path = resolve_path(&entry.abs_path, manifest_dir);
            let gt_path = resolve_path(gt_rel, manifest_dir);
            let Ok(bytes) = fs::read(&psd_path) else {
                continue;
            };
            let Ok(doc) = import_psd_bytes(&bytes, Some(&entry.id)) else {
                continue;
            };
            let doc_w = doc.settings.width.round().max(1.0) as u32;
            let doc_h = doc.settings.height.round().max(1.0) as u32;
            let argb = composite_layers_argb(doc_w as usize, doc_h as usize, &doc.layers);
            let actual_rgba = argb_to_rgba(&argb);

            let Ok(gt_dyn) = image::open(&gt_path) else {
                continue;
            };
            let gt_img = gt_dyn.to_rgba8();

            let triptych = build_triptych_image(
                &gt_img,
                doc_w,
                doc_h,
                &actual_rgba,
                entry.gt_has_transparency,
            );

            let rank = idx + 1;
            let mae = sample.mae.unwrap_or(0.0);
            let safe_id = sanitize_filename(&sample.id);
            let file_name = format!("{rank:02}_mae{mae:05.1}_{safe_id}.png");
            let out_path = diff_dir.join(file_name);

            triptych
                .save(&out_path)
                .map_err(|e| format!("保存对比图失败 ({}): {e}", out_path.display()))?;

            exports.push(DiffExportEntry {
                rank,
                id: sample.id.clone(),
                bucket: sample.bucket.clone(),
                mae,
                match_score: sample.match_score.unwrap_or(0.0),
                diff_png: out_path.to_string_lossy().to_string(),
            });
        }

        eprintln!(
            "[psd_bench] 已导出 {} 张 3 联对比图至 {}",
            exports.len(),
            diff_dir.display()
        );
        Ok(exports)
    }

    fn build_triptych_image(
        gt_img: &RgbaImage,
        actual_w: u32,
        actual_h: u32,
        actual_rgba: &[u8],
        has_transparency: bool,
    ) -> RgbaImage {
        let (gt_w, gt_h) = gt_img.dimensions();
        let canvas_w = gt_w.max(actual_w).max(1);
        let canvas_h = gt_h.max(actual_h).max(1);

        let mut panel_gt = RgbaImage::new(canvas_w, canvas_h);
        let mut panel_mr = RgbaImage::new(canvas_w, canvas_h);
        let mut panel_diff = RgbaImage::new(canvas_w, canvas_h);

        let gt_raw = gt_img.as_raw();

        for y in 0..canvas_h {
            for x in 0..canvas_w {
                let bg = if has_transparency {
                    if ((x / 8) + (y / 8)) % 2 == 0 {
                        255u8
                    } else {
                        216u8
                    }
                } else {
                    255u8
                };

                let g_px: [u8; 4] = if x < gt_w && y < gt_h {
                    let off = ((y * gt_w + x) as usize) * 4;
                    [
                        gt_raw[off],
                        gt_raw[off + 1],
                        gt_raw[off + 2],
                        gt_raw[off + 3],
                    ]
                } else {
                    [0, 0, 0, 0]
                };

                let a_px: [u8; 4] = if x < actual_w && y < actual_h {
                    let off = ((y * actual_w + x) as usize) * 4;
                    [
                        actual_rgba[off],
                        actual_rgba[off + 1],
                        actual_rgba[off + 2],
                        actual_rgba[off + 3],
                    ]
                } else {
                    [0, 0, 0, 0]
                };

                panel_gt.put_pixel(x, y, composite_over_gray(g_px, bg));
                panel_mr.put_pixel(x, y, composite_over_gray(a_px, bg));

                let max_diff = if has_transparency {
                    let aa = a_px[3] as f64;
                    let ga = g_px[3] as f64;
                    let af = aa / 255.0;
                    let gf = ga / 255.0;
                    let dr = (a_px[0] as f64 * af - g_px[0] as f64 * gf).abs();
                    let dg = (a_px[1] as f64 * af - g_px[1] as f64 * gf).abs();
                    let db = (a_px[2] as f64 * af - g_px[2] as f64 * gf).abs();
                    let da = (aa - ga).abs();
                    dr.max(dg).max(db).max(da)
                } else {
                    let (ar, ag, ab) = blend_over_white_f64(&a_px);
                    let (gr, gg, gb) = blend_over_white_f64(&g_px);
                    (ar - gr).abs().max((ag - gg).abs()).max((ab - gb).abs())
                };

                panel_diff.put_pixel(x, y, diff_to_heatmap(max_diff));
            }
        }

        let (panel_gt, panel_mr, panel_diff) =
            if canvas_w > MAX_DIFF_PANEL_EDGE || canvas_h > MAX_DIFF_PANEL_EDGE {
                let scale = (MAX_DIFF_PANEL_EDGE as f64 / canvas_w as f64)
                    .min(MAX_DIFF_PANEL_EDGE as f64 / canvas_h as f64);
                let nw = ((canvas_w as f64 * scale).round() as u32).max(1);
                let nh = ((canvas_h as f64 * scale).round() as u32).max(1);
                (
                    resize(&panel_gt, nw, nh, FilterType::Triangle),
                    resize(&panel_mr, nw, nh, FilterType::Triangle),
                    resize(&panel_diff, nw, nh, FilterType::Triangle),
                )
            } else {
                (panel_gt, panel_mr, panel_diff)
            };

        let (pw, ph) = panel_gt.dimensions();
        let sep = 2u32;
        let total_w = pw * 3 + sep * 2;
        let mut out = RgbaImage::from_pixel(total_w, ph, Rgba([64, 64, 64, 255]));

        for y in 0..ph {
            for x in 0..pw {
                out.put_pixel(x, y, *panel_gt.get_pixel(x, y));
                out.put_pixel(pw + sep + x, y, *panel_mr.get_pixel(x, y));
                out.put_pixel((pw + sep) * 2 + x, y, *panel_diff.get_pixel(x, y));
            }
        }
        out
    }

    #[inline]
    fn composite_over_gray(px: [u8; 4], bg: u8) -> Rgba<u8> {
        let a = px[3] as u32;
        let inv = 255 - a;
        let bg = bg as u32;
        let r = ((px[0] as u32 * a + bg * inv + 127) / 255) as u8;
        let g = ((px[1] as u32 * a + bg * inv + 127) / 255) as u8;
        let b = ((px[2] as u32 * a + bg * inv + 127) / 255) as u8;
        Rgba([r, g, b, 255])
    }

    #[inline]
    fn diff_to_heatmap(diff: f64) -> Rgba<u8> {
        let d = diff.clamp(0.0, 255.0);
        if d <= 0.5 {
            return Rgba([18, 20, 28, 255]);
        }
        // 分段热力图：1..=8 蓝紫，8..=32 青绿，32..=96 黄橙，96..=255 红白
        let (r, g, b) = if d <= 8.0 {
            let t = (d - 0.5) / 7.5;
            lerp_rgb((30.0, 40.0, 120.0), (40.0, 130.0, 240.0), t)
        } else if d <= 32.0 {
            let t = (d - 8.0) / 24.0;
            lerp_rgb((0.0, 200.0, 220.0), (80.0, 235.0, 110.0), t)
        } else if d <= 96.0 {
            let t = (d - 32.0) / 64.0;
            lerp_rgb((245.0, 230.0, 40.0), (255.0, 120.0, 20.0), t)
        } else {
            let t = (d - 96.0) / 159.0;
            lerp_rgb((240.0, 30.0, 30.0), (255.0, 245.0, 255.0), t)
        };
        Rgba([r, g, b, 255])
    }

    #[inline]
    fn lerp_rgb(a: (f64, f64, f64), b: (f64, f64, f64), t: f64) -> (u8, u8, u8) {
        let t = t.clamp(0.0, 1.0);
        (
            (a.0 + (b.0 - a.0) * t).round().clamp(0.0, 255.0) as u8,
            (a.1 + (b.1 - a.1) * t).round().clamp(0.0, 255.0) as u8,
            (a.2 + (b.2 - a.2) * t).round().clamp(0.0, 255.0) as u8,
        )
    }

    fn sanitize_filename(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len().min(80));
        for ch in raw.chars() {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                out.push(ch);
            } else {
                out.push('_');
            }
            if out.len() >= 80 {
                break;
            }
        }
        if out.is_empty() {
            "sample".to_string()
        } else {
            out
        }
    }

    fn build_report(
        cfg: &CliConfig,
        elapsed_ms: u64,
        samples: Vec<SampleResult>,
        diff_exports: Vec<DiffExportEntry>,
    ) -> BenchReport {
        let all_refs: Vec<&SampleResult> = samples.iter().collect();
        let psd_refs: Vec<&SampleResult> = samples.iter().filter(|s| s.ext == "psd").collect();

        let all = summarize_group("All", &all_refs);
        let all_psd = summarize_group("All .psd", &psd_refs);

        let mut bucket_map: BTreeMap<String, Vec<&SampleResult>> = BTreeMap::new();
        for s in &samples {
            let b = if s.bucket.is_empty() {
                "(unbucketed)".to_string()
            } else {
                s.bucket.clone()
            };
            bucket_map.entry(b).or_default().push(s);
        }

        let mut by_bucket = Vec::with_capacity(bucket_map.len());
        if let Some(core) = bucket_map.remove("rgb8_core") {
            by_bucket.push(summarize_group("rgb8_core", &core));
        }
        for (name, items) in bucket_map {
            by_bucket.push(summarize_group(&name, &items));
        }

        let known_features = [
            "groups",
            "masks",
            "clipping",
            "adjustments",
            "fill_layers",
            "effects",
            "smart_objects",
            "text",
            "zip",
        ];
        let mut by_feature = Vec::new();
        for feat in known_features {
            let matching: Vec<&SampleResult> = samples
                .iter()
                .filter(|s| s.feature_tags.iter().any(|t| t == feat))
                .collect();
            if !matching.is_empty() {
                by_feature.push(summarize_group(feat, &matching));
            }
        }

        let error_clusters = cluster_errors(&samples);

        let rgb8_core_samples: Vec<&SampleResult> =
            samples.iter().filter(|s| s.bucket == "rgb8_core").collect();
        let rgb8_core_top25_mae = top_mae_rows(&rgb8_core_samples, TOP_N_WORST);
        let rgb8_core_failures = top_failure_rows(&rgb8_core_samples, TOP_N_WORST);
        let all_top25_mae = top_mae_rows(&all_refs, TOP_N_WORST);
        let all_top25_failures = top_failure_rows(&all_refs, TOP_N_WORST);

        BenchReport {
            generated_at_utc: Utc::now().to_rfc3339(),
            manifest_path: cfg.manifest.to_string_lossy().to_string(),
            bucket_filter: cfg.bucket.clone(),
            roundtrip_enabled: cfg.roundtrip,
            elapsed_ms,
            summary: SummarySection {
                all,
                all_psd,
                by_bucket,
                by_feature,
            },
            error_clusters,
            rgb8_core_top25_mae,
            rgb8_core_failures,
            all_top25_mae,
            all_top25_failures,
            diff_exports,
            samples,
        }
    }

    fn summarize_group(name: &str, items: &[&SampleResult]) -> GroupSummary {
        let total = items.len();
        let open_ok = items.iter().filter(|s| s.status == OpenStatus::Ok).count();
        let err_count = items.iter().filter(|s| s.status == OpenStatus::Err).count();
        let panic_count = items
            .iter()
            .filter(|s| s.status == OpenStatus::Panic)
            .count();

        let gt_total = items
            .iter()
            .filter(|s| s.gt_png.as_deref().is_some_and(|p| !p.trim().is_empty()))
            .count();

        let eval_items: Vec<&&SampleResult> = items
            .iter()
            .filter(|s| s.status == OpenStatus::Ok && s.gt_evaluated && s.mae.is_some())
            .collect();
        let gt_evaluated = eval_items.len();

        let mut match_scores: Vec<f64> = eval_items.iter().filter_map(|s| s.match_score).collect();
        match_scores.sort_by(|a, b| a.total_cmp(b));

        let avg_match_score = if match_scores.is_empty() {
            None
        } else {
            Some(round2(
                match_scores.iter().sum::<f64>() / match_scores.len() as f64,
            ))
        };

        let median_match_score = if match_scores.is_empty() {
            None
        } else {
            let mid = match_scores.len() / 2;
            let med = if match_scores.len() % 2 == 1 {
                match_scores[mid]
            } else {
                (match_scores[mid - 1] + match_scores[mid]) * 0.5
            };
            Some(round2(med))
        };

        let avg_mae = if gt_evaluated == 0 {
            None
        } else {
            let sum: f64 = eval_items.iter().filter_map(|s| s.mae).sum();
            Some(round2(sum / gt_evaluated as f64))
        };

        let within_10pct_count = eval_items
            .iter()
            .filter(|s| s.within_10pct == Some(true))
            .count();
        let exact_or_near_count = eval_items
            .iter()
            .filter(|s| s.exact_or_near == Some(true))
            .count();

        let rt_attempted = items.iter().filter(|s| s.rt_ok.is_some()).count();
        let rt_ok = items.iter().filter(|s| s.rt_ok == Some(true)).count();
        let rt_exact_count = items.iter().filter(|s| s.rt_exact == Some(true)).count();
        let rt_maes: Vec<f64> = items
            .iter()
            .filter(|s| s.rt_ok == Some(true))
            .filter_map(|s| s.rt_mae)
            .collect();
        let rt_avg_mae = if rt_maes.is_empty() {
            None
        } else {
            Some(round4(rt_maes.iter().sum::<f64>() / rt_maes.len() as f64))
        };

        GroupSummary {
            name: name.to_string(),
            total,
            open_ok,
            open_ok_rate: pct(open_ok, total),
            err_count,
            panic_count,
            gt_total,
            gt_evaluated,
            avg_match_score,
            median_match_score,
            avg_mae,
            within_10pct_count,
            within_10pct_rate_of_eval: pct(within_10pct_count, gt_evaluated),
            within_10pct_rate_of_gt_total: pct(within_10pct_count, gt_total),
            exact_or_near_count,
            exact_or_near_rate_of_eval: pct(exact_or_near_count, gt_evaluated),
            rt_attempted,
            rt_ok,
            rt_ok_rate: pct(rt_ok, rt_attempted),
            rt_exact_count,
            rt_avg_mae,
        }
    }

    fn cluster_errors(samples: &[SampleResult]) -> Vec<ErrorCluster> {
        let mut map: BTreeMap<String, ErrorCluster> = BTreeMap::new();
        for s in samples {
            if s.status == OpenStatus::Ok {
                continue;
            }
            let raw_msg = s.error.as_deref().unwrap_or("(no error message)");
            let key = normalize_error_key(s.status, raw_msg);
            let entry = map.entry(key.clone()).or_insert_with(|| ErrorCluster {
                key,
                kind: s.status.as_str().to_string(),
                count: 0,
                buckets: BTreeMap::new(),
                sample_ids: Vec::new(),
                example_message: raw_msg.lines().next().unwrap_or(raw_msg).to_string(),
            });
            entry.count += 1;
            let b = if s.bucket.is_empty() {
                "(unbucketed)".to_string()
            } else {
                s.bucket.clone()
            };
            *entry.buckets.entry(b).or_insert(0) += 1;
            if entry.sample_ids.len() < 5 {
                entry.sample_ids.push(s.id.clone());
            }
        }

        let mut list: Vec<ErrorCluster> = map.into_values().collect();
        list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
        list
    }

    fn normalize_error_key(status: OpenStatus, raw_msg: &str) -> String {
        let first_line = raw_msg.lines().next().unwrap_or(raw_msg).trim();
        let tokens: Vec<String> = first_line
            .split_whitespace()
            .map(|tok| {
                // 替换绝对路径
                if tok.contains("/Users/")
                    || tok.contains("/Library/")
                    || tok.contains("/tmp/")
                    || tok.starts_with("(/")
                {
                    return "<path>".to_string();
                }
                // 替换十六进制数
                if tok.starts_with("0x") && tok.len() > 2 {
                    return "<hex>".to_string();
                }
                // 替换大数字（>= 3 位数字或带标点的数字，如 slice 索引/字节长度），保留 1~2 位格式码（如 8/16/32 位深或版本 1/2）
                let trimmed =
                    tok.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '(' | ')' | '.'));
                if trimmed.len() >= 3 && trimmed.chars().all(|c| c.is_ascii_digit()) {
                    return tok.replace(trimmed, "<N>");
                }
                tok.to_string()
            })
            .collect();

        let mut normalized = tokens.join(" ");
        // 对常见动态上下文中的短数字也进行归一化（例如 "len is 4", "index is 5", "at 12"）
        for prefix in [
            "len is ",
            "index is ",
            "starts at ",
            "ends at ",
            "offset ",
            "byte ",
            "capacity ",
        ] {
            normalized = replace_number_after_prefix(&normalized, prefix);
        }

        let mut key = format!("[{}] {}", status.as_str(), normalized);
        if key.chars().count() > 140 {
            key = key.chars().take(137).collect::<String>() + "...";
        }
        key
    }

    fn replace_number_after_prefix(input: &str, prefix: &str) -> String {
        let mut result = String::with_capacity(input.len());
        let mut rest = input;
        while let Some(pos) = rest.find(prefix) {
            result.push_str(&rest[..pos + prefix.len()]);
            let after = &rest[pos + prefix.len()..];
            let digit_len = after.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digit_len > 0 {
                result.push_str("<N>");
                rest = &after[digit_len..];
            } else {
                rest = after;
            }
        }
        result.push_str(rest);
        result
    }

    fn to_top_row(s: &SampleResult) -> TopSampleRow {
        let dims = match (s.imported_width, s.imported_height) {
            (Some(w), Some(h)) => format!("{w}x{h}"),
            _ => format!("{}x{}", s.width, s.height),
        };
        TopSampleRow {
            id: s.id.clone(),
            bucket: s.bucket.clone(),
            ext: s.ext.clone(),
            dimensions: dims,
            depth: s.depth,
            color_mode: s.color_mode.clone(),
            layer_count: s.imported_layer_count.unwrap_or(s.layer_count),
            status: s.status,
            mae: s.mae,
            match_score: s.match_score,
            diff_pixel_ratio: s.diff_pixel_ratio,
            psnr: s.psnr,
            rt_mae: s.rt_mae,
            feature_tags: s.feature_tags.clone(),
            error: s.error.clone().or_else(|| s.gt_error.clone()),
        }
    }

    fn top_mae_rows(items: &[&SampleResult], limit: usize) -> Vec<TopSampleRow> {
        let mut list: Vec<&SampleResult> = items
            .iter()
            .copied()
            .filter(|s| s.status == OpenStatus::Ok && s.gt_evaluated && s.mae.is_some())
            .collect();
        list.sort_by(|a, b| {
            b.mae
                .unwrap_or(0.0)
                .total_cmp(&a.mae.unwrap_or(0.0))
                .then_with(|| a.id.cmp(&b.id))
        });
        list.into_iter().take(limit).map(to_top_row).collect()
    }

    fn top_failure_rows(items: &[&SampleResult], limit: usize) -> Vec<TopSampleRow> {
        let mut list: Vec<&SampleResult> = items
            .iter()
            .copied()
            .filter(|s| s.status != OpenStatus::Ok)
            .collect();
        list.sort_by(|a, b| {
            let ord_a = if a.status == OpenStatus::Panic { 0 } else { 1 };
            let ord_b = if b.status == OpenStatus::Panic { 0 } else { 1 };
            ord_a.cmp(&ord_b).then_with(|| a.id.cmp(&b.id))
        });
        list.into_iter().take(limit).map(to_top_row).collect()
    }

    fn write_json_report(path: &Path, report: &BenchReport) -> Result<(), String> {
        let json = serde_json::to_string_pretty(report)
            .map_err(|e| format!("序列化 JSON 报告失败: {e}"))?;
        write_text_file(path, &json)
    }

    fn write_text_file(path: &Path, content: &str) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("创建输出目录失败 ({}): {e}", parent.display()))?;
            }
        }
        fs::write(path, content).map_err(|e| format!("写入文件失败 ({}): {e}", path.display()))
    }

    fn render_markdown_report(report: &BenchReport) -> String {
        let mut md = String::new();
        md.push_str("# MisaRin2 PSD 兼容性与自渲染跑分报告\n\n");
        md.push_str(&format!(
            "- 生成时间（UTC）: `{}`\n",
            report.generated_at_utc
        ));
        md.push_str(&format!("- 语料清单: `{}`\n", report.manifest_path));
        if let Some(b) = &report.bucket_filter {
            md.push_str(&format!("- 分桶过滤: `{b}`\n"));
        }
        md.push_str(&format!(
            "- Round-Trip 自检: {}\n",
            if report.roundtrip_enabled {
                "开启"
            } else {
                "关闭"
            }
        ));
        md.push_str(&format!(
            "- 总耗时: `{:.2}s`（`{} ms`）\n\n",
            report.elapsed_ms as f64 / 1000.0,
            report.elapsed_ms
        ));

        md.push_str("## 1. 总体与分桶看板\n\n");
        md.push_str(
            "| 分组 | 总数 | Open OK | Open 成功率 | Err | Panic | 含 GT 评测数 | 平均 Match% | 平均 MAE | within_10%（评测/总 GT） | Near-Exact | RT 通过 | RT 均 MAE |\n",
        );
        md.push_str(
            "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n",
        );

        let mut rows: Vec<&GroupSummary> = Vec::new();
        rows.push(&report.summary.all);
        rows.push(&report.summary.all_psd);
        for b in &report.summary.by_bucket {
            rows.push(b);
        }
        for g in rows {
            md.push_str(&format_group_md_row(g));
        }
        md.push('\n');

        if !report.summary.by_feature.is_empty() {
            md.push_str("## 2. 按 PSD 特性标签统计\n\n");
            md.push_str(
                "| 特性标签 | 总数 | Open OK | Open 成功率 | Err | Panic | 含 GT 评测数 | 平均 Match% | 平均 MAE | within_10%（评测/总 GT） | Near-Exact | RT 通过 | RT 均 MAE |\n",
            );
            md.push_str(
                "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n",
            );
            for g in &report.summary.by_feature {
                md.push_str(&format_group_md_row(g));
            }
            md.push('\n');
        }

        md.push_str("## 3. 错误与 Panic 聚类统计\n\n");
        if report.error_clusters.is_empty() {
            md.push_str("无导入错误或 Panic。\n\n");
        } else {
            md.push_str("| 排名 | 类型 | 次数 | 归一化错误前缀 | 涉及分桶 | 示例样本 ID |\n");
            md.push_str("| ---: | --- | ---: | --- | --- | --- |\n");
            for (idx, c) in report.error_clusters.iter().enumerate() {
                let buckets = c
                    .buckets
                    .iter()
                    .map(|(k, v)| format!("{k}:{v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let ids = c.sample_ids.join(", ");
                md.push_str(&format!(
                    "| {} | `{}` | {} | `{}` | {} | {} |\n",
                    idx + 1,
                    c.kind,
                    c.count,
                    escape_md_cell(&c.key),
                    escape_md_cell(&buckets),
                    escape_md_cell(&ids),
                ));
            }
            md.push('\n');
        }

        md.push_str("## 4. `rgb8_core` Top 25 高误差 / 失败样本清单\n\n");
        if !report.rgb8_core_failures.is_empty() {
            md.push_str("### `rgb8_core` 导入失败 / Panic 样本\n\n");
            append_failure_table(&mut md, &report.rgb8_core_failures);
        }
        md.push_str("### `rgb8_core` Top 25 最高 MAE 样本\n\n");
        if report.rgb8_core_top25_mae.is_empty() {
            md.push_str("无已评测的 `rgb8_core` 样本。\n\n");
        } else {
            append_mae_table(&mut md, &report.rgb8_core_top25_mae);
        }

        md.push_str("## 5. 全量 Top 25 高误差 / 失败样本清单\n\n");
        md.push_str("### 全量 Top 25 最高 MAE 样本\n\n");
        if report.all_top25_mae.is_empty() {
            md.push_str("无已评测的含 GT 样本。\n\n");
        } else {
            append_mae_table(&mut md, &report.all_top25_mae);
        }

        if !report.all_top25_failures.is_empty() {
            md.push_str("### 全量 Top 25 导入失败 / Panic 样本\n\n");
            append_failure_table(&mut md, &report.all_top25_failures);
        }

        if !report.diff_exports.is_empty() {
            md.push_str("## 6. Top 误差 3 联对比图（GT | MisaRin | DiffHeatmap）\n\n");
            md.push_str("| 排名 | 样本 ID | 分桶 | MAE | Match% | 文件路径 |\n");
            md.push_str("| ---: | --- | --- | ---: | ---: | --- |\n");
            for d in &report.diff_exports {
                md.push_str(&format!(
                    "| {} | `{}` | `{}` | {:.2} | {:.2}% | `{}` |\n",
                    d.rank,
                    escape_md_cell(&d.id),
                    escape_md_cell(&d.bucket),
                    d.mae,
                    d.match_score,
                    escape_md_cell(&d.diff_png),
                ));
            }
            md.push('\n');
        }

        md
    }

    fn format_group_md_row(g: &GroupSummary) -> String {
        let avg_match = g
            .avg_match_score
            .map(|v| format!("{v:.2}%"))
            .unwrap_or_else(|| "-".to_string());
        let avg_mae = g
            .avg_mae
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| "-".to_string());
        let within = if g.gt_evaluated == 0 && g.gt_total == 0 {
            "-".to_string()
        } else {
            format!(
                "{} ({:.1}% / {:.1}%)",
                g.within_10pct_count, g.within_10pct_rate_of_eval, g.within_10pct_rate_of_gt_total
            )
        };
        let exact = if g.gt_evaluated == 0 {
            "-".to_string()
        } else {
            format!(
                "{} ({:.1}%)",
                g.exact_or_near_count, g.exact_or_near_rate_of_eval
            )
        };
        let rt = if g.rt_attempted == 0 {
            "-".to_string()
        } else {
            format!("{}/{} ({:.1}%)", g.rt_ok, g.rt_attempted, g.rt_ok_rate)
        };
        let rt_mae = g
            .rt_avg_mae
            .map(|v| format!("{v:.3}"))
            .unwrap_or_else(|| "-".to_string());

        format!(
            "| `{}` | {} | {} | {:.2}% | {} | {} | {}/{} | {} | {} | {} | {} | {} | {} |\n",
            escape_md_cell(&g.name),
            g.total,
            g.open_ok,
            g.open_ok_rate,
            g.err_count,
            g.panic_count,
            g.gt_evaluated,
            g.gt_total,
            avg_match,
            avg_mae,
            within,
            exact,
            rt,
            rt_mae,
        )
    }

    fn append_mae_table(md: &mut String, rows: &[TopSampleRow]) {
        md.push_str(
            "| 排名 | 样本 ID | 分桶 | 尺寸 | 深度/色彩 | 层数 | MAE | Match% | Diff>8 占比 | PSNR | 特性标签 | 备注 |\n",
        );
        md.push_str(
            "| ---: | --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- | --- |\n",
        );
        for (idx, r) in rows.iter().enumerate() {
            let tags = if r.feature_tags.is_empty() {
                "-".to_string()
            } else {
                r.feature_tags.join(", ")
            };
            let note = r
                .error
                .as_deref()
                .map(|s| escape_md_cell(s.lines().next().unwrap_or(s)))
                .unwrap_or_else(|| "-".to_string());
            md.push_str(&format!(
                "| {} | `{}` | `{}` | {} | {}b/{} | {} | {:.2} | {:.2}% | {:.2}% | {:.2} | {} | {} |\n",
                idx + 1,
                escape_md_cell(&r.id),
                escape_md_cell(&r.bucket),
                r.dimensions,
                r.depth,
                escape_md_cell(&r.color_mode),
                r.layer_count,
                r.mae.unwrap_or(0.0),
                r.match_score.unwrap_or(0.0),
                r.diff_pixel_ratio.unwrap_or(0.0) * 100.0,
                r.psnr.unwrap_or(0.0),
                escape_md_cell(&tags),
                note,
            ));
        }
        md.push('\n');
    }

    fn append_failure_table(md: &mut String, rows: &[TopSampleRow]) {
        md.push_str("| 排名 | 样本 ID | 分桶 | 状态 | 尺寸 | 深度/色彩 | 特性标签 | 错误信息 |\n");
        md.push_str("| ---: | --- | --- | --- | --- | --- | --- | --- |\n");
        for (idx, r) in rows.iter().enumerate() {
            let tags = if r.feature_tags.is_empty() {
                "-".to_string()
            } else {
                r.feature_tags.join(", ")
            };
            let err = r
                .error
                .as_deref()
                .map(|s| escape_md_cell(s.lines().next().unwrap_or(s)))
                .unwrap_or_else(|| "-".to_string());
            md.push_str(&format!(
                "| {} | `{}` | `{}` | `{}` | {} | {}b/{} | {} | {} |\n",
                idx + 1,
                escape_md_cell(&r.id),
                escape_md_cell(&r.bucket),
                r.status.as_str(),
                r.dimensions,
                r.depth,
                escape_md_cell(&r.color_mode),
                escape_md_cell(&tags),
                err,
            ));
        }
        md.push('\n');
    }

    fn escape_md_cell(s: &str) -> String {
        s.replace('|', "\\|").replace('\n', " ").replace('\r', "")
    }

    fn print_console_summary(report: &BenchReport) {
        println!(
            "\n=== MisaRin2 PSD 跑分汇总（耗时 {:.2}s）===",
            report.elapsed_ms as f64 / 1000.0
        );
        let mut groups = vec![&report.summary.all, &report.summary.all_psd];
        groups.extend(report.summary.by_bucket.iter());
        for g in groups {
            let match_str = g
                .avg_match_score
                .map(|v| format!("{v:.2}%"))
                .unwrap_or_else(|| "-".to_string());
            let rt_str = if g.rt_attempted == 0 {
                "-".to_string()
            } else {
                format!(
                    "{}/{} (mae={})",
                    g.rt_ok,
                    g.rt_attempted,
                    g.rt_avg_mae
                        .map(|v| format!("{v:.3}"))
                        .unwrap_or_else(|| "-".to_string())
                )
            };
            println!(
                "  {:<22} total={:>3} ok={:>3} ({:>6.2}%) err={:>3} panic={:>3} | gt={:>3}/{:<3} match={:>7} within10%={:>3} near={:>3} | rt={}",
                g.name,
                g.total,
                g.open_ok,
                g.open_ok_rate,
                g.err_count,
                g.panic_count,
                g.gt_evaluated,
                g.gt_total,
                match_str,
                g.within_10pct_count,
                g.exact_or_near_count,
                rt_str
            );
        }
        if !report.error_clusters.is_empty() {
            println!("\nTop 错误/Panic 聚类:");
            for c in report.error_clusters.iter().take(8) {
                println!("  [{:>3}x] {}", c.count, c.key);
            }
        }
    }

    #[inline]
    fn pct(num: usize, den: usize) -> f64 {
        if den == 0 {
            0.0
        } else {
            round2(num as f64 * 100.0 / den as f64)
        }
    }

    #[inline]
    fn round2(v: f64) -> f64 {
        (v * 100.0).round() / 100.0
    }

    #[inline]
    fn round4(v: f64) -> f64 {
        (v * 10_000.0).round() / 10_000.0
    }

    #[inline]
    fn round6(v: f64) -> f64 {
        (v * 1_000_000.0).round() / 1_000_000.0
    }
}
