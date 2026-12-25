// Co-located Web HTML5 HiDPI 50/50 Dual Pressure Curve + Live Stylus Test Pad (`id: pressure_lab`).
// Supports real stylus pressure & tilt via Pointer Events (`e.pointerType === "pen"`, `e.pressure`,
// `e.tiltX`, `e.tiltY`) plus speed-based natural pressure synthesis for mouse / trackpad testing.

const GAMMA_MIN = 0.25;
const GAMMA_MAX = 3.20;
const PRESETS = [0.65, 1.00, 1.55, 2.20];
const PAD_L = 26;
const PAD_R = 14;
const PAD_T = 14;
const PAD_B = 22;
const GAMMA_THROTTLE_MS = 25;

function clamp(v, lo, hi) {
  return !Number.isFinite(v) ? lo : v < lo ? lo : v > hi ? hi : v;
}

function clamp01(v) {
  return clamp(v, 0, 1);
}

function snapGamma(v) {
  return Math.round(clamp(v, GAMMA_MIN, GAMMA_MAX) * 100) / 100;
}

function pressureLabPackRgb(r, g, b) {
  return ((clamp(Math.round(r), 0, 255) << 16) |
    (clamp(Math.round(g), 0, 255) << 8) |
    clamp(Math.round(b), 0, 255)) >>> 0;
}

function pressureLabParseColorRgba(value, fallbackRgb) {
  const fallback = { rgb: (fallbackRgb >>> 0) & 0xffffff, alpha: 1 };
  if (typeof value === "number" && Number.isFinite(value)) {
    return { rgb: (value >>> 0) & 0xffffff, alpha: 1 };
  }
  const text = String(value || "").trim();
  if (!text) return fallback;
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(text);
  if (hex) {
    const h = hex[1];
    if (h.length === 3 || h.length === 4) {
      const rgbHex = h.slice(0, 3).split("").map((c) => c + c).join("");
      const alpha = h.length === 4 ? parseInt(h[3] + h[3], 16) / 255 : 1;
      return { rgb: parseInt(rgbHex, 16) >>> 0, alpha: clamp(alpha, 0, 1) };
    }
    const alpha = h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1;
    return { rgb: parseInt(h.slice(0, 6), 16) >>> 0, alpha: clamp(alpha, 0, 1) };
  }
  const fn = /^rgba?\(([^)]+)\)$/i.exec(text);
  if (fn) {
    const parts = fn[1].trim().split(/[\s,/]+/).filter(Boolean);
    if (parts.length >= 3) {
      const channel = (part) => part.endsWith("%") ? parseFloat(part) * 2.55 : parseFloat(part);
      const r = channel(parts[0]);
      const g = channel(parts[1]);
      const b = channel(parts[2]);
      let alpha = 1;
      if (parts.length >= 4) {
        const rawA = parts[3].endsWith("%") ? parseFloat(parts[3]) / 100 : parseFloat(parts[3]);
        if (!Number.isFinite(rawA)) return fallback;
        alpha = clamp(rawA, 0, 1);
      }
      if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) {
        return { rgb: pressureLabPackRgb(r, g, b), alpha };
      }
    }
  }
  return fallback;
}

function pressureLabMixRgb(a, b, t) {
  const k = clamp(t, 0, 1);
  const chan = (shift) => {
    const x = (a >>> shift) & 0xff;
    const y = (b >>> shift) & 0xff;
    return x + (y - x) * k;
  };
  return pressureLabPackRgb(chan(16), chan(8), chan(0));
}

function pressureLabOverRgb(fg, bg) {
  return pressureLabMixRgb(bg, fg.rgb, clamp(fg.alpha, 0, 1));
}

function pressureLabPackedToHex(v) {
  return `#${(v >>> 0).toString(16).padStart(6, "0").toUpperCase()}`;
}

function pressureLabPackedToRgbChannels(v) {
  return `${(v >>> 16) & 255}, ${(v >>> 8) & 255}, ${v & 255}`;
}

