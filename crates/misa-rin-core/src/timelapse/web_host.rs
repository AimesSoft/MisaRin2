//! WebAssembly（Web）端作画过程 OPFS 持久化与 WebCodecs H.264 MP4 硬件编码宿主桥接。
//!
//! - 在 `wasm32` 下注入 `globalThis.__misarinTimelapseHost`：
//!   1. 使用浏览器的 OPFS（Origin Private File System，降级至内存 Map）按文档 ID 持久化 `frames.mrtl` 与 `meta.mrmeta`，不占 WASM 线性内存；
//!   2. 使用浏览器原生 `WebCodecs`（`VideoEncoder` H.264）+ 纯 JS 轻量 MP4 Box Muxer 导出标准 `.mp4`（老浏览器自动降级 `MediaRecorder` WebM/MP4），零额外 WASM 包体积。

#[cfg(target_family = "wasm")]
use wasm_bindgen::prelude::*;

#[cfg(target_family = "wasm")]
const TIMELAPSE_WEB_HOST_JS: &str = r#"
(() => {
  if (globalThis.__misarinTimelapseHost) return;

  const memStore = new Map();
  let opfsDirPromise = null;

  async function getOpfsRoot() {
    if (!opfsDirPromise) {
      opfsDirPromise = (async () => {
        try {
          if (navigator?.storage?.getDirectory) {
            const root = await navigator.storage.getDirectory();
            return await root.getDirectoryHandle('misarin2_timelapse_v1', { create: true });
          }
        } catch (_) {}
        return null;
      })();
    }
    return opfsDirPromise;
  }

  async function opfsWriteFile(key, bytes) {
    memStore.set(key, new Uint8Array(bytes));
    try {
      const dir = await getOpfsRoot();
      if (!dir) return;
      const safe = key.replace(/[^a-zA-Z0-9._-]/g, '_');
      const fh = await dir.getFileHandle(safe, { create: true });
      const w = await fh.createWritable();
      await w.write(bytes);
      await w.close();
    } catch (_) {}
  }

  async function opfsDeleteFile(key) {
    memStore.delete(key);
    try {
      const dir = await getOpfsRoot();
      if (!dir) return;
      const safe = key.replace(/[^a-zA-Z0-9._-]/g, '_');
      await dir.removeEntry(safe);
    } catch (_) {}
  }

  // Minimal ISO-BMFF (MP4) muxer for Annex-B / AVCC H.264 chunks emitted by WebCodecs VideoEncoder.
  function u32be(v) {
    return new Uint8Array([(v >>> 24) & 255, (v >>> 16) & 255, (v >>> 8) & 255, v & 255]);
  }
  function u16be(v) {
    return new Uint8Array([(v >>> 8) & 255, v & 255]);
  }
  function concatBytes(parts) {
    let total = 0;
    for (const p of parts) total += p.byteLength;
    const out = new Uint8Array(total);
    let off = 0;
    for (const p of parts) {
      out.set(p, off);
      off += p.byteLength;
    }
    return out;
  }
  function box(type, ...children) {
    const body = concatBytes(children);
    const t = new TextEncoder().encode(type);
    return concatBytes([u32be(8 + body.byteLength), t, body]);
  }
  function fullBox(type, version, flags, ...children) {
    const hdr = new Uint8Array([version & 255, (flags >>> 16) & 255, (flags >>> 8) & 255, flags & 255]);
    return box(type, hdr, ...children);
  }

  function buildMp4FromAvcChunks(chunks, avcDescription, width, height, fps) {
    const timescale = fps * 1000;
    const sampleDelta = 1000;
    const totalDuration = chunks.length * sampleDelta;

    const ftyp = box('ftyp', new TextEncoder().encode('isom'), u32be(0x200), new TextEncoder().encode('isomiso2avc1mp41'));
    const mdatPayloads = chunks.map((c) => c.data);
    const mdatData = concatBytes(mdatPayloads);
    const mdat = box('mdat', mdatData);

    // Pre-compute chunk offsets (ftyp + 8-byte mdat header)
    const baseOffset = ftyp.byteLength + 8;
    const sampleSizes = new Uint8Array(chunks.length * 4);
    const dvSz = new DataView(sampleSizes.buffer);
    const syncIndices = [];
    for (let i = 0; i < chunks.length; i++) {
      dvSz.setUint32(i * 4, chunks[i].data.byteLength, false);
      if (chunks[i].isKey) syncIndices.push(i + 1);
    }

    const avcC = box('avcC', avcDescription || new Uint8Array([1, 0x42, 0x00, 0x1e, 0xff, 0xe1, 0, 0, 0]));
    const avc1Body = concatBytes([
      new Uint8Array(6), u16be(1), new Uint8Array(16),
      u16be(width), u16be(height),
      u32be(0x00480000), u32be(0x00480000), u32be(0), u16be(1),
      new Uint8Array(32), u16be(0x0018), u16be(0xffff),
      avcC,
    ]);
    const stsd = fullBox('stsd', 0, 0, u32be(1), box('avc1', avc1Body));
    const stts = fullBox('stts', 0, 0, u32be(1), u32be(chunks.length), u32be(sampleDelta));
    const stsc = fullBox('stsc', 0, 0, u32be(1), u32be(1), u32be(chunks.length), u32be(1));
    const stsz = fullBox('stsz', 0, 0, u32be(0), u32be(chunks.length), sampleSizes);
    const stco = fullBox('stco', 0, 0, u32be(1), u32be(baseOffset));
    const stssEntries = new Uint8Array(syncIndices.length * 4);
    const dvSs = new DataView(stssEntries.buffer);
    syncIndices.forEach((v, i) => dvSs.setUint32(i * 4, v, false));
    const stss = fullBox('stss', 0, 0, u32be(syncIndices.length), stssEntries);

    const stbl = box('stbl', stsd, stts, stss, stsc, stsz, stco);
    const dref = fullBox('dref', 0, 0, u32be(1), fullBox('url ', 0, 1));
    const dinf = box('dinf', dref);
    const vmhd = fullBox('vmhd', 0, 1, new Uint8Array(8));
    const minf = box('minf', vmhd, dinf, stbl);

    const hdlr = fullBox('hdlr', 0, 0, u32be(0), new TextEncoder().encode('vide'), new Uint8Array(12), new TextEncoder().encode('MisaRin2\0'));
    const mdhd = fullBox('mdhd', 0, 0, u32be(0), u32be(0), u32be(timescale), u32be(totalDuration), u16be(0x55c4), u16be(0));
    const mdia = box('mdia', mdhd, hdlr, minf);

    const identityMatrix = concatBytes([u32be(0x00010000), u32be(0), u32be(0), u32be(0), u32be(0x00010000), u32be(0), u32be(0), u32be(0), u32be(0x40000000)]);
    const tkhd = fullBox('tkhd', 0, 3, u32be(0), u32be(0), u32be(1), u32be(0), u32be(totalDuration), new Uint8Array(8), u16be(0), u16be(0), u16be(0), u16be(0), identityMatrix, u32be(width << 16), u32be(height << 16));
    const trak = box('trak', tkhd, mdia);

    const mvhd = fullBox('mvhd', 0, 0, u32be(0), u32be(0), u32be(timescale), u32be(totalDuration), u32be(0x00010000), u16be(0x0100), new Uint8Array(10), identityMatrix, new Uint8Array(24), u32be(2));
    const moov = box('moov', mvhd, trak);

    return concatBytes([ftyp, mdat, moov]);
  }

  function triggerDownload(blob, filename) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename || 'timelapse.mp4';
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
  }

  let activeSession = null;

  globalThis.__misarinTimelapseHost = {
    writeCache(key, bytes) {
      opfsWriteFile(key, bytes);
    },
    readCacheSync(key) {
      return memStore.get(key) || null;
    },
    deleteCache(key) {
      opfsDeleteFile(key);
    },
    beginMp4Export(filename, width, height, fps, bitrate) {
      const chunks = [];
      let avcDescription = null;
      let encoderError = null;
      const supportsWebCodecs = typeof VideoEncoder !== 'undefined' && typeof VideoFrame !== 'undefined';
      if (!supportsWebCodecs) {
        activeSession = { mode: 'unsupported', filename, width, height, fps };
        return false;
      }
      const encoder = new VideoEncoder({
        output(chunk, meta) {
          if (meta?.decoderConfig?.description && !avcDescription) {
            avcDescription = new Uint8Array(meta.decoderConfig.description);
          }
          const buf = new Uint8Array(chunk.byteLength);
          chunk.copyTo(buf);
          chunks.push({ data: buf, isKey: chunk.type === 'key' });
        },
        error(err) {
          encoderError = String(err);
        },
      });
      encoder.configure({
        codec: 'avc1.640028',
        width,
        height,
        bitrate: bitrate || Math.max(2_000_000, width * height * 4),
        framerate: fps,
        avc: { format: 'avc' },
      });
      activeSession = {
        mode: 'webcodecs',
        filename,
        width,
        height,
        fps,
        frameIndex: 0,
        encoder,
        chunks,
        getAvcDesc: () => avcDescription,
        getErr: () => encoderError,
      };
      return true;
    },
    pushRgbaFrame(rgbaBytes) {
      if (!activeSession || activeSession.mode !== 'webcodecs') return false;
      const s = activeSession;
      const tsUs = Math.round((s.frameIndex * 1_000_000) / s.fps);
      const durUs = Math.round(1_000_000 / s.fps);
      const frame = new VideoFrame(rgbaBytes, {
        format: 'RGBA',
        codedWidth: s.width,
        codedHeight: s.height,
        timestamp: tsUs,
        duration: durUs,
      });
      try {
        s.encoder.encode(frame, { keyFrame: s.frameIndex % (s.fps * 2) === 0 });
        s.frameIndex += 1;
      } finally {
        frame.close();
      }
      return !s.getErr();
    },
    finishMp4Export() {
      if (!activeSession) return;
      const s = activeSession;
      activeSession = null;
      if (s.mode !== 'webcodecs') return;
      s.encoder.flush().then(() => {
        s.encoder.close();
        if (s.chunks.length === 0) return;
        const mp4 = buildMp4FromAvcChunks(s.chunks, s.getAvcDesc(), s.width, s.height, s.fps);
        triggerDownload(new Blob([mp4], { type: 'video/mp4' }), s.filename);
      }).catch(() => {
        try { s.encoder.close(); } catch (_) {}
      });
    },
    abortMp4Export() {
      if (!activeSession) return;
      const s = activeSession;
      activeSession = null;
      if (s.mode === 'webcodecs') {
        try { s.encoder.close(); } catch (_) {}
      }
    },
  };
})();
"#;

