//! Browser-native `fetch()` and `IndexedDB` bridge for the Web (`wasm32`) plugin store.
//!
//! Uses pure `wasm-bindgen` + `js-sys` (zero `#[wasm_bindgen(inline_js = ...)]` snippet
//! imports so `app.wasm` only imports `./bern_bindgen_bg.js`, matching Bern Web's loader).

use js_sys::{Array, Function, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;

const BRIDGE_HOST_KEY: &str = "__misarinPluginStoreHost";

const BRIDGE_BOOTSTRAP_JS: &str = r#"
const HOST_KEY = "__misarinPluginStoreHost";
if (globalThis[HOST_KEY]) return globalThis[HOST_KEY];

const DB_NAME = "misarin2_plugins_v1";
const STORE_NAME = "packages";

function sameOriginStoreBase() {
  try {
    const loc = globalThis.location;
    if (!loc || (loc.protocol !== "http:" && loc.protocol !== "https:")) return "";
    const pathname = loc.pathname || "/";
    const dir = pathname.endsWith("/")
      ? pathname
      : pathname.slice(0, pathname.lastIndexOf("/") + 1);
    return `${loc.origin}${dir}plugin-store/`;
  } catch {
    return "";
  }
}

async function fetchOneCandidate(url, maxBytes, timeoutMs) {
  const controller = typeof AbortController === "function" ? new AbortController() : null;
  const timer = controller ? setTimeout(() => controller.abort(), timeoutMs) : null;
  try {
    const isJson = /\.json($|\?)/i.test(url);
    const resp = await fetch(url, {
      cache: isJson ? "no-cache" : "default",
      signal: controller ? controller.signal : undefined,
    });
    if (!resp.ok || resp.status !== 200) {
      throw new Error(`HTTP ${resp.status}`);
    }
    const ct = (resp.headers.get("content-type") || "").toLowerCase();
    if (ct.includes("text/html") || ct.includes("application/xhtml+xml")) {
      throw new Error(`返回了非预期页面 (${ct})`);
    }
    const buf = await resp.arrayBuffer();
    if (buf.byteLength > maxBytes) {
      throw new Error(`文件超出上限 (${maxBytes} bytes)`);
    }
    return new Uint8Array(buf);
  } finally {
    if (timer !== null) clearTimeout(timer);
  }
}

function fetchFirstOk(urlsJson, maxBytes, timeoutMs, callback) {
  (async () => {
    let urls = [];
    try {
      urls = JSON.parse(urlsJson);
    } catch (e) {
      callback(null, "", `无效 URL 列表: ${e}`);
      return;
    }
    let lastError = "网络不可用";
    for (const url of urls) {
      try {
        const bytes = await fetchOneCandidate(url, maxBytes, timeoutMs);
        callback(bytes, url, "");
        return;
      } catch (err) {
        const msg = err && err.name === "AbortError" ? "请求超时" : String(err?.message || err);
        lastError = `${url}: ${msg}`;
      }
    }
    callback(null, "", `所有下载节点均失败（共尝试 ${urls.length} 个）: ${lastError}`);
  })();
}

function fetchIcons(jobsJson, maxBytes, timeoutMs, callback) {
  (async () => {
    let jobs = [];
    try {
      jobs = JSON.parse(jobsJson);
    } catch {
      callback([]);
      return;
    }
    const results = await Promise.all(
      jobs.map(async (job) => {
        for (const url of job.urls || []) {
          try {
            const bytes = await fetchOneCandidate(url, maxBytes, timeoutMs);
            if (bytes && bytes.byteLength > 0) {
              return [job.id, job.relName, bytes];
            }
          } catch {
            // Try next fallback candidate
          }
        }
        return null;
      })
    );
    callback(results.filter(Boolean));
  })();
}

function openPluginDb() {
  return new Promise((resolve, reject) => {
    const idb = globalThis.indexedDB;
    if (!idb) {
      reject(new Error("IndexedDB unavailable"));
      return;
    }
    const req = idb.open(DB_NAME, 1);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(STORE_NAME)) {
        db.createObjectStore(STORE_NAME, { keyPath: "id" });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error || new Error("IndexedDB open failed"));
  });
}

