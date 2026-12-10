// Co-located Web HTML5 HiDPI Interactive Natural Cubic Spline Brush Curve Editor (`id: curve_editor`).
// Dispatches curve updates to `globalThis.__misarinBridge?.setBrushCurve(channel, curve)`
// and triggers `actions.curveCommitted?.()`.

const PLOT_PAD = 12;
const MIN_POINTS = 2;
const MAX_POINTS = 16;
const MIN_X_GAP = 0.008;
const ENDPOINT_SNAP_EPS = 0.015;
const THROTTLE_MS = 33;
const DOUBLE_CLICK_MS = 320;
const DOUBLE_CLICK_DIST = 12;
const LONG_PRESS_MS = 450;
const LONG_PRESS_SLOP = 7;

function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

function clamp01(v) {
  return Number.isFinite(v) ? clamp(v, 0, 1) : 0;
}

function defaultPoints() {
  return [
    { x: 0, y: 0, corner: false },
    { x: 1, y: 1, corner: false },
  ];
}

function parseCurve(raw) {
  if (typeof raw !== "string" || !raw.trim()) {
    return defaultPoints();
  }
  const pts = [];
  for (const piece of raw.split(";")) {
    let token = piece.trim();
    if (!token) continue;
    let corner = false;
    if (token.endsWith("@")) {
      corner = true;
      token = token.slice(0, -1).trim();
    }
    const comma = token.indexOf(",");
    if (comma <= 0 || comma >= token.length - 1) continue;
    const x = Number(token.slice(0, comma).trim());
    const y = Number(token.slice(comma + 1).trim());
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    pts.push({ x: clamp01(x), y: clamp01(y), corner });
  }
  if (pts.length < MIN_POINTS) {
    return defaultPoints();
  }
  pts.sort((a, b) => a.x - b.x);
  if (pts.length > MAX_POINTS) {
    const last = pts[pts.length - 1];
    pts.length = MAX_POINTS - 1;
    pts.push(last);
  }
  for (let i = 1; i < pts.length; i++) {
    if (pts[i].x <= pts[i - 1].x + 1e-5) {
      pts[i].x = Math.min(1, pts[i - 1].x + 1e-4);
    }
  }
  return pts;
}

function serializeCurve(points) {
  const sorted = (points.length >= MIN_POINTS ? points : defaultPoints())
    .slice()
    .sort((a, b) => a.x - b.x);
  let out = "";
  for (const p of sorted) {
    out += `${clamp01(p.x).toFixed(3)},${clamp01(p.y).toFixed(3)}${p.corner ? "@" : ""};`;
  }
  return out;
}

function secondDerivatives(seg) {
  const m = seg.length;
  const mVals = new Float64Array(m);
  if (m <= 2) return mVals;

  const h = new Float64Array(m - 1);
  for (let i = 0; i < m - 1; i++) {
    h[i] = Math.max(seg[i + 1].x - seg[i].x, 1e-6);
  }

  const k = m - 2;
  const lower = new Float64Array(k);
  const diag = new Float64Array(k);
  const upper = new Float64Array(k);
  const rhs = new Float64Array(k);

  for (let i = 0; i < k; i++) {
    const idx = i + 1;
    const hPrev = h[idx - 1];
    const hNext = h[idx];
    lower[i] = hPrev;
    diag[i] = 2 * (hPrev + hNext);
    upper[i] = hNext;
    const slopeNext = (seg[idx + 1].y - seg[idx].y) / hNext;
    const slopePrev = (seg[idx].y - seg[idx - 1].y) / hPrev;
    rhs[i] = 6 * (slopeNext - slopePrev);
  }

  for (let i = 1; i < k; i++) {
    const factor = lower[i] / Math.max(diag[i - 1], 1e-12);
    diag[i] -= factor * upper[i - 1];
    rhs[i] -= factor * rhs[i - 1];
  }

  mVals[k] = rhs[k - 1] / Math.max(diag[k - 1], 1e-12);
  for (let i = k - 2; i >= 0; i--) {
    mVals[i + 1] = (rhs[i] - upper[i] * mVals[i + 2]) / Math.max(diag[i], 1e-12);
  }
  return mVals;
}