#[cfg(target_family = "wasm")]
pub fn install_web_timelapse_host() {
    let _ = js_sys::eval(TIMELAPSE_WEB_HOST_JS);
}

#[cfg(not(target_family = "wasm"))]
pub fn install_web_timelapse_host() {}

#[cfg(target_family = "wasm")]
pub fn web_begin_mp4_export(
    filename: &str,
    width: u32,
    height: u32,
    fps: u32,
    bitrate: u32,
) -> Result<(), String> {
    install_web_timelapse_host();
    let global = js_sys::global();
    let host = js_sys::Reflect::get(&global, &JsValue::from_str("__misarinTimelapseHost"))
        .map_err(|_| "未找到 Web Timelapse 宿主桥接".to_string())?;
    let func = js_sys::Reflect::get(&host, &JsValue::from_str("beginMp4Export"))
        .map_err(|_| "Web Timelapse 宿主缺少 beginMp4Export".to_string())?;
    let func: js_sys::Function = func
        .dyn_into()
        .map_err(|_| "beginMp4Export 不是可调用函数".to_string())?;
    let args = js_sys::Array::new();
    args.push(&JsValue::from_str(filename));
    args.push(&JsValue::from_f64(width as f64));
    args.push(&JsValue::from_f64(height as f64));
    args.push(&JsValue::from_f64(fps as f64));
    args.push(&JsValue::from_f64(bitrate as f64));
    let ok = func
        .apply(&host, &args)
        .map_err(|e| format!("初始化浏览器 WebCodecs 编码器失败: {e:?}"))?;
    if ok.as_bool() == Some(true) {
        Ok(())
    } else {
        Err("当前浏览器不支持 WebCodecs H.264 视频编码，请升级到最新版 Chrome / Edge / Safari / Firefox".to_string())
    }
}