function idbPut(id, bytes) {
  const copy = new Uint8Array(bytes);
  openPluginDb()
    .then((db) => new Promise((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readwrite");
      tx.objectStore(STORE_NAME).put({ id, bytes: copy });
      tx.oncomplete = () => { db.close(); resolve(); };
      tx.onerror = () => { db.close(); reject(tx.error); };
    }))
    .catch(() => {});
}

function idbDelete(id) {
  openPluginDb()
    .then((db) => new Promise((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readwrite");
      tx.objectStore(STORE_NAME).delete(id);
      tx.oncomplete = () => { db.close(); resolve(); };
      tx.onerror = () => { db.close(); reject(tx.error); };
    }))
    .catch(() => {});
}

function idbLoadAll(callback) {
  openPluginDb()
    .then((db) => new Promise((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readonly");
      const req = tx.objectStore(STORE_NAME).getAll();
      req.onsuccess = () => {
        const rows = Array.isArray(req.result) ? req.result : [];
        db.close();
        resolve(rows);
      };
      req.onerror = () => {
        db.close();
        reject(req.error);
      };
    }))
    .then((rows) => {
      const packed = [];
      for (const row of rows) {
        if (row && typeof row.id === "string" && row.bytes) {
          const u8 = row.bytes instanceof Uint8Array ? row.bytes : new Uint8Array(row.bytes);
          packed.push([row.id, u8]);
        }
      }
      callback(packed);
    })
    .catch(() => callback([]));
}

async function fetchOneWithMeta(url, ifNoneMatch, maxBytes, timeoutMs, callback) {
  const controller = typeof AbortController === "function" ? new AbortController() : null;
  const timer = controller ? setTimeout(() => controller.abort(), timeoutMs) : null;
  try {
    const headers = {};
    if (ifNoneMatch && typeof ifNoneMatch === "string") {
      headers["If-None-Match"] = ifNoneMatch;
    }
    const resp = await fetch(url, {
      cache: "no-cache",
      headers,
      signal: controller ? controller.signal : undefined,
    });
    const etag = resp.headers.get("etag") || "";
    const sig = resp.headers.get("x-plugin-signature") || resp.headers.get("x-misarin-signature") || "";
    const rev = resp.headers.get("x-plugin-revision") || resp.headers.get("x-misarin-revision") || "";
    if (resp.status === 304) {
      callback(304, null, etag, sig, rev, "");
      return;
    }
    if (!resp.ok || resp.status !== 200) {
      callback(resp.status, null, etag, sig, rev, `HTTP ${resp.status}`);
      return;
    }
    const ct = (resp.headers.get("content-type") || "").toLowerCase();
    if (ct.includes("text/html") || ct.includes("application/xhtml+xml")) {
      callback(resp.status, null, etag, sig, rev, `返回了非预期页面 (${ct})`);
      return;
    }
    const buf = await resp.arrayBuffer();
    if (buf.byteLength > maxBytes) {
      callback(resp.status, null, etag, sig, rev, `文件超出上限 (${maxBytes} bytes)`);
      return;
    }
    callback(200, new Uint8Array(buf), etag, sig, rev, "");
  } catch (err) {
    const msg = err && err.name === "AbortError" ? "请求超时" : String(err?.message || err);
    callback(0, null, "", "", "", msg);
  } finally {
    if (timer !== null) clearTimeout(timer);
  }
}

const STORE_CACHE_KEY = "misarin2_plugin_store_cache_v1";

function storeCacheGet() {
  try {
    if (typeof globalThis.localStorage !== "undefined") {
      return globalThis.localStorage.getItem(STORE_CACHE_KEY) || "";
    }
  } catch {}
  return "";
}

function storeCacheSet(jsonStr) {
  try {
    if (typeof globalThis.localStorage !== "undefined") {
      globalThis.localStorage.setItem(STORE_CACHE_KEY, jsonStr);
      return true;
    }
  } catch {}
  return false;
}

function openExternalUrl(url) {
  try {
    if (typeof url === "string" && url.startsWith("https://") && typeof globalThis.open === "function") {
      globalThis.open(url, "_blank", "noopener,noreferrer");
      return true;
    }
  } catch {}
  return false;
}