function sampleCurve(points, totalSegments = 112) {
  const pts = (points.length >= MIN_POINTS ? points : defaultPoints())
    .slice()
    .sort((a, b) => a.x - b.x);
  const out = [];
  if (pts[0].x > 1e-6) {
    out.push([0, clamp01(pts[0].y)]);
  }

  let segStart = 0;
  while (segStart < pts.length - 1) {
    let segEnd = segStart + 1;
    while (segEnd < pts.length - 1 && !pts[segEnd].corner) {
      segEnd++;
    }
    const seg = pts.slice(segStart, segEnd + 1);
    const mVals = secondDerivatives(seg);

    for (let i = 0; i < seg.length - 1; i++) {
      const p0 = seg[i];
      const p1 = seg[i + 1];
      const h = Math.max(p1.x - p0.x, 1e-6);
      const steps = Math.max(2, Math.round(h * totalSegments));
      const startStep = out.length === 0 ? 0 : 1;
      for (let s = startStep; s <= steps; s++) {
        const t = s / steps;
        const x = p0.x + h * t;
        let y;
        if (seg.length === 2) {
          y = p0.y + (p1.y - p0.y) * t;
        } else {
          const dx = x - p0.x;
          const u = p1.x - x;
          const m0 = mVals[i];
          const m1 = mVals[i + 1];
          y =
            (m0 * u * u * u + m1 * dx * dx * dx) / (6 * h) +
            (p0.y / h - (m0 * h) / 6) * u +
            (p1.y / h - (m1 * h) / 6) * dx;
        }
        out.push([clamp01(x), clamp01(y)]);
      }
    }
    segStart = segEnd;
  }

  const last = pts[pts.length - 1];
  if (last.x < 1 - 1e-6) {
    out.push([1, clamp01(last.y)]);
  }
  return out;
}

function darkSurfaceCss(darkBrightness) {
  const b = clamp01(darkBrightness);
  const knots = [0.0, 0.25, 0.5, 0.8, 1.0];
  const anchors = [24, 32, 42, 52, 62];
  const i0 = b <= knots[1] ? 0 : b <= knots[2] ? 1 : b <= knots[3] ? 2 : 3;
  const t = clamp01((b - knots[i0]) / (knots[i0 + 1] - knots[i0]));
  const v = Math.round(anchors[i0] + (anchors[i0 + 1] - anchors[i0]) * t);
  const bv = Math.min(255, v + 3);
  return `rgb(${v}, ${v}, ${bv})`;
}

function roundRectPath(ctx, x, y, w, h, r) {
  const rad = Math.min(r, w * 0.5, h * 0.5);
  ctx.beginPath();
  ctx.moveTo(x + rad, y);
  ctx.arcTo(x + w, y, x + w, y + h, rad);
  ctx.arcTo(x + w, y + h, x, y + h, rad);
  ctx.arcTo(x, y + h, x, y, rad);
  ctx.arcTo(x, y, x + w, y, rad);
  ctx.closePath();
}