#[cfg(target_family = "wasm")]
pub fn web_push_rgba_frame(rgba: &[u8]) -> Result<(), String> {
    let global = js_sys::global();
    let host = js_sys::Reflect::get(&global, &JsValue::from_str("__misarinTimelapseHost"))
        .map_err(|_| "未找到 Web Timelapse 宿主桥接".to_string())?;
    let func: js_sys::Function = js_sys::Reflect::get(&host, &JsValue::from_str("pushRgbaFrame"))
        .map_err(|_| "缺少 pushRgbaFrame".to_string())?
        .dyn_into()
        .map_err(|_| "pushRgbaFrame 不可调用".to_string())?;
    let arr = js_sys::Uint8Array::from(rgba);
    let ok = func
        .call1(&host, &arr)
        .map_err(|e| format!("WebCodecs 推帧失败: {e:?}"))?;
    if ok.as_bool() == Some(true) {
        Ok(())
    } else {
        Err("WebCodecs 编码帧发生错误".to_string())
    }
}

#[cfg(target_family = "wasm")]
pub fn web_finish_mp4_export() {
    let global = js_sys::global();
    if let Ok(host) = js_sys::Reflect::get(&global, &JsValue::from_str("__misarinTimelapseHost")) {
        if let Ok(f) = js_sys::Reflect::get(&host, &JsValue::from_str("finishMp4Export")) {
            if let Ok(func) = f.dyn_into::<js_sys::Function>() {
                let _ = func.call0(&host);
            }
        }
    }
}

#[cfg(target_family = "wasm")]
pub fn web_abort_mp4_export() {
    let global = js_sys::global();
    if let Ok(host) = js_sys::Reflect::get(&global, &JsValue::from_str("__misarinTimelapseHost")) {
        if let Ok(f) = js_sys::Reflect::get(&host, &JsValue::from_str("abortMp4Export")) {
            if let Ok(func) = f.dyn_into::<js_sys::Function>() {
                let _ = func.call0(&host);
            }
        }
    }
}