const host = {
  sameOriginStoreBase,
  fetchFirstOk,
  fetchOneWithMeta,
  fetchIcons,
  storeCacheGet,
  storeCacheSet,
  idbPut,
  idbDelete,
  idbLoadAll,
  openExternalUrl,
};
globalThis[HOST_KEY] = host;
return host;
"#;

fn ensure_host() -> Option<JsValue> {
    let global = js_sys::global();
    if let Ok(existing) = Reflect::get(&global, &JsValue::from_str(BRIDGE_HOST_KEY)) {
        if !existing.is_null() && !existing.is_undefined() {
            return Some(existing);
        }
    }
    let factory = Function::new_no_args(BRIDGE_BOOTSTRAP_JS);
    factory.call0(&global).ok()
}

fn call_host_method(name: &str, args: &Array) -> Option<JsValue> {
    let host = ensure_host()?;
    let method = Reflect::get(&host, &JsValue::from_str(name)).ok()?;
    let func: Function = method.dyn_into().ok()?;
    func.apply(&host, args).ok()
}

/// Returns the same-origin `./plugin-store/` base URL when served over `http(s):`.
pub fn same_origin_store_base() -> Option<String> {
    let val = call_host_method("sameOriginStoreBase", &Array::new())?;
    let base = val.as_string().unwrap_or_default();
    if base.is_empty() { None } else { Some(base) }
}

/// Fetch the first valid response from `urls` using browser `fetch()`.
pub fn fetch_first_ok<F>(urls: &[String], max_bytes: usize, timeout_ms: u32, on_done: F)
where
    F: FnOnce(Result<(Vec<u8>, String), String>) + 'static,
{
    let urls_json = serde_json::to_string(urls).unwrap_or_else(|_| "[]".to_string());
    let cb = Closure::once_into_js(
        move |bytes_val: JsValue, matched_url: String, err: String| {
            if !err.is_empty() || bytes_val.is_null() || bytes_val.is_undefined() {
                let reason = if err.is_empty() {
                    "网络请求返回空数据".to_string()
                } else {
                    err
                };
                on_done(Err(reason));
            } else {
                let u8_arr = Uint8Array::new(&bytes_val);
                on_done(Ok((u8_arr.to_vec(), matched_url)));
            }
        },
    );
    let args = Array::new();
    args.push(&JsValue::from_str(&urls_json));
    args.push(&JsValue::from_f64(max_bytes as f64));
    args.push(&JsValue::from_f64(timeout_ms as f64));
    args.push(&cb);
    let _ = call_host_method("fetchFirstOk", &args);
}

/// Parallel icon fetch jobs: each entry is `(plugin_id, rel_name, candidate_urls)`.
pub fn fetch_icons<F>(
    jobs: &[(String, String, Vec<String>)],
    max_bytes: usize,
    timeout_ms: u32,
    on_done: F,
) where
    F: FnOnce(Vec<(String, String, Vec<u8>)>) + 'static,
{
    #[derive(serde::Serialize)]
    struct JsIconJob<'a> {
        id: &'a str,
        #[serde(rename = "relName")]
        rel_name: &'a str,
        urls: &'a [String],
    }
    let payload: Vec<JsIconJob<'_>> = jobs
        .iter()
        .map(|(id, rel, urls)| JsIconJob {
            id,
            rel_name: rel,
            urls,
        })
        .collect();
    let jobs_json = serde_json::to_string(&payload).unwrap_or_else(|_| "[]".to_string());
    let cb = Closure::once_into_js(move |arr_val: JsValue| {
        let mut out = Vec::new();
        if let Ok(arr) = arr_val.dyn_into::<Array>() {
            for entry in arr.iter() {
                if let Ok(tuple) = entry.dyn_into::<Array>() {
                    let id = tuple.get(0).as_string().unwrap_or_default();
                    let rel = tuple.get(1).as_string().unwrap_or_default();
                    let bytes_js = tuple.get(2);
                    if !id.is_empty() && !bytes_js.is_null() && !bytes_js.is_undefined() {
                        let bytes = Uint8Array::new(&bytes_js).to_vec();
                        out.push((id, rel, bytes));
                    }
                }
            }
        }
        on_done(out);
    });
    let args = Array::new();
    args.push(&JsValue::from_str(&jobs_json));
    args.push(&JsValue::from_f64(max_bytes as f64));
    args.push(&JsValue::from_f64(timeout_ms as f64));
    args.push(&cb);
    let _ = call_host_method("fetchIcons", &args);
}

