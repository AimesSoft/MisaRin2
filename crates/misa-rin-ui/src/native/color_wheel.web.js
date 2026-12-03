// Co-located Web HTML5 HiDPI HSV Color Wheel + Inscribed SV Square (`id: color_wheel`).
// Dispatches HSV updates in real time to `globalThis.__misarinBridge?.setHsv(h, s, v)`
// and supports bottom-left foreground/background swatch display & swap click target.

const DRAG_NONE = 0;
const DRAG_HUE_RING = 1;
const DRAG_SV_SQUARE = 2;

function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

function wrapDeg(deg) {
  const m = deg % 360;
  return m < 0 ? m + 360 : m;
}

function hsvToRgb(hDeg, s, v) {
  const h = wrapDeg(hDeg);
  const sc = clamp(s, 0, 1);
  const vc = clamp(v, 0, 1);
  const c = vc * sc;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = vc - c;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (h < 60) {
    r1 = c;
    g1 = x;
  } else if (h < 120) {
    r1 = x;
    g1 = c;
  } else if (h < 180) {
    g1 = c;
    b1 = x;
  } else if (h < 240) {
    g1 = x;
    b1 = c;
  } else if (h < 300) {
    r1 = x;
    b1 = c;
  } else {
    r1 = c;
    b1 = x;
  }
  return [r1 + m, g1 + m, b1 + m];
}

function rgbFloatToCss(r, g, b) {
  return `rgb(${Math.round(clamp(r, 0, 1) * 255)}, ${Math.round(clamp(g, 0, 1) * 255)}, ${Math.round(clamp(b, 0, 1) * 255)})`;
}

function argbToCss(argb) {
  const u = Number(argb) >>> 0;
  const r = (u >>> 16) & 0xff;
  const g = (u >>> 8) & 0xff;
  const b = u & 0xff;
  return `rgb(${r}, ${g}, ${b})`;
}

function computeGeometry(w, h) {
  const minSide = Math.min(w, h);
  const diam = clamp(minSide - 12, 84, 168);
  const outerR = diam * 0.5;
  const ringW = clamp(diam * (18 / 168), 12, 18);
  const innerR = Math.max(24, outerR - ringW);
  const halfSv = Math.floor(Math.max(16, innerR - 5) * Math.SQRT1_2);
  const cx = w * 0.5;
  const cy = h * 0.5;

  // Compact overlapping foreground / background swatch pair in bottom-left corner
  const swSize = clamp(Math.round(minSide * 0.085), 13, 16);
  const swOffsetX = Math.round(swSize * 0.56);
  const swOffsetY = Math.round(swSize * 0.44);
  const swPad = 6;
  const fgX = swPad;
  const fgY = Math.max(swPad, h - swPad - swSize - swOffsetY);
  const bgX = fgX + swOffsetX;
  const bgY = fgY + swOffsetY;
  const swatchHitRect = {
    x: fgX - 3,
    y: fgY - 3,
    w: swSize + swOffsetX + 6,
    h: swSize + swOffsetY + 6,
  };

  return {
    cx,
    cy,
    outerR,
    innerR,
    ringW,
    svLeft: cx - halfSv,
    svTop: cy - halfSv,
    svSide: halfSv * 2,
    swSize,
    fgX,
    fgY,
    bgX,
    bgY,
    swatchHitRect,
  };
}

function inRect(x, y, rect) {
  return x >= rect.x && x <= rect.x + rect.w && y >= rect.y && y <= rect.y + rect.h;
}