export function mount({ host, props, actions, theme, effect, onCleanup }) {
  host.style.width = "100%";
  host.style.height = "100%";
  host.style.minHeight = "180px";
  host.style.position = "relative";

  const canvas = document.createElement("canvas");
  canvas.style.cssText =
    "width:100%;height:100%;display:block;touch-action:none;user-select:none;-webkit-user-select:none;";
  const ctx = canvas.getContext("2d");

  const state = {
    viewW: 260,
    viewH: 180,
    dpr: Math.min(Math.max(window.devicePixelRatio || 1, 1), 3),
    isDark: true,
    darkBrightness: 0.5,
    channel: "",
    points: defaultPoints(),
    selectedIndex: -1,
    hoverIndex: -1,
    draggingIndex: -1,
    activePointerId: null,
    lastSyncedCurve: "",
    lastDispatchedCurve: "",
    lastDispatchMs: 0,
    lastTapMs: 0,
    lastTapX: 0,
    lastTapY: 0,
    lastTapIndex: -1,
    pressStartX: 0,
    pressStartY: 0,
    longPressTimer: null,
  };

  function clearLongPress() {
    if (state.longPressTimer !== null) {
      clearTimeout(state.longPressTimer);
      state.longPressTimer = null;
    }
  }

  function plotRect() {
    const pw = Math.max(16, state.viewW - PLOT_PAD * 2);
    const ph = Math.max(16, state.viewH - PLOT_PAD * 2);
    return { x: PLOT_PAD, y: PLOT_PAD, w: pw, h: ph, r: PLOT_PAD + pw, b: PLOT_PAD + ph };
  }

  function normToView(cp, pr) {
    return [pr.x + cp.x * pr.w, pr.b - cp.y * pr.h];
  }

  function viewToNorm(vx, vy, pr) {
    return [clamp01((vx - pr.x) / pr.w), clamp01((pr.b - vy) / pr.h)];
  }

  function hitTest(vx, vy, radius) {
    const pr = plotRect();
    let bestIdx = -1;
    let bestD = radius;
    for (let i = 0; i < state.points.length; i++) {
      const [px, py] = normToView(state.points[i], pr);
      const d = Math.hypot(vx - px, vy - py);
      if (d <= bestD) {
        bestD = d;
        bestIdx = i;
      }
    }
    return bestIdx;
  }

  function dispatchCurve(force) {
    const serialized = serializeCurve(state.points);
    const now = performance.now();
    if (!force) {
      if (serialized === state.lastDispatchedCurve) return;
      if (now - state.lastDispatchMs < THROTTLE_MS) return;
    }
    state.lastDispatchedCurve = serialized;
    state.lastSyncedCurve = serialized;
    state.lastDispatchMs = now;

    const bridge = globalThis.__misarinBridge;
    if (bridge && typeof bridge.setBrushCurve === "function") {
      bridge.setBrushCurve(state.channel, serialized);
    }
    actions.curveCommitted?.();
  }

  function toggleCorner(idx) {
    if (idx <= 0 || idx >= state.points.length - 1) return false;
    state.points[idx].corner = !state.points[idx].corner;
    state.selectedIndex = idx;
    dispatchCurve(true);
    draw();
    return true;
  }

  function deletePoint(idx) {
    if (state.points.length <= MIN_POINTS) return false;
    if (idx <= 0 || idx >= state.points.length - 1) return false;
    state.points.splice(idx, 1);
    state.selectedIndex = -1;
    state.draggingIndex = -1;
    state.hoverIndex = -1;
    dispatchCurve(true);
    draw();
    return true;
  }

  function draw() {
    if (!ctx || state.viewW <= 0 || state.viewH <= 0) return;
    const w = state.viewW;
    const h = state.viewH;
    const dpr = state.dpr;

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    // 1. Rounded recessed card backdrop + hairline border
    roundRectPath(ctx, 0.5, 0.5, Math.max(1, w - 1), Math.max(1, h - 1), 8);
    ctx.fillStyle = state.isDark ? darkSurfaceCss(state.darkBrightness) : "#f1f2f6";
    ctx.fill();
    ctx.strokeStyle = state.isDark ? "rgba(255, 255, 255, 0.11)" : "rgba(0, 0, 0, 0.12)";
    ctx.lineWidth = 1;
    ctx.stroke();

    const pr = plotRect();
    const gridRgb = state.isDark ? "255, 255, 255" : "0, 0, 0";

    // 2. 4x4 fine grid lines & 0..1 boundary box
    ctx.save();
    ctx.lineWidth = 1;
    for (let step = 1; step <= 3; step++) {
      const frac = step / 4;
      const alpha = state.isDark ? (step === 2 ? 0.16 : 0.08) : step === 2 ? 0.14 : 0.07;
      ctx.strokeStyle = `rgba(${gridRgb}, ${alpha})`;
      const gx = Math.floor(pr.x + frac * pr.w) + 0.5;
      const gy = Math.floor(pr.y + frac * pr.h) + 0.5;
      ctx.beginPath();
      ctx.moveTo(gx, pr.y);
      ctx.lineTo(gx, pr.b);
      ctx.moveTo(pr.x, gy);
      ctx.lineTo(pr.r, gy);
      ctx.stroke();
    }
    ctx.strokeStyle = `rgba(${gridRgb}, ${state.isDark ? 0.18 : 0.16})`;
    ctx.strokeRect(pr.x + 0.5, pr.y + 0.5, Math.max(1, pr.w - 1), Math.max(1, pr.h - 1));
    ctx.restore();

    // 3. Dashed diagonal y = x reference line
    ctx.save();
    ctx.strokeStyle = `rgba(${gridRgb}, ${state.isDark ? 0.22 : 0.18})`;
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    ctx.moveTo(pr.x, pr.b);
    ctx.lineTo(pr.r, pr.y);
    ctx.stroke();
    ctx.restore();

    // 4. Natural cubic spline curve + soft vertical gradient area fill
    const samples = sampleCurve(state.points, 112);
    const accentCss = state.isDark ? "rgb(99, 181, 255)" : "rgb(28, 115, 235)";
    const accentRgb = state.isDark ? "99, 181, 255" : "28, 115, 235";

    if (samples.length >= 2) {
      const firstX = pr.x + samples[0][0] * pr.w;
      const firstY = pr.b - samples[0][1] * pr.h;

      ctx.save();
      ctx.beginPath();
      ctx.moveTo(firstX, pr.b);
      ctx.lineTo(firstX, firstY);
      for (let i = 1; i < samples.length; i++) {
        ctx.lineTo(pr.x + samples[i][0] * pr.w, pr.b - samples[i][1] * pr.h);
      }
      const lastX = pr.x + samples[samples.length - 1][0] * pr.w;
      ctx.lineTo(lastX, pr.b);
      ctx.closePath();

      const grad = ctx.createLinearGradient(pr.x, pr.y, pr.x, pr.b);
      grad.addColorStop(0, `rgba(${accentRgb}, ${state.isDark ? 0.24 : 0.18})`);
      grad.addColorStop(1, `rgba(${accentRgb}, 0.02)`);
      ctx.fillStyle = grad;
      ctx.fill();
      ctx.restore();

      ctx.save();
      ctx.beginPath();
      ctx.moveTo(firstX, firstY);
      for (let i = 1; i < samples.length; i++) {
        ctx.lineTo(pr.x + samples[i][0] * pr.w, pr.b - samples[i][1] * pr.h);
      }
      ctx.strokeStyle = accentCss;
      ctx.lineWidth = 2.2;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.stroke();
      ctx.restore();
    }

    // 5. Control points (circle for smooth spline, diamond for `@` C^0 corner)
    for (let i = 0; i < state.points.length; i++) {
      const cp = state.points[i];
      const [cx, cy] = normToView(cp, pr);
      const active = i === state.draggingIndex || i === state.selectedIndex;
      const hovered = i === state.hoverIndex;
      const emphasized = active || hovered;

      if (emphasized) {
        const haloR = cp.corner ? 10 : 9.5;
        ctx.save();
        ctx.beginPath();
        ctx.arc(cx, cy, haloR, 0, Math.PI * 2);
        ctx.fillStyle = cp.corner
          ? `rgba(255, 168, 64, ${active ? 0.28 : 0.18})`
          : `rgba(${accentRgb}, ${active ? 0.28 : 0.18})`;
        ctx.fill();
        ctx.restore();
      }

      ctx.save();
      if (cp.corner) {
        const r = emphasized ? 6.8 : 5.8;
        ctx.beginPath();
        ctx.moveTo(cx, cy - r);
        ctx.lineTo(cx + r, cy);
        ctx.lineTo(cx, cy + r);
        ctx.lineTo(cx - r, cy);
        ctx.closePath();
        ctx.fillStyle = "#ffa638";
        ctx.fill();
        ctx.strokeStyle = "rgba(13, 13, 20, 0.85)";
        ctx.lineWidth = 2.6;
        ctx.stroke();
        ctx.strokeStyle = "rgba(255, 255, 255, 0.96)";
        ctx.lineWidth = 1.3;
        ctx.stroke();
      } else {
        const r = emphasized ? 5.8 : 4.8;
        ctx.beginPath();
        ctx.arc(cx, cy, r, 0, Math.PI * 2);
        ctx.fillStyle = active ? accentCss : state.isDark ? "#242933" : "#ffffff";
        ctx.fill();
        ctx.strokeStyle = state.isDark ? "rgba(13, 13, 20, 0.82)" : "rgba(13, 13, 20, 0.32)";
        ctx.lineWidth = 2.6;
        ctx.stroke();
        ctx.strokeStyle = state.isDark ? "rgba(242, 247, 255, 0.96)" : accentCss;
        ctx.lineWidth = 1.5;
        ctx.stroke();
      }
      ctx.restore();
    }

    // 6. Lightweight corner coordinate readout only while dragging
    if (state.draggingIndex >= 0 && state.draggingIndex < state.points.length) {
      const cp = state.points[state.draggingIndex];
      const label = `${cp.x.toFixed(2)}, ${cp.y.toFixed(2)}${cp.corner ? " @" : ""}`;
      ctx.save();
      ctx.font = "500 10.5px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";
      const textW = Math.ceil(ctx.measureText(label).width);
      const padX = 6;
      const padY = 3;
      const bw = textW + padX * 2;
      const bh = 12 + padY * 2;
      const avoidTopLeft = cp.x < 0.42 && cp.y > 0.62;
      const bx = avoidTopLeft ? pr.r - bw - 6 : pr.x + 6;
      const by = avoidTopLeft ? pr.b - bh - 6 : pr.y + 6;

      roundRectPath(ctx, bx, by, bw, bh, 4.5);
      ctx.fillStyle = state.isDark ? "rgba(20, 22, 30, 0.84)" : "rgba(255, 255, 255, 0.88)";
      ctx.fill();
      ctx.strokeStyle = `rgba(${gridRgb}, ${state.isDark ? 0.16 : 0.12})`;
      ctx.lineWidth = 0.75;
      ctx.stroke();

      ctx.fillStyle = state.isDark ? "rgba(242, 245, 250, 0.96)" : "rgba(24, 26, 30, 0.92)";
      ctx.textBaseline = "middle";
      ctx.fillText(label, bx + padX, by + bh * 0.5 + 0.5);
      ctx.restore();
    }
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
    const hitRadius = e.pointerType === "touch" ? 16 : 11;
    const hitIdx = hitTest(x, y, hitRadius);

    // Right-click toggles `@` corner on interior control points
    if (e.button === 2) {
      e.preventDefault();
      if (hitIdx >= 0) toggleCorner(hitIdx);
      return;
    }
    if (e.button !== 0) return;
    e.preventDefault();
    clearLongPress();

    const now = performance.now();

    if (hitIdx >= 0) {
      if (e.shiftKey) {
        state.lastTapMs = 0;
        state.lastTapIndex = -1;
        toggleCorner(hitIdx);
        return;
      }
      const isDoubleTap =
        e.detail >= 2 ||
        (state.lastTapIndex === hitIdx &&
          now - state.lastTapMs <= DOUBLE_CLICK_MS &&
          Math.hypot(x - state.lastTapX, y - state.lastTapY) <= DOUBLE_CLICK_DIST);
      if (
        isDoubleTap &&
        hitIdx > 0 &&
        hitIdx < state.points.length - 1 &&
        state.points.length > MIN_POINTS
      ) {
        state.lastTapMs = 0;
        state.lastTapIndex = -1;
        deletePoint(hitIdx);
        return;
      }

      state.lastTapMs = now;
      state.lastTapX = x;
      state.lastTapY = y;
      state.lastTapIndex = hitIdx;
      state.selectedIndex = hitIdx;
      state.draggingIndex = hitIdx;
      state.activePointerId = e.pointerId;
      state.pressStartX = x;
      state.pressStartY = y;

      if (e.pointerType === "touch" && hitIdx > 0 && hitIdx < state.points.length - 1) {
        state.longPressTimer = setTimeout(() => {
          state.longPressTimer = null;
          if (state.draggingIndex === hitIdx) {
            toggleCorner(hitIdx);
          }
        }, LONG_PRESS_MS);
      }
    } else {
      state.lastTapMs = 0;
      state.lastTapIndex = -1;
      if (state.points.length >= MAX_POINTS) {
        state.selectedIndex = -1;
        state.draggingIndex = -1;
        draw();
        return;
      }

      const pr = plotRect();
      const [rawNx, ny] = viewToNorm(x, y, pr);
      let insertIdx = state.points.length;
      for (let i = 0; i < state.points.length; i++) {
        if (rawNx < state.points[i].x) {
          insertIdx = i;
          break;
        }
      }
      const minX = insertIdx > 0 ? state.points[insertIdx - 1].x + MIN_X_GAP : 0;
      const maxX = insertIdx < state.points.length ? state.points[insertIdx].x - MIN_X_GAP : 1;
      if (minX > maxX) {
        const fallback = clamp(insertIdx - 1, 0, state.points.length - 1);
        state.selectedIndex = fallback;
        state.draggingIndex = fallback;
      } else {
        const nx = clamp(rawNx, minX, maxX);
        state.points.splice(insertIdx, 0, { x: nx, y: ny, corner: false });
        state.selectedIndex = insertIdx;
        state.draggingIndex = insertIdx;
        dispatchCurve(false);
      }
      state.activePointerId = e.pointerId;
      state.pressStartX = x;
      state.pressStartY = y;
    }

    try {
      canvas.setPointerCapture(e.pointerId);
    } catch {
      // Ignore
    }
    canvas.style.cursor = "grabbing";
    draw();
  };

  const onPointerMove = (e) => {
    const [x, y] = localPoint(e);
    if (state.draggingIndex >= 0 && e.pointerId === state.activePointerId) {
      e.preventDefault();
      if (Math.hypot(x - state.pressStartX, y - state.pressStartY) > LONG_PRESS_SLOP) {
        clearLongPress();
      }
      const idx = state.draggingIndex;
      if (idx < 0 || idx >= state.points.length) return;
      const pr = plotRect();
      const [rawX, rawY] = viewToNorm(x, y, pr);
      let nextX = rawX;
      if (idx === 0) {
        const maxX = Math.max(0, state.points[1].x - MIN_X_GAP);
        nextX = clamp(rawX, 0, maxX);
        if (nextX <= ENDPOINT_SNAP_EPS) nextX = 0;
      } else if (idx === state.points.length - 1) {
        const minX = Math.min(1, state.points[idx - 1].x + MIN_X_GAP);
        nextX = clamp(rawX, minX, 1);
        if (nextX >= 1 - ENDPOINT_SNAP_EPS) nextX = 1;
      } else {
        const minX = state.points[idx - 1].x + MIN_X_GAP;
        const maxX = state.points[idx + 1].x - MIN_X_GAP;
        nextX = clamp(rawX, minX, maxX);
      }
      state.points[idx].x = clamp01(nextX);
      state.points[idx].y = clamp01(rawY);
      dispatchCurve(false);
      draw();
      return;
    }

    const hitIdx = hitTest(x, y, 11);
    if (hitIdx !== state.hoverIndex) {
      state.hoverIndex = hitIdx;
      draw();
    }
    canvas.style.cursor = hitIdx >= 0 ? "grab" : "crosshair";
  };

  const endDrag = (e) => {
    if (e.pointerId !== state.activePointerId) return;
    clearLongPress();
    try {
      if (canvas.hasPointerCapture(e.pointerId)) {
        canvas.releasePointerCapture(e.pointerId);
      }
    } catch {
      // Ignore
    }
    state.activePointerId = null;
    if (state.draggingIndex >= 0) {
      state.draggingIndex = -1;
      dispatchCurve(true);
    }
    canvas.style.cursor = state.hoverIndex >= 0 ? "grab" : "crosshair";
    draw();
  };

  const onPointerLeave = () => {
    if (state.hoverIndex >= 0) {
      state.hoverIndex = -1;
      draw();
    }
  };

  function syncSize() {
    const rect = host.getBoundingClientRect();
    const w = Math.max(1, rect.width || 260);
    const h = Math.max(1, rect.height || 180);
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
    const nextBrightness = Number(props.darkBrightness?.());
    if (Number.isFinite(nextBrightness)) {
      state.darkBrightness = clamp01(nextBrightness);
    }
    const nextChannel = String(props.channel?.() ?? "");
    const nextCurve = String(props.curve?.() ?? "");

    const channelChanged = nextChannel !== state.channel;
    if (channelChanged) {
      state.channel = nextChannel;
      state.draggingIndex = -1;
      state.selectedIndex = -1;
      state.hoverIndex = -1;
      state.lastSyncedCurve = "";
      state.lastDispatchedCurve = "";
    }
    if (state.draggingIndex < 0 || channelChanged) {
      if (nextCurve !== state.lastSyncedCurve) {
        state.lastSyncedCurve = nextCurve;
        state.points = parseCurve(nextCurve);
        if (state.selectedIndex >= state.points.length) {
          state.selectedIndex = -1;
        }
      }
    }
    draw();
  });

  syncSize();
  draw();

  onCleanup(() => {
    clearLongPress();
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
