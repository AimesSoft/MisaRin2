// Co-located Web HTML5 HiDPI Reference Image Viewer (`id: reference_viewer`).
// Uses `globalThis.__misarinBridge` (`refRevision`, `refMeta`, `refRgba`, `refViewUpdate`, `refEyedrop`)
// for cached RGBA rendering, cursor-anchored zoom/pan, and pixel-accurate eyedropper sampling.

const MIN_ZOOM = 0.35;
const MAX_ZOOM = 8.0;
const DRAG_NONE = 0;
const DRAG_PAN = 1;
const DRAG_EYEDROP = 2;

function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

export function mount({ host, props, actions, theme, effect, onCleanup }) {
  void actions;
  host.style.width = "100%";
  host.style.height = "100%";
  host.style.position = "relative";
  host.style.overflow = "hidden";

  const canvas = document.createElement("canvas");
  canvas.style.cssText =
    "width:100%;height:100%;display:block;touch-action:none;user-select:none;-webkit-user-select:none;";
  const ctx = canvas.getContext("2d");

  const srcCanvas = document.createElement("canvas");
  const srcCtx = srcCanvas.getContext("2d");

  const state = {
    viewW: 320,
    viewH: 300,
    dpr: Math.min(Math.max(window.devicePixelRatio || 1, 1), 3),
    cardId: "",
    fetchedBridgeRev: 0,
    lastPropRev: -1,
    srcW: 0,
    srcH: 0,
    srcRgba: null,
    zoom: 1.0,
    panX: 0.0,
    panY: 0.0,
    isDark: true,
    darkBrightness: 0.50,
    eyedropperProp: false,
    altHeld: false,
    dragMode: DRAG_NONE,
    activePointerId: null,
    lastPtrX: 0,
    lastPtrY: 0,
    hoverActive: false,
    hoverX: 0,
    hoverY: 0,
    sampledArgb: 0,
    hasSampledColor: false,
  };

  function isEyedropperActive() {
    return state.eyedropperProp || state.altHeld;
  }

  function refreshPixelsIfNeeded(force) {
    const bridge = globalThis.__misarinBridge;
    if (!bridge || typeof bridge.refRevision !== "function") return false;
    const curRev = Number(bridge.refRevision()) || 0;
    if (!force && curRev === state.fetchedBridgeRev && state.srcW > 0 && state.srcH > 0) {
      return false;
    }
    const meta = typeof bridge.refMeta === "function" ? bridge.refMeta(state.cardId) : null;
    const w = meta && meta.length >= 2 ? Number(meta[0]) : 0;
    const h = meta && meta.length >= 2 ? Number(meta[1]) : 0;
    if (w > 0 && h > 0 && typeof bridge.refRgba === "function") {
      const bytes = bridge.refRgba(state.cardId);
      if (bytes && bytes.length >= w * h * 4 && srcCtx) {
        srcCanvas.width = w;
        srcCanvas.height = h;
        const imgData = new ImageData(new Uint8ClampedArray(bytes.buffer, bytes.byteOffset, w * h * 4), w, h);
        srcCtx.putImageData(imgData, 0, 0);
        state.srcW = w;
        state.srcH = h;
        state.srcRgba = bytes;
        state.fetchedBridgeRev = curRev;
        return true;
      }
    }
    state.srcW = 0;
    state.srcH = 0;
    state.srcRgba = null;
    state.fetchedBridgeRev = curRev;
    return true;
  }

  function computeDrawRect() {
    if (state.srcW <= 0 || state.srcH <= 0 || state.viewW <= 1 || state.viewH <= 1) {
      return null;
    }
    const baseScale = Math.min(state.viewW / state.srcW, state.viewH / state.srcH);
    const effScale = baseScale * state.zoom;
    const w = state.srcW * effScale;
    const h = state.srcH * effScale;
    if (w <= 0.5 || h <= 0.5) return null;
    const x = (state.viewW - w) * 0.5 + state.panX;
    const y = (state.viewH - h) * 0.5 + state.panY;
    return { x, y, w, h, effScale };
  }

  function localToUv(px, py, clampToImg) {
    const dr = computeDrawRect();
    if (!dr) return null;
    const u = (px - dr.x) / dr.w;
    const v = (py - dr.y) / dr.h;
    if (!clampToImg && (u < 0 || u > 1 || v < 0 || v > 1)) return null;
    return [clamp(u, 0, 1), clamp(v, 0, 1)];
  }

  function sampleLocalArgb(u, v) {
    if (!state.srcRgba || state.srcW <= 0 || state.srcH <= 0) return 0;
    const sx = Math.min(state.srcW - 1, Math.max(0, Math.floor(clamp(u, 0, 1) * state.srcW)));
    const sy = Math.min(state.srcH - 1, Math.max(0, Math.floor(clamp(v, 0, 1) * state.srcH)));
    const off = (sy * state.srcW + sx) * 4;
    if (off + 3 >= state.srcRgba.length) return 0;
    return (
      (0xff000000 |
        (state.srcRgba[off] << 16) |
        (state.srcRgba[off + 1] << 8) |
        state.srcRgba[off + 2]) >>>
      0
    );
  }

  function syncViewToBridge() {
    const bridge = globalThis.__misarinBridge;
    if (bridge && typeof bridge.refViewUpdate === "function") {
      bridge.refViewUpdate(state.cardId, state.zoom, state.panX, state.panY);
    }
  }

  function performEyedrop(px, py, commit, clampToImg) {
    const uv = localToUv(px, py, clampToImg);
    if (!uv) return false;
    const bridge = globalThis.__misarinBridge;
    if (bridge && typeof bridge.refEyedrop === "function") {
      const argb = Number(bridge.refEyedrop(state.cardId, uv[0], uv[1], Boolean(commit))) >>> 0;
      if (argb !== 0) {
        state.sampledArgb = argb;
        state.hasSampledColor = true;
        return true;
      }
    }
    return false;
  }

  function updateCursorStyle() {
    if (isEyedropperActive()) {
      canvas.style.cursor = "crosshair";
    } else if (state.dragMode === DRAG_PAN) {
      canvas.style.cursor = "grabbing";
    } else {
      canvas.style.cursor = "grab";
    }
  }

  function draw() {
    if (!ctx || state.viewW <= 0 || state.viewH <= 0) return;
    const w = state.viewW;
    const h = state.viewH;
    const dpr = state.dpr;

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, 0, w, h);
    ctx.clip();

    const darkGray = Math.round(20 + clamp(state.darkBrightness, 0, 1) * 40);
    ctx.fillStyle = state.isDark ? `rgb(${darkGray}, ${darkGray}, ${darkGray})` : "#eaeaea";
    ctx.fillRect(0, 0, w, h);

    const dr = computeDrawRect();
    if (dr && state.srcW > 0 && state.srcH > 0) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(dr.x, dr.y, dr.w, dr.h);
      ctx.clip();

      const tile = 8;
      ctx.fillStyle = state.isDark ? "#262626" : "#ececec";
      ctx.fillRect(dr.x, dr.y, dr.w, dr.h);
      ctx.fillStyle = state.isDark ? "#303030" : "#d8d8d8";
      const col0 = Math.floor(Math.max(0, dr.x) / tile);
      const col1 = Math.ceil(Math.min(w, dr.x + dr.w) / tile);
      const row0 = Math.floor(Math.max(0, dr.y) / tile);
      const row1 = Math.ceil(Math.min(h, dr.y + dr.h) / tile);
      for (let r = row0; r < row1; r++) {
        for (let c = col0; c < col1; c++) {
          if (((r + c) & 1) === 0) {
            ctx.fillRect(c * tile, r * tile, tile, tile);
          }
        }
      }

      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(srcCanvas, dr.x, dr.y, dr.w, dr.h);
      ctx.restore();

      ctx.save();
      ctx.strokeStyle = state.isDark ? "rgba(255,255,255,0.10)" : "rgba(255,255,255,0.18)";
      ctx.lineWidth = 1;
      ctx.strokeRect(dr.x + 0.5, dr.y + 0.5, Math.max(0, dr.w - 1), Math.max(0, dr.h - 1));
      ctx.restore();
    }

    if (state.hoverActive && isEyedropperActive() && state.srcW > 0 && state.srcH > 0) {
      const x = state.hoverX;
      const y = state.hoverY;
      const arm = 9;
      const uv = localToUv(x, y, state.dragMode === DRAG_EYEDROP);
      if (uv) {
        const col =
          state.dragMode === DRAG_EYEDROP && state.hasSampledColor
            ? state.sampledArgb
            : sampleLocalArgb(uv[0], uv[1]);
        if (col !== 0) {
          const r = (col >>> 16) & 0xff;
          const g = (col >>> 8) & 0xff;
          const b = col & 0xff;
          ctx.save();
          ctx.beginPath();
          ctx.arc(x, y, 17, 0, Math.PI * 2);
          ctx.strokeStyle = "rgba(10, 10, 15, 0.88)";
          ctx.lineWidth = 8;
          ctx.stroke();

          ctx.beginPath();
          ctx.arc(x, y, 17, 0, Math.PI * 2);
          ctx.strokeStyle = `rgb(${r}, ${g}, ${b})`;
          ctx.lineWidth = 5;
          ctx.stroke();

          ctx.beginPath();
          ctx.arc(x, y, 14.5, 0, Math.PI * 2);
          ctx.strokeStyle = "rgba(255, 255, 255, 0.92)";
          ctx.lineWidth = 1.2;
          ctx.stroke();
          ctx.restore();
        }
      }

      ctx.save();
      ctx.strokeStyle = "rgba(10, 10, 15, 0.88)";
      ctx.lineWidth = 3;
      ctx.beginPath();
      ctx.moveTo(x - arm, y);
      ctx.lineTo(x + arm, y);
      ctx.moveTo(x, y - arm);
      ctx.lineTo(x, y + arm);
      ctx.stroke();

      ctx.strokeStyle = "rgba(255, 255, 255, 0.96)";
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.moveTo(x - arm, y);
      ctx.lineTo(x + arm, y);
      ctx.moveTo(x, y - arm);
      ctx.lineTo(x, y + arm);
      ctx.stroke();
      ctx.restore();
    }
    ctx.restore();
  }

  function localPoint(e) {
    const rect = canvas.getBoundingClientRect();
    return [e.clientX - rect.left, e.clientY - rect.top];
  }

  const onWheel = (e) => {
    state.altHeld = Boolean(e.altKey);
    if (isEyedropperActive() || state.dragMode === DRAG_EYEDROP) {
      e.preventDefault();
      return;
    }
    e.preventDefault();
    const [mx, my] = localPoint(e);
    const factor =
      e.deltaMode === 1
        ? Math.pow(1.12, clamp(-e.deltaY / 3, -6, 6))
        : Math.exp(clamp(-e.deltaY, -300, 300) * 0.0018);
    const oldZoom = state.zoom;
    const newZoom = clamp(oldZoom * factor, MIN_ZOOM, MAX_ZOOM);
    if (Math.abs(newZoom - oldZoom) > 1e-6) {
      const ratio = newZoom / oldZoom;
      const cx = state.viewW * 0.5;
      const cy = state.viewH * 0.5;
      state.panX = mx - cx - (mx - cx - state.panX) * ratio;
      state.panY = my - cy - (my - cy - state.panY) * ratio;
      state.zoom = newZoom;
      draw();
      syncViewToBridge();
    }
  };

  const onPointerDown = (e) => {
    if (e.button !== 0) return;
    state.altHeld = Boolean(e.altKey);
    const [x, y] = localPoint(e);
    state.hoverActive = true;
    state.hoverX = x;
    state.hoverY = y;
    state.lastPtrX = x;
    state.lastPtrY = y;
    state.activePointerId = e.pointerId;
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch {
      // Ignore
    }
    if (isEyedropperActive()) {
      if (performEyedrop(x, y, false, false)) {
        state.dragMode = DRAG_EYEDROP;
      } else {
        state.dragMode = DRAG_NONE;
      }
    } else {
      state.dragMode = DRAG_PAN;
    }
    updateCursorStyle();
    draw();
  };

  const onPointerMove = (e) => {
    state.altHeld = Boolean(e.altKey);
    const [x, y] = localPoint(e);
    state.hoverActive = true;
    state.hoverX = x;
    state.hoverY = y;
    updateCursorStyle();

    if (state.dragMode === DRAG_EYEDROP && e.pointerId === state.activePointerId) {
      performEyedrop(x, y, false, true);
      draw();
      return;
    }
    if (state.dragMode === DRAG_PAN && e.pointerId === state.activePointerId) {
      if (isEyedropperActive()) {
        draw();
        return;
      }
      state.panX += x - state.lastPtrX;
      state.panY += y - state.lastPtrY;
      state.lastPtrX = x;
      state.lastPtrY = y;
      draw();
      syncViewToBridge();
      return;
    }
    if (isEyedropperActive()) {
      draw();
    }
  };

  const onPointerUp = (e) => {
    if (e.pointerId !== state.activePointerId) return;
    const [x, y] = localPoint(e);
    state.hoverX = x;
    state.hoverY = y;
    if (state.dragMode === DRAG_EYEDROP) {
      performEyedrop(x, y, true, true);
    } else if (state.dragMode === DRAG_PAN) {
      syncViewToBridge();
    }
    try {
      if (canvas.hasPointerCapture(e.pointerId)) {
        canvas.releasePointerCapture(e.pointerId);
      }
    } catch {
      // Ignore
    }
    state.dragMode = DRAG_NONE;
    state.activePointerId = null;
    updateCursorStyle();
    draw();
  };

  const onPointerLeave = () => {
    if (state.dragMode === DRAG_NONE) {
      state.hoverActive = false;
      draw();
    }
  };

  const onKeyDown = (e) => {
    if (e.key === "Alt" && !state.altHeld) {
      state.altHeld = true;
      updateCursorStyle();
      draw();
    }
  };

  const onKeyUp = (e) => {
    if (e.key === "Alt" && state.altHeld) {
      state.altHeld = false;
      updateCursorStyle();
      draw();
    }
  };

  function syncSize() {
    const rect = host.getBoundingClientRect();
    const w = Math.max(1, rect.width || 320);
    const h = Math.max(1, rect.height || 300);
    const dpr = Math.min(Math.max(window.devicePixelRatio || 1, 1), 3);
    const pxW = Math.max(1, Math.round(w * dpr));
    const pxH = Math.max(1, Math.round(h * dpr));
    if (
      Math.abs(w - state.viewW) > 0.25 ||
      Math.abs(h - state.viewH) > 0.25 ||
      dpr !== state.dpr ||
      canvas.width !== pxW ||
      canvas.height !== pxH
    ) {
      state.viewW = w;
      state.viewH = h;
      state.dpr = dpr;
      canvas.width = pxW;
      canvas.height = pxH;
      draw();
    }
  }

  const ro = new ResizeObserver(() => syncSize());
  ro.observe(host);

  canvas.addEventListener("wheel", onWheel, { passive: false });
  canvas.addEventListener("pointerdown", onPointerDown);
  canvas.addEventListener("pointermove", onPointerMove);
  canvas.addEventListener("pointerup", onPointerUp);
  canvas.addEventListener("pointercancel", onPointerUp);
  canvas.addEventListener("pointerleave", onPointerLeave);
  window.addEventListener("keydown", onKeyDown);
  window.addEventListener("keyup", onKeyUp);

  effect(() => {
    state.isDark = Boolean(theme.dark());
    const nextCardId = String(props.cardId?.() ?? "");
    const nextZoom = clamp(Number(props.zoom?.() ?? 1.0) || 1.0, MIN_ZOOM, MAX_ZOOM);
    const nextPanX = Number(props.panX?.() ?? 0.0) || 0.0;
    const nextPanY = Number(props.panY?.() ?? 0.0) || 0.0;
    const nextPropRev = Number(props.revision?.() ?? 0);
    void props.imgWidth?.();
    void props.imgHeight?.();
    state.eyedropperProp = Boolean(props.eyedropperActive?.());
    const rawDb = Number(props.darkBrightness?.() ?? 0.50);
    state.darkBrightness = Number.isFinite(rawDb) ? clamp(rawDb, 0, 1) : 0.50;

    const cardChanged = nextCardId !== state.cardId;
    const propRevChanged = nextPropRev !== state.lastPropRev;
    state.cardId = nextCardId;

    refreshPixelsIfNeeded(cardChanged);
    if (state.dragMode === DRAG_NONE && (cardChanged || propRevChanged)) {
      state.zoom = nextZoom;
      state.panX = nextPanX;
      state.panY = nextPanY;
      state.lastPropRev = nextPropRev;
    } else if (propRevChanged) {
      state.lastPropRev = nextPropRev;
    }
    updateCursorStyle();
    draw();
  });

  host.appendChild(canvas);
  syncSize();
  updateCursorStyle();
  draw();

  // Lightweight 30Hz revision poller for live canvas-linked reference updates.
  const liveTimerId = window.setInterval(() => {
    if (document.hidden || !state.cardId) return;
    const bridge = globalThis.__misarinBridge;
    if (!bridge || typeof bridge.refRevision !== "function") return;
    const curRev = Number(bridge.refRevision()) || 0;
    if (curRev !== state.fetchedBridgeRev && refreshPixelsIfNeeded(false)) {
      draw();
    }
  }, 33);

  onCleanup(() => {
    window.clearInterval(liveTimerId);
    ro.disconnect();
    canvas.removeEventListener("wheel", onWheel);
    canvas.removeEventListener("pointerdown", onPointerDown);
    canvas.removeEventListener("pointermove", onPointerMove);
    canvas.removeEventListener("pointerup", onPointerUp);
    canvas.removeEventListener("pointercancel", onPointerUp);
    canvas.removeEventListener("pointerleave", onPointerLeave);
    window.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("keyup", onKeyUp);
  });
}