function pressureLabLuminance(rgb) {
  const linear = (v) => {
    const x = v / 255;
    return x <= 0.04045 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * linear((rgb >>> 16) & 255) +
    0.7152 * linear((rgb >>> 8) & 255) +
    0.0722 * linear(rgb & 255);
}

function pressureLabContrast(a, b) {
  const x = pressureLabLuminance(a);
  const y = pressureLabLuminance(b);
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

function resolvePalette(theme) {
  const isDark = theme ? Boolean(theme.dark()) : true;
  const baseBg = isDark ? 0x1E1F25 : 0xF7F7FA;
  const role = (name, fallbackRgb) =>
    pressureLabParseColorRgba(theme ? theme.role(name) : "", fallbackRgb);

  const surface = pressureLabOverRgb(
    role("surface.canvas", isDark ? 0x282828 : 0xECECEF),
    baseBg,
  );
  const panel = pressureLabOverRgb(
    role("surface.panel", isDark ? 0x323232 : 0xE5E5E9),
    surface,
  );
  const accent = pressureLabOverRgb(
    role("accent", isDark ? 0xEAEAEA : 0x18181C),
    panel,
  );
  const border = pressureLabOverRgb(
    role("control.border", isDark ? 0x565656 : 0xBCBCC6),
    panel,
  );
  const textPrimary = pressureLabOverRgb(
    role("text.primary", isDark ? 0xECECEC : 0x141418),
    panel,
  );
  const textSecondary = pressureLabOverRgb(
    role("text.secondary", isDark ? 0xBCBCBC : 0x52525C),
    panel,
  );

  const raised = isDark
    ? pressureLabMixRgb(panel, textPrimary, 0.05)
    : pressureLabMixRgb(panel, 0xFFFFFF, 0.55);
  const selection = pressureLabMixRgb(panel, accent, isDark ? 0.17 : 0.08);
  const divider = pressureLabMixRgb(surface, border, 0.55);
  const muted = pressureLabMixRgb(textSecondary, surface, 0.35);
  const onDark = 0x1C1C1E;
  const onLight = 0xF8F8FA;
  const onAccent = pressureLabContrast(accent, onDark) >= pressureLabContrast(accent, onLight) ? onDark : onLight;

  return {
    surfaceCanvas: pressureLabPackedToHex(surface),
    surfacePanel: pressureLabPackedToHex(panel),
    surfaceRaised: pressureLabPackedToHex(raised),
    selectionBg: pressureLabPackedToHex(selection),
    controlBorder: pressureLabPackedToHex(border),
    divider: pressureLabPackedToHex(divider),
    accent: pressureLabPackedToHex(accent),
    accentRgb: pressureLabPackedToRgbChannels(accent),
    onAccent: pressureLabPackedToHex(onAccent),
    textPrimary: pressureLabPackedToHex(textPrimary),
    textSecondary: pressureLabPackedToHex(textSecondary),
    textMuted: pressureLabPackedToHex(muted),
    textMutedRgb: pressureLabPackedToRgbChannels(muted),
  };
}

function nibWidthRange(nib) {
  if (nib === "pencil") return [0.6, 6.2];
  if (nib === "ink") return [0.6, 20.0];
  return [0.6, 14.5];
}

function mapPressure(raw, gamma, enabled) {
  const r = clamp01(raw);
  if (!enabled) return 1.0;
  return Math.pow(r, clamp(gamma, GAMMA_MIN, GAMMA_MAX));
}

function widthFor(mapped, nib) {
  const [lo, hi] = nibWidthRange(nib);
  return lo + (hi - lo) * clamp01(mapped);
}

function makeDemoStroke(nib) {
  const N = 110;
  const pts = [];
  for (let i = 0; i <= N; i++) {
    const t = i / N;
    const nx = 0.10 + 0.80 * t;
    const ny = 0.53 - 0.25 * Math.sin(t * Math.PI * 1.92) + 0.03 * Math.cos(t * Math.PI * 3);
    const env = Math.pow(Math.max(0, Math.sin(t * Math.PI)), 1.35);
    const swell = 0.62 + 0.38 * Math.sin(t * Math.PI * 2.15 - 0.25);
    const raw = clamp(env * swell * 1.18, 0.015, 0.99);
    pts.push({ nx, ny, raw, tiltDeg: 0 });
  }
  return { nib, isDemo: true, points: pts };
}

let styleInstalled = false;
function ensureStyles() {
  if (styleInstalled) return;
  styleInstalled = true;
  const style = document.createElement("style");
  style.textContent = `
    .misa-plab {
      display: grid;
      grid-template-columns: minmax(0, 1fr) 1px minmax(0, 1fr);
      width: 100%;
      height: 266px;
      box-sizing: border-box;
      border: 1px solid var(--pl-border);
      border-radius: 2px;
      background: var(--pl-canvas);
      color: var(--pl-t1);
      overflow: hidden;
      user-select: none;
      -webkit-user-select: none;
      font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", "PingFang SC", "Helvetica Neue", "Microsoft YaHei", sans-serif;
    }
    .misa-plab * { box-sizing: border-box; }
    .misa-plab-sep { background: var(--pl-border); }
    .misa-plab-pane {
      display: flex;
      flex-direction: column;
      min-width: 0;
      height: 100%;
    }
    .misa-plab-pane.dim { opacity: 0.45; }
    .misa-plab-head {
      height: 30px;
      flex-shrink: 0;
      padding: 0 8px;
      background: var(--pl-panel);
      border-bottom: 1px solid var(--pl-border);
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 6px;
    }
    .misa-plab-title {
      font-size: 12.5px;
      font-weight: 600;
      color: var(--pl-t1);
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }
    .misa-plab-right {
      display: flex;
      align-items: center;
      gap: 5px;
      flex-shrink: 0;
    }
    .misa-plab-badge {
      font-family: "SF Mono", ui-monospace, Menlo, Consolas, monospace;
      font-size: 11.5px;
      font-variant-numeric: tabular-nums;
      color: var(--pl-t1);
      background: var(--pl-raised);
      border: 1px solid var(--pl-border);
      border-radius: 2px;
      height: 20px;
      padding: 0 6px;
      display: inline-flex;
      align-items: center;
    }
    .misa-plab-icon {
      width: 22px;
      height: 22px;
      border-radius: 2px;
      border: 1px solid transparent;
      background: transparent;
      color: var(--pl-t2);
      font-size: 13px;
      cursor: pointer;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      padding: 0;
    }
    .misa-plab-icon:hover {
      background: var(--pl-raised);
      border-color: var(--pl-border);
      color: var(--pl-t1);
    }
    .misa-plab-stage {
      flex: 1;
      min-height: 0;
      position: relative;
      cursor: crosshair;
      touch-action: none;
      overflow: hidden;
    }
    .misa-plab-stage.paper { background: #FFFFFF; }
    .misa-plab-stage canvas {
      width: 100%;
      height: 100%;
      display: block;
    }
    .misa-plab-presets {
      height: 34px;
      flex-shrink: 0;
      display: grid;
      grid-template-columns: repeat(4, 1fr);
      border-top: 1px solid var(--pl-border);
      background: var(--pl-panel);
    }
    .misa-plab-preset {
      border: none;
      border-right: 1px solid var(--pl-border);
      background: transparent;
      color: var(--pl-t2);
      font-size: 11.5px;
      font-variant-numeric: tabular-nums;
      cursor: pointer;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 3px;
      padding: 0 2px;
      min-width: 0;
      white-space: nowrap;
    }
    .misa-plab-preset:last-child { border-right: none; }
    .misa-plab-preset:hover {
      background: var(--pl-raised);
      color: var(--pl-t1);
    }
    .misa-plab-preset.active {
      background: var(--pl-sel);
      color: var(--pl-t1);
      font-weight: 600;
      box-shadow: inset 0 2px 0 var(--pl-accent);
    }
    .misa-plab-preset .num {
      font-family: "SF Mono", ui-monospace, Menlo, Consolas, monospace;
      font-size: 10.5px;
      opacity: 0.78;
    }
    .misa-plab-seg {
      display: inline-flex;
      height: 22px;
      border: 1px solid var(--pl-border);
      border-radius: 2px;
      overflow: hidden;
      background: var(--pl-canvas);
    }
    .misa-plab-nib {
      height: 100%;
      padding: 0 8px;
      border: none;
      border-right: 1px solid var(--pl-border);
      background: transparent;
      color: var(--pl-t2);
      font-size: 11.5px;
      cursor: pointer;
      white-space: nowrap;
    }
    .misa-plab-nib:last-child { border-right: none; }
    .misa-plab-nib:hover { color: var(--pl-t1); }
    .misa-plab-nib.active {
      background: var(--pl-accent);
      color: var(--pl-on-accent);
      font-weight: 600;
    }
    .misa-plab-btn {
      height: 22px;
      padding: 0 7px;
      border-radius: 2px;
      border: 1px solid var(--pl-border);
      background: var(--pl-raised);
      color: var(--pl-t1);
      font-size: 11.5px;
      cursor: pointer;
      white-space: nowrap;
    }
    .misa-plab-btn:hover {
      background: var(--pl-sel);
      border-color: var(--pl-t2);
    }
    .misa-plab-tel {
      height: 34px;
      flex-shrink: 0;
      padding: 0 8px;
      border-top: 1px solid var(--pl-border);
      background: var(--pl-panel);
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 6px;
      font-family: "SF Mono", ui-monospace, Menlo, Consolas, monospace;
      font-size: 10.5px;
      font-variant-numeric: tabular-nums;
      color: var(--pl-t2);
      white-space: nowrap;
      overflow: hidden;
    }
    .misa-plab-tel strong { color: var(--pl-t1); font-weight: 600; }
    .misa-plab-tel-left {
      display: flex;
      align-items: center;
      gap: 6px;
      min-width: 0;
      overflow: hidden;
    }
    .misa-plab-meter {
      width: 36px;
      height: 12px;
      background: var(--pl-canvas);
      border: 1px solid var(--pl-border);
      border-radius: 1px;
      padding: 1px 2px;
      display: flex;
      flex-direction: column;
      justify-content: space-between;
      flex-shrink: 0;
      position: relative;
    }
    .misa-plab-meter::after {
      content: "";
      position: absolute;
      left: 50%;
      top: 0;
      bottom: 0;
      width: 1px;
      background: var(--pl-divider);
      pointer-events: none;
    }
    .misa-plab-bar-row { width: 100%; height: 3px; overflow: hidden; }
    .misa-plab-bar-fill { height: 100%; width: 0%; }
    .misa-plab-bar-fill.raw { background: var(--pl-t3); }
    .misa-plab-bar-fill.mapped { background: var(--pl-accent); }
  `;
  document.head.appendChild(style);
}

export function mount({ host, props, actions, theme, effect, onCleanup }) {
  ensureStyles();
  host.style.width = "100%";
  host.style.height = "266px";

  const state = {
    pressureEnabled: true,
    simulatePressure: false,
    gamma: 1.0,
    nib: "cel",
    pal: resolvePalette(null),

    draggingCurve: false,
    hoveringCurve: false,
    curvePointerId: null,
    lastGammaDispatchMs: 0,
    lastDispatchedGamma: -1,

    liveRaw: null,
    liveMapped: null,
    strokes: [makeDemoStroke("cel")],
    activeStroke: null,
    paperPointerId: null,
    strokeStartMs: 0,
    lastPointMs: 0,
    lastX: 0,
    lastY: 0,
    simSmooth: 0.16,
    peakRaw: 0,
    peakTiltDeg: 0,

    telRaw: 0.62,
    telTiltDeg: 0,
    lblRaw: "Raw",
    lblMapped: "Mapped",
    lblWidth: "Width",
    lblTilt: "Tilt",

    curveW: 300,
    curveH: 200,
    paperW: 300,
    paperH: 200,
    dpr: Math.min(Math.max(window.devicePixelRatio || 1, 1), 3),
  };

  // --- DOM Construction ---
  const root = document.createElement("div");
  root.className = "misa-plab";

  // Left Pane
  const leftPane = document.createElement("div");
  leftPane.className = "misa-plab-pane";

  const leftHead = document.createElement("div");
  leftHead.className = "misa-plab-head";
  const titleEl = document.createElement("span");
  titleEl.className = "misa-plab-title";
  const leftHeadRight = document.createElement("div");
  leftHeadRight.className = "misa-plab-right";
  const gammaBadge = document.createElement("span");
  gammaBadge.className = "misa-plab-badge";
  gammaBadge.textContent = "γ 1.00"; // bern-ignore-l10n
  const resetBtn = document.createElement("button");
  resetBtn.type = "button";
  resetBtn.className = "misa-plab-icon";
  resetBtn.textContent = "↺";
  leftHeadRight.append(gammaBadge, resetBtn);
  leftHead.append(titleEl, leftHeadRight);

  const curveStage = document.createElement("div");
  curveStage.className = "misa-plab-stage";
  const curveCanvas = document.createElement("canvas");
  curveStage.appendChild(curveCanvas);
  const curveCtx = curveCanvas.getContext("2d");

  const presetBar = document.createElement("div");
  presetBar.className = "misa-plab-presets";
  const presetBtns = PRESETS.map((pg) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "misa-plab-preset";
    const lblSpan = document.createElement("span");
    const numSpan = document.createElement("span");
    numSpan.className = "num";
    numSpan.textContent = pg.toFixed(2);
    btn.append(lblSpan, numSpan);
    btn.addEventListener("click", () => commitGamma(pg, true));
    presetBar.appendChild(btn);
    return { btn, lblSpan, pg };
  });

  leftPane.append(leftHead, curveStage, presetBar);

  // Center Divider
  const centerSep = document.createElement("div");
  centerSep.className = "misa-plab-sep";

  // Right Pane
  const rightPane = document.createElement("div");
  rightPane.className = "misa-plab-pane";

  const rightHead = document.createElement("div");
  rightHead.className = "misa-plab-head";
  const nibSeg = document.createElement("div");
  nibSeg.className = "misa-plab-seg";
  const nibKeys = ["pencil", "cel", "ink"];
  const nibBtns = nibKeys.map((key) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "misa-plab-nib";
    btn.addEventListener("click", () => {
      state.nib = key;
      if (state.strokes.length === 1 && state.strokes[0].isDemo) {
        state.strokes[0].nib = key;
        drawPaper();
      }
      updateChromeState();
    });
    nibSeg.appendChild(btn);
    return { btn, key };
  });

  const rightHeadActions = document.createElement("div");
  rightHeadActions.className = "misa-plab-right";
  const redrawBtn = document.createElement("button");
  redrawBtn.type = "button";
  redrawBtn.className = "misa-plab-btn";
  const clearBtn = document.createElement("button");
  clearBtn.type = "button";
  clearBtn.className = "misa-plab-btn";
  rightHeadActions.append(redrawBtn, clearBtn);
  rightHead.append(nibSeg, rightHeadActions);

  const paperStage = document.createElement("div");
  paperStage.className = "misa-plab-stage paper";
  const paperCanvas = document.createElement("canvas");
  paperStage.appendChild(paperCanvas);
  const paperCtx = paperCanvas.getContext("2d");

  const telBar = document.createElement("div");
  telBar.className = "misa-plab-tel";
  const telLeft = document.createElement("span");
  telLeft.className = "misa-plab-tel-left";
  const meter = document.createElement("span");
  meter.className = "misa-plab-meter";
  const barRow1 = document.createElement("span");
  barRow1.className = "misa-plab-bar-row";
  const barRaw = document.createElement("span");
  barRaw.className = "misa-plab-bar-fill raw";
  barRow1.appendChild(barRaw);
  const barRow2 = document.createElement("span");
  barRow2.className = "misa-plab-bar-row";
  const barMapped = document.createElement("span");
  barMapped.className = "misa-plab-bar-fill mapped";
  barRow2.appendChild(barMapped);
  meter.append(barRow1, barRow2);

  const telPressureSpan = document.createElement("span");
  const telWidthSpan = document.createElement("span");
  telLeft.append(meter, telPressureSpan);
  telBar.append(telLeft, telWidthSpan);

  rightPane.append(rightHead, paperStage, telBar);
  root.append(leftPane, centerSep, rightPane);
  host.appendChild(root);

  function applyPaletteCss() {
    const p = state.pal;
    root.style.setProperty("--pl-canvas", p.surfaceCanvas);
    root.style.setProperty("--pl-panel", p.surfacePanel);
    root.style.setProperty("--pl-raised", p.surfaceRaised);
    root.style.setProperty("--pl-sel", p.selectionBg);
    root.style.setProperty("--pl-border", p.controlBorder);
    root.style.setProperty("--pl-divider", p.divider);
    root.style.setProperty("--pl-accent", p.accent);
    root.style.setProperty("--pl-on-accent", p.onAccent);
    root.style.setProperty("--pl-t1", p.textPrimary);
    root.style.setProperty("--pl-t2", p.textSecondary);
    root.style.setProperty("--pl-t3", p.textMuted);
  }

  function updateTelemetryDom() {
    const r = clamp01(state.telRaw);
    const m = r > 0 ? mapPressure(r, state.gamma, state.pressureEnabled) : 0;
    const w = r > 0 ? widthFor(m, state.nib) : 0;
    barRaw.style.width = `${(r * 100).toFixed(1)}%`;
    barMapped.style.width = `${(m * 100).toFixed(1)}%`;
    telPressureSpan.innerHTML = `${state.lblRaw} <strong>${r.toFixed(2)}</strong> → ${state.lblMapped} <strong>${m.toFixed(2)}</strong>`;
    telWidthSpan.innerHTML = `${state.lblWidth} <strong>${w.toFixed(1)}px</strong> · ${state.lblTilt} <strong>${Math.round(state.telTiltDeg)}°</strong>`;
  }

  function updateChromeState() {
    leftPane.classList.toggle("dim", !state.pressureEnabled);
    gammaBadge.textContent = `γ ${state.gamma.toFixed(2)}`;
    for (const item of presetBtns) {
      item.btn.classList.toggle("active", Math.abs(state.gamma - item.pg) < 0.03);
    }
    for (const item of nibBtns) {
      item.btn.classList.toggle("active", state.nib === item.key);
    }
    updateTelemetryDom();
  }

  function commitGamma(val, force) {
    const next = snapGamma(val);
    if (Math.abs(next - state.gamma) > 1e-5) {
      state.gamma = next;
      updateChromeState();
      drawCurve();
      drawPaper();
    }
    const now = performance.now();
    if (force || (Math.abs(next - state.lastDispatchedGamma) > 1e-5 && now - state.lastGammaDispatchMs >= GAMMA_THROTTLE_MS)) {
      state.lastDispatchedGamma = next;
      state.lastGammaDispatchMs = now;
      actions.setCurveGamma?.(next);
    }
  }

  function emitDiag(kind, x, y, raw, mapped, tiltDeg) {
    const entry = `STYLUS ${kind} (${x.toFixed(1)},${y.toFixed(1)}) p=${clamp01(raw).toFixed(2)}->${clamp01(mapped).toFixed(2)} tilt=${Math.round(tiltDeg)}°`;
    actions.setDiagEntry?.(entry);
  }

  function drawCurve() {
    if (!curveCtx || state.curveW <= 4 || state.curveH <= 4) return;
    const w = state.curveW;
    const h = state.curveH;
    const dpr = state.dpr;
    const pal = state.pal;

    curveCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    curveCtx.fillStyle = pal.surfaceCanvas;
    curveCtx.fillRect(0, 0, w, h);

    const pL = PAD_L;
    const pT = PAD_T;
    const pW = Math.max(24, w - PAD_L - PAD_R);
    const pH = Math.max(24, h - PAD_T - PAD_B);
    const pR = pL + pW;
    const pB = pT + pH;

    // 4x4 grid
    curveCtx.save();
    curveCtx.strokeStyle = pal.divider;
    curveCtx.lineWidth = 1;
    for (let step = 1; step <= 3; step++) {
      const f = step / 4;
      const gx = Math.floor(pL + f * pW) + 0.5;
      const gy = Math.floor(pT + f * pH) + 0.5;
      curveCtx.beginPath();
      curveCtx.moveTo(gx, pT);
      curveCtx.lineTo(gx, pB);
      curveCtx.moveTo(pL, gy);
      curveCtx.lineTo(pR, gy);
      curveCtx.stroke();
    }
    curveCtx.strokeStyle = pal.controlBorder;
    curveCtx.strokeRect(Math.floor(pL) + 0.5, Math.floor(pT) + 0.5, Math.floor(pW), Math.floor(pH));
    curveCtx.restore();

    // Diagonal y = x
    curveCtx.save();
    curveCtx.strokeStyle = `rgba(${pal.textMutedRgb}, 0.65)`;
    curveCtx.lineWidth = 1;
    curveCtx.setLineDash([4, 4]);
    curveCtx.beginPath();
    curveCtx.moveTo(pL, pB);
    curveCtx.lineTo(pR, pT);
    curveCtx.stroke();
    curveCtx.restore();

    // Curve area fill + 2px stroke
    const steps = 64;
    curveCtx.save();
    curveCtx.beginPath();
    curveCtx.moveTo(pL, pB);
    for (let i = 1; i <= steps; i++) {
      const x = i / steps;
      const y = Math.pow(x, state.gamma);
      curveCtx.lineTo(pL + x * pW, pB - y * pH);
    }
    curveCtx.lineTo(pR, pB);
    curveCtx.closePath();
    curveCtx.fillStyle = `rgba(${pal.accentRgb}, 0.09)`;
    curveCtx.fill();

    curveCtx.beginPath();
    curveCtx.moveTo(pL, pB);
    for (let i = 1; i <= steps; i++) {
      const x = i / steps;
      const y = Math.pow(x, state.gamma);
      curveCtx.lineTo(pL + x * pW, pB - y * pH);
    }
    curveCtx.strokeStyle = pal.accent;
    curveCtx.lineWidth = 2;
    curveCtx.lineCap = "round";
    curveCtx.lineJoin = "round";
    curveCtx.stroke();
    curveCtx.restore();

    // Control handle at x = 0.5
    const hx = pL + 0.5 * pW;
    const hy = pB - Math.pow(0.5, state.gamma) * pH;
    curveCtx.save();
    curveCtx.strokeStyle = `rgba(${pal.textMutedRgb}, 0.5)`;
    curveCtx.lineWidth = 1;
    curveCtx.setLineDash([2, 3]);
    curveCtx.beginPath();
    curveCtx.moveTo(hx, pT);
    curveCtx.lineTo(hx, pB);
    curveCtx.moveTo(pL, hy);
    curveCtx.lineTo(pR, hy);
    curveCtx.stroke();
    curveCtx.restore();

    if (state.draggingCurve || state.hoveringCurve) {
      curveCtx.save();
      curveCtx.beginPath();
      curveCtx.arc(hx, hy, state.draggingCurve ? 11 : 9.5, 0, Math.PI * 2);
      curveCtx.fillStyle = `rgba(${pal.accentRgb}, ${state.draggingCurve ? 0.18 : 0.11})`;
      curveCtx.fill();
      curveCtx.restore();
    }

    curveCtx.save();
    curveCtx.beginPath();
    curveCtx.arc(hx, hy, 6.5, 0, Math.PI * 2);
    curveCtx.fillStyle = pal.surfaceCanvas;
    curveCtx.fill();
    curveCtx.strokeStyle = pal.accent;
    curveCtx.lineWidth = 2;
    curveCtx.stroke();
    curveCtx.beginPath();
    curveCtx.arc(hx, hy, 2.2, 0, Math.PI * 2);
    curveCtx.fillStyle = pal.accent;
    curveCtx.fill();
    curveCtx.restore();

    // Live stylus tracking dot
    if (state.liveRaw !== null && state.liveMapped !== null) {
      const tx = pL + clamp01(state.liveRaw) * pW;
      const ty = pB - clamp01(state.liveMapped) * pH;
      curveCtx.save();
      curveCtx.strokeStyle = `rgba(${pal.accentRgb}, 0.6)`;
      curveCtx.lineWidth = 1;
      curveCtx.setLineDash([3, 2]);
      curveCtx.beginPath();
      curveCtx.moveTo(tx, ty);
      curveCtx.lineTo(tx, pB);
      curveCtx.moveTo(pL, ty);
      curveCtx.lineTo(tx, ty);
      curveCtx.stroke();
      curveCtx.setLineDash([]);
      curveCtx.beginPath();
      curveCtx.arc(tx, ty, 8, 0, Math.PI * 2);
      curveCtx.fillStyle = `rgba(${pal.accentRgb}, 0.22)`;
      curveCtx.fill();
      curveCtx.beginPath();
      curveCtx.arc(tx, ty, 3.5, 0, Math.PI * 2);
      curveCtx.fillStyle = pal.accent;
      curveCtx.fill();
      curveCtx.restore();
    }

    // Minimal axis ticks
    curveCtx.save();
    curveCtx.font = '10px "SF Mono", ui-monospace, Menlo, Consolas, monospace';
    curveCtx.fillStyle = pal.textMuted;
    curveCtx.textBaseline = "middle";
    curveCtx.textAlign = "right";
    curveCtx.fillText("0", pL - 5, pB);
    curveCtx.fillText(".5", pL - 5, pT + pH * 0.5);
    curveCtx.fillText("1", pL - 5, pT + 3);

    const by = Math.min(h - 9, pB + 12);
    curveCtx.textAlign = "left";
    curveCtx.fillText("0.0", pL, by);
    curveCtx.textAlign = "center";
    curveCtx.fillText("0.5", pL + pW * 0.5, by);
    curveCtx.textAlign = "right";
    curveCtx.fillText("1.0", pR, by);
    curveCtx.restore();
  }

  function drawStrokeSegment(p0, p1, nib) {
    const w = state.paperW;
    const h = state.paperH;
    const x0 = p0.nx * w;
    const y0 = p0.ny * h;
    const x1 = p1.nx * w;
    const y1 = p1.ny * h;
    const m0 = mapPressure(p0.raw, state.gamma, state.pressureEnabled);
    const m1 = mapPressure(p1.raw, state.gamma, state.pressureEnabled);
    const w0 = widthFor(m0, nib);
    const w1 = widthFor(m1, nib);
    const dx = x1 - x0;
    const dy = y1 - y0;
    const dist = Math.hypot(dx, dy);
    const steps = Math.max(1, Math.ceil(dist / 1.4));

    for (let i = 0; i <= steps; i++) {
      const t = i / steps;
      const x = x0 + dx * t;
      const y = y0 + dy * t;
      const bw = w0 + (w1 - w0) * t;
      const m = m0 + (m1 - m0) * t;
      if (nib === "pencil") {
        const a = 0.20 + m * 0.72;
        paperCtx.fillStyle = `rgba(26, 26, 28, ${a.toFixed(3)})`;
        paperCtx.beginPath();
        paperCtx.arc(x, y, bw * 0.5, 0, Math.PI * 2);
        paperCtx.fill();
        const grain = (Math.sin(x * 12.9898 + y * 78.233) * 43758.5453) % 1;
        if (Math.abs(grain) > 0.35) {
          paperCtx.fillStyle = `rgba(40, 40, 44, ${(a * 0.45).toFixed(3)})`;
          paperCtx.fillRect(x + grain * bw * 0.6, y - grain * bw * 0.5, 1.1, 1.1);
        }
      } else if (nib === "ink") {
        paperCtx.fillStyle = "rgba(12, 12, 14, 0.12)";
        paperCtx.beginPath();
        paperCtx.arc(x, y, bw * 0.58, 0, Math.PI * 2);
        paperCtx.fill();
        paperCtx.fillStyle = "#0D0D0F";
        paperCtx.beginPath();
        paperCtx.arc(x, y, bw * 0.48, 0, Math.PI * 2);
        paperCtx.fill();
      } else {
        paperCtx.fillStyle = "#111113";
        paperCtx.beginPath();
        paperCtx.arc(x, y, bw * 0.5, 0, Math.PI * 2);
        paperCtx.fill();
      }
    }
  }

  function drawPaper() {
    if (!paperCtx || state.paperW <= 4 || state.paperH <= 4) return;
    const w = state.paperW;
    const h = state.paperH;
    const dpr = state.dpr;
    paperCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    paperCtx.fillStyle = "#FFFFFF";
    paperCtx.fillRect(0, 0, w, h);

    // Extremely faint center crosshair
    paperCtx.save();
    paperCtx.strokeStyle = "rgba(0, 0, 0, 0.055)";
    paperCtx.lineWidth = 1;
    const mx = Math.floor(w * 0.5) + 0.5;
    const my = Math.floor(h * 0.5) + 0.5;
    paperCtx.beginPath();
    paperCtx.moveTo(0, my);
    paperCtx.lineTo(w, my);
    paperCtx.moveTo(mx, 0);
    paperCtx.lineTo(mx, h);
    paperCtx.stroke();
    paperCtx.restore();

    for (const s of state.strokes) {
      if (!s.points.length) continue;
      if (s.points.length === 1) {
        drawStrokeSegment(s.points[0], s.points[0], s.nib);
      } else {
        for (let i = 1; i < s.points.length; i++) {
          drawStrokeSegment(s.points[i - 1], s.points[i], s.nib);
        }
      }
    }
  }

  // --- Event Handlers ---
  const onResetClick = () => commitGamma(1.0, true);
  resetBtn.addEventListener("click", onResetClick);

  const onRedrawClick = () => {
    if (state.strokes.length === 0) {
      state.strokes.push(makeDemoStroke(state.nib));
      state.telRaw = 0.62;
      state.telTiltDeg = 0;
    } else {
      for (const s of state.strokes) {
        if (s.isDemo) s.nib = state.nib;
      }
    }
    updateTelemetryDom();
    drawPaper();
  };
  redrawBtn.addEventListener("click", onRedrawClick);

  const onClearClick = () => {
    state.strokes = [];
    state.activeStroke = null;
    state.liveRaw = null;
    state.liveMapped = null;
    state.telRaw = 0;
    state.telTiltDeg = 0;
    updateTelemetryDom();
    drawCurve();
    drawPaper();
  };
  clearBtn.addEventListener("click", onClearClick);

  function gammaFromCurveEvent(e) {
    const rect = curveStage.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const pW = Math.max(24, rect.width - PAD_L - PAD_R);
    const pH = Math.max(24, rect.height - PAD_T - PAD_B);
    const nx = clamp((x - PAD_L) / pW, 0.12, 0.88);
    const ny = clamp(1 - (y - PAD_T) / pH, 0.03, 0.97);
    return snapGamma(Math.log(ny) / Math.log(nx));
  }

  const onCurveDown = (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    state.draggingCurve = true;
    state.curvePointerId = e.pointerId;
    try { curveStage.setPointerCapture(e.pointerId); } catch {}
    commitGamma(gammaFromCurveEvent(e), false);
    drawCurve();
  };
  const onCurveMove = (e) => {
    if (!state.draggingCurve || e.pointerId !== state.curvePointerId) return;
    e.preventDefault();
    commitGamma(gammaFromCurveEvent(e), false);
  };
  const onCurveUp = (e) => {
    if (!state.draggingCurve || e.pointerId !== state.curvePointerId) return;
    state.draggingCurve = false;
    state.curvePointerId = null;
    try { curveStage.releasePointerCapture(e.pointerId); } catch {}
    commitGamma(gammaFromCurveEvent(e), true);
    drawCurve();
  };
  const onCurveEnter = () => { state.hoveringCurve = true; drawCurve(); };
  const onCurveLeave = () => { state.hoveringCurve = false; drawCurve(); };
  const onCurveWheel = (e) => {
    e.preventDefault();
    const step = e.deltaY < 0 ? -0.05 : 0.05;
    commitGamma(state.gamma + step, true);
  };

  curveStage.addEventListener("pointerdown", onCurveDown);
  curveStage.addEventListener("pointermove", onCurveMove);
  curveStage.addEventListener("pointerup", onCurveUp);
  curveStage.addEventListener("pointercancel", onCurveUp);
  curveStage.addEventListener("pointerenter", onCurveEnter);
  curveStage.addEventListener("pointerleave", onCurveLeave);
  curveStage.addEventListener("wheel", onCurveWheel, { passive: false });

  function computeRawPressure(e, isDown, dist, dtMs) {
    if (e.pointerType === "pen" && typeof e.pressure === "number" && e.pressure > 0) {
      return clamp(e.pressure, 0.01, 1.0);
    }
    if (!state.pressureEnabled && !state.simulatePressure) {
      return 1.0;
    }
    if (isDown) {
      state.simSmooth = 0.16;
      return 0.18;
    }
    const speed = dist / Math.max(8, dtMs);
    const rampIn = Math.min(1, (performance.now() - state.strokeStartMs) / 110);
    const k = state.simulatePressure ? 1.55 : 1.05;
    const speedFactor = Math.exp(-speed * k);
    const target = clamp((0.18 + 0.78 * speedFactor) * (0.35 + 0.65 * rampIn), 0.08, 0.96);
    state.simSmooth = state.simSmooth * 0.65 + target * 0.35;
    return state.simSmooth;
  }

  const onPaperDown = (e) => {
    if (e.button !== 0 && e.pointerType !== "pen") return;
    e.preventDefault();
    const rect = paperStage.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const now = performance.now();
    state.strokeStartMs = now;
    state.lastPointMs = now;
    state.lastX = x;
    state.lastY = y;
    state.paperPointerId = e.pointerId;
    try { paperStage.setPointerCapture(e.pointerId); } catch {}

    const raw = computeRawPressure(e, true, 0, 16);
    const tiltDeg = e.pointerType === "pen" ? clamp(Math.hypot(e.tiltX || 0, e.tiltY || 0), 0, 90) : 0;
    const mapped = mapPressure(raw, state.gamma, state.pressureEnabled);
    const pt = {
      nx: clamp01(x / Math.max(1, rect.width)),
      ny: clamp01(y / Math.max(1, rect.height)),
      raw,
      tiltDeg,
    };
    state.activeStroke = { nib: state.nib, isDemo: false, points: [pt] };
    state.strokes.push(state.activeStroke);
    state.peakRaw = raw;
    state.peakTiltDeg = tiltDeg;

    state.liveRaw = raw;
    state.liveMapped = mapped;
    state.telRaw = raw;
    state.telTiltDeg = tiltDeg;
    updateTelemetryDom();
    emitDiag("DOWN", x, y, raw, mapped, tiltDeg);
    drawCurve();
    drawPaper();
  };

  const onPaperMove = (e) => {
    if (!state.activeStroke || e.pointerId !== state.paperPointerId) return;
    const rect = paperStage.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const dist = Math.hypot(x - state.lastX, y - state.lastY);
    if (dist < 1.2) return;

    const now = performance.now();
    const dtMs = Math.max(1, now - state.lastPointMs);
    const raw = computeRawPressure(e, false, dist, dtMs);
    const tiltDeg = e.pointerType === "pen" ? clamp(Math.hypot(e.tiltX || 0, e.tiltY || 0), 0, 90) : 0;
    const mapped = mapPressure(raw, state.gamma, state.pressureEnabled);
    const prev = state.activeStroke.points[state.activeStroke.points.length - 1];
    const next = {
      nx: clamp01(x / Math.max(1, rect.width)),
      ny: clamp01(y / Math.max(1, rect.height)),
      raw,
      tiltDeg,
    };
    state.activeStroke.points.push(next);
    drawStrokeSegment(prev, next, state.activeStroke.nib);

    if (raw > state.peakRaw) {
      state.peakRaw = raw;
      state.peakTiltDeg = tiltDeg;
    }
    state.lastX = x;
    state.lastY = y;
    state.lastPointMs = now;
    state.liveRaw = raw;
    state.liveMapped = mapped;
    state.telRaw = raw;
    state.telTiltDeg = tiltDeg;
    updateTelemetryDom();
    drawCurve();
  };

  const onPaperUp = (e) => {
    if (!state.activeStroke || e.pointerId !== state.paperPointerId) return;
    const rect = paperStage.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const pm = mapPressure(state.peakRaw, state.gamma, state.pressureEnabled);
    emitDiag("UP", x, y, state.peakRaw, pm, state.peakTiltDeg);
    state.activeStroke = null;
    state.paperPointerId = null;
    state.liveRaw = null;
    state.liveMapped = null;
    state.telRaw = state.peakRaw;
    state.telTiltDeg = state.peakTiltDeg;
    try { paperStage.releasePointerCapture(e.pointerId); } catch {}
    updateTelemetryDom();
    drawCurve();
  };

  paperStage.addEventListener("pointerdown", onPaperDown);
  paperStage.addEventListener("pointermove", onPaperMove);
  paperStage.addEventListener("pointerup", onPaperUp);
  paperStage.addEventListener("pointercancel", onPaperUp);

  function syncSizes() {
    const dpr = Math.min(Math.max(window.devicePixelRatio || 1, 1), 3);
    state.dpr = dpr;
    const cr = curveStage.getBoundingClientRect();
    const cw = Math.max(40, cr.width || 300);
    const ch = Math.max(40, cr.height || 200);
    if (Math.abs(cw - state.curveW) > 0.25 || Math.abs(ch - state.curveH) > 0.25 || curveCanvas.width !== Math.round(cw * dpr)) {
      state.curveW = cw;
      state.curveH = ch;
      curveCanvas.width = Math.round(cw * dpr);
      curveCanvas.height = Math.round(ch * dpr);
      drawCurve();
    }
    const pr = paperStage.getBoundingClientRect();
    const pw = Math.max(40, pr.width || 300);
    const ph = Math.max(40, pr.height || 200);
    if (Math.abs(pw - state.paperW) > 0.25 || Math.abs(ph - state.paperH) > 0.25 || paperCanvas.width !== Math.round(pw * dpr)) {
      state.paperW = pw;
      state.paperH = ph;
      paperCanvas.width = Math.round(pw * dpr);
      paperCanvas.height = Math.round(ph * dpr);
      drawPaper();
    }
  }

  const ro = new ResizeObserver(() => syncSizes());
  ro.observe(root);

  effect(() => {
    const pEnabled = Boolean(props.pressureEnabled?.() ?? true);
    const simP = Boolean(props.simulatePressure?.() ?? false);
    const incomingGamma = snapGamma(Number(props.curveGamma?.() ?? 1.0));

    titleEl.textContent = String(props.titleCurve?.() ?? "");
    nibBtns[0].btn.textContent = String(props.brushPencil?.() ?? "");
    nibBtns[1].btn.textContent = String(props.brushCel?.() ?? "");
    nibBtns[2].btn.textContent = String(props.brushInk?.() ?? "");
    redrawBtn.textContent = String(props.btnRedraw?.() ?? "");
    clearBtn.textContent = String(props.btnClear?.() ?? "");
    presetBtns[0].lblSpan.textContent = String(props.presetLight?.() ?? "");
    presetBtns[1].lblSpan.textContent = String(props.presetLinear?.() ?? "");
    presetBtns[2].lblSpan.textContent = String(props.presetHeavy?.() ?? "");
    presetBtns[3].lblSpan.textContent = String(props.presetHard?.() ?? "");
    state.lblRaw = String(props.lblRaw?.() ?? "Raw");
    state.lblMapped = String(props.lblMapped?.() ?? "Mapped");
    state.lblWidth = String(props.lblWidth?.() ?? "Width");
    state.lblTilt = String(props.lblTilt?.() ?? "Tilt");

    state.pressureEnabled = pEnabled;
    state.simulatePressure = simP;
    state.pal = resolvePalette(theme);
    if (!state.draggingCurve && Math.abs(incomingGamma - state.gamma) > 1e-4) {
      state.gamma = incomingGamma;
      state.lastDispatchedGamma = incomingGamma;
    }

    applyPaletteCss();
    updateChromeState();
    drawCurve();
    drawPaper();
  });

  syncSizes();
  applyPaletteCss();
  updateChromeState();
  drawCurve();
  drawPaper();

  onCleanup(() => {
    ro.disconnect();
    resetBtn.removeEventListener("click", onResetClick);
    redrawBtn.removeEventListener("click", onRedrawClick);
    clearBtn.removeEventListener("click", onClearClick);
    curveStage.removeEventListener("pointerdown", onCurveDown);
    curveStage.removeEventListener("pointermove", onCurveMove);
    curveStage.removeEventListener("pointerup", onCurveUp);
    curveStage.removeEventListener("pointercancel", onCurveUp);
    curveStage.removeEventListener("pointerenter", onCurveEnter);
    curveStage.removeEventListener("pointerleave", onCurveLeave);
    curveStage.removeEventListener("wheel", onCurveWheel);
    paperStage.removeEventListener("pointerdown", onPaperDown);
    paperStage.removeEventListener("pointermove", onPaperMove);
    paperStage.removeEventListener("pointerup", onPaperUp);
    paperStage.removeEventListener("pointercancel", onPaperUp);
  });

  return root;
}