pub fn idb_put_plugin(id: &str, bytes: &[u8]) {
    let args = Array::new();
    args.push(&JsValue::from_str(id));
    args.push(&Uint8Array::from(bytes));
    let _ = call_host_method("idbPut", &args);
}

pub fn idb_delete_plugin(id: &str) {
    let args = Array::new();
    args.push(&JsValue::from_str(id));
    let _ = call_host_method("idbDelete", &args);
}

pub fn idb_load_all<F>(on_done: F)
where
    F: FnOnce(Vec<(String, Vec<u8>)>) + 'static,
{
    let cb = Closure::once_into_js(move |arr_val: JsValue| {
        let mut out = Vec::new();
        if let Ok(arr) = arr_val.dyn_into::<Array>() {
            for entry in arr.iter() {
                if let Ok(tuple) = entry.dyn_into::<Array>() {
                    let id = tuple.get(0).as_string().unwrap_or_default();
                    let bytes_js = tuple.get(1);
                    if !id.is_empty() && !bytes_js.is_null() && !bytes_js.is_undefined() {
                        let bytes = Uint8Array::new(&bytes_js).to_vec();
                        out.push((id, bytes));
                    }
                }
            }
        }
        on_done(out);
    });
    let args = Array::new();
    args.push(&cb);
    let _ = call_host_method("idbLoadAll", &args);
}

/// Result metadata returned by `fetch_one_with_meta`.
pub struct WebFetchMetaResponse {
    pub status: u16,
    pub bytes: Option<Vec<u8>>,
    pub etag: Option<String>,
    pub signature: Option<String>,
    pub revision: Option<String>,
}

/// Fetch a single URL with optional `If-None-Match` and return HTTP status + response headers + bytes.
pub fn fetch_one_with_meta<F>(
    url: &str,
    if_none_match: Option<&str>,
    max_bytes: usize,
    timeout_ms: u32,
    on_done: F,
) where
    F: FnOnce(Result<WebFetchMetaResponse, String>) + 'static,
{
    let cb = Closure::once_into_js(
        move |status_f: f64,
              bytes_val: JsValue,
              etag: String,
              sig: String,
              rev: String,
              err: String| {
            let status = status_f as u16;
            if !err.is_empty() {
                on_done(Err(err));
                return;
            }
            let bytes = if bytes_val.is_null() || bytes_val.is_undefined() {
                None
            } else {
                Some(Uint8Array::new(&bytes_val).to_vec())
            };
            let opt = |s: String| {
                let t = s.trim();
                if t.is_empty() {
                    None
                } else {
                    Some(t.to_string())
                }
            };
            on_done(Ok(WebFetchMetaResponse {
                status,
                bytes,
                etag: opt(etag),
                signature: opt(sig),
                revision: opt(rev),
            }));
        },
    );
    let args = Array::new();
    args.push(&JsValue::from_str(url));
    args.push(&JsValue::from_str(if_none_match.unwrap_or("")));
    args.push(&JsValue::from_f64(max_bytes as f64));
    args.push(&JsValue::from_f64(timeout_ms as f64));
    args.push(&cb);
    if call_host_method("fetchOneWithMeta", &args).is_none() {
        // Fallback error if bridge unavailable.
    }
}

pub fn store_cache_get() -> Option<String> {
    let val = call_host_method("storeCacheGet", &Array::new())?;
    let s = val.as_string().unwrap_or_default();
    if s.is_empty() { None } else { Some(s) }
}

pub fn store_cache_set(json: &str) -> bool {
    let args = Array::new();
    args.push(&JsValue::from_str(json));
    call_host_method("storeCacheSet", &args)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn open_external_url(url: &str) -> bool {
    let args = Array::new();
    args.push(&JsValue::from_str(url));
    call_host_method("openExternalUrl", &args)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}