export function mount({ host, props, actions, theme, effect, onCleanup }) {
  host.style.width = "100%";
  host.style.height = "100%";
  host.style.position = "relative";

  const canvas = document.createElement("canvas");
  canvas.style.cssText =
    "width:100%;height:100%;display:block;touch-action:none;user-select:none;-webkit-user-select:none;";

  const ctx = canvas.getContext("2d");

  // Cached HiDPI offscreen hue ring canvas so dragging is O(1) blit
  const ringCanvas = document.createElement("canvas");
  const ringCtx = ringCanvas.getContext("2d");
  let cachedRingKey = "";

  const state = {
    viewW: 184,
    viewH: 184,
    dpr: Math.min(Math.max(window.devicePixelRatio || 1, 1), 3),
    hue: 346.0,
    saturation: 0.67,
    value: 0.91,
    primaryArgb: 0xffe84d70,
    secondaryArgb: 0xffffffff,
    isDark: true,
    dragTarget: DRAG_NONE,
    activePointerId: null,
    hoverSwatch: false,
  };

  function ensureRingCache(outerR, innerR, dpr) {
    if (!ringCtx) return null;
    const outerPx = Math.max(16, Math.round(outerR * dpr));
    const innerPx = Math.max(8, Math.round(innerR * dpr));
    const pad = 2;
    const side = (outerPx + pad) * 2;
    const key = `${side}:${outerPx}:${innerPx}`;
    if (cachedRingKey === key) {
      return { canvas: ringCanvas, logicalSide: side / dpr };
    }

    ringCanvas.width = side;
    ringCanvas.height = side;
    const img = ringCtx.createImageData(side, side);
    const data = img.data;
    const center = side * 0.5;

    for (let y = 0; y < side; y++) {
      const dy = y + 0.5 - center;
      for (let x = 0; x < side; x++) {
        const dx = x + 0.5 - center;
        const dist = Math.hypot(dx, dy);
        if (dist < innerPx - 1.5 || dist > outerPx + 1.5) continue;
        const outerCov = clamp(outerPx + 0.5 - dist, 0, 1);
        const innerCov = clamp(dist - (innerPx - 0.5), 0, 1);
        const alpha = outerCov * innerCov;
        if (alpha <= 0) continue;

        const deg = wrapDeg((Math.atan2(dy, dx) * 180) / Math.PI);
        const [rf, gf, bf] = hsvToRgb(deg, 1, 1);
        const off = (y * side + x) * 4;
        data[off] = Math.round(rf * 255);
        data[off + 1] = Math.round(gf * 255);
        data[off + 2] = Math.round(bf * 255);
        data[off + 3] = Math.round(alpha * 255);
      }
    }

    ringCtx.putImageData(img, 0, 0);
    cachedRingKey = key;
    return { canvas: ringCanvas, logicalSide: side / dpr };
  }

  function drawDualCursor(c, x, y, radius, fillCss) {
    c.save();
    c.beginPath();
    c.arc(x, y, radius, 0, Math.PI * 2);
    c.fillStyle = fillCss;
    c.fill();
    c.strokeStyle = "rgba(13, 13, 18, 0.85)";
    c.lineWidth = 3.2;
    c.stroke();
    c.strokeStyle = "rgba(255, 255, 255, 0.98)";
    c.lineWidth = 1.6;
    c.stroke();
    c.restore();
  }

  function draw() {
    if (!ctx || state.viewW <= 0 || state.viewH <= 0) return;
    const w = state.viewW;
    const h = state.viewH;
    const dpr = state.dpr;

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const g = computeGeometry(w, h);

    // 1. Smooth 360° rainbow HSV Hue ring
    const ring = ensureRingCache(g.outerR, g.innerR, dpr);
    if (ring) {
      const half = ring.logicalSide * 0.5;
      ctx.drawImage(ring.canvas, g.cx - half, g.cy - half, ring.logicalSide, ring.logicalSide);
    }

    ctx.save();
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.arc(g.cx, g.cy, g.outerR, 0, Math.PI * 2);
    ctx.strokeStyle = state.isDark
      ? "rgba(255, 255, 255, 0.08)"
      : "rgba(255, 255, 255, 0.14)";
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(g.cx, g.cy, g.innerR, 0, Math.PI * 2);
    ctx.strokeStyle = state.isDark
      ? "rgba(0, 0, 0, 0.45)"
      : "rgba(0, 0, 0, 0.18)";
    ctx.stroke();
    ctx.restore();

    // 2. Inscribed SV square (White -> Pure Hue horizontally, Transparent -> Black vertically)
    const [hr, hg, hb] = hsvToRgb(state.hue, 1, 1);
    const pureHueCss = rgbFloatToCss(hr, hg, hb);

    ctx.save();
    ctx.beginPath();
    ctx.rect(g.svLeft, g.svTop, g.svSide, g.svSide);
    ctx.clip();

    const hGrad = ctx.createLinearGradient(g.svLeft, g.svTop, g.svLeft + g.svSide, g.svTop);
    hGrad.addColorStop(0, "#ffffff");
    hGrad.addColorStop(1, pureHueCss);
    ctx.fillStyle = hGrad;
    ctx.fillRect(g.svLeft, g.svTop, g.svSide, g.svSide);

    const vGrad = ctx.createLinearGradient(g.svLeft, g.svTop, g.svLeft, g.svTop + g.svSide);
    vGrad.addColorStop(0, "rgba(0, 0, 0, 0)");
    vGrad.addColorStop(1, "rgba(0, 0, 0, 1)");
    ctx.fillStyle = vGrad;
    ctx.fillRect(g.svLeft, g.svTop, g.svSide, g.svSide);
    ctx.restore();

    ctx.save();
    ctx.strokeStyle = state.isDark
      ? "rgba(255, 255, 255, 0.16)"
      : "rgba(255, 255, 255, 0.24)";
    ctx.lineWidth = 1;
    ctx.strokeRect(g.svLeft + 0.5, g.svTop + 0.5, g.svSide - 1, g.svSide - 1);
    ctx.restore();

    // 3. Outer Hue Ring Cursor
    const hueRad = (state.hue * Math.PI) / 180;
    const rMid = (g.innerR + g.outerR) * 0.5;
    const hx = g.cx + Math.cos(hueRad) * rMid;
    const hy = g.cy + Math.sin(hueRad) * rMid;
    drawDualCursor(ctx, hx, hy, Math.max(5.5, g.ringW * 0.42), pureHueCss);

    // 4. Central SV Square Cursor
    const sx = g.svLeft + state.saturation * g.svSide;
    const sy = g.svTop + (1 - state.value) * g.svSide;
    const [cr, cg, cb] = hsvToRgb(state.hue, state.saturation, state.value);
    const activeCss = rgbFloatToCss(cr, cg, cb);
    drawDualCursor(ctx, sx, sy, 5.5, activeCss);

    // 5. Bottom-left overlapping foreground / background swatches (click to swap)
    const fgCss =
      state.dragTarget !== DRAG_NONE
        ? activeCss
        : state.primaryArgb
          ? argbToCss(state.primaryArgb)
          : activeCss;
    const bgCss = argbToCss(state.secondaryArgb);
    const borderOuter = state.isDark ? "rgba(0, 0, 0, 0.72)" : "rgba(0, 0, 0, 0.35)";
    const borderInner = state.hoverSwatch
      ? "rgba(255, 255, 255, 0.98)"
      : "rgba(255, 255, 255, 0.78)";

    // Secondary (background) swatch behind, bottom-right offset
    ctx.save();
    ctx.fillStyle = bgCss;
    ctx.fillRect(g.bgX, g.bgY, g.swSize, g.swSize);
    ctx.strokeStyle = borderOuter;
    ctx.lineWidth = 2;
    ctx.strokeRect(g.bgX, g.bgY, g.swSize, g.swSize);
    ctx.strokeStyle = borderInner;
    ctx.lineWidth = 1;
    ctx.strokeRect(g.bgX + 0.5, g.bgY + 0.5, g.swSize - 1, g.swSize - 1);

    // Primary (foreground) swatch in front, top-left
    ctx.fillStyle = fgCss;
    ctx.fillRect(g.fgX, g.fgY, g.swSize, g.swSize);
    ctx.strokeStyle = borderOuter;
    ctx.lineWidth = 2;
    ctx.strokeRect(g.fgX, g.fgY, g.swSize, g.swSize);
    ctx.strokeStyle = borderInner;
    ctx.lineWidth = 1;
    ctx.strokeRect(g.fgX + 0.5, g.fgY + 0.5, g.swSize - 1, g.swSize - 1);
    ctx.restore();
  }

  function dispatchHsv() {
    const bridge = globalThis.__misarinBridge;
    if (bridge && typeof bridge.setHsv === "function") {
      bridge.setHsv(state.hue, state.saturation, state.value);
    } else if (typeof actions.setHueNum === "function") {
      actions.setHueNum(state.hue);
    }
  }

  function updateDrag(x, y) {
    const g = computeGeometry(state.viewW, state.viewH);
    if (state.dragTarget === DRAG_HUE_RING) {
      state.hue = wrapDeg((Math.atan2(y - g.cy, x - g.cx) * 180) / Math.PI);
      dispatchHsv();
      draw();
      return true;
    }
    if (state.dragTarget === DRAG_SV_SQUARE) {
      state.saturation = clamp((x - g.svLeft) / Math.max(1, g.svSide), 0, 1);
      state.value = clamp(1 - (y - g.svTop) / Math.max(1, g.svSide), 0, 1);
      dispatchHsv();
      draw();
      return true;
    }
    return false;
  }

  function localPoint(e) {
    const rect = canvas.getBoundingClientRect();
    return [e.clientX - rect.left, e.clientY - rect.top];
  }

  const onContextMenu = (e) => {
    e.preventDefault();
  };

  const onPointerDown = (e) => {
    const [x, y] = localPoint(e);
    const g = computeGeometry(state.viewW, state.viewH);

    // Right-click anywhere or left-click on bottom-left swatches swaps primary/secondary colors
    if (e.button === 2 || inRect(x, y, g.swatchHitRect)) {
      e.preventDefault();
      actions.swapColors?.();
      return;
    }
    if (e.button !== 0) return;

    if (
      x >= g.svLeft - 4 &&
      x <= g.svLeft + g.svSide + 4 &&
      y >= g.svTop - 4 &&
      y <= g.svTop + g.svSide + 4
    ) {
      state.dragTarget = DRAG_SV_SQUARE;
    } else {
      const dist = Math.hypot(x - g.cx, y - g.cy);
      if (dist >= g.innerR - 6 && dist <= g.outerR + 10) {
        state.dragTarget = DRAG_HUE_RING;
      } else {
        state.dragTarget = DRAG_NONE;
        return;
      }
    }

    e.preventDefault();
    state.activePointerId = e.pointerId;
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch {
      // Ignore
    }
    updateDrag(x, y);
  };

  const onPointerMove = (e) => {
    const [x, y] = localPoint(e);
    if (state.dragTarget !== DRAG_NONE && e.pointerId === state.activePointerId) {
      e.preventDefault();
      updateDrag(x, y);
      return;
    }
    const g = computeGeometry(state.viewW, state.viewH);
    const hoveringSw = inRect(x, y, g.swatchHitRect);
    if (hoveringSw !== state.hoverSwatch) {
      state.hoverSwatch = hoveringSw;
      draw();
    }
    if (hoveringSw) {
      canvas.style.cursor = "pointer";
    } else if (
      x >= g.svLeft - 4 &&
      x <= g.svLeft + g.svSide + 4 &&
      y >= g.svTop - 4 &&
      y <= g.svTop + g.svSide + 4
    ) {
      canvas.style.cursor = "crosshair";
    } else {
      const dist = Math.hypot(x - g.cx, y - g.cy);
      canvas.style.cursor =
        dist >= g.innerR - 6 && dist <= g.outerR + 10 ? "pointer" : "default";
    }
  };

  const endDrag = (e) => {
    if (e.pointerId !== state.activePointerId) return;
    try {
      if (canvas.hasPointerCapture(e.pointerId)) {
        canvas.releasePointerCapture(e.pointerId);
      }
    } catch {
      // Ignore
    }
    state.activePointerId = null;
    state.dragTarget = DRAG_NONE;
    draw();
  };

  const onPointerLeave = () => {
    if (state.hoverSwatch) {
      state.hoverSwatch = false;
      draw();
    }
  };

  function syncSize() {
    const rect = host.getBoundingClientRect();
    const w = Math.max(1, rect.width || 184);
    const h = Math.max(1, rect.height || 184);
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

  canvas.addEventListener("contextmenu", onContextMenu);
  canvas.addEventListener("pointerdown", onPointerDown);
  canvas.addEventListener("pointermove", onPointerMove);
  canvas.addEventListener("pointerup", endDrag);
  canvas.addEventListener("pointercancel", endDrag);
  canvas.addEventListener("pointerleave", onPointerLeave);

  effect(() => {
    state.isDark = Boolean(theme.dark());
    void props.darkBrightness?.();
    const nextPrimary = props.primaryRgb?.();
    const nextSecondary = props.secondaryRgb?.();
    if (Number.isFinite(nextPrimary)) state.primaryArgb = nextPrimary >>> 0;
    if (Number.isFinite(nextSecondary)) state.secondaryArgb = nextSecondary >>> 0;

    const h = Number(props.hue?.());
    const s = Number(props.saturation?.());
    const v = Number(props.value?.());
    if (state.dragTarget === DRAG_NONE) {
      if (Number.isFinite(h)) state.hue = wrapDeg(h);
      if (Number.isFinite(s)) state.saturation = clamp(s, 0, 1);
      if (Number.isFinite(v)) state.value = clamp(v, 0, 1);
    }
    draw();
  });

  syncSize();
  draw();

  onCleanup(() => {
    ro.disconnect();
    canvas.removeEventListener("contextmenu", onContextMenu);
    canvas.removeEventListener("pointerdown", onPointerDown);
    canvas.removeEventListener("pointermove", onPointerMove);
    canvas.removeEventListener("pointerup", endDrag);
    canvas.removeEventListener("pointercancel", endDrag);
    canvas.removeEventListener("pointerleave", onPointerLeave);
  });

  return canvas;
}
