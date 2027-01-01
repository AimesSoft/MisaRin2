// Co-located Web HTML5 WebGL 2 + 2D Overlay high-refresh painting surface (`id: canvas_surface`).
// Connects directly to the in-process WASM `globalThis.__misarinBridge` with WebGL 2 incremental
// `texSubImage2D` VRAM uploads (automatic 2D Canvas fallback), GPU compositor cursor/ruler
// hairlines, on-demand 2D vector overlays, HiDPI ResizeObserver scaling, pointer/stylus/touch/wheel
// input, darkroom pixel rulers, continuous spray ticks, and in-canvas IME.

const POINTER_DOWN = 0;
const POINTER_MOVE = 1;
const POINTER_UP = 2;
const POINTER_CANCEL = 3;
const POINTER_HOVER = 4;

const DEVICE_MOUSE = 0;
const DEVICE_STYLUS = 1;
const DEVICE_TOUCH = 2;
const DEVICE_STYLUS_ERASER = 3;

const MOD_SHIFT = 1;
const MOD_ALT = 2;
const MOD_CTRL = 4;
const MOD_META = 8;
const MOD_SPACE = 16;
const MOD_SECONDARY = 32;
const MOD_APPLE_HOST = 64;

const GESTURE_PINCH_PAN_ROTATE = 0;
const GESTURE_TWO_FINGER_TAP_UNDO = 1;
const GESTURE_THREE_FINGER_TAP_REDO = 4;

const FLAG_SHOW_RULERS = 1 << 0;
const FLAG_SHOW_PIXEL_GRID = 1 << 1;
const FLAG_MIRROR_PREVIEW = 1 << 2;
const FLAG_BLACK_WHITE_PREVIEW = 1 << 3;
const FLAG_HAS_ACTIVE_OVERLAY = 1 << 4;
const FLAG_IS_SPRAYING = 1 << 5;

const TEXT_ACTION_LEFT = 1;
const TEXT_ACTION_RIGHT = 2;
const TEXT_ACTION_UP = 3;
const TEXT_ACTION_DOWN = 4;
const TEXT_ACTION_HOME = 5;
const TEXT_ACTION_END = 6;
const TEXT_ACTION_DOC_START = 7;
const TEXT_ACTION_DOC_END = 8;
const TEXT_ACTION_BACKSPACE = 9;
const TEXT_ACTION_DELETE = 10;
const TEXT_ACTION_NEWLINE = 11;
const TEXT_ACTION_TAB = 12;
const TEXT_ACTION_SELECT_ALL = 13;
const TEXT_ACTION_UNDO = 14;
const TEXT_ACTION_REDO = 15;
const TEXT_ACTION_COMMIT = 16;
const TEXT_ACTION_CANCEL = 17;
const TEXT_ACTION_TOGGLE_BOLD = 18;
const TEXT_ACTION_TOGGLE_ITALIC = 19;
const TEXT_ACTION_TOGGLE_UNDERLINE = 20;
const TEXT_ACTION_INCREASE_FONT_SIZE = 21;
const TEXT_ACTION_DECREASE_FONT_SIZE = 22;
const TEXT_ACTION_INCREASE_LETTER_SPACING = 23;
const TEXT_ACTION_DECREASE_LETTER_SPACING = 24;
const TEXT_ACTION_INCREASE_LINE_HEIGHT = 25;
const TEXT_ACTION_DECREASE_LINE_HEIGHT = 26;

const RULER_SIZE = 18;
const CARET_BLINK_MS = 530;
const SINGLE_TAP_MAX_DURATION_MS = 260;
const SINGLE_TAP_MAX_TRAVEL_PX = 20;
const DOUBLE_TAP_MAX_GAP_MS = 320;
const DOUBLE_TAP_MAX_DIST_PX = 44;
const MULTI_TAP_MAX_DURATION_MS = 260;
const MULTI_TAP_MAX_STAGGER_MS = 140;
const MULTI_TAP_MAX_TRAVEL_PX = 14;
const MULTI_TAP_MAX_CENTROID_PX = 12;
const MULTI_TAP_MAX_SPAN_DELTA_PX = 10;
const MULTI_TAP_MAX_SCALE_DELTA = 0.06;
const MULTI_TAP_MIN_SCALE_SPAN_PX = 20;
const MULTI_TAP_MAX_ROTATION_RAD = 0.087266; // ~5 deg
const POST_MULTITOUCH_TRANSFORM_COOLDOWN_MS = 180;
const RULER_STEPS = [
  1, 2, 5, 10, 20, 25, 50, 100, 200, 400, 500, 800, 1000, 2000, 4000, 8000,
];

// ===========================================================================
// Global Web Text-Selection & Copy Shield (installed once on module load)
// ===========================================================================
// Prevents mobile/tablet browsers (iOS/iPadOS Safari, Android Chrome/WebView)
// from initiating text selection or popping up the native Copy/Callout menu
// during touch drawing or UI interaction, and completely disables web text
// copying across the app without breaking form inputs or canvas Cmd/Ctrl+C.
let __webCopyShieldInstalled = false;

function isWebFormInputElement(el) {
  if (!el) return false;
  const elem = el instanceof Element ? el : el.parentElement;
  if (!elem || !(elem instanceof Element)) return false;
  if (elem.hasAttribute("data-misarin-ime-proxy")) return false;
  const tag = elem.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA") return true;
  if (elem.isContentEditable) return true;
  return false;
}

function clearNonInputSelection() {
  try {
    if (isWebFormInputElement(document.activeElement)) return;
    const sel = window.getSelection ? window.getSelection() : null;
    if (sel && !sel.isCollapsed) {
      sel.removeAllRanges();
    }
  } catch {
    // Ignore selection API errors
  }
}

function installWebNoTextCopyShield() {
  if (__webCopyShieldInstalled) return;
  if (typeof window === "undefined" || typeof document === "undefined") return;
  __webCopyShieldInstalled = true;

  const STYLE_ID = "misarin-web-no-text-copy-style";
  if (!document.getElementById(STYLE_ID)) {
    const style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = [
      "html, body, body *, body *::before, body *::after {",
      "  -webkit-user-select: none !important;",
      "  -moz-user-select: none !important;",
      "  -ms-user-select: none !important;",
      "  user-select: none !important;",
      "  -webkit-touch-callout: none !important;",
      "  -webkit-tap-highlight-color: transparent !important;",
      "}",
      'input:not([data-misarin-ime-proxy]), textarea:not([data-misarin-ime-proxy]), [contenteditable="true"]:not([data-misarin-ime-proxy]) {',
      "  -webkit-user-select: text !important;",
      "  user-select: text !important;",
      "  -webkit-touch-callout: none !important;",
      "}",
      'textarea[data-misarin-ime-proxy="editing"] {',
      "  -webkit-user-select: text !important;",
      "  user-select: text !important;",
      "  -webkit-touch-callout: none !important;",
      "}",
    ].join("\n");
    (document.head || document.documentElement).appendChild(style);
  }

  const blockCopyOrCut = (e) => {
    if (isWebFormInputElement(e.target)) return;
    e.preventDefault();
  };

  const blockSelectStart = (e) => {
    if (isWebFormInputElement(e.target)) return;
    e.preventDefault();
    clearNonInputSelection();
  };

  const blockSelectionChange = () => {
    clearNonInputSelection();
  };

  const blockDragStart = (e) => {
    if (isWebFormInputElement(e.target)) return;
    if (e.target instanceof Element && e.target.closest("[draggable='true']")) return;
    e.preventDefault();
  };

  document.addEventListener("selectstart", blockSelectStart, true);
  document.addEventListener("selectionchange", blockSelectionChange, true);
  document.addEventListener("copy", blockCopyOrCut, true);
  document.addEventListener("cut", blockCopyOrCut, true);
  window.addEventListener("copy", blockCopyOrCut, true);
  window.addEventListener("cut", blockCopyOrCut, true);
  document.addEventListener("dragstart", blockDragStart, true);
}

installWebNoTextCopyShield();

function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

function wrapAngleRad(rad) {
  let a = rad;
  while (a > Math.PI) a -= Math.PI * 2;
  while (a <= -Math.PI) a += Math.PI * 2;
  return a;
}

const FILTER_TIER_NEAREST = 0;
const FILTER_TIER_BILINEAR = 1;
const FILTER_TIER_TRILINEAR_MIPMAP = 2;

function resolveCanvasFilterTier(mode, effectiveScale, cw, ch, rotationDeg) {
  if (mode === 2) return FILTER_TIER_NEAREST;
  const rot = Number.isFinite(rotationDeg) ? rotationDeg : 0;
  const rotRem = ((rot % 90) + 90) % 90;
  const isOrthogonal = rotRem < 0.05 || rotRem > 89.95;
  const isExactOneToOne = isOrthogonal && Math.abs(effectiveScale - 1.0) < 0.01;
  if (mode === 0 && Math.max(cw, ch) <= 512) return FILTER_TIER_NEAREST;
  if (effectiveScale >= 2.0) return FILTER_TIER_NEAREST;
  if (isExactOneToOne) return FILTER_TIER_NEAREST;
  if (effectiveScale < 1.0) return FILTER_TIER_TRILINEAR_MIPMAP;
  return FILTER_TIER_BILINEAR;
}

function selectRulerStep(zoom) {
  const z = Math.max(0.05, zoom);
  for (let i = 0; i < RULER_STEPS.length; i++) {
    if (RULER_STEPS[i] * z >= 72) return RULER_STEPS[i];
  }
  return 8000;
}

function rgbCssFromPacked(rgb, delta = 0) {
  const r = clamp(((rgb >>> 16) & 0xff) + delta, 0, 255);
  const g = clamp(((rgb >>> 8) & 0xff) + delta, 0, 255);
  const b = clamp((rgb & 0xff) + delta, 0, 255);
  return `rgb(${r}, ${g}, ${b})`;
}

function rgbFloatsFromPacked(rgb, delta = 0) {
  const r = clamp(((rgb >>> 16) & 0xff) + delta, 0, 255) / 255;
  const g = clamp(((rgb >>> 8) & 0xff) + delta, 0, 255) / 255;
  const b = clamp((rgb & 0xff) + delta, 0, 255) / 255;
  return [r, g, b];
}

function packRgb(r, g, b) {
  return ((clamp(Math.round(r), 0, 255) << 16) |
    (clamp(Math.round(g), 0, 255) << 8) |
    clamp(Math.round(b), 0, 255)) >>> 0;
}

function mixPackedRgb(a, b, t) {
  const clampedT = clamp(t, 0, 1);
  const chan = (shift) => {
    const x = (a >>> shift) & 0xff;
    const y = (b >>> shift) & 0xff;
    return x + (y - x) * clampedT;
  };
  return packRgb(chan(16), chan(8), chan(0));
}

function parseCssColorRgba(value, fallbackRgb) {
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
        return { rgb: packRgb(r, g, b), alpha };
      }
    }
  }
  return fallback;
}

function overPackedRgb(fg, bg) {
  return mixPackedRgb(bg, fg.rgb, clamp(fg.alpha, 0, 1));
}

function neutralCanvasChrome(isDark, darkCanvasRgb, darkRulerRgb) {
  if (isDark) {
    const cv = darkCanvasRgb & 0xff;
    const rv = darkRulerRgb & 0xff;
    return {
      backdrop: packRgb(cv, cv, cv),
      paperBorder: packRgb(cv + 46, cv + 46, cv + 46),
      rulerBg: packRgb(rv, rv, rv),
      rulerBorder: packRgb(rv + 36, rv + 36, rv + 36),
      rulerMajor: packRgb(rv + 64, rv + 64, rv + 64),
      rulerMinor: packRgb(rv + 30, rv + 30, rv + 30),
      rulerText: packRgb(rv + 128, rv + 128, rv + 128),
    };
  }
  return {
    backdrop: 0xececef,
    paperBorder: 0xbcbcc6,
    rulerBg: 0xe5e5e9,
    rulerBorder: 0xbcbcc6,
    rulerMajor: 0x8e8e98,
    rulerMinor: 0xb8b8c2,
    rulerText: 0x52525c,
  };
}

function themeCanvasChrome(theme) {
  const dark = Boolean(theme.dark());
  const baseBg = dark ? 0x1e1f25 : 0xf7f7fa;
  const canvasSurface = overPackedRgb(
    parseCssColorRgba(theme.role("surface.canvas"), baseBg),
    baseBg,
  );
  const panel = overPackedRgb(
    parseCssColorRgba(theme.role("surface.panel"), dark ? 0x24262e : 0xefeff4),
    canvasSurface,
  );
  const accent = overPackedRgb(
    parseCssColorRgba(theme.role("accent"), dark ? 0xb6c4ff : 0x3b6ef5),
    panel,
  );
  const border = overPackedRgb(
    parseCssColorRgba(theme.role("control.border"), dark ? 0x444444 : 0xc8c8d2),
    panel,
  );
  const textPrimary = overPackedRgb(
    parseCssColorRgba(theme.role("text.primary"), dark ? 0xe3e1e9 : 0x1c1d22),
    panel,
  );
  const backdrop = mixPackedRgb(panel, accent, dark ? 0.06 : 0.05);
  const rulerBg = mixPackedRgb(panel, textPrimary, dark ? 0.12 : 0.07);
  const text = overPackedRgb(
    parseCssColorRgba(theme.role("text.secondary"), dark ? 0xc6c6d0 : 0x5c5d66),
    rulerBg,
  );
  const paperBorder = mixPackedRgb(border, text, 0.15);
  return {
    backdrop,
    paperBorder,
    rulerBg,
    rulerBorder: paperBorder,
    rulerMajor: mixPackedRgb(rulerBg, text, 0.55),
    rulerMinor: mixPackedRgb(rulerBg, paperBorder, 0.82),
    rulerText: text,
  };
}

function sameCanvasChrome(a, b) {
  return Boolean(a && b && a.backdrop === b.backdrop && a.paperBorder === b.paperBorder &&
    a.rulerBg === b.rulerBg && a.rulerBorder === b.rulerBorder &&
    a.rulerMajor === b.rulerMajor && a.rulerMinor === b.rulerMinor &&
    a.rulerText === b.rulerText);
}

const SVG_NS = "http://www.w3.org/2000/svg";

const WEBGL2_VERT_SRC = `#version 300 es
precision highp float;
const vec2 POS[3] = vec2[3](
  vec2(-1.0, -1.0),
  vec2( 3.0, -1.0),
  vec2(-1.0,  3.0)
);
void main() {
  gl_Position = vec4(POS[gl_VertexID], 0.0, 1.0);
}
`;

const WEBGL2_FRAG_SRC = `#version 300 es
precision highp float;

uniform vec2 u_viewSizePx;
uniform float u_dpr;
uniform float u_rulerSize;
uniform vec2 u_canvasSize;
uniform vec2 u_center;
uniform float u_zoom;
uniform vec2 u_rotSinCos;
uniform vec3 u_backdropColor;
uniform vec3 u_borderColor;
uniform float u_isDark;
uniform float u_showPixelGrid;
uniform float u_hasPixels;
uniform sampler2D u_tex;

out vec4 outColor;

void main() {
  // Logical viewport coordinates (top-left origin), subpixel-aligned with 2D overlayCanvas
  vec2 vp = vec2(gl_FragCoord.x, u_viewSizePx.y - gl_FragCoord.y) / u_dpr;

  // Ruler strip area (covered by overlayCanvas rulers)
  if (vp.x < u_rulerSize || vp.y < u_rulerSize) {
    outColor = vec4(u_backdropColor, 1.0);
    return;
  }

  // Inverse transform from viewport logical space to canvas pixel space:
  // Forward (2D canvas): v = center + R(+rot) * ((c - canvasSize * 0.5) * zoom)
  // Inverse:             c = R(-rot) * ((v - center) / zoom) + canvasSize * 0.5
  // Note: mirrorPreview is already baked into the Rust RGBA texture, so do NOT flip X here.
  vec2 d = vp - u_center;
  float s = u_rotSinCos.x;
  float c = u_rotSinCos.y;
  float invZ = 1.0 / u_zoom;
  vec2 cp = vec2(d.x * c + d.y * s, -d.x * s + d.y * c) * invZ + u_canvasSize * 0.5;

  vec3 col = u_backdropColor;

  // Two-layer lightweight paper elevation shadow
  float pad1 = 4.0 * invZ;
  float pad2 = 1.5 * invZ;
  float offY = 2.5 * invZ;
  if (
    cp.x >= -pad1 && cp.x <= u_canvasSize.x + pad1 &&
    cp.y >= -pad1 + offY && cp.y <= u_canvasSize.y + pad1 + offY
  ) {
    float a1 = u_isDark > 0.5 ? 0.22 : 0.06;
    col = mix(col, vec3(0.0), a1);
  }
  if (
    cp.x >= -pad2 && cp.x <= u_canvasSize.x + pad2 &&
    cp.y >= -pad2 + offY * 0.5 && cp.y <= u_canvasSize.y + pad2 + offY * 0.5
  ) {
    float a2 = u_isDark > 0.5 ? 0.34 : 0.10;
    col = mix(col, vec3(0.0), a2);
  }

  bool inside =
    cp.x >= 0.0 && cp.x <= u_canvasSize.x &&
    cp.y >= 0.0 && cp.y <= u_canvasSize.y;

  if (inside) {
    // O(1) checkerboard (#FFFFFF and #DCDCE0)
    float tile = max(4.0, ceil(12.0 / u_zoom));
    vec2 cell = floor(cp / tile);
    float parity = mod(cell.x + cell.y, 2.0);
    vec3 checker = mix(vec3(1.0), vec3(0.8627451, 0.8627451, 0.8784314), parity);

    if (u_hasPixels > 0.5) {
      vec2 uv = cp / u_canvasSize;
      vec4 tex = texture(u_tex, uv);
      // Straight RGBA composite over opaque checkerboard
      col = mix(checker, tex.rgb, tex.a);
    } else {
      col = checker;
    }

    // O(1) 1-physical-pixel grid when zoomed >= 4x
    if (u_showPixelGrid > 0.5 && u_zoom >= 4.0) {
      float lineW = invZ / u_dpr;
      vec2 f = fract(cp);
      bool onX = (cp.x >= 0.5 && cp.x <= u_canvasSize.x - 0.5) && (f.x < lineW);
      bool onY = (cp.y >= 0.5 && cp.y <= u_canvasSize.y - 0.5) && (f.y < lineW);
      if (onX || onY) {
        col = mix(col, vec3(0.5019608, 0.5019608, 0.5490196), 0.35);
      }
    }
  }

  // Crisp 1 logical pixel canvas border centered on the canvas boundary
  vec2 halfSize = u_canvasSize * 0.5;
  vec2 q = abs(cp - halfSize) - halfSize;
  float distToEdge = max(q.x, q.y);
  float borderHalf = 0.5 * invZ;
  if (abs(distToEdge) <= borderHalf && q.x <= borderHalf && q.y <= borderHalf) {
    col = u_borderColor;
  }

  outColor = vec4(col, 1.0);
}
`;

function compileGlShader(gl, type, source) {
  const shader = gl.createShader(type);
  if (!shader) return null;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    gl.deleteShader(shader);
    return null;
  }
  return shader;
}

function createGlProgram(gl, vertSrc, fragSrc) {
  const vs = compileGlShader(gl, gl.VERTEX_SHADER, vertSrc);
  const fs = compileGlShader(gl, gl.FRAGMENT_SHADER, fragSrc);
  if (!vs || !fs) {
    if (vs) gl.deleteShader(vs);
    if (fs) gl.deleteShader(fs);
    return null;
  }
  const prog = gl.createProgram();
  if (!prog) {
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    return null;
  }
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    gl.deleteProgram(prog);
    return null;
  }
  return prog;
}

function getBridge() {
  const b = globalThis.__misarinBridge;
  return b && typeof b === "object" ? b : null;
}

function isEditableElement(el, imeProxy) {
  if (!el || el === imeProxy) return false;
  const tag = el.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
  if (el.isContentEditable) return true;
  return false;
}

export function mount({ host, props, actions, theme, effect, onCleanup }) {
  host.style.width = "100%";
  host.style.height = "100%";
  host.style.position = "relative";
  host.style.overflow = "hidden";

  effect(() => {
    globalThis.__bernSetTooltipsEnabled?.(!!props.showTooltips());
  });

  const container = document.createElement("div");
  container.tabIndex = 0;
  container.style.cssText =
    "position:relative;width:100%;height:100%;overflow:hidden;touch-action:none;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;outline:none;";

  // Layer 1: Primary WebGL 2 canvas (falls back to 2D Canvas if WebGL 2 is unavailable)
  let glCanvas = document.createElement("canvas");
  glCanvas.style.cssText =
    "position:absolute;inset:0;width:100%;height:100%;display:block;touch-action:none;pointer-events:none;user-select:none;-webkit-user-select:none;";

  let gl = null;
  const glOptsBase = {
    alpha: false,
    antialias: false,
    depth: false,
    stencil: false,
    preserveDrawingBuffer: false,
    powerPreference: "high-performance",
  };
  try {
    gl = glCanvas.getContext("webgl2", { ...glOptsBase, desynchronized: true });
  } catch {
    gl = null;
  }
  if (!gl) {
    try {
      gl = glCanvas.getContext("webgl2", glOptsBase);
    } catch {
      gl = null;
    }
  }

  const glState = {
    program: null,
    vao: null,
    tex: null,
    texW: 0,
    texH: 0,
    texFilterMode: -1,
    mipmapsDirty: true,
    maxTexSize: 8192,
    lost: false,
    u: null,
  };

  function initWebGLResources() {
    if (!gl) return false;
    const program = createGlProgram(gl, WEBGL2_VERT_SRC, WEBGL2_FRAG_SRC);
    if (!program) return false;
    const vao = gl.createVertexArray();
    const tex = gl.createTexture();
    if (!vao || !tex) {
      if (vao) gl.deleteVertexArray(vao);
      if (tex) gl.deleteTexture(tex);
      gl.deleteProgram(program);
      return false;
    }

    glState.program = program;
    glState.vao = vao;
    glState.tex = tex;
    glState.texW = 0;
    glState.texH = 0;
    glState.texFilterMode = -1;
    glState.mipmapsDirty = true;
    glState.maxTexSize = Number(gl.getParameter(gl.MAX_TEXTURE_SIZE)) || 8192;
    glState.u = {
      viewSizePx: gl.getUniformLocation(program, "u_viewSizePx"),
      dpr: gl.getUniformLocation(program, "u_dpr"),
      rulerSize: gl.getUniformLocation(program, "u_rulerSize"),
      canvasSize: gl.getUniformLocation(program, "u_canvasSize"),
      center: gl.getUniformLocation(program, "u_center"),
      zoom: gl.getUniformLocation(program, "u_zoom"),
      rotSinCos: gl.getUniformLocation(program, "u_rotSinCos"),
      backdropColor: gl.getUniformLocation(program, "u_backdropColor"),
      borderColor: gl.getUniformLocation(program, "u_borderColor"),
      isDark: gl.getUniformLocation(program, "u_isDark"),
      showPixelGrid: gl.getUniformLocation(program, "u_showPixelGrid"),
      hasPixels: gl.getUniformLocation(program, "u_hasPixels"),
      tex: gl.getUniformLocation(program, "u_tex"),
    };

    gl.bindVertexArray(vao);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    // Seed 1x1 dummy pixel so texture unit 0 is always complete before first bridge frame
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA8,
      1,
      1,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      new Uint8Array(4)
    );
    glState.mipmapsDirty = true;
    gl.useProgram(program);
    gl.uniform1i(glState.u.tex, 0);
    glState.lost = false;
    return true;
  }

  let useWebGL2 = false;
  if (gl && initWebGLResources()) {
    useWebGL2 = true;
  } else {
    if (gl) {
      // Canvas already bound to WebGL2 context cannot switch to 2d; replace element for clean fallback
      gl = null;
      glCanvas = document.createElement("canvas");
      glCanvas.style.cssText =
        "position:absolute;inset:0;width:100%;height:100%;display:block;touch-action:none;pointer-events:none;user-select:none;-webkit-user-select:none;";
    }
    useWebGL2 = false;
  }

  container.dataset.renderer = useWebGL2 ? "webgl2" : "2d";

  let reportedRenderBackend = "";
  function reportRenderBackend(bridge) {
    if (!bridge || typeof bridge.setRenderBackend !== "function") return;
    const backend = useWebGL2 ? "WebGL 2" : "Canvas 2D";
    if (reportedRenderBackend === backend) return;
    bridge.setRenderBackend("Web", backend);
    reportedRenderBackend = backend;
  }
  reportRenderBackend(getBridge());

  // Layer 2: Lightweight on-demand 2D vector overlay & rulers canvas (used in WebGL 2 mode)
  let overlayCanvas = null;
  let overlayCtx = null;
  // Fallback 2D context & offscreen backing surface (used only when WebGL 2 is unavailable)
  let ctx2d = null;
  let offscreen = null;
  let offCtx = null;
  let offW = 0;
  let offH = 0;
  const mip2d = [];
  let checkerPattern = null;

  if (useWebGL2) {
    overlayCanvas = document.createElement("canvas");
    overlayCanvas.style.cssText =
      "position:absolute;inset:0;width:100%;height:100%;display:block;pointer-events:none;user-select:none;-webkit-user-select:none;";
    overlayCtx = overlayCanvas.getContext("2d", { alpha: true });
  } else {
    try {
      // Keep compositing local to the display canvas on the 2D fallback.
      // The source stays accelerated so downscaling can reuse its cached texture.
      ctx2d = glCanvas.getContext("2d", {
        alpha: false, desynchronized: true, willReadFrequently: true,
      });
    } catch {
      ctx2d = null;
    }
    if (!ctx2d) {
      ctx2d = glCanvas.getContext("2d", { alpha: false }) || glCanvas.getContext("2d");
    }
    offscreen = document.createElement("canvas");
    offCtx = offscreen.getContext("2d", { alpha: true });

    const checkerTile = document.createElement("canvas");
    checkerTile.width = 2;
    checkerTile.height = 2;
    const checkerTileCtx = checkerTile.getContext("2d");
    if (checkerTileCtx) {
      checkerTileCtx.fillStyle = "rgb(255, 255, 255)";
      checkerTileCtx.fillRect(0, 0, 2, 2);
      checkerTileCtx.fillStyle = "rgb(220, 220, 224)";
      checkerTileCtx.fillRect(0, 0, 1, 1);
      checkerTileCtx.fillRect(1, 1, 1, 1);
    }
    checkerPattern = ctx2d ? ctx2d.createPattern(checkerTile, "repeat") : null;
  }

  // Layer 3: Independent GPU-composited cursor & ruler hover hairlines (zero rAF / zero 2D redraw)
  const cursorLayer = document.createElement("div");
  cursorLayer.style.cssText =
    "position:absolute;inset:0;pointer-events:none;overflow:hidden;user-select:none;-webkit-user-select:none;";

  const rulerTopLine = document.createElement("div");
  rulerTopLine.style.cssText = `position:absolute;left:0;top:0;width:1px;height:${RULER_SIZE}px;pointer-events:none;will-change:transform;display:none;background-color:rgba(255,255,255,0.94);`;

  const rulerLeftLine = document.createElement("div");
  rulerLeftLine.style.cssText = `position:absolute;left:0;top:0;width:${RULER_SIZE}px;height:1px;pointer-events:none;will-change:transform;display:none;background-color:rgba(255,255,255,0.94);`;

  const cursorClip = document.createElement("div");
  cursorClip.style.cssText = `position:absolute;left:${RULER_SIZE}px;top:${RULER_SIZE}px;right:0;bottom:0;pointer-events:none;overflow:hidden;`;

  const cursorSvg = document.createElementNS(SVG_NS, "svg");
  cursorSvg.setAttribute("width", "28");
  cursorSvg.setAttribute("height", "28");
  cursorSvg.setAttribute("viewBox", "-14 -14 28 28");
  cursorSvg.setAttribute("shape-rendering", "geometricPrecision");
  cursorSvg.style.cssText =
    "position:absolute;left:0;top:0;pointer-events:none;will-change:transform;display:none;overflow:visible;";

  const brushGroup = document.createElementNS(SVG_NS, "g");
  const brushOuterCircle = document.createElementNS(SVG_NS, "circle");
  brushOuterCircle.setAttribute("cx", "0");
  brushOuterCircle.setAttribute("cy", "0");
  brushOuterCircle.setAttribute("r", "5");
  brushOuterCircle.setAttribute("fill", "none");
  brushOuterCircle.setAttribute("stroke", "#ffffff");
  brushOuterCircle.setAttribute("stroke-width", "1");
  const brushMidCircle = document.createElementNS(SVG_NS, "circle");
  brushMidCircle.setAttribute("cx", "0");
  brushMidCircle.setAttribute("cy", "0");
  brushMidCircle.setAttribute("r", "4");
  brushMidCircle.setAttribute("fill", "none");
  brushMidCircle.setAttribute("stroke", "#000000");
  brushMidCircle.setAttribute("stroke-width", "1");
  const brushInnerCircle = document.createElementNS(SVG_NS, "circle");
  brushInnerCircle.setAttribute("cx", "0");
  brushInnerCircle.setAttribute("cy", "0");
  brushInnerCircle.setAttribute("r", "3");
  brushInnerCircle.setAttribute("fill", "none");
  brushInnerCircle.setAttribute("stroke", "#ffffff");
  brushInnerCircle.setAttribute("stroke-width", "1");
  const brushCenterDot = document.createElementNS(SVG_NS, "rect");
  brushCenterDot.setAttribute("x", "-0.5");
  brushCenterDot.setAttribute("y", "-0.5");
  brushCenterDot.setAttribute("width", "1");
  brushCenterDot.setAttribute("height", "1");
  brushCenterDot.setAttribute("fill", "#ffffff");
  brushCenterDot.style.display = "none";
  brushGroup.append(brushOuterCircle, brushMidCircle, brushInnerCircle, brushCenterDot);

  const crosshairGroup = document.createElementNS(SVG_NS, "g");
  crosshairGroup.style.display = "none";
  const crosshairOuter = document.createElementNS(SVG_NS, "path");
  crosshairOuter.setAttribute("d", "M-10 0H-3M3 0H10M0 -10V-3M0 3V10");
  crosshairOuter.setAttribute("fill", "none");
  crosshairOuter.setAttribute("stroke", "rgba(0, 0, 0, 0.78)");
  crosshairOuter.setAttribute("stroke-width", "2.5");
  const crosshairInner = document.createElementNS(SVG_NS, "path");
  crosshairInner.setAttribute("d", "M-10 0H-3M3 0H10M0 -10V-3M0 3V10");
  crosshairInner.setAttribute("fill", "none");
  crosshairInner.setAttribute("stroke", "rgba(255, 255, 255, 0.96)");
  crosshairInner.setAttribute("stroke-width", "1.1");
  const crosshairDot = document.createElementNS(SVG_NS, "circle");
  crosshairDot.setAttribute("cx", "0");
  crosshairDot.setAttribute("cy", "0");
  crosshairDot.setAttribute("r", "1.25");
  crosshairDot.setAttribute("fill", "rgba(255, 255, 255, 0.96)");
  crosshairGroup.append(crosshairOuter, crosshairInner, crosshairDot);

  cursorSvg.append(brushGroup, crosshairGroup);
  cursorClip.append(cursorSvg);
  cursorLayer.append(cursorClip, rulerTopLine, rulerLeftLine);

  const compositorCache = {
    rulerOffset: RULER_SIZE,
    isDark: true,
    topVisible: false,
    topX: -99999,
    leftVisible: false,
    leftY: -99999,
    cursorVisible: false,
    cursorMode: "",
    brushRad: -1,
    half: 14,
    cursorTx: -99999,
    cursorTy: -99999,
  };

  const imeProxy = document.createElement("textarea");
  imeProxy.setAttribute("autocapitalize", "off");
  imeProxy.setAttribute("autocomplete", "off");
  imeProxy.setAttribute("autocorrect", "off");
  imeProxy.setAttribute("spellcheck", "false");
  imeProxy.setAttribute("data-misarin-ime-proxy", "idle");
  imeProxy.readOnly = true;
  imeProxy.tabIndex = -1;
  imeProxy.style.cssText =
    "position:absolute;left:0;top:0;width:1px;height:1px;opacity:0;pointer-events:none;border:0;padding:0;margin:0;resize:none;overflow:hidden;background:transparent;color:transparent;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;";

  if (overlayCanvas) {
    container.append(glCanvas, overlayCanvas, cursorLayer, imeProxy);
  } else {
    container.append(glCanvas, cursorLayer, imeProxy);
  }

  // Offscreen cached ruler strips so 120Hz sketching incurs 0 fillText() calls per frame
  const topRulerCanvas = document.createElement("canvas");
  const topRulerCtx = topRulerCanvas.getContext("2d", { alpha: false });
  const leftRulerCanvas = document.createElement("canvas");
  const leftRulerCtx = leftRulerCanvas.getContext("2d", { alpha: false });
  let rulerCacheKey = "";

  // Cached container client rect to avoid synchronous layout reflow in high-frequency pointermove
  const cachedRect = { left: 0, top: 0, width: 0, height: 0, valid: false };

  const startedAt = performance.now();
  const state = {
    viewW: 0,
    viewH: 0,
    dpr: Math.min(Math.max(window.devicePixelRatio || 1, 1), 4),

    canvasW: 1024,
    canvasH: 1024,
    zoom: 1.0,
    panX: 0.0,
    panY: 0.0,
    rotationDeg: 0.0,
    showRulers: true,
    showPixelGrid: false,
    propShowPixelGrid: false,
    canvasFilterMode: 0,
    mirrorPreview: false,
    blackWhitePreview: false,
    hasActiveOverlay: false,
    isSpraying: false,
    touchDrawingEnabled: true,
    stylusPressureEnabled: true,
    blockUiTouchWhileDrawing: true,
    penHoverActive: false,
    uiTouchGuardCooldownUntil: 0,
    blockedTouchPointerIds: new Set(),
    blockedTouchIds: new Set(),
    suppressSyntheticClickUntil: 0,
    isDark: true,
    darkCanvasBgRgb: 0x282828,
    darkRulerBgRgb: 0x323232,
    systemDynamicColor: false,
    dynamicChrome: null,
    effectInitialized: false,
    lastDarkBrightness: null,

    lastBridgeRev: -1,
    lastViewportRev: -1,
    lastOverlayRev: -1,
    lastPixelRev: -1,
    lastPixelsMirror: false,
    lastPixelsBw: false,
    lastOverlayPixelGrid: false,
    hasPixels: false,
    lastPropRev: -1,
    lastPropZoom: -1,
    lastPropRot: -9999,
    lastAutoFitW: 0,
    lastAutoFitH: 0,
    lastReportedViewportW: -1,
    lastReportedViewportH: -1,
    lastReportedViewportR: -1,

    overlay: null,
    marchingPhase: 0,
    needsSync: true,
    needsGlDraw: true,
    needsOverlayDraw: true,
    destroyed: false,

    hoverViewPos: null,
    hoverCanvasPos: null,
    spacePressed: false,
    modifiers: 0,

    activePointerId: null,
    activePointerButton: 0,
    activePointerType: "mouse",
    activeStylusDev: DEVICE_MOUSE,
    lastPenPressure: null,
    lastContactCanvasPos: null,
    lastContactDev: DEVICE_MOUSE,
    activeDrawing: false,
    viewPanning: false,
    viewRotating: false,
    lastDragX: 0,
    lastDragY: 0,
    rotateLastAngle: null,
    lastCursorCss: "",
    modalOpen: false,

    // Multi-touch gesture tracking
    activeTouches: new Map(),
    pinchActive: false,
    pinchInitCx: 0,
    pinchInitCy: 0,
    pinchInitDist: 0,
    pinchInitAngle: 0,
    pinchPrevCx: 0,
    pinchPrevCy: 0,
    pinchPrevDist: 0,
    pinchPrevAngle: 0,
    touchMultiActive: false,
    touchMultiStartTime: 0,
    touchMultiMaxTravel: 0,
    touchMultiCancelled: false,
    touchMultiTapEligible: false,
    touchMultiTransformLocked: false,
    touchMultiEverReleasedFinger: false,
    lastMultiTouchTransformEndMs: -1e9,
    maxTouchCount: 0,

    // Single-finger double-tap undo tracking
    singleTouchTrack: null,
    lastSingleTouchTap: null,

    // Text editing & IME state
    caretVisible: true,
    caretBlinkAt: performance.now(),
    lastTextSessionActive: false,
    lastTextSessionSeq: 0,
    lastTextCaretRev: 0,
    imeComposing: false,
    textMultiClickActive: false,

    // Wheel end-flush & post-stroke thumbnail debounce timers
    wheelFlushTimer: 0,
    thumbFlushTimer: 0,
    resizeRafId: 0,

    lastFrameTime: performance.now(),
  };

  function nowMs() {
    return performance.now() - startedAt;
  }

  function rulerSize() {
    return state.showRulers ? RULER_SIZE : 0;
  }

  function viewportPaintCenter() {
    const r = rulerSize();
    const paintW = Math.max(1, state.viewW - r);
    const paintH = Math.max(1, state.viewH - r);
    return [r + paintW * 0.5, r + paintH * 0.5];
  }

  function viewToCanvas(vx, vy) {
    const r = rulerSize();
    const paintW = Math.max(1, state.viewW - r);
    const paintH = Math.max(1, state.viewH - r);
    const cx = r + paintW * 0.5 + state.panX;
    const cy = r + paintH * 0.5 + state.panY;
    const dx = vx - cx;
    const dy = vy - cy;
    const rad = (-state.rotationDeg * Math.PI) / 180;
    const sinR = Math.sin(rad);
    const cosR = Math.cos(rad);
    const invZ = 1 / Math.max(0.05, state.zoom);
    const rx = (dx * cosR - dy * sinR) * invZ;
    const ry = (dx * sinR + dy * cosR) * invZ;
    let x = rx + state.canvasW * 0.5;
    const y = ry + state.canvasH * 0.5;
    if (state.mirrorPreview) {
      x = state.canvasW - x;
    }
    return [x, y];
  }

  function canvasToView(px, py) {
    const r = rulerSize();
    const paintW = Math.max(1, state.viewW - r);
    const paintH = Math.max(1, state.viewH - r);
    const lx = state.mirrorPreview ? state.canvasW - px : px;
    const ox = (lx - state.canvasW * 0.5) * state.zoom;
    const oy = (py - state.canvasH * 0.5) * state.zoom;
    const rad = (state.rotationDeg * Math.PI) / 180;
    const sinR = Math.sin(rad);
    const cosR = Math.cos(rad);
    const vx = r + paintW * 0.5 + state.panX + (ox * cosR - oy * sinR);
    const vy = r + paintH * 0.5 + state.panY + (ox * sinR + oy * cosR);
    return [vx, vy];
  }

  function activeTool() {
    return state.overlay?.active_tool || "pen";
  }

  function isTextEditing(bridge) {
    return Boolean(bridge && typeof bridge.textIsEditing === "function" && bridge.textIsEditing());
  }

  function eventModifiers(e, bridge) {
    let m = 0;
    if (e.shiftKey) m |= MOD_SHIFT;
    if (e.altKey) m |= MOD_ALT;
    if (/Mac|iPhone|iPad|iPod/.test(navigator.platform)) m |= MOD_APPLE_HOST;
    if (e.ctrlKey) m |= MOD_CTRL;
    if (e.metaKey) m |= MOD_META;
    if (state.spacePressed && !isTextEditing(bridge)) m |= MOD_SPACE;
    return m;
  }

  function refreshCanvasRect() {
    const r = container.getBoundingClientRect();
    cachedRect.left = r.left;
    cachedRect.top = r.top;
    cachedRect.width = r.width;
    cachedRect.height = r.height;
    cachedRect.valid = r.width > 0 && r.height > 0;
  }

  function localPoint(e) {
    if (!cachedRect.valid) {
      refreshCanvasRect();
    }
    return [e.clientX - cachedRect.left, e.clientY - cachedRect.top];
  }

  function cancelThumbnailFlush() {
    if (state.thumbFlushTimer) {
      clearTimeout(state.thumbFlushTimer);
      state.thumbFlushTimer = 0;
    }
  }

  function scheduleThumbnailFlush() {
    cancelThumbnailFlush();
    if (state.destroyed) return;
    state.thumbFlushTimer = setTimeout(() => {
      state.thumbFlushTimer = 0;
      if (state.destroyed || state.activeDrawing) return;
      const b = getBridge();
      if (b && typeof b.flushThumbnails === "function") {
        b.flushThumbnails();
      }
    }, 120);
  }

  function ensureSurfaceSize(w, h) {
    if (useWebGL2) {
      if (!gl || glState.lost || !glState.tex) return false;
      if (w <= 0 || h <= 0 || w > glState.maxTexSize || h > glState.maxTexSize) return false;
      if (glState.texW === w && glState.texH === h) return false;
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, glState.tex);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
      gl.texImage2D(
        gl.TEXTURE_2D,
        0,
        gl.RGBA8,
        w,
        h,
        0,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        null
      );
      glState.texW = w;
      glState.texH = h;
      glState.mipmapsDirty = true;
      return true;
    }
    if (!offscreen || !offCtx) return false;
    if (offW === w && offH === h) return false;
    offscreen.width = w;
    offscreen.height = h;
    offW = w;
    offH = h;
    mip2d.length = 0;
    return true;
  }

  // Match every source pair to one pixel. Keep an unpaired edge pixel
  // intact instead of changing the sample phase across the whole image.
  function halve2D(ctx, source, x, y, right, bottom) {
    const w = source.width;
    const h = source.height;
    const midX = Math.min(w >> 1, right);
    const midY = Math.min(h >> 1, bottom);
    const dw = midX - x;
    const dh = midY - y;
    ctx.clearRect(x, y, right - x, bottom - y);
    if (dw && dh) {
      ctx.drawImage(source, x * 2, y * 2, dw * 2, dh * 2, x, y, dw, dh);
    }
    if (right > midX && dh) {
      ctx.drawImage(source, w - 1, y * 2, 1, dh * 2, midX, y, 1, dh);
    }
    if (bottom > midY && dw) {
      ctx.drawImage(source, x * 2, h - 1, dw * 2, 1, x, midY, dw, 1);
    }
    if (right > midX && bottom > midY) {
      ctx.drawImage(source, w - 1, h - 1, 1, 1, midX, midY, 1, 1);
    }
  }

  // Canvas 2D can sample just four source pixels at any zoom. Prefilter
  // one octave at a time so a thin stroke cannot fall between samples.
  // The canonical RGBA surface stays at document resolution.
  function reducedSurface2D(scale) {
    let source = offscreen;
    let level = 0;
    while (scale < Math.SQRT1_2 && (source.width > 1 || source.height > 1)) {
      let dest = mip2d[level];
      if (!dest) {
        const canvas = document.createElement("canvas");
        canvas.width = Math.ceil(source.width / 2);
        canvas.height = Math.ceil(source.height / 2);
        // Keep the reduced images on the same compositing path as
        // the 2D display, even across repeated reads of a partial image.
        const ctx = canvas.getContext("2d", { alpha: true, willReadFrequently: true });
        if (!ctx) break;
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = "low";
        dest = { canvas, ctx };
        halve2D(ctx, source, 0, 0, canvas.width, canvas.height);
        mip2d.push(dest);
      }
      source = dest.canvas;
      level++;
      scale *= 2;
    }
    mip2d.length = level;
    return source;
  }

  function updateReduced2D(x, y, right, bottom) {
    let source = offscreen;
    for (const { canvas, ctx } of mip2d) {
      x = Math.floor(x / 2);
      y = Math.floor(y / 2);
      right = Math.ceil(right / 2);
      bottom = Math.ceil(bottom / 2);
      halve2D(ctx, source, x, y, right, bottom);
      source = canvas;
    }
  }

  function uploadDirtyRect(dx, dy, rw, rh, bytes) {
    const expected = rw * rh * 4;
    if (!bytes || expected <= 0 || bytes.byteLength !== expected) return false;

    if (useWebGL2) {
      if (!gl || glState.lost || !glState.tex) return false;
      if (dx < 0 || dy < 0 || dx + rw > glState.texW || dy + rh > glState.texH) return false;
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, glState.tex);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
      try {
        const src = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength);
        gl.texSubImage2D(
          gl.TEXTURE_2D,
          0,
          dx,
          dy,
          rw,
          rh,
          gl.RGBA,
          gl.UNSIGNED_BYTE,
          src
        );
      } catch {
        const copy = new Uint8Array(bytes);
        gl.texSubImage2D(
          gl.TEXTURE_2D,
          0,
          dx,
          dy,
          rw,
          rh,
          gl.RGBA,
          gl.UNSIGNED_BYTE,
          copy
        );
      }
      glState.mipmapsDirty = true;
      return true;
    }

    if (!offCtx) return false;
    let imgData;
    try {
      const clamped = new Uint8ClampedArray(
        bytes.buffer,
        bytes.byteOffset,
        bytes.byteLength
      );
      imgData = new ImageData(clamped, rw, rh);
    } catch {
      imgData = offCtx.createImageData(rw, rh);
      imgData.data.set(bytes);
    }
    offCtx.putImageData(imgData, dx, dy);
    updateReduced2D(dx, dy, dx + rw, dy + rh);
    return true;
  }

  function updateCompositorCursorAndHairlines() {
    const r = rulerSize();
    if (r !== compositorCache.rulerOffset) {
      compositorCache.rulerOffset = r;
      const px = `${r}px`;
      cursorClip.style.left = px;
      cursorClip.style.top = px;
      compositorCache.cursorTx = -99999;
      compositorCache.cursorTy = -99999;
    }

    if (state.isDark !== compositorCache.isDark) {
      compositorCache.isDark = state.isDark;
      const col = state.isDark
        ? "rgba(255, 255, 255, 0.94)"
        : "rgba(17, 17, 21, 0.92)";
      rulerTopLine.style.backgroundColor = col;
      rulerLeftLine.style.backgroundColor = col;
    }

    const ov = state.overlay;
    let pos = state.hoverViewPos;
    if (!pos && ov?.cursor?.visible) {
      pos = canvasToView(ov.cursor.x, ov.cursor.y);
    }

    const showRulers =
      state.showRulers && state.viewW > RULER_SIZE && state.viewH > RULER_SIZE;

    const showTop = Boolean(showRulers && pos && pos[0] >= RULER_SIZE && pos[0] <= state.viewW);
    if (showTop) {
      const ix = Math.round(pos[0]);
      if (!compositorCache.topVisible) {
        rulerTopLine.style.display = "block";
        compositorCache.topVisible = true;
      }
      if (ix !== compositorCache.topX) {
        rulerTopLine.style.transform = `translate3d(${ix}px, 0, 0)`;
        compositorCache.topX = ix;
      }
    } else if (compositorCache.topVisible) {
      rulerTopLine.style.display = "none";
      compositorCache.topVisible = false;
    }

    const showLeft = Boolean(showRulers && pos && pos[1] >= RULER_SIZE && pos[1] <= state.viewH);
    if (showLeft) {
      const iy = Math.round(pos[1]);
      if (!compositorCache.leftVisible) {
        rulerLeftLine.style.display = "block";
        compositorCache.leftVisible = true;
      }
      if (iy !== compositorCache.leftY) {
        rulerLeftLine.style.transform = `translate3d(0, ${iy}px, 0)`;
        compositorCache.leftY = iy;
      }
    } else if (compositorCache.leftVisible) {
      rulerLeftLine.style.display = "none";
      compositorCache.leftVisible = false;
    }

    if (ov?.cursor?.resizing) pos = canvasToView(ov.cursor.x, ov.cursor.y);
    let cursorMode = "none";
    let brushRad = 0;
    if (
      ov &&
      pos &&
      !state.modalOpen &&
      !state.viewPanning &&
      !state.viewRotating &&
      !state.spacePressed &&
      !ov.text_preview?.active
    ) {
      const kind = ov.cursor_kind || ov.cursor?.kind || "brush";
      if (kind === "brush") {
        const bridge = getBridge();
        const liveDiam =
          bridge && typeof bridge.liveBrushCursorDiameter === "function"
            ? Number(bridge.liveBrushCursorDiameter())
            : 0;
        const rawDiam =
          Number.isFinite(liveDiam) && liveDiam > 0
            ? liveDiam
            : Number(ov.cursor?.diameter);
        const z = Math.max(0.05, state.zoom);
        const screenDiam = Number.isFinite(rawDiam) && rawDiam > 0 ? rawDiam * z : 1;
        const rad = Math.max(0.5, screenDiam * 0.5);
        if (rad <= 2048) {
          cursorMode = "brush";
          brushRad = Math.round(rad * 4) / 4;
        }
      } else if (
        kind === "crosshair" ||
        kind === "eyedropper" ||
        kind === "bucket" ||
        kind === "wand"
      ) {
        cursorMode = "crosshair";
      }
    }

    if (cursorMode === "none") {
      if (compositorCache.cursorVisible) {
        cursorSvg.style.display = "none";
        compositorCache.cursorVisible = false;
      }
      return;
    }

    if (
      cursorMode !== compositorCache.cursorMode ||
      (cursorMode === "brush" && brushRad !== compositorCache.brushRad)
    ) {
      if (cursorMode === "brush") {
        const outerRad = brushRad + 1;
        const innerRad = Math.max(brushRad - 1, 0);
        const half = Math.ceil(outerRad + 2);
        const size = half * 2;
        cursorSvg.setAttribute("width", String(size));
        cursorSvg.setAttribute("height", String(size));
        cursorSvg.setAttribute("viewBox", `${-half} ${-half} ${size} ${size}`);
        brushOuterCircle.setAttribute("r", String(outerRad));
        brushMidCircle.setAttribute("r", String(brushRad));
        if (innerRad > 0) {
          brushInnerCircle.setAttribute("r", String(innerRad));
          brushInnerCircle.style.display = "";
          brushCenterDot.style.display = "none";
        } else {
          brushInnerCircle.style.display = "none";
          brushCenterDot.style.display = "";
        }
        brushGroup.style.display = "";
        crosshairGroup.style.display = "none";
        compositorCache.half = half;
      } else {
        const half = 14;
        cursorSvg.setAttribute("width", "28");
        cursorSvg.setAttribute("height", "28");
        cursorSvg.setAttribute("viewBox", "-14 -14 28 28");
        brushGroup.style.display = "none";
        crosshairGroup.style.display = "";
        compositorCache.half = half;
      }
      compositorCache.cursorMode = cursorMode;
      compositorCache.brushRad = brushRad;
      compositorCache.cursorTx = -99999;
      compositorCache.cursorTy = -99999;
    }

    if (!compositorCache.cursorVisible) {
      cursorSvg.style.display = "block";
      compositorCache.cursorVisible = true;
    }

    const tx = pos[0] - r - compositorCache.half;
    const ty = pos[1] - r - compositorCache.half;
    if (
      Math.abs(tx - compositorCache.cursorTx) > 0.01 ||
      Math.abs(ty - compositorCache.cursorTy) > 0.01
    ) {
      cursorSvg.style.transform = `translate3d(${tx.toFixed(2)}px, ${ty.toFixed(2)}px, 0)`;
      compositorCache.cursorTx = tx;
      compositorCache.cursorTy = ty;
    }
  }

  function isHoveringActiveTextBounds() {
    if (!state.hoverCanvasPos) return false;
    const tp = state.overlay?.text_preview;
    if (!tp || !tp.active || !Array.isArray(tp.bounds) || tp.bounds.length < 4) return false;
    const [cx, cy] = state.hoverCanvasPos;
    const minX = Math.min(tp.bounds[0], tp.bounds[2]);
    const maxX = Math.max(tp.bounds[0], tp.bounds[2]);
    const minY = Math.min(tp.bounds[1], tp.bounds[3]);
    const maxY = Math.max(tp.bounds[1], tp.bounds[3]);
    return cx >= minX && cx <= maxX && cy >= minY && cy <= maxY;
  }

  function hoverPosInPaintArea(vx, vy) {
    const r = rulerSize();
    const withinRight = state.viewW > 0 ? vx < state.viewW : true;
    const withinBottom = state.viewH > 0 ? vy < state.viewH : true;
    return vx >= r && vy >= r && withinRight && withinBottom ? [vx, vy] : null;
  }

  function syncCursorStyle(bridge) {
    let next = "default";
    if (state.modalOpen) {
      next = "default";
    } else if (state.viewPanning || state.viewRotating) {
      next = "grabbing";
    } else if (state.spacePressed && !isTextEditing(bridge)) {
      next = "grab";
    } else if (state.overlay?.text_preview?.active) {
      const tp = state.overlay.text_preview;
      switch (tp.hover_cursor) {
        case "move":
        case "rotate":
          next = state.activeDrawing ? "grabbing" : "grab";
          break;
        case "resize_ew":
          next = "ew-resize";
          break;
        case "resize_ns":
          next = "ns-resize";
          break;
        case "resize_nwse":
          next = "nwse-resize";
          break;
        case "resize_nesw":
          next = "nesw-resize";
          break;
        case "crosshair":
          next = "crosshair";
          break;
        default:
          next = tp.vertical ? "vertical-text" : "text";
          break;
      }
    } else {
      const kind = state.overlay?.cursor_kind || state.overlay?.cursor?.kind || "brush";
      switch (kind) {
        case "resize_ew":
        case "resize_ns":
        case "resize_nwse":
        case "resize_nesw":
          next = kind.slice(7) + "-resize";
          break;
        case "hand":
        case "rotate":
          next = state.activeDrawing ? "grabbing" : "grab";
          break;
        case "text":
          next = isHoveringActiveTextBounds()
            ? state.activeDrawing
              ? "grabbing"
              : "grab"
            : "text";
          break;
        case "brush":
        case "crosshair":
        case "eyedropper":
        case "bucket":
        case "wand": {
          const onCanvas =
            state.hoverViewPos !== null ||
            state.activeDrawing ||
            Boolean(state.overlay?.cursor?.resizing);
          next = onCanvas ? "none" : "default";
          break;
        }
        default:
          next = "default";
          break;
      }
    }
    if (next !== state.lastCursorCss) {
      state.lastCursorCss = next;
      container.style.cursor = next;
    }
  }

  function resetCaretBlink() {
    state.caretVisible = true;
    state.caretBlinkAt = performance.now();
  }

  function updateImeProxyPosition() {
    const tp = state.overlay?.text_preview;
    if (!tp || !tp.active || state.viewW <= 1 || state.viewH <= 1) return;
    let vx = rulerSize() + 16;
    let vy = rulerSize() + 16;
    if (Array.isArray(tp.caret) && tp.caret.length >= 2) {
      const p0 = canvasToView(tp.caret[0][0], tp.caret[0][1]);
      const p1 = canvasToView(tp.caret[1][0], tp.caret[1][1]);
      vx = clamp(Math.min(p0[0], p1[0]), rulerSize(), state.viewW - 4);
      vy = clamp(Math.max(p0[1], p1[1]), rulerSize(), state.viewH - 4);
    }
    imeProxy.style.left = `${Math.round(vx)}px`;
    imeProxy.style.top = `${Math.round(vy)}px`;
  }

  function syncTextEditingState(bridge) {
    const tp = state.overlay?.text_preview;
    const editing = isTextEditing(bridge);
    const active = editing && Boolean(tp && tp.active);
    let dirty = false;

    if (active) {
      const seq = Number(tp.session_seq || 0);
      const caretRev = Number(tp.caret_rev || 0);
      const hasSel = Boolean(tp.has_selection);
      const hasPreedit = Boolean(tp.has_preedit);
      const newlyActivated =
        !state.lastTextSessionActive || (seq !== 0 && seq !== state.lastTextSessionSeq);

      if (newlyActivated) {
        state.spacePressed = false;
        state.viewPanning = false;
        state.lastTextSessionActive = true;
        state.lastTextSessionSeq = seq;
        state.lastTextCaretRev = caretRev;
        resetCaretBlink();
        updateImeProxyPosition();
        imeProxy.setAttribute("data-misarin-ime-proxy", "editing");
        imeProxy.readOnly = false;
        if (document.activeElement !== imeProxy) {
          imeProxy.focus({ preventScroll: true });
        }
        dirty = true;
      } else if (caretRev !== state.lastTextCaretRev) {
        state.lastTextCaretRev = caretRev;
        if (!state.caretVisible) dirty = true;
        resetCaretBlink();
        updateImeProxyPosition();
      } else if (hasSel && !hasPreedit) {
        if (!state.caretVisible) {
          state.caretVisible = true;
          dirty = true;
        }
        state.caretBlinkAt = performance.now();
      } else if (performance.now() - state.caretBlinkAt >= CARET_BLINK_MS) {
        state.caretVisible = !state.caretVisible;
        state.caretBlinkAt = performance.now();
        dirty = true;
      }
      updateImeProxyPosition();
    } else if (state.lastTextSessionActive) {
      state.lastTextSessionActive = false;
      state.lastTextSessionSeq = 0;
      state.lastTextCaretRev = 0;
      state.imeComposing = false;
      imeProxy.value = "";
      imeProxy.setAttribute("data-misarin-ime-proxy", "idle");
      imeProxy.readOnly = true;
      if (document.activeElement === imeProxy) {
        container.focus({ preventScroll: true });
      }
      if (!state.caretVisible) {
        state.caretVisible = true;
        dirty = true;
      }
    }
    return dirty;
  }

  function pullViewport(bridge) {
    if (!bridge || typeof bridge.readViewport !== "function") return false;
    const vp = bridge.readViewport();
    if (!vp || vp.length < 12) return false;

    const zoom = Number.isFinite(vp[0]) ? Math.max(0.05, vp[0]) : state.zoom;
    const panX = Number.isFinite(vp[1]) ? vp[1] : state.panX;
    const panY = Number.isFinite(vp[2]) ? vp[2] : state.panY;
    const rotDeg = Number.isFinite(vp[3]) ? vp[3] : state.rotationDeg;
    let cw = Math.round(vp[4]);
    let ch = Math.round(vp[5]);
    if ((cw <= 0 || ch <= 0) && typeof bridge.canvasDimensions === "function") {
      const dims = bridge.canvasDimensions();
      if (dims && dims.length >= 2 && dims[0] > 0 && dims[1] > 0) {
        cw = dims[0];
        ch = dims[1];
      }
    }
    const flags = vp[6] | 0;
    const vpRev = vp[7];
    const ovRev = vp[8];
    const pixRev = vp[9];
    const darkCanvasRgb = (vp[10] >>> 0) || 0x282828;
    const darkRulerRgb = (vp[11] >>> 0) || 0x323232;

    const showRulers = (flags & FLAG_SHOW_RULERS) !== 0;
    const showPixelGrid = (flags & FLAG_SHOW_PIXEL_GRID) !== 0;
    const mirrorPreview = (flags & FLAG_MIRROR_PREVIEW) !== 0;
    const blackWhitePreview = (flags & FLAG_BLACK_WHITE_PREVIEW) !== 0;
    const hasActiveOverlay = (flags & FLAG_HAS_ACTIVE_OVERLAY) !== 0;
    const isSpraying = (flags & FLAG_IS_SPRAYING) !== 0;

    const viewportTransformChanged =
      vpRev !== state.lastViewportRev ||
      Math.abs(zoom - state.zoom) > 1e-9 ||
      Math.abs(panX - state.panX) > 1e-9 ||
      Math.abs(panY - state.panY) > 1e-9 ||
      Math.abs(rotDeg - state.rotationDeg) > 1e-9 ||
      showRulers !== state.showRulers ||
      mirrorPreview !== state.mirrorPreview ||
      (cw > 0 && cw !== state.canvasW) ||
      (ch > 0 && ch !== state.canvasH);

    let glChanged =
      viewportTransformChanged ||
      showPixelGrid !== state.showPixelGrid ||
      blackWhitePreview !== state.blackWhitePreview ||
      darkCanvasRgb !== state.darkCanvasBgRgb;

    let overlayChanged =
      viewportTransformChanged ||
      darkRulerRgb !== state.darkRulerBgRgb;

    state.zoom = zoom;
    state.panX = panX;
    state.panY = panY;
    state.rotationDeg = rotDeg;
    if (cw > 0 && ch > 0) {
      state.canvasW = cw;
      state.canvasH = ch;
    }
    state.showRulers = showRulers;
    reportViewportSizeIfNeeded(bridge);
    state.showPixelGrid = showPixelGrid;
    state.mirrorPreview = mirrorPreview;
    state.blackWhitePreview = blackWhitePreview;
    state.hasActiveOverlay = hasActiveOverlay;
    state.isSpraying = isSpraying;
    state.darkCanvasBgRgb = darkCanvasRgb;
    state.darkRulerBgRgb = darkRulerRgb;
    state.lastViewportRev = vpRev;
    if (typeof bridge.revision === "function") {
      state.lastBridgeRev = bridge.revision();
    }
    state.needsSync = false;

    // Pull composited RGBA pixels only when pixel_rev, dimensions, or view proof flags change.
    // Prefer localized dirty-rect upload (typically 4–64 KB) directly to WebGL2 VRAM via texSubImage2D.
    const canUploadPixels = useWebGL2
      ? Boolean(gl && !glState.lost && glState.tex)
      : Boolean(offCtx);
    const surfW = useWebGL2 ? glState.texW : offW;
    const surfH = useWebGL2 ? glState.texH : offH;
    const needFull =
      !state.hasPixels ||
      state.canvasW !== surfW ||
      state.canvasH !== surfH ||
      mirrorPreview !== state.lastPixelsMirror ||
      blackWhitePreview !== state.lastPixelsBw;
    const needPixels = needFull || pixRev !== state.lastPixelRev;

    if (needPixels && canUploadPixels) {
      if (
        typeof bridge.pullDirtyRgbaMeta === "function" &&
        typeof bridge.dirtyRgbaBytes === "function"
      ) {
        if (needFull && typeof bridge.invalidatePresent === "function") {
          bridge.invalidatePresent();
        }
        let meta = bridge.pullDirtyRgbaMeta(needFull);
        if (meta && meta.length >= 9) {
          let status = meta[0] | 0;
          const cwMeta = meta[1] | 0;
          const chMeta = meta[2] | 0;
          let dx = meta[3] | 0;
          let dy = meta[4] | 0;
          let rw = meta[5] | 0;
          let rh = meta[6] | 0;
          if (cwMeta > 0 && chMeta > 0) {
            if (cwMeta !== state.canvasW || chMeta !== state.canvasH) {
              state.canvasW = cwMeta;
              state.canvasH = chMeta;
              glChanged = true;
              overlayChanged = true;
            }
          }
          if ((status === 1 || status === 2) && rw > 0 && rh > 0) {
            const w = state.canvasW;
            const h = state.canvasH;
            const reallocated = ensureSurfaceSize(w, h);
            if (reallocated && status === 1) {
              meta = bridge.pullDirtyRgbaMeta(true);
              if (meta && meta.length >= 9) {
                status = meta[0] | 0;
                dx = meta[3] | 0;
                dy = meta[4] | 0;
                rw = meta[5] | 0;
                rh = meta[6] | 0;
              }
            }
            if ((status === 1 || status === 2) && rw > 0 && rh > 0) {
              const bytes = bridge.dirtyRgbaBytes();
              if (uploadDirtyRect(dx, dy, rw, rh, bytes)) {
                state.hasPixels = true;
                state.lastPixelRev = pixRev;
                state.lastPixelsMirror = mirrorPreview;
                state.lastPixelsBw = blackWhitePreview;
                glChanged = true;
              }
            }
          } else if (status === 0 && state.hasPixels) {
            state.lastPixelRev = pixRev;
            state.lastPixelsMirror = mirrorPreview;
            state.lastPixelsBw = blackWhitePreview;
          }
        }
      } else if (typeof bridge.renderCompositeRgba === "function") {
        const rgba = bridge.renderCompositeRgba();
        const w = state.canvasW;
        const h = state.canvasH;
        const expected = w * h * 4;
        if (rgba && expected > 0 && rgba.length === expected) {
          ensureSurfaceSize(w, h);
          if (uploadDirtyRect(0, 0, w, h, rgba)) {
            state.hasPixels = true;
            state.lastPixelRev = pixRev;
            state.lastPixelsMirror = mirrorPreview;
            state.lastPixelsBw = blackWhitePreview;
            glChanged = true;
          }
        }
      }
    }

    // Pull overlay JSON only when overlay_rev changes
    let overlayRefreshed = false;
    if (
      (!state.overlay || ovRev !== state.lastOverlayRev) &&
      typeof bridge.overlayJson === "function"
    ) {
      const raw = bridge.overlayJson();
      if (raw && typeof raw === "string" && raw.length > 0) {
        try {
          state.overlay = JSON.parse(raw);
          state.lastOverlayRev = ovRev;
          overlayChanged = true;
          overlayRefreshed = true;
          const ovGrid = Boolean(state.overlay?.view?.pixel_grid_visible);
          if (ovGrid !== state.lastOverlayPixelGrid) {
            state.lastOverlayPixelGrid = ovGrid;
            glChanged = true;
          }
        } catch {
          // Ignore malformed JSON transient
        }
      }
    }

    if (glChanged) state.needsGlDraw = true;
    if (overlayChanged) state.needsOverlayDraw = true;
    if (viewportTransformChanged || overlayRefreshed) {
      updateCompositorCursorAndHairlines();
    }

    return glChanged || overlayChanged;
  }

  function reportViewportSizeIfNeeded(bridge) {
    if (!bridge) return;
    const fn =
      typeof bridge.set_canvas_viewport === "function"
        ? bridge.set_canvas_viewport
        : typeof bridge.setCanvasViewport === "function"
          ? bridge.setCanvasViewport
          : null;
    if (!fn) return;
    const vw = state.viewW;
    const vh = state.viewH;
    if (!Number.isFinite(vw) || !Number.isFinite(vh) || vw < 1 || vh < 1) return;
    const r = rulerSize();
    if (
      Math.abs(vw - state.lastReportedViewportW) > 1e-3 ||
      Math.abs(vh - state.lastReportedViewportH) > 1e-3 ||
      Math.abs(r - state.lastReportedViewportR) > 1e-3
    ) {
      state.lastReportedViewportW = vw;
      state.lastReportedViewportH = vh;
      state.lastReportedViewportR = r;
      fn.call(bridge, vw, vh, r);
    }
  }

  function maybeAutoFit(bridge) {
    reportViewportSizeIfNeeded(bridge);
    if (!bridge || typeof bridge.fitView !== "function") return false;
    const r = rulerSize();
    const paintW = state.viewW - r;
    const paintH = state.viewH - r;
    if (paintW <= 64 || paintH <= 64 || state.canvasW <= 0 || state.canvasH <= 0) {
      return false;
    }
    if (state.lastAutoFitW === state.canvasW && state.lastAutoFitH === state.canvasH) {
      return false;
    }
    state.lastAutoFitW = state.canvasW;
    state.lastAutoFitH = state.canvasH;
    if (bridge.fitView(paintW, paintH)) {
      pullViewport(bridge);
      state.needsGlDraw = true;
      state.needsOverlayDraw = true;
      updateCompositorCursorAndHairlines();
      return true;
    }
    return false;
  }

  function syncAfterInput(bridge) {
    if (!bridge) return;
    pullViewport(bridge);
    syncTextEditingState(bridge);
    syncCursorStyle(bridge);
    updateCompositorCursorAndHairlines();
    state.needsOverlayDraw = true;
  }

  // ===========================================================================
  // Drawing Routines
  // ===========================================================================

  function currentCanvasChrome() {
    if (state.systemDynamicColor && state.dynamicChrome) return state.dynamicChrome;
    return neutralCanvasChrome(state.isDark, state.darkCanvasBgRgb, state.darkRulerBgRgb);
  }

  function ensureRulerCache(vw, vh) {
    if (!topRulerCtx || !leftRulerCtx) return false;
    const dpr = state.dpr;
    const z = Math.max(0.05, state.zoom);
    const chrome = currentCanvasChrome();
    const key = `${vw}|${vh}|${dpr}|${z}|${state.panX}|${state.panY}|${state.canvasW}|${state.canvasH}|${state.mirrorPreview ? 1 : 0}|${chrome.rulerBg}|${chrome.rulerBorder}|${chrome.rulerMajor}|${chrome.rulerMinor}|${chrome.rulerText}`;
    if (key === rulerCacheKey) return true;
    rulerCacheKey = key;

    const paintW = vw - RULER_SIZE;
    const paintH = vh - RULER_SIZE;
    const step = selectRulerStep(z);
    const subCount = step >= 4 ? (Math.round(step) % 4 === 0 ? 4 : 5) : 1;
    const subStep = step / subCount;

    const bgCss = rgbCssFromPacked(chrome.rulerBg, 0);
    const bdCss = rgbCssFromPacked(chrome.rulerBorder, 0);
    const mjCss = rgbCssFromPacked(chrome.rulerMajor, 0);
    const mnCss = rgbCssFromPacked(chrome.rulerMinor, 0);
    const txCss = rgbCssFromPacked(chrome.rulerText, 0);

    const originX = RULER_SIZE + paintW * 0.5 + state.panX - state.canvasW * 0.5 * z;
    const originY = RULER_SIZE + paintH * 0.5 + state.panY - state.canvasH * 0.5 * z;

    // Top ruler strip (includes top-left corner box)
    const topPxW = Math.max(1, Math.round(vw * dpr));
    const topPxH = Math.max(1, Math.round(RULER_SIZE * dpr));
    if (topRulerCanvas.width !== topPxW || topRulerCanvas.height !== topPxH) {
      topRulerCanvas.width = topPxW;
      topRulerCanvas.height = topPxH;
    }
    const tcCtx = topRulerCtx;
    tcCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    tcCtx.fillStyle = bgCss;
    tcCtx.fillRect(0, 0, vw, RULER_SIZE);
    tcCtx.lineWidth = 1;
    tcCtx.font = "8.5px ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
    tcCtx.textBaseline = "alphabetic";
    tcCtx.textAlign = "left";

    const minCx = (RULER_SIZE - originX) / z;
    const maxCx = (vw - originX) / z;
    let cxVal = Math.floor(minCx / step) * step - step;
    const endCx = Math.ceil(maxCx / step) * step + step;
    tcCtx.save();
    tcCtx.beginPath();
    tcCtx.rect(RULER_SIZE, 0, paintW, RULER_SIZE);
    tcCtx.clip();
    while (cxVal <= endCx) {
      for (let s = 0; s < subCount; s++) {
        const tc = cxVal + s * subStep;
        const sx = Math.round(originX + tc * z) + 0.5;
        if (sx < RULER_SIZE - 1 || sx > vw + 1) continue;
        const isMajor = s === 0;
        const isMid = !isMajor && subCount === 4 && s === 2;
        const tickH = isMajor ? 7 : isMid ? 5 : 3;
        tcCtx.strokeStyle = isMajor ? mjCss : mnCss;
        tcCtx.beginPath();
        tcCtx.moveTo(sx, RULER_SIZE - tickH);
        tcCtx.lineTo(sx, RULER_SIZE);
        tcCtx.stroke();
        if (isMajor) {
          const displayVal = state.mirrorPreview ? state.canvasW - tc : tc;
          tcCtx.fillStyle = txCss;
          tcCtx.fillText(String(Math.round(displayVal)), sx + 2.5, 9.5);
        }
      }
      cxVal += step;
    }
    tcCtx.strokeStyle = bdCss;
    tcCtx.beginPath();
    tcCtx.moveTo(RULER_SIZE, RULER_SIZE - 0.5);
    tcCtx.lineTo(vw, RULER_SIZE - 0.5);
    tcCtx.stroke();
    tcCtx.restore();

    // Top-left 18x18 corner box
    tcCtx.fillStyle = bgCss;
    tcCtx.fillRect(0, 0, RULER_SIZE, RULER_SIZE);
    tcCtx.strokeStyle = bdCss;
    tcCtx.beginPath();
    tcCtx.moveTo(RULER_SIZE - 0.5, 0);
    tcCtx.lineTo(RULER_SIZE - 0.5, RULER_SIZE - 0.5);
    tcCtx.lineTo(0, RULER_SIZE - 0.5);
    tcCtx.stroke();
    tcCtx.fillStyle = txCss;
    tcCtx.font = "8px ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
    tcCtx.fillText("px", 3.5, 11.5);

    // Left ruler strip (from y = RULER_SIZE to vh)
    const leftPxW = Math.max(1, Math.round(RULER_SIZE * dpr));
    const leftPxH = Math.max(1, Math.round(paintH * dpr));
    if (leftRulerCanvas.width !== leftPxW || leftRulerCanvas.height !== leftPxH) {
      leftRulerCanvas.width = leftPxW;
      leftRulerCanvas.height = leftPxH;
    }
    const lcCtx = leftRulerCtx;
    lcCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    lcCtx.fillStyle = bgCss;
    lcCtx.fillRect(0, 0, RULER_SIZE, paintH);
    lcCtx.lineWidth = 1;
    lcCtx.font = "8.5px ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
    lcCtx.textBaseline = "alphabetic";
    lcCtx.textAlign = "left";

    const minCy = (RULER_SIZE - originY) / z;
    const maxCy = (vh - originY) / z;
    let cyVal = Math.floor(minCy / step) * step - step;
    const endCy = Math.ceil(maxCy / step) * step + step;
    while (cyVal <= endCy) {
      for (let s = 0; s < subCount; s++) {
        const tc = cyVal + s * subStep;
        const sy = Math.round(originY + tc * z) + 0.5;
        if (sy < RULER_SIZE - 1 || sy > vh + 1) continue;
        const ly = sy - RULER_SIZE;
        const isMajor = s === 0;
        const isMid = !isMajor && subCount === 4 && s === 2;
        const tickW = isMajor ? 7 : isMid ? 5 : 3;
        lcCtx.strokeStyle = isMajor ? mjCss : mnCss;
        lcCtx.beginPath();
        lcCtx.moveTo(RULER_SIZE - tickW, ly);
        lcCtx.lineTo(RULER_SIZE, ly);
        lcCtx.stroke();
        if (isMajor) {
          lcCtx.save();
          lcCtx.translate(9.5, ly - 2.5);
          lcCtx.rotate(-Math.PI * 0.5);
          lcCtx.fillStyle = txCss;
          lcCtx.fillText(String(Math.round(tc)), 0, 0);
          lcCtx.restore();
        }
      }
      cyVal += step;
    }
    lcCtx.strokeStyle = bdCss;
    lcCtx.beginPath();
    lcCtx.moveTo(RULER_SIZE - 0.5, 0);
    lcCtx.lineTo(RULER_SIZE - 0.5, paintH);
    lcCtx.stroke();
    return true;
  }

  function drawPixelRulers(c, vw, vh) {
    if (!state.showRulers || vw <= RULER_SIZE || vh <= RULER_SIZE) return;
    if (ensureRulerCache(vw, vh)) {
      c.drawImage(topRulerCanvas, 0, 0, vw, RULER_SIZE);
      c.drawImage(leftRulerCanvas, 0, RULER_SIZE, RULER_SIZE, vh - RULER_SIZE);
    }
  }

  // Cache one off-page texture per document revision. Dragging the crop
  // only changes the clip and viewport, never the full-resolution layer data.
  let cropTexture = null;
  function drawCropExtension(c, ov, vw, vh, z) {
    const ext = ov.crop_extension;
    const [cx, cy] = canvasToView(ext.cx, ext.cy);
    const x0 = Math.max(0, cx - ext.width * z * 0.5);
    const y0 = Math.max(0, cy - ext.height * z * 0.5);
    const x1 = Math.min(vw, cx + ext.width * z * 0.5);
    const y1 = Math.min(vh, cy + ext.height * z * 0.5);
    if (x1 <= x0 || y1 <= y0) return;
    c.save();
    c.beginPath();
    c.rect(x0, y0, x1 - x0, y1 - y0);
    c.clip();
    c.moveTo(...canvasToView(0, 0));
    c.lineTo(...canvasToView(state.canvasW, 0));
    c.lineTo(...canvasToView(state.canvasW, state.canvasH));
    c.lineTo(...canvasToView(0, state.canvasH));
    c.closePath();
    c.clip("evenodd");
    c.fillStyle = "#fff";
    c.fillRect(x0, y0, x1 - x0, y1 - y0);
    c.fillStyle = "#dcdce0";
    for (let y = y0, row = 0; y < y1; y += 12, row++) {
      for (let x = x0 + (row % 2) * 12; x < x1; x += 24) c.fillRect(x, y, 12, 12);
    }
    const info = ext.reveal;
    if (info) {
      const key = JSON.stringify([ov.doc_id, info]);
      if (cropTexture?.key !== key) {
        const w = info.pixel_width, h = info.pixel_height;
        const bytes = getBridge()?.cropRevealRgba?.(w, h);
        if (bytes?.length === w * h * 4) {
          const surface = document.createElement("canvas");
          surface.width = w;
          surface.height = h;
          const ctx = surface.getContext("2d");
          if (ctx) {
            ctx.putImageData(new ImageData(new Uint8ClampedArray(bytes), w, h), 0, 0);
            cropTexture = { key, surface };
          }
        }
      }
      if (cropTexture?.key === key) {
        c.translate(...canvasToView(info.x, info.y));
        c.rotate(state.rotationDeg * Math.PI / 180);
        c.drawImage(cropTexture.surface, 0, 0, info.width * z, info.height * z);
      }
    }
    c.restore();
  }

  function drawOverlays(c, vw, vh) {
    const ov = state.overlay;
    if (!ov) return;
    const z = Math.max(0.05, state.zoom);

    // 3a. Perspective guide lines & vanishing-point handles
    const persp = ov.perspective;
    if (persp && persp.visible) {
      if (Array.isArray(persp.lines)) {
        for (let i = 0; i < persp.lines.length; i++) {
          const l = persp.lines[i];
          const [vx0, vy0] = canvasToView(l.x0, l.y0);
          const [vx1, vy1] = canvasToView(l.x1, l.y1);
          c.strokeStyle = l.is_horizon
            ? "rgba(255, 173, 56, 0.85)"
            : "rgba(66, 199, 255, 0.45)";
          c.lineWidth = l.is_horizon ? 1.5 : 1.0;
          c.beginPath();
          c.moveTo(vx0, vy0);
          c.lineTo(vx1, vy1);
          c.stroke();
        }
      }
      if (Array.isArray(persp.handles)) {
        for (let i = 0; i < persp.handles.length; i++) {
          const h = persp.handles[i];
          const [vx, vy] = canvasToView(h.x, h.y);
          c.beginPath();
          c.arc(vx, vy, 7, 0, Math.PI * 2);
          c.fillStyle = "rgba(36, 168, 255, 0.92)";
          c.fill();
          c.strokeStyle = "rgba(255, 255, 255, 0.95)";
          c.lineWidth = 1.5;
          c.stroke();
        }
      }
    }

    // 3a2. Symmetry axis guide lines & center reticle
    const sym = ov.symmetry;
    if (sym && sym.visible && Array.isArray(sym.lines) && sym.lines.length > 0) {
      c.save();
      c.setLineDash([6, 4]);
      for (let i = 0; i < sym.lines.length; i++) {
        const l = sym.lines[i];
        const [vx0, vy0] = canvasToView(l.x0, l.y0);
        const [vx1, vy1] = canvasToView(l.x1, l.y1);
        c.strokeStyle = "rgba(10, 15, 24, 0.25)";
        c.lineWidth = 2.4;
        c.beginPath();
        c.moveTo(vx0, vy0);
        c.lineTo(vx1, vy1);
        c.stroke();

        c.strokeStyle = "rgba(56, 189, 248, 0.78)";
        c.lineWidth = 1.4;
        c.beginPath();
        c.moveTo(vx0, vy0);
        c.lineTo(vx1, vy1);
        c.stroke();
      }
      if (Number.isFinite(sym.axisX) && Number.isFinite(sym.axisY)) {
        c.setLineDash([]);
        const [cx, cy] = canvasToView(sym.axisX, sym.axisY);
        c.beginPath();
        c.arc(cx, cy, 5, 0, Math.PI * 2);
        c.strokeStyle = "rgba(10, 15, 24, 0.35)";
        c.lineWidth = 2.6;
        c.stroke();
        c.strokeStyle = "rgba(56, 189, 248, 0.92)";
        c.lineWidth = 1.5;
        c.stroke();

        c.beginPath();
        c.moveTo(cx - 3, cy);
        c.lineTo(cx + 3, cy);
        c.moveTo(cx, cy - 3);
        c.lineTo(cx, cy + 3);
        c.lineWidth = 1.25;
        c.stroke();
      }
      c.restore();
    }

    // 3b. Animated marching ants selection polygons
    if (Array.isArray(ov.selection_polygons) && ov.selection_polygons.length > 0) {
      c.beginPath();
      for (let p = 0; p < ov.selection_polygons.length; p++) {
        const poly = ov.selection_polygons[p];
        if (!Array.isArray(poly) || poly.length < 2) continue;
        const [fx, fy] = canvasToView(poly[0][0], poly[0][1]);
        c.moveTo(fx, fy);
        for (let i = 1; i < poly.length; i++) {
          const [vx, vy] = canvasToView(poly[i][0], poly[i][1]);
          c.lineTo(vx, vy);
        }
        c.closePath();
      }
      const selectionFillAlpha =
        typeof ov.selection_fill_alpha === "number" && Number.isFinite(ov.selection_fill_alpha)
          ? ov.selection_fill_alpha
          : 0;
      if (selectionFillAlpha > 0) {
        c.fillStyle = `rgba(138, 43, 226, ${selectionFillAlpha})`;
        c.fill("evenodd");
      }
      c.lineWidth = 1.25;
      c.setLineDash([]);
      c.strokeStyle = "rgba(255, 255, 255, 0.95)";
      c.stroke();
      c.setLineDash([6, 6]);
      c.lineDashOffset = -state.marchingPhase;
      c.strokeStyle = "rgba(13, 13, 20, 0.95)";
      c.stroke();
      c.setLineDash([]);
      c.lineDashOffset = 0;
    }

    // 3c. Live selection preview (rectangle / ellipse / polygon / freehand lasso)
    const sp = ov.selection_preview;
    if (sp) {
      let canvasPts = Array.isArray(sp.points) ? sp.points : [];
      if (canvasPts.length < 2 && sp.shape !== "lasso" && Array.isArray(sp.bounds) && sp.bounds.length >= 4) {
        const [minX, minY, maxX, maxY] = sp.bounds;
        if (Math.abs(maxX - minX) > 0.01 || Math.abs(maxY - minY) > 0.01) {
          if (sp.shape === "ellipse") {
            canvasPts = [];
            const ecx = (minX + maxX) * 0.5;
            const ecy = (minY + maxY) * 0.5;
            const rx = Math.abs(maxX - minX) * 0.5;
            const ry = Math.abs(maxY - minY) * 0.5;
            for (let i = 0; i < 48; i++) {
              const a = (i / 48) * Math.PI * 2;
              canvasPts.push([ecx + rx * Math.cos(a), ecy + ry * Math.sin(a)]);
            }
          } else {
            canvasPts = [
              [minX, minY],
              [maxX, minY],
              [maxX, maxY],
              [minX, maxY],
            ];
          }
        }
      }
      if (canvasPts.length >= 2) {
        const viewPts = canvasPts.map((pt) => canvasToView(pt[0], pt[1]));
        const closed = sp.closed !== false;
        const fill = sp.fill !== false;
        const subtract = sp.subtract === true;
        if (fill && viewPts.length >= 3) {
          c.beginPath();
          c.moveTo(viewPts[0][0], viewPts[0][1]);
          for (let i = 1; i < viewPts.length; i++) {
            c.lineTo(viewPts[i][0], viewPts[i][1]);
          }
          c.closePath();
          c.fillStyle = subtract ? "rgba(235, 68, 90, 0.282353)" : "rgba(138, 43, 226, 0.333333)";
          c.fill();
        }
        c.beginPath();
        c.moveTo(viewPts[0][0], viewPts[0][1]);
        for (let i = 1; i < viewPts.length; i++) {
          c.lineTo(viewPts[i][0], viewPts[i][1]);
        }
        if (closed) c.closePath();
        const isLasso = sp.shape === "lasso" || !fill;
        c.lineWidth = subtract ? 1.35 : (isLasso ? 1.25 : 1.4);
        c.setLineDash([]);
        c.strokeStyle = isLasso || subtract ? "rgba(255, 255, 255, 0.95)" : "rgba(255, 255, 255, 0.92)";
        c.stroke();
        c.setLineDash(isLasso || subtract ? [6, 6] : [5, 5]);
        c.lineDashOffset = -state.marchingPhase;
        c.strokeStyle = subtract
          ? "rgba(235, 68, 90, 0.98)"
          : (isLasso ? "rgba(13, 13, 20, 0.95)" : "rgba(138, 43, 226, 0.98)");
        c.stroke();
        c.setLineDash([]);
        c.lineDashOffset = 0;

        if (sp.shape === "polygon" && !closed) {
          const vCount = sp.hover ? Math.max(0, viewPts.length - 1) : viewPts.length;
          for (let i = 0; i < vCount; i++) {
            const [vx, vy] = viewPts[i];
            c.beginPath();
            c.arc(vx, vy, i === 0 ? 4.5 : 3.2, 0, Math.PI * 2);
            c.fillStyle = "#ffffff";
            c.fill();
            c.strokeStyle = "rgb(138, 43, 226)";
            c.lineWidth = 1.3;
            c.stroke();
          }
        }
      }
    }

    // 3d. Live shape tool preview (rectangle / ellipse / triangle / line)
    const shp = ov.shape_preview;
    if (shp) {
      let canvasPts = Array.isArray(shp.points) && shp.points.length >= 2
        ? shp.points
        : shp.start && shp.end
          ? [shp.start, shp.end]
          : [];
      if (canvasPts.length >= 2) {
        const viewPts = canvasPts.map((pt) => canvasToView(pt[0], pt[1]));
        const argb = (Number(shp.color_argb ?? 0xff000000) >>> 0);
        const a = Math.max(0.45, ((argb >>> 24) & 0xff) / 255);
        const r = (argb >>> 16) & 0xff;
        const g = (argb >>> 8) & 0xff;
        const b = argb & 0xff;
        const isLine = shp.variant === "line";

        c.save();
        c.beginPath();
        c.moveTo(viewPts[0][0], viewPts[0][1]);
        for (let i = 1; i < viewPts.length; i++) {
          c.lineTo(viewPts[i][0], viewPts[i][1]);
        }
        if (!isLine) {
          c.closePath();
          if (shp.filled) {
            c.fillStyle = `rgba(${r}, ${g}, ${b}, ${clamp(a * 0.72, 0.18, 0.85)})`;
            c.fill();
          }
        }
        c.lineJoin = "round";
        c.lineCap = "round";
        c.lineWidth = clamp(Number(shp.stroke_width || 2) * z, 1.25, 256);
        c.strokeStyle = `rgba(${r}, ${g}, ${b}, ${a * 0.85})`;
        c.stroke();

        c.lineWidth = 1;
        c.setLineDash([4, 4]);
        c.strokeStyle = "rgba(61, 173, 255, 0.90)";
        c.stroke();
        c.restore();
      }
    }

    // 3e. Perspective pen live alignment preview
    const pp = ov.perspective_pen_preview;
    if (pp && pp.anchor && pp.target && pp.snapped) {
      const [ax, ay] = canvasToView(pp.anchor[0], pp.anchor[1]);
      const [tx, ty] = canvasToView(pp.target[0], pp.target[1]);
      const [sx, sy] = canvasToView(pp.snapped[0], pp.snapped[1]);
      const rgb = pp.valid ? "46, 214, 107" : "245, 71, 71";

      c.save();
      if (Math.hypot(tx - sx, ty - sy) > 2) {
        c.setLineDash([4, 4]);
        c.lineWidth = 1;
        c.strokeStyle = `rgba(${rgb}, 0.42)`;
        c.beginPath();
        c.moveTo(ax, ay);
        c.lineTo(tx, ty);
        c.stroke();
        c.setLineDash([]);
      }

      c.lineCap = "round";
      c.beginPath();
      c.moveTo(ax, ay);
      c.lineTo(sx, sy);
      c.lineWidth = 3.2;
      c.strokeStyle = "rgba(0, 0, 0, 0.55)";
      c.stroke();
      c.lineWidth = 1.8;
      c.strokeStyle = `rgba(${rgb}, 0.96)`;
      c.stroke();

      c.beginPath();
      c.arc(ax, ay, 4.5, 0, Math.PI * 2);
      c.fillStyle = "#ffffff";
      c.fill();
      c.strokeStyle = `rgb(${rgb})`;
      c.lineWidth = 1.6;
      c.stroke();

      c.beginPath();
      c.arc(sx, sy, 4.0, 0, Math.PI * 2);
      c.fillStyle = `rgba(${rgb}, 0.95)`;
      c.fill();
      c.strokeStyle = "rgba(255, 255, 255, 0.95)";
      c.lineWidth = 1.3;
      c.stroke();
      c.restore();
    }

    if (ov.crop?.length) {
      if (ov.crop_extension) drawCropExtension(c, ov, vw, vh, z);
      c.save();
      c.lineCap = "butt";
      c.setLineDash([]);
      // Fill adjoining regions once to avoid translucent seams.
      c.beginPath();
      for (const [x0, y0, x1, y1, width, alpha] of ov.crop) {
        if (width !== 0) continue;
        const [a, b] = canvasToView(x0, y0);
        const [x, y] = canvasToView(x1, y1);
        c.globalAlpha = Math.abs(alpha);
        c.fillStyle = alpha < 0 ? "#000" : "#fff";
        c.rect(a, b, x - a, y - b);
      }
      c.fill();
      for (const [x0, y0, x1, y1, width, alpha] of ov.crop) {
        if (width === 0) continue;
        c.globalAlpha = Math.abs(alpha);
        c.strokeStyle = alpha < 0 ? "#000" : "#fff";
        c.lineWidth = width;
        c.beginPath();
        c.moveTo(...canvasToView(x0, y0));
        c.lineTo(...canvasToView(x1, y1));
        c.stroke();
      }
      c.restore();
    } else {
      cropTexture = null;
    }

    // 3f. Free transform quad & handles
    const ft = ov.free_transform;
    if (ft && ft.active && Array.isArray(ft.corners) && ft.corners.length === 4) {
      const pts = ft.corners.map((pt) => canvasToView(pt[0], pt[1]));
      c.save();
      c.beginPath();
      c.moveTo(pts[0][0], pts[0][1]);
      c.lineTo(pts[1][0], pts[1][1]);
      c.lineTo(pts[2][0], pts[2][1]);
      c.lineTo(pts[3][0], pts[3][1]);
      c.closePath();
      c.strokeStyle = "rgba(64, 158, 255, 0.95)";
      c.lineWidth = 1.5;
      c.stroke();

      if (Array.isArray(ft.handles)) {
        for (let i = 0; i < ft.handles.length; i++) {
          const h = ft.handles[i];
          const [vx, vy] = canvasToView(h.x, h.y);
          c.beginPath();
          if (h.kind === "Rotation") {
            c.arc(vx, vy, 6, 0, Math.PI * 2);
          } else {
            c.rect(vx - 4.5, vy - 4.5, 9, 9);
          }
          c.fillStyle = "#ffffff";
          c.fill();
          c.strokeStyle = "rgb(41, 133, 250)";
          c.lineWidth = 1.5;
          c.stroke();
        }
      }
      c.restore();
    }

    // 3f2. 3D Layer Gizmo (X=#FF4D5A, Y=#38D97A, Z=#4DA3FF)
    const gz = ov.scene3d_gizmo;
    if (
      gz &&
      gz.active &&
      Array.isArray(gz.center) &&
      gz.center.length >= 2 &&
      gz.axes &&
      Array.isArray(gz.axes.x) &&
      Array.isArray(gz.axes.y) &&
      Array.isArray(gz.axes.z)
    ) {
      const [cx, cy] = canvasToView(gz.center[0], gz.center[1]);
      const [xx, xy] = canvasToView(gz.axes.x[0], gz.axes.x[1]);
      const [yx, yy] = canvasToView(gz.axes.y[0], gz.axes.y[1]);
      const [zx, zy] = canvasToView(gz.axes.z[0], gz.axes.z[1]);
      const mode = gz.mode || "rotate";
      const isScale = mode === "scale";
      const isTranslate = mode === "translate";
      const isRotate = !isScale && !isTranslate;

      c.save();
      c.lineCap = "round";
      c.lineJoin = "round";

      if (isRotate) {
        const ringR = Math.max(
          24,
          Math.hypot(xx - cx, xy - cy),
          Math.hypot(yx - cx, yy - cy),
          Math.hypot(zx - cx, zy - cy)
        );
        c.beginPath();
        c.arc(cx, cy, ringR, 0, Math.PI * 2);
        c.strokeStyle = "rgba(10, 10, 15, 0.45)";
        c.lineWidth = 2.8;
        c.stroke();
        c.strokeStyle = "rgba(255, 255, 255, 0.35)";
        c.lineWidth = 1.25;
        c.stroke();
      }

      const axes = [
        { key: "x", ex: xx, ey: xy, rgb: "255, 77, 90" },
        { key: "y", ex: yx, ey: yy, rgb: "56, 217, 122" },
        { key: "z", ex: zx, ey: zy, rgb: "77, 163, 255" },
      ];

      for (let i = 0; i < axes.length; i++) {
        const ax = axes[i];
        const isActive = gz.active_axis === ax.key;
        const lineW = isActive ? 3.8 : 2.2;
        const alpha = isActive ? 1.0 : 0.9;
        const col = `rgba(${ax.rgb}, ${alpha})`;

        c.beginPath();
        c.moveTo(cx, cy);
        c.lineTo(ax.ex, ax.ey);
        c.strokeStyle = "rgba(10, 10, 15, 0.72)";
        c.lineWidth = lineW + 2.0;
        c.stroke();
        c.strokeStyle = col;
        c.lineWidth = lineW;
        c.stroke();

        const dx = ax.ex - cx;
        const dy = ax.ey - cy;
        const len = Math.hypot(dx, dy);
        const ux = len > 1e-3 ? dx / len : 1.0;
        const uy = len > 1e-3 ? dy / len : 0.0;
        const nx = -uy;
        const ny = ux;

        if (isScale) {
          const hs = isActive ? 6.0 : 4.5;
          c.beginPath();
          c.rect(ax.ex - hs, ax.ey - hs, hs * 2, hs * 2);
          c.fillStyle = col;
          c.fill();
          c.strokeStyle = isActive ? "#ffffff" : "rgba(12, 12, 20, 0.95)";
          c.lineWidth = 1.4;
          c.stroke();
        } else if (isTranslate) {
          const ahLen = isActive ? 13.0 : 10.5;
          const ahHw = isActive ? 5.8 : 4.6;
          c.beginPath();
          c.moveTo(ax.ex + ux * (ahLen * 0.45), ax.ey + uy * (ahLen * 0.45));
          c.lineTo(
            ax.ex - ux * (ahLen * 0.55) + nx * ahHw,
            ax.ey - uy * (ahLen * 0.55) + ny * ahHw
          );
          c.lineTo(
            ax.ex - ux * (ahLen * 0.55) - nx * ahHw,
            ax.ey - uy * (ahLen * 0.55) - ny * ahHw
          );
          c.closePath();
          c.fillStyle = col;
          c.fill();
          c.strokeStyle = isActive ? "#ffffff" : "rgba(12, 12, 20, 0.90)";
          c.lineWidth = 1.25;
          c.stroke();
        } else {
          const hr = isActive ? 6.8 : 5.2;
          c.beginPath();
          c.arc(ax.ex, ax.ey, hr, 0, Math.PI * 2);
          c.fillStyle = "rgba(15, 15, 23, 0.85)";
          c.fill();
          c.strokeStyle = col;
          c.lineWidth = isActive ? 2.8 : 2.1;
          c.stroke();
          c.beginPath();
          c.arc(ax.ex, ax.ey, isActive ? 2.4 : 1.8, 0, Math.PI * 2);
          c.fillStyle = isActive ? "#ffffff" : col;
          c.fill();
        }
      }

      // White origin ring
      c.beginPath();
      c.arc(cx, cy, 5.5, 0, Math.PI * 2);
      c.fillStyle = "rgba(12, 12, 20, 0.82)";
      c.fill();
      c.strokeStyle = "rgba(255, 255, 255, 0.98)";
      c.lineWidth = 2.0;
      c.stroke();
      c.beginPath();
      c.arc(cx, cy, 1.8, 0, Math.PI * 2);
      c.fillStyle = "rgba(255, 255, 255, 0.98)";
      c.fill();

      c.restore();
    }

    // 3f3. Bucket Plaid interactive drag preview guide (Plan B)
    const bp = ov.bucket_plaid_drag_preview;
    if (bp && Number.isFinite(bp.origin_x) && Number.isFinite(bp.origin_y)) {
      const curX = Number.isFinite(bp.current_x) ? bp.current_x : bp.origin_x;
      const curY = Number.isFinite(bp.current_y) ? bp.current_y : bp.origin_y;
      const [ox, oy] = canvasToView(bp.origin_x, bp.origin_y);
      const [cx, cy] = canvasToView(curX, curY);
      const darkHalo = "rgba(10, 10, 15, 0.78)";
      const accent = "rgba(61, 173, 255, 0.96)";
      const crispWhite = "rgba(255, 255, 255, 0.96)";

      c.save();
      if (bp.dragged) {
        const rad = ((Number.isFinite(bp.angle_deg) ? bp.angle_deg : 0) * Math.PI) / 180;
        const ux = Math.cos(rad);
        const uy = Math.sin(rad);
        const vx = -uy;
        const vy = ux;
        const tile = Math.max(4, Number.isFinite(bp.tile_size) ? bp.tile_size : 64);
        const [uEndX, uEndY] = canvasToView(bp.origin_x + ux * tile, bp.origin_y + uy * tile);
        const [vEndX, vEndY] = canvasToView(bp.origin_x + vx * tile, bp.origin_y + vy * tile);
        const [uvEndX, uvEndY] = canvasToView(
          bp.origin_x + (ux + vx) * tile,
          bp.origin_y + (uy + vy) * tile
        );

        // Subtle dashed opposite edges to frame one exact repeat cell.
        c.lineCap = "butt";
        c.setLineDash([4, 4]);
        c.beginPath();
        c.moveTo(uEndX, uEndY);
        c.lineTo(uvEndX, uvEndY);
        c.lineTo(vEndX, vEndY);
        c.strokeStyle = "rgba(10, 10, 15, 0.42)";
        c.lineWidth = 2.0;
        c.stroke();
        c.strokeStyle = "rgba(255, 255, 255, 0.62)";
        c.lineWidth = 1.0;
        c.stroke();

        // Primary warp/weft unit period bars from origin.
        c.setLineDash([]);
        c.lineCap = "round";
        const axisEnds = [
          [uEndX, uEndY],
          [vEndX, vEndY],
        ];
        for (let i = 0; i < axisEnds.length; i++) {
          const [ex, ey] = axisEnds[i];
          c.beginPath();
          c.moveTo(ox, oy);
          c.lineTo(ex, ey);
          c.strokeStyle = "rgba(10, 10, 15, 0.62)";
          c.lineWidth = 2.6;
          c.stroke();
          c.strokeStyle = "rgba(255, 255, 255, 0.88)";
          c.lineWidth = 1.3;
          c.stroke();
        }

        // Direction guide line from origin to current cursor.
        c.beginPath();
        c.moveTo(ox, oy);
        c.lineTo(cx, cy);
        c.strokeStyle = "rgba(10, 10, 15, 0.68)";
        c.lineWidth = 3.0;
        c.stroke();
        c.strokeStyle = accent;
        c.lineWidth = 1.6;
        c.stroke();

        // Endpoint indicator: solid accent dot when tile scaling is unlocked, hollow white ring when locked.
        if (bp.scale_unlocked) {
          c.beginPath();
          c.arc(cx, cy, 6.2, 0, Math.PI * 2);
          c.strokeStyle = darkHalo;
          c.lineWidth = 2.0;
          c.stroke();

          c.beginPath();
          c.arc(cx, cy, 5.0, 0, Math.PI * 2);
          c.fillStyle = accent;
          c.fill();
          c.strokeStyle = crispWhite;
          c.lineWidth = 1.4;
          c.stroke();
        } else {
          c.beginPath();
          c.arc(cx, cy, 5.2, 0, Math.PI * 2);
          c.strokeStyle = darkHalo;
          c.lineWidth = 2.6;
          c.stroke();
          c.strokeStyle = crispWhite;
          c.lineWidth = 1.5;
          c.stroke();
        }
      }

      // Origin dual-contrast anchor ring (visible on both dark and light artwork).
      c.beginPath();
      c.arc(ox, oy, 6.0, 0, Math.PI * 2);
      c.strokeStyle = darkHalo;
      c.lineWidth = 2.8;
      c.stroke();
      c.strokeStyle = crispWhite;
      c.lineWidth = 1.5;
      c.stroke();
      c.beginPath();
      c.arc(ox, oy, 2.0, 0, Math.PI * 2);
      c.fillStyle = accent;
      c.fill();

      c.restore();
    }

    // 3g. Curve pen committed nodes & interactive preview
    if (Array.isArray(ov.curve_points) && ov.curve_points.length > 0) {
      const pts = ov.curve_points.map((pt) => canvasToView(pt.x, pt.y));
      c.save();
      if (pts.length >= 2) {
        c.beginPath();
        c.moveTo(pts[0][0], pts[0][1]);
        for (let i = 1; i < pts.length; i++) c.lineTo(pts[i][0], pts[i][1]);
        c.strokeStyle = "rgba(250, 122, 46, 0.72)";
        c.lineWidth = 1.35;
        c.stroke();
      }
      for (let i = 0; i < pts.length; i++) {
        c.beginPath();
        c.arc(pts[i][0], pts[i][1], 3.8, 0, Math.PI * 2);
        c.fillStyle = "#ffffff";
        c.fill();
        c.strokeStyle = "rgb(250, 122, 46)";
        c.lineWidth = 1.4;
        c.stroke();
      }
      c.restore();
    }

    const cp = ov.curve_pen;
    if (
      cp &&
      (cp.active || cp.placing || (Array.isArray(cp.preview_points) && cp.preview_points.length > 0))
    ) {
      c.save();
      if (Array.isArray(cp.preview_points) && cp.preview_points.length >= 2) {
        const sPts = cp.preview_points.map((pt) => canvasToView(pt[0], pt[1]));
        c.lineCap = "round";
        c.lineJoin = "round";
        c.beginPath();
        c.moveTo(sPts[0][0], sPts[0][1]);
        for (let i = 1; i < sPts.length; i++) c.lineTo(sPts[i][0], sPts[i][1]);
        c.lineWidth = 3.0;
        c.strokeStyle = "rgba(0, 0, 0, 0.45)";
        c.stroke();
        c.lineWidth = 1.8;
        c.strokeStyle = "rgba(250, 122, 46, 0.96)";
        c.stroke();
      }
      const anchorV = cp.anchor ? canvasToView(cp.anchor[0], cp.anchor[1]) : null;
      const endV = cp.end ? canvasToView(cp.end[0], cp.end[1]) : null;
      const ctrlV = cp.control ? canvasToView(cp.control[0], cp.control[1]) : null;
      if (ctrlV) {
        c.setLineDash([4, 4]);
        c.lineWidth = 1.1;
        c.strokeStyle = "rgba(71, 189, 255, 0.85)";
        if (anchorV) {
          c.beginPath();
          c.moveTo(anchorV[0], anchorV[1]);
          c.lineTo(ctrlV[0], ctrlV[1]);
          c.stroke();
        }
        if (endV) {
          c.beginPath();
          c.moveTo(endV[0], endV[1]);
          c.lineTo(ctrlV[0], ctrlV[1]);
          c.stroke();
        }
        c.setLineDash([]);
        c.beginPath();
        c.arc(ctrlV[0], ctrlV[1], 4.2, 0, Math.PI * 2);
        c.fillStyle = "rgba(61, 184, 255, 0.95)";
        c.fill();
        c.strokeStyle = "rgba(255, 255, 255, 0.98)";
        c.lineWidth = 1.4;
        c.stroke();
      }
      for (const pt of [anchorV, endV]) {
        if (!pt) continue;
        c.beginPath();
        c.arc(pt[0], pt[1], 4.5, 0, Math.PI * 2);
        c.fillStyle = "#ffffff";
        c.fill();
        c.strokeStyle = "rgb(250, 122, 46)";
        c.lineWidth = 1.6;
        c.stroke();
      }
      c.restore();
    }

    // 3g-2. Photoshop-style vector pen path, Bezier handles, anchors & hover feedback
    const vp = ov.vector_pen;
    if (vp && vp.active) {
      c.save();
      const psBlue = "#1E88E5";

      // 1. Main path curve (contrast halo + PS blue solid stroke)
      if (Array.isArray(vp.curve_points) && vp.curve_points.length >= 2) {
        c.lineCap = "round";
        c.lineJoin = "round";
        c.beginPath();
        let started = false;
        for (let i = 0; i < vp.curve_points.length; i++) {
          const raw = vp.curve_points[i];
          if (!Array.isArray(raw) || raw.length < 2) continue;
          const pt = canvasToView(raw[0], raw[1]);
          if (!started) {
            c.moveTo(pt[0], pt[1]);
            started = true;
          } else {
            c.lineTo(pt[0], pt[1]);
          }
        }
        if (started) {
          c.lineWidth = 2.6;
          c.strokeStyle = "rgba(255, 255, 255, 0.55)";
          c.stroke();
          c.lineWidth = 1.5;
          c.strokeStyle = psBlue;
          c.stroke();
        }
      }

      // 2. Rubber-band live preview curve (dashed PS blue)
      if (Array.isArray(vp.rubber_points) && vp.rubber_points.length >= 2) {
        c.lineCap = "round";
        c.lineJoin = "round";
        c.setLineDash([5, 4]);
        c.beginPath();
        let started = false;
        for (let i = 0; i < vp.rubber_points.length; i++) {
          const raw = vp.rubber_points[i];
          if (!Array.isArray(raw) || raw.length < 2) continue;
          const pt = canvasToView(raw[0], raw[1]);
          if (!started) {
            c.moveTo(pt[0], pt[1]);
            started = true;
          } else {
            c.lineTo(pt[0], pt[1]);
          }
        }
        if (started) {
          c.lineWidth = 1.3;
          c.strokeStyle = "rgba(30, 136, 229, 0.78)";
          c.stroke();
        }
        c.setLineDash([]);
      }

      // 3. Bezier control handles (lines + white/blue circular knobs)
      const anchors = Array.isArray(vp.anchors) ? vp.anchors : [];
      const drawVpHandle = (ancV, handleV) => {
        c.beginPath();
        c.moveTo(ancV[0], ancV[1]);
        c.lineTo(handleV[0], handleV[1]);
        c.lineWidth = 1.0;
        c.strokeStyle = "rgba(30, 136, 229, 0.85)";
        c.stroke();

        c.beginPath();
        c.arc(handleV[0], handleV[1], 3.2, 0, Math.PI * 2);
        c.fillStyle = "#ffffff";
        c.fill();
        c.lineWidth = 1.3;
        c.strokeStyle = psBlue;
        c.stroke();
      };
      for (const anc of anchors) {
        if (!anc || !Array.isArray(anc.pos) || anc.pos.length < 2) continue;
        const ancV = canvasToView(anc.pos[0], anc.pos[1]);
        if (Array.isArray(anc.in) && anc.in.length >= 2) {
          drawVpHandle(ancV, canvasToView(anc.in[0], anc.in[1]));
        }
        if (Array.isArray(anc.out) && anc.out.length >= 2) {
          drawVpHandle(ancV, canvasToView(anc.out[0], anc.out[1]));
        }
      }

      // 4. Anchor squares (drawn above control handles)
      c.lineCap = "butt";
      c.lineJoin = "miter";
      for (const anc of anchors) {
        if (!anc || !Array.isArray(anc.pos) || anc.pos.length < 2) continue;
        const ancV = canvasToView(anc.pos[0], anc.pos[1]);
        const x = ancV[0] - 3.0;
        const y = ancV[1] - 3.0;
        if (anc.selected) {
          c.fillStyle = psBlue;
          c.fillRect(x, y, 6.0, 6.0);
          c.strokeStyle = "#ffffff";
          c.lineWidth = 1.2;
          c.strokeRect(x, y, 6.0, 6.0);
        } else {
          c.fillStyle = "#ffffff";
          c.fillRect(x, y, 6.0, 6.0);
          c.strokeStyle = psBlue;
          c.lineWidth = 1.4;
          c.strokeRect(x, y, 6.0, 6.0);
        }
      }

      // 5. Hover interaction feedback
      if (
        vp.hover_kind &&
        vp.hover_kind !== "none" &&
        Array.isArray(vp.hover_point) &&
        vp.hover_point.length >= 2
      ) {
        const hp = canvasToView(vp.hover_point[0], vp.hover_point[1]);
        if (vp.hover_kind === "close") {
          c.beginPath();
          c.arc(hp[0], hp[1], 7.5, 0, Math.PI * 2);
          c.strokeStyle = psBlue;
          c.lineWidth = 1.8;
          c.stroke();
        } else if (vp.hover_kind === "add") {
          c.beginPath();
          c.arc(hp[0], hp[1], 4.5, 0, Math.PI * 2);
          c.fillStyle = "#ffffff";
          c.fill();
          c.strokeStyle = psBlue;
          c.lineWidth = 1.3;
          c.stroke();
          c.lineCap = "round";
          c.lineWidth = 1.2;
          c.beginPath();
          c.moveTo(hp[0] - 2.2, hp[1]);
          c.lineTo(hp[0] + 2.2, hp[1]);
          c.moveTo(hp[0], hp[1] - 2.2);
          c.lineTo(hp[0], hp[1] + 2.2);
          c.stroke();
        } else if (vp.hover_kind === "delete") {
          c.beginPath();
          c.arc(hp[0], hp[1], 7.0, 0, Math.PI * 2);
          c.strokeStyle = "#E53935";
          c.lineWidth = 1.8;
          c.stroke();
        } else if (vp.hover_kind === "convert") {
          c.beginPath();
          c.arc(hp[0], hp[1], 7.0, 0, Math.PI * 2);
          c.strokeStyle = "#FB8C00";
          c.lineWidth = 1.8;
          c.stroke();
        } else if (vp.hover_kind === "select") {
          c.beginPath();
          c.arc(hp[0], hp[1], 6.5, 0, Math.PI * 2);
          c.fillStyle = "rgba(30, 136, 229, 0.28)";
          c.fill();
          c.strokeStyle = "rgba(30, 136, 229, 0.85)";
          c.lineWidth = 1.2;
          c.stroke();
        }
      }

      c.restore();
    }

    // 3h. Text hover highlight border
    const th = ov.text_hover;
    if (th && (Array.isArray(th.corners) || Array.isArray(th.bounds))) {
      let corners;
      if (Array.isArray(th.corners) && th.corners.length === 4) {
        corners = th.corners.map((p) => canvasToView(p[0], p[1]));
      } else if (Array.isArray(th.bounds) && th.bounds.length >= 4) {
        const [hl, ht, hr, hb] = th.bounds;
        corners = [
          canvasToView(hl, ht),
          canvasToView(hr, ht),
          canvasToView(hr, hb),
          canvasToView(hl, hb),
        ];
      }
      if (corners) {
        c.save();
        c.beginPath();
        c.moveTo(corners[0][0], corners[0][1]);
        c.lineTo(corners[1][0], corners[1][1]);
        c.lineTo(corners[2][0], corners[2][1]);
        c.lineTo(corners[3][0], corners[3][1]);
        c.closePath();
        c.lineJoin = "miter";
        c.lineWidth = 2.2;
        c.strokeStyle = "rgba(255, 255, 255, 0.72)";
        c.stroke();
        c.lineWidth = 1.0;
        c.strokeStyle = "rgba(56, 189, 248, 0.96)";
        c.stroke();
        c.restore();
      }
    }

    // 3i. Active text session overlay
    const tp = ov.text_preview;
    if (tp && tp.active) {
      c.save();
      if (Array.isArray(tp.creating_box) && tp.creating_box.length >= 4) {
        const [cx0, cy0, cx1, cy1] = tp.creating_box;
        const cPts = [
          canvasToView(cx0, cy0),
          canvasToView(cx1, cy0),
          canvasToView(cx1, cy1),
          canvasToView(cx0, cy1),
        ];
        c.beginPath();
        c.moveTo(cPts[0][0], cPts[0][1]);
        c.lineTo(cPts[1][0], cPts[1][1]);
        c.lineTo(cPts[2][0], cPts[2][1]);
        c.lineTo(cPts[3][0], cPts[3][1]);
        c.closePath();
        c.fillStyle = "rgba(59, 130, 246, 0.10)";
        c.fill();
        c.lineWidth = 2.0;
        c.strokeStyle = "rgba(255, 255, 255, 0.88)";
        c.stroke();
        c.setLineDash([5, 4]);
        c.lineWidth = 1.25;
        c.strokeStyle = "rgba(37, 99, 235, 0.98)";
        c.stroke();
        c.setLineDash([]);
      }

      let viewCorners;
      if (Array.isArray(tp.corners) && tp.corners.length === 4) {
        viewCorners = tp.corners.map((p) => canvasToView(p[0], p[1]));
      } else {
        const b = Array.isArray(tp.bounds) && tp.bounds.length >= 4
          ? tp.bounds
          : [0, 0, 48, 24];
        viewCorners = [
          canvasToView(b[0], b[1]),
          canvasToView(b[2], b[1]),
          canvasToView(b[2], b[3]),
          canvasToView(b[0], b[3]),
        ];
      }

      // Selection quads
      if (Array.isArray(tp.selection_quads) && tp.selection_quads.length > 0) {
        c.fillStyle = "rgba(37, 99, 235, 0.28)";
        for (let i = 0; i < tp.selection_quads.length; i++) {
          const q = tp.selection_quads[i];
          if (!Array.isArray(q) || q.length < 4) continue;
          const q0 = canvasToView(q[0][0], q[0][1]);
          const q1 = canvasToView(q[1][0], q[1][1]);
          const q2 = canvasToView(q[2][0], q[2][1]);
          const q3 = canvasToView(q[3][0], q[3][1]);
          c.beginPath();
          c.moveTo(q0[0], q0[1]);
          c.lineTo(q1[0], q1[1]);
          c.lineTo(q2[0], q2[1]);
          c.lineTo(q3[0], q3[1]);
          c.closePath();
          c.fill();
        }
      }

      // Text box boundary frame
      c.beginPath();
      c.moveTo(viewCorners[0][0], viewCorners[0][1]);
      c.lineTo(viewCorners[1][0], viewCorners[1][1]);
      c.lineTo(viewCorners[2][0], viewCorners[2][1]);
      c.lineTo(viewCorners[3][0], viewCorners[3][1]);
      c.closePath();
      if (tp.is_box_mode) {
        c.fillStyle = "rgba(59, 130, 246, 0.03)";
        c.fill();
      }
      c.lineJoin = "miter";
      c.setLineDash([]);
      c.lineWidth = tp.is_box_mode ? 2.0 : 1.6;
      c.strokeStyle = tp.is_box_mode
        ? "rgba(255, 255, 255, 0.88)"
        : "rgba(255, 255, 255, 0.80)";
      c.stroke();
      if (tp.is_box_mode) {
        c.setLineDash([6, 3]);
        c.lineWidth = 1.2;
        c.strokeStyle = "rgba(37, 99, 235, 0.96)";
      } else {
        c.setLineDash([4, 4]);
        c.lineWidth = 1.0;
        c.strokeStyle = "rgba(59, 130, 246, 0.88)";
      }
      c.stroke();
      c.setLineDash([]);

      // IME preedit underlines
      if (Array.isArray(tp.preedit_underlines) && tp.preedit_underlines.length > 0) {
        c.lineCap = "round";
        for (let i = 0; i < tp.preedit_underlines.length; i++) {
          const seg = tp.preedit_underlines[i];
          if (!Array.isArray(seg) || seg.length < 2) continue;
          const u0 = canvasToView(seg[0][0], seg[0][1]);
          const u1 = canvasToView(seg[1][0], seg[1][1]);
          c.beginPath();
          c.moveTo(u0[0], u0[1]);
          c.lineTo(u1[0], u1[1]);
          c.lineWidth = 3.2;
          c.strokeStyle = "rgba(255, 255, 255, 0.86)";
          c.stroke();
          c.lineWidth = 2.0;
          c.strokeStyle = "rgba(37, 99, 235, 0.98)";
          c.stroke();
        }
      }

      // 8+1 transform handles
      c.lineCap = "butt";
      if (Array.isArray(tp.handles) && tp.handles.length > 0) {
        const topMid = [
          (viewCorners[0][0] + viewCorners[1][0]) * 0.5,
          (viewCorners[0][1] + viewCorners[1][1]) * 0.5,
        ];
        const rotH = tp.handles.find((h) => h.kind === "rotate");
        if (rotH && Array.isArray(rotH.pos)) {
          const rp = canvasToView(rotH.pos[0], rotH.pos[1]);
          c.beginPath();
          c.moveTo(topMid[0], topMid[1]);
          c.lineTo(rp[0], rp[1]);
          c.lineWidth = 2.4;
          c.strokeStyle = "rgba(255, 255, 255, 0.84)";
          c.stroke();
          c.lineWidth = 1.1;
          c.strokeStyle = "rgba(37, 99, 235, 0.94)";
          c.stroke();
        }
        for (let i = 0; i < tp.handles.length; i++) {
          const handle = tp.handles[i];
          if (!Array.isArray(handle.pos)) continue;
          const [hx, hy] = canvasToView(handle.pos[0], handle.pos[1]);
          if (handle.kind === "rotate") {
            c.beginPath();
            c.arc(hx, hy, 4.5, 0, Math.PI * 2);
            c.fillStyle = "#ffffff";
            c.fill();
            c.strokeStyle = "rgb(37, 99, 235)";
            c.lineWidth = 1.4;
            c.stroke();
            c.beginPath();
            c.arc(hx, hy, 1.4, 0, Math.PI * 2);
            c.fillStyle = "rgb(37, 99, 235)";
            c.fill();
          } else {
            c.beginPath();
            c.rect(hx - 3.5, hy - 3.5, 7, 7);
            c.fillStyle = "#ffffff";
            c.fill();
            c.strokeStyle = "rgb(37, 99, 235)";
            c.lineWidth = 1.3;
            c.stroke();
          }
        }
      } else {
        for (let i = 0; i < viewCorners.length; i++) {
          const [hx, hy] = viewCorners[i];
          c.beginPath();
          c.rect(hx - 3.5, hy - 3.5, 7, 7);
          c.fillStyle = "#ffffff";
          c.fill();
          c.strokeStyle = "rgb(37, 99, 235)";
          c.lineWidth = 1.3;
          c.stroke();
        }
      }

      // Blinking vector caret
      if ((!tp.has_selection || tp.has_preedit) && state.caretVisible) {
        if (Array.isArray(tp.caret) && tp.caret.length >= 2) {
          const p0 = canvasToView(tp.caret[0][0], tp.caret[0][1]);
          const p1 = canvasToView(tp.caret[1][0], tp.caret[1][1]);
          c.lineCap = "round";
          c.beginPath();
          c.moveTo(p0[0], p0[1]);
          c.lineTo(p1[0], p1[1]);
          c.lineWidth = 3.2;
          c.strokeStyle = "rgba(255, 255, 255, 0.90)";
          c.stroke();
          c.lineWidth = 1.8;
          c.strokeStyle = "rgb(24, 92, 232)";
          c.stroke();
        }
      }
      c.restore();
    }
  }

  function renderGlFrame() {
    if (!gl || glState.lost || !glState.program || state.viewW <= 0 || state.viewH <= 0) return;
    const vw = state.viewW;
    const vh = state.viewH;
    const dpr = state.dpr;
    const pxW = glCanvas.width;
    const pxH = glCanvas.height;
    const r = rulerSize();
    const paintW = Math.max(1, vw - r);
    const paintH = Math.max(1, vh - r);
    const cw = Math.max(1, state.canvasW);
    const ch = Math.max(1, state.canvasH);
    const z = Math.max(0.05, state.zoom);
    const rotRad = (state.rotationDeg * Math.PI) / 180;

    gl.viewport(0, 0, pxW, pxH);
    gl.useProgram(glState.program);
    gl.bindVertexArray(glState.vao);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, glState.tex);

    const effectiveScale = z * dpr;
    const filterTier = resolveCanvasFilterTier(
      state.canvasFilterMode,
      effectiveScale,
      cw,
      ch,
      state.rotationDeg
    );
    if (filterTier === FILTER_TIER_TRILINEAR_MIPMAP) {
      if (glState.mipmapsDirty && glState.texW > 0 && glState.texH > 0) {
        gl.generateMipmap(gl.TEXTURE_2D);
        glState.mipmapsDirty = false;
      }
      if (glState.texFilterMode !== FILTER_TIER_TRILINEAR_MIPMAP) {
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        glState.texFilterMode = FILTER_TIER_TRILINEAR_MIPMAP;
      }
    } else if (filterTier === FILTER_TIER_BILINEAR) {
      if (glState.texFilterMode !== FILTER_TIER_BILINEAR) {
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        glState.texFilterMode = FILTER_TIER_BILINEAR;
      }
    } else if (glState.texFilterMode !== FILTER_TIER_NEAREST) {
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      glState.texFilterMode = FILTER_TIER_NEAREST;
    }

    const chrome = currentCanvasChrome();
    const [bgR, bgG, bgB] = rgbFloatsFromPacked(chrome.backdrop, 0);
    const [bdR, bdG, bdB] = rgbFloatsFromPacked(chrome.paperBorder, 0);
    const showGrid =
      state.showPixelGrid ||
      state.propShowPixelGrid ||
      Boolean(state.overlay?.view?.pixel_grid_visible);

    const u = glState.u;
    gl.uniform2f(u.viewSizePx, pxW, pxH);
    gl.uniform1f(u.dpr, dpr);
    gl.uniform1f(u.rulerSize, r);
    gl.uniform2f(u.canvasSize, cw, ch);
    gl.uniform2f(u.center, r + paintW * 0.5 + state.panX, r + paintH * 0.5 + state.panY);
    gl.uniform1f(u.zoom, z);
    gl.uniform2f(u.rotSinCos, Math.sin(rotRad), Math.cos(rotRad));
    gl.uniform3f(u.backdropColor, bgR, bgG, bgB);
    gl.uniform3f(u.borderColor, bdR, bdG, bdB);
    gl.uniform1f(u.isDark, state.isDark ? 1.0 : 0.0);
    gl.uniform1f(u.showPixelGrid, showGrid ? 1.0 : 0.0);
    gl.uniform1f(u.hasPixels, state.hasPixels && glState.texW > 0 && glState.texH > 0 ? 1.0 : 0.0);

    gl.drawArrays(gl.TRIANGLES, 0, 3);
    state.needsGlDraw = false;
  }

  function renderOverlayFrame() {
    if (!overlayCtx || !overlayCanvas || state.viewW <= 0 || state.viewH <= 0) return;
    const vw = state.viewW;
    const vh = state.viewH;
    const dpr = state.dpr;
    const r = rulerSize();
    const paintW = Math.max(1, vw - r);
    const paintH = Math.max(1, vh - r);

    overlayCtx.setTransform(1, 0, 0, 1, 0, 0);
    overlayCtx.clearRect(0, 0, overlayCanvas.width, overlayCanvas.height);
    overlayCtx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // Vector overlays clipped to paintable region (right/below rulers)
    if (state.overlay) {
      overlayCtx.save();
      overlayCtx.beginPath();
      overlayCtx.rect(r, r, paintW, paintH);
      overlayCtx.clip();
      drawOverlays(overlayCtx, vw, vh);
      overlayCtx.restore();
    }

    // Studio darkroom pixel rulers (cached offscreen strips)
    drawPixelRulers(overlayCtx, vw, vh);
    state.needsOverlayDraw = false;
  }

  function renderFrame2D() {
    if (!ctx2d || state.viewW <= 0 || state.viewH <= 0) return;
    const vw = state.viewW;
    const vh = state.viewH;
    const dpr = state.dpr;

    ctx2d.setTransform(dpr, 0, 0, dpr, 0, 0);

    // 1. Neutral darkroom / light backdrop
    ctx2d.fillStyle = rgbCssFromPacked(currentCanvasChrome().backdrop, 0);
    ctx2d.fillRect(0, 0, vw, vh);

    const r = rulerSize();
    const paintW = Math.max(1, vw - r);
    const paintH = Math.max(1, vh - r);
    const cw = Math.max(1, state.canvasW);
    const ch = Math.max(1, state.canvasH);
    const z = Math.max(0.05, state.zoom);

    // Clip paintable region (right/below rulers)
    ctx2d.save();
    ctx2d.beginPath();
    ctx2d.rect(r, r, paintW, paintH);
    ctx2d.clip();

    // 2. Transformed canvas space
    ctx2d.save();
    ctx2d.translate(r + paintW * 0.5 + state.panX, r + paintH * 0.5 + state.panY);
    ctx2d.rotate((state.rotationDeg * Math.PI) / 180);
    ctx2d.scale(z, z);
    ctx2d.translate(-cw * 0.5, -ch * 0.5);

    // Lightweight paper elevation shadow (avoids costly per-frame 2D Canvas shadowBlur)
    const invZ = 1 / z;
    const pad1 = 4 * invZ;
    const pad2 = 1.5 * invZ;
    const offY = 2.5 * invZ;
    ctx2d.fillStyle = state.isDark ? "rgba(0, 0, 0, 0.22)" : "rgba(0, 0, 0, 0.06)";
    ctx2d.fillRect(-pad1, -pad1 + offY, cw + pad1 * 2, ch + pad1 * 2);
    ctx2d.fillStyle = state.isDark ? "rgba(0, 0, 0, 0.34)" : "rgba(0, 0, 0, 0.10)";
    ctx2d.fillRect(-pad2, -pad2 + offY * 0.5, cw + pad2 * 2, ch + pad2 * 2);

    // Clip to canvas bounds for checkerboard, composite image, and pixel grid
    ctx2d.save();
    ctx2d.beginPath();
    ctx2d.rect(0, 0, cw, ch);
    ctx2d.clip();

    // Checkerboard background (O(1) scaled pattern)
    const tile = Math.max(4, Math.ceil(12 / z));
    if (checkerPattern) {
      ctx2d.save();
      ctx2d.scale(tile, tile);
      ctx2d.fillStyle = checkerPattern;
      ctx2d.fillRect(0, 0, cw / tile + 1, ch / tile + 1);
      ctx2d.restore();
    } else {
      ctx2d.fillStyle = "rgb(255, 255, 255)";
      ctx2d.fillRect(0, 0, cw, ch);
    }

    // Composited RGBA canvas image (mirror & B&W proof are baked in by renderCompositeRgba)
    if (state.hasPixels && offW > 0 && offH > 0 && offscreen) {
      const filterTier = resolveCanvasFilterTier(
        state.canvasFilterMode,
        z * dpr,
        cw,
        ch,
        state.rotationDeg
      );
      if (filterTier === FILTER_TIER_TRILINEAR_MIPMAP) {
        ctx2d.imageSmoothingEnabled = true;
        ctx2d.imageSmoothingQuality = "high";
      } else if (filterTier === FILTER_TIER_BILINEAR) {
        ctx2d.imageSmoothingEnabled = true;
        ctx2d.imageSmoothingQuality = "medium";
      } else {
        ctx2d.imageSmoothingEnabled = false;
      }
      const scale = filterTier === FILTER_TIER_TRILINEAR_MIPMAP ? z * dpr : 1;
      const source = reducedSurface2D(scale);
      const step = 2 ** mip2d.length;
      ctx2d.drawImage(source, 0, 0, offW / step, offH / step, 0, 0, cw, ch);
    }

    // Pixel grid when zoomed >= 4x (culled to visible canvas bounds)
    const showGrid =
      state.showPixelGrid ||
      state.propShowPixelGrid ||
      Boolean(state.overlay?.view?.pixel_grid_visible);
    if (showGrid && z >= 4.0) {
      const c0 = viewToCanvas(r, r);
      const c1 = viewToCanvas(vw, r);
      const c2 = viewToCanvas(vw, vh);
      const c3 = viewToCanvas(r, vh);
      const minX = Math.max(1, Math.floor(Math.min(c0[0], c1[0], c2[0], c3[0])));
      const maxX = Math.min(cw - 1, Math.ceil(Math.max(c0[0], c1[0], c2[0], c3[0])));
      const minY = Math.max(1, Math.floor(Math.min(c0[1], c1[1], c2[1], c3[1])));
      const maxY = Math.min(ch - 1, Math.ceil(Math.max(c0[1], c1[1], c2[1], c3[1])));

      if (maxX >= minX || maxY >= minY) {
        ctx2d.strokeStyle = "rgba(128, 128, 140, 0.35)";
        ctx2d.lineWidth = 1 / z;
        ctx2d.beginPath();
        for (let gx = minX; gx <= maxX; gx++) {
          ctx2d.moveTo(gx, Math.max(0, minY - 1));
          ctx2d.lineTo(gx, Math.min(ch, maxY + 1));
        }
        for (let gy = minY; gy <= maxY; gy++) {
          ctx2d.moveTo(Math.max(0, minX - 1), gy);
          ctx2d.lineTo(Math.min(cw, maxX + 1), gy);
        }
        ctx2d.stroke();
      }
    }
    ctx2d.restore(); // end canvas clip

    // Crisp 1px canvas border
    ctx2d.strokeStyle = rgbCssFromPacked(currentCanvasChrome().paperBorder, 0);
    ctx2d.lineWidth = 1 / z;
    ctx2d.strokeRect(0, 0, cw, ch);

    ctx2d.restore(); // end canvas transform

    // 3. Screen-space vector overlays
    drawOverlays(ctx2d, vw, vh);

    ctx2d.restore(); // end paintable clip

    // 4. Studio darkroom pixel rulers
    drawPixelRulers(ctx2d, vw, vh);

    state.needsGlDraw = false;
    state.needsOverlayDraw = false;
  }

  // ===========================================================================
  // WebGL 2 Context Loss / Restore
  // ===========================================================================

  const onWebGLContextLost = (e) => {
    e.preventDefault();
    glState.lost = true;
    glState.texW = 0;
    glState.texH = 0;
    glState.mipmapsDirty = true;
    glState.texFilterMode = -1;
  };

  const onWebGLContextRestored = () => {
    if (!useWebGL2 || !gl) return;
    if (initWebGLResources()) {
      state.hasPixels = false;
      state.lastPixelRev = -1;
      const bridge = getBridge();
      if (bridge && typeof bridge.invalidatePresent === "function") {
        bridge.invalidatePresent();
      }
      state.needsSync = true;
      state.needsGlDraw = true;
      state.needsOverlayDraw = true;
    }
  };

  if (useWebGL2) {
    glCanvas.addEventListener("webglcontextlost", onWebGLContextLost);
    glCanvas.addEventListener("webglcontextrestored", onWebGLContextRestored);
  }

  // ===========================================================================
  // ResizeObserver & HiDPI Sync
  // ===========================================================================

  function syncCanvasSize() {
    const rect = container.getBoundingClientRect();
    const w = Math.max(0, rect.width);
    const h = Math.max(0, rect.height);
    const dpr = Math.min(Math.max(window.devicePixelRatio || 1, 1), 4);
    const pxW = Math.max(1, Math.round(w * dpr));
    const pxH = Math.max(1, Math.round(h * dpr));
    refreshCanvasRect();
    if (
      Math.abs(w - state.viewW) > 0.25 ||
      Math.abs(h - state.viewH) > 0.25 ||
      dpr !== state.dpr ||
      glCanvas.width !== pxW ||
      glCanvas.height !== pxH ||
      (overlayCanvas && (overlayCanvas.width !== pxW || overlayCanvas.height !== pxH))
    ) {
      state.viewW = w;
      state.viewH = h;
      state.dpr = dpr;
      glCanvas.width = pxW;
      glCanvas.height = pxH;
      if (overlayCanvas) {
        overlayCanvas.width = pxW;
        overlayCanvas.height = pxH;
      }
      rulerCacheKey = "";
      state.needsSync = true;
      state.needsGlDraw = true;
      state.needsOverlayDraw = true;
      updateCompositorCursorAndHairlines();
    }
    reportViewportSizeIfNeeded(getBridge());
  }

  const invalidateCanvasRect = () => {
    cachedRect.valid = false;
  };

  const scheduleResizeSync = () => {
    cachedRect.valid = false;
    if (state.resizeRafId || state.destroyed) return;
    state.resizeRafId = requestAnimationFrame(() => {
      state.resizeRafId = 0;
      if (!state.destroyed) {
        syncCanvasSize();
      }
    });
  };

  const ro = new ResizeObserver(scheduleResizeSync);
  ro.observe(container);

  // ===========================================================================
  // Pointer, Stylus, Touch Pinch/Pan/Rotate & Wheel Input
  // ===========================================================================

  function computeTouchStats() {
    const pts = Array.from(state.activeTouches.values());
    if (pts.length < 2) return null;
    const p0 = pts[0];
    const p1 = pts[1];
    const cx = (p0.x + p1.x) * 0.5;
    const cy = (p0.y + p1.y) * 0.5;
    const dx = p1.x - p0.x;
    const dy = p1.y - p0.y;
    const dist = Math.max(1, Math.hypot(dx, dy));
    const angle = Math.atan2(dy, dx);
    return { cx, cy, dist, angle };
  }

  function dispatchPointer(
    bridge,
    kind,
    x,
    y,
    pressure,
    tiltX,
    tiltY,
    barrelRotationDeg,
    deviceType,
    modifiers,
    timestampMs
  ) {
    const rot = Number.isFinite(barrelRotationDeg) ? barrelRotationDeg : 0;
    const prevLiveDiam =
      typeof bridge.liveBrushCursorDiameter === "function"
        ? Number(bridge.liveBrushCursorDiameter())
        : 0;
    const res =
      typeof bridge.pointerEventExt === "function"
        ? bridge.pointerEventExt(
            kind,
            x,
            y,
            pressure,
            tiltX,
            tiltY,
            rot,
            deviceType,
            modifiers,
            timestampMs
          )
        : bridge.pointerEvent(
            kind,
            x,
            y,
            pressure,
            tiltX,
            tiltY,
            deviceType,
            modifiers,
            timestampMs
          );
    const nextLiveDiam =
      typeof bridge.liveBrushCursorDiameter === "function"
        ? Number(bridge.liveBrushCursorDiameter())
        : 0;
    if (nextLiveDiam !== prevLiveDiam) {
      updateCompositorCursorAndHairlines();
    }
    return res;
  }

  const isIPadOS =
    typeof navigator !== "undefined" &&
    (/iPad|iPhone|iPod/.test(navigator.userAgent || "") ||
      (navigator.platform === "MacIntel" && (navigator.maxTouchPoints || 0) > 1));

  // iPadOS Safari/WebKit exposes raw linear Apple Pencil `UITouch.force / maximumPossibleForce (~4.17)`,
  // where light sketching outputs ~0.02–0.08, normal drawing sits at ~0.12–0.25, and 0.50 already
  // exceeds typical desktop Wacom max force (~350 gf). Apply Stevens'-law ergonomic normalization
  // (0.50 -> 1.0, gamma 0.55) on iPadOS only so Apple Pencil matches desktop pen tablet feel;
  // desktop Wacom/Huion tablets remain 100% raw unmodified pressure.
  function normalizeHardwarePenPressure(rawP) {
    const p = clamp(rawP, 0, 1);
    if (!isIPadOS || p <= 0) return p;
    return Math.pow(Math.min(1.0, p / 0.5), 0.55);
  }

  function pointerDeviceInfo(e, fallbackType = null) {
    const pType = e.pointerType || fallbackType || "mouse";
    const mozSrc = typeof e.mozInputSource === "number" ? e.mozInputSource : 0;
    const hasRealFloatPressure =
      Number.isFinite(e.pressure) &&
      e.pressure > 0.0005 &&
      e.pressure < 0.9995 &&
      Math.abs(e.pressure - 0.5) > 0.002;
    const hasTilt =
      (Number.isFinite(e.tiltX) && e.tiltX !== 0) ||
      (Number.isFinite(e.tiltY) && e.tiltY !== 0);
    const treatAsPen =
      pType === "pen" ||
      mozSrc === 2 || // MouseEvent.MOZ_SOURCE_PEN (Firefox Linux GTK fallback)
      mozSrc === 4 || // MouseEvent.MOZ_SOURCE_ERASER
      (pType !== "touch" && (hasRealFloatPressure || hasTilt)) ||
      (fallbackType === "pen" && (pType === "mouse" || pType === ""));
    if (treatAsPen) {
      const isEraser = (e.buttons & 32) !== 0 || e.button === 5 || mozSrc === 4;
      const dev = isEraser ? DEVICE_STYLUS_ERASER : DEVICE_STYLUS;
      const rawP = Number.isFinite(e.pressure) ? clamp(e.pressure, 0, 1) : 1.0;
      const pressure = state.stylusPressureEnabled
        ? normalizeHardwarePenPressure(rawP)
        : 1.0;
      const tiltX = clamp((Number(e.tiltX) || 0) / 90, -1, 1);
      const tiltY = clamp((Number(e.tiltY) || 0) / 90, -1, 1);
      const barrelRotationDeg = Number.isFinite(e.twist) ? Number(e.twist) : 0;
      return { dev, isEraser, pressure, rawPressure: rawP, tiltX, tiltY, barrelRotationDeg };
    }
    if (pType === "touch") {
      return { dev: DEVICE_TOUCH, isEraser: false, pressure: 1.0, rawPressure: 1.0, tiltX: 0, tiltY: 0, barrelRotationDeg: 0 };
    }
    return { dev: DEVICE_MOUSE, isEraser: false, pressure: 1.0, rawPressure: 1.0, tiltX: 0, tiltY: 0, barrelRotationDeg: 0 };
  }

  const UI_TOUCH_GUARD_COOLDOWN_MS = 220;
  const UI_TOUCH_GUARD_CLICK_SUPPRESS_MS = 450;

  function isStylusDevice(dev) {
    return dev === DEVICE_STYLUS || dev === DEVICE_STYLUS_ERASER;
  }

  function armUiTouchGuardCooldown() {
    state.uiTouchGuardCooldownUntil = Math.max(
      state.uiTouchGuardCooldownUntil,
      performance.now() + UI_TOUCH_GUARD_COOLDOWN_MS
    );
  }

  function isUiTouchGuardActiveNow() {
    return (
      state.blockUiTouchWhileDrawing &&
      (state.activeDrawing ||
        state.viewPanning ||
        state.viewRotating ||
        state.penHoverActive ||
        performance.now() < state.uiTouchGuardCooldownUntil)
    );
  }

  const onContextMenu = (e) => {
    e.preventDefault();
  };

  const onPointerEnter = (e) => {
    const info = pointerDeviceInfo(e);
    if (
      isStylusDevice(info.dev) &&
      (state.activePointerId === null || state.activePointerType === "pen")
    ) {
      state.penHoverActive = true;
    }
  };

  // Let the browser compile the first dab and partial upload off the input
  // path. No work is scheduled until a real canvas has been presented.
  let canPrepareBrush = true;
  const hasBrushIdle = typeof window.requestIdleCallback === "function" &&
    typeof window.cancelIdleCallback === "function";
  let brushIdle = null;
  function stopBrushPreparation() {
    canPrepareBrush = false;
    if (brushIdle !== null) {
      window.cancelIdleCallback(brushIdle);
      brushIdle = null;
    }
  }

  function readPixelRev(bridge) {
    return bridge && typeof bridge.pixelRevision === "function"
      ? Number(bridge.pixelRevision())
      : -1;
  }

  function readOverlayRev(bridge) {
    return bridge && typeof bridge.overlayRevision === "function"
      ? Number(bridge.overlayRevision())
      : -1;
  }

  function canTriggerSingleFingerDoubleTapUndo(bridge, touchDrawEnabled, tool) {
    if (state.modalOpen || isTextEditing(bridge)) return false;
    if (!touchDrawEnabled) return true;
    return (
      tool !== "text" &&
      tool !== "curve_pen" &&
      tool !== "vector_pen" &&
      tool !== "perspective_pen" &&
      tool !== "selection"
    );
  }

  function didSingleTapCommitUndo(bridge, track) {
    if (!bridge || !track || !track.touchDrawAtDown) return false;
    const tool = track.toolAtDown;
    if (tool === "selection_pen" || tool === "magic_wand") {
      return readOverlayRev(bridge) !== track.overlayRevBefore;
    }
    if (
      tool === "pen" ||
      tool === "eraser" ||
      tool === "intersect_eraser" ||
      tool === "spray" ||
      tool === "scatter" ||
      tool === "smudge" ||
      tool === "grab" ||
      tool === "liquify" ||
      tool === "bucket" ||
      tool === "enclose_fill" ||
      tool === "shape" ||
      tool === "layer_adjust"
    ) {
      return readPixelRev(bridge) !== track.pixelRevBefore;
    }
    return false;
  }

  function triggerUnifiedUndo(bridge) {
    if (actions && typeof actions.undo === "function") {
      actions.undo();
    } else if (bridge) {
      bridge.gesture(GESTURE_TWO_FINGER_TAP_UNDO, 1, 0, 0, 0);
    }
    state.needsSync = true;
    state.needsGlDraw = true;
    state.needsOverlayDraw = true;
    scheduleThumbnailFlush();
  }

  function triggerUnifiedRedo(bridge) {
    if (actions && typeof actions.redo === "function") {
      actions.redo();
    } else if (bridge) {
      bridge.gesture(GESTURE_THREE_FINGER_TAP_REDO, 1, 0, 0, 0);
    }
    state.needsSync = true;
    state.needsGlDraw = true;
    state.needsOverlayDraw = true;
    scheduleThumbnailFlush();
  }

  const onCanvasTouchStart = (e) => {
    const bridge = getBridge();
    if (!isTextEditing(bridge) && activeTool() !== "text") {
      e.preventDefault();
    }
    clearNonInputSelection();
  };

  const onCanvasTouchMove = (e) => {
    const bridge = getBridge();
    if (!isTextEditing(bridge) && activeTool() !== "text") {
      e.preventDefault();
    }
  };

  const onSafariGesture = (e) => {
    e.preventDefault();
  };

  const onPointerDown = (e) => {
    if (canPrepareBrush) stopBrushPreparation();
    const initialInfo = pointerDeviceInfo(e);
    if (
      state.blockUiTouchWhileDrawing &&
      state.penHoverActive &&
      initialInfo.dev === DEVICE_TOUCH
    ) {
      e.preventDefault();
      return;
    }

    cancelThumbnailFlush();
    refreshCanvasRect();
    const bridge = getBridge();
    const [vx, vy] = localPoint(e);
    const r = rulerSize();

    if (!isTextEditing(bridge)) {
      container.focus({ preventScroll: true });
      clearNonInputSelection();
    } else {
      imeProxy.setAttribute("data-misarin-ime-proxy", "editing");
      imeProxy.readOnly = false;
      imeProxy.focus({ preventScroll: true });
    }

    if (e.pointerType !== "touch") {
      state.singleTouchTrack = null;
      state.lastSingleTouchTap = null;
    }

    // Track touch pointers for 2-finger pinch/pan/rotate, 2/3-finger tap undo/redo,
    // and single-finger double-tap undo
    if (e.pointerType === "touch") {
      const now = performance.now();
      state.activeTouches.set(e.pointerId, { startX: vx, startY: vy, x: vx, y: vy, downTime: now });
      state.maxTouchCount = Math.max(state.maxTouchCount, state.activeTouches.size);
      if (state.activeTouches.size === 1 && !state.touchMultiActive) {
        state.touchMultiActive = false;
        state.touchMultiCancelled = false;
        state.touchMultiTapEligible = false;
        state.touchMultiTransformLocked = false;
        state.touchMultiEverReleasedFinger = false;
        state.touchMultiMaxTravel = 0;
        state.touchMultiStartTime = now;
        const tool = activeTool();
        const inPaintArea = vx >= r && vy >= r;
        const inPostTransformCooldown =
          now - state.lastMultiTouchTransformEndMs < POST_MULTITOUCH_TRANSFORM_COOLDOWN_MS;
        const allowDoubleTap =
          inPaintArea &&
          !inPostTransformCooldown &&
          canTriggerSingleFingerDoubleTapUndo(bridge, state.touchDrawingEnabled, tool);
        if (allowDoubleTap) {
          const prevTap = state.lastSingleTouchTap;
          const pendingDoubleTap =
            prevTap !== null &&
            now - prevTap.upTime <= DOUBLE_TAP_MAX_GAP_MS &&
            Math.hypot(vx - prevTap.x, vy - prevTap.y) <= DOUBLE_TAP_MAX_DIST_PX;
          state.singleTouchTrack = {
            pointerId: e.pointerId,
            startX: vx,
            startY: vy,
            downTime: now,
            maxTravel: 0,
            pixelRevBefore: readPixelRev(bridge),
            overlayRevBefore: readOverlayRev(bridge),
            pendingDoubleTap,
            toolAtDown: tool,
            touchDrawAtDown: state.touchDrawingEnabled,
          };
        } else {
          state.singleTouchTrack = null;
          state.lastSingleTouchTap = null;
        }
      }
      if (state.activeTouches.size >= 2 || state.touchMultiActive) {
        state.singleTouchTrack = null;
        state.lastSingleTouchTap = null;
        if (!state.touchMultiActive) {
          state.touchMultiActive = true;
          let earliestDown = now;
          state.touchMultiMaxTravel = 0;
          state.touchMultiCancelled = false;
          state.touchMultiEverReleasedFinger = false;
          for (const t of state.activeTouches.values()) {
            if (typeof t.downTime === "number" && t.downTime < earliestDown) {
              earliestDown = t.downTime;
            }
            const distFromStart = Math.hypot(t.x - t.startX, t.y - t.startY);
            if (distFromStart > state.touchMultiMaxTravel) {
              state.touchMultiMaxTravel = distFromStart;
            }
          }
          state.touchMultiStartTime = earliestDown;
          const staggerMs = now - earliestDown;
          state.touchMultiTapEligible =
            staggerMs >= 0 &&
            staggerMs <= MULTI_TAP_MAX_STAGGER_MS &&
            state.touchMultiMaxTravel <= MULTI_TAP_MAX_TRAVEL_PX;
          state.touchMultiTransformLocked = !state.touchMultiTapEligible;
          const stats = computeTouchStats();
          if (stats) {
            state.pinchActive = true;
            state.pinchInitCx = stats.cx;
            state.pinchInitCy = stats.cy;
            state.pinchInitDist = stats.dist;
            state.pinchInitAngle = stats.angle;
            state.pinchPrevCx = stats.cx;
            state.pinchPrevCy = stats.cy;
            state.pinchPrevDist = stats.dist;
            state.pinchPrevAngle = stats.angle;
          }
        } else {
          if (state.touchMultiEverReleasedFinger) {
            state.touchMultiTapEligible = false;
            state.touchMultiTransformLocked = true;
          } else if (now - state.touchMultiStartTime > MULTI_TAP_MAX_STAGGER_MS) {
            state.touchMultiTapEligible = false;
          }
          const stats = computeTouchStats();
          if (stats) {
            state.pinchActive = true;
            state.pinchPrevCx = stats.cx;
            state.pinchPrevCy = stats.cy;
            state.pinchPrevDist = stats.dist;
            state.pinchPrevAngle = stats.angle;
            if (!state.touchMultiTransformLocked && state.pinchInitDist <= 0) {
              state.pinchInitCx = stats.cx;
              state.pinchInitCy = stats.cy;
              state.pinchInitDist = stats.dist;
              state.pinchInitAngle = stats.angle;
            }
          }
        }
        // Cancel any in-flight single-finger stroke
        if (state.activeDrawing && bridge) {
          bridge.pointerEvent(POINTER_CANCEL, 0, 0, 0, 0, 0, DEVICE_TOUCH, 0, nowMs());
          state.activeDrawing = false;
          state.activePointerId = null;
          state.lastContactCanvasPos = null;
          armUiTouchGuardCooldown();
          state.needsSync = true;
          state.needsGlDraw = true;
        }
        try {
          container.setPointerCapture(e.pointerId);
        } catch {
          // Ignore capture errors
        }
        updateCompositorCursorAndHairlines();
        e.preventDefault();
        return;
      }
      if (!state.touchDrawingEnabled) {
        e.preventDefault();
        try {
          container.setPointerCapture(e.pointerId);
        } catch {
          // Ignore
        }
        return;
      }
    }

    if (vx < r || vy < r) return;
    if (!bridge) return;

    e.preventDefault();
    try {
      container.setPointerCapture(e.pointerId);
    } catch {
      // Ignore capture errors
    }

    state.hoverViewPos = hoverPosInPaintArea(vx, vy);
    state.activePointerId = e.pointerId;
    state.activePointerButton = e.button;
    state.activePointerType = e.pointerType || "mouse";
    state.lastDragX = vx;
    state.lastDragY = vy;
    updateCompositorCursorAndHairlines();

    // Multi-click text selection (2=word, 3=line, 4+=select all)
    if (
      e.button === 0 &&
      e.detail >= 2 &&
      isTextEditing(bridge) &&
      activeTool() !== "hand" &&
      activeTool() !== "rotate" &&
      typeof bridge.textPointerClick === "function"
    ) {
      const [cx, cy] = viewToCanvas(vx, vy);
      state.hoverCanvasPos = [cx, cy];
      const count = Math.min(4, e.detail);
      if (bridge.textPointerClick(cx, cy, count, Boolean(e.shiftKey))) {
        state.textMultiClickActive = true;
        syncAfterInput(bridge);
        return;
      }
    }
    state.textMultiClickActive = false;

    const { dev, isEraser, pressure, rawPressure, tiltX, tiltY, barrelRotationDeg } = pointerDeviceInfo(e);
    state.activeStylusDev = dev;
    state.lastPenPressure =
      (dev === DEVICE_STYLUS || dev === DEVICE_STYLUS_ERASER) &&
      (isIPadOS || Math.abs(rawPressure - 0.5) > 0.002) &&
      rawPressure > 0.0005
        ? pressure
        : null;
    let mods = eventModifiers(e, bridge);
    const isRightClick = e.button === 2;
    const isMiddleClick = e.button === 1;
    const altHeld = isRightClick || (mods & MOD_ALT) !== 0;

    // Middle-button / Space+drag / Hand tool -> screen-space pan
    if (
      isMiddleClick ||
      (!isEraser &&
        !altHeld &&
        ((state.spacePressed && !isTextEditing(bridge)) || activeTool() === "hand"))
    ) {
      state.viewPanning = true;
      syncCursorStyle(bridge);
      updateCompositorCursorAndHairlines();
      return;
    }

    // Rotate tool -> screen-space rotation around viewport paint center
    if (!isEraser && !altHeld && e.button === 0 && activeTool() === "rotate") {
      state.viewRotating = true;
      const [centerX, centerY] = viewportPaintCenter();
      state.rotateLastAngle = Math.atan2(vy - centerY, vx - centerX);
      syncCursorStyle(bridge);
      updateCompositorCursorAndHairlines();
      return;
    }

    if (isRightClick) {
      mods |= MOD_ALT | MOD_SECONDARY;
    }

    const [cx, cy] = viewToCanvas(vx, vy);
    state.hoverCanvasPos = [cx, cy];
    state.lastContactCanvasPos = [cx, cy];
    state.lastContactDev = dev;
    state.activeDrawing = true;
    const tool = activeTool();
    const wasText = tool === "text" || isTextEditing(bridge);
    const changed = dispatchPointer(
      bridge,
      POINTER_DOWN,
      cx,
      cy,
      pressure,
      tiltX,
      tiltY,
      barrelRotationDeg,
      dev,
      mods,
      nowMs()
    );
    // Submit first ink in the pointer task. Moves still coalesce on the
    // frame clock, and text keeps IME focus inside the user gesture.
    if (wasText || isTextEditing(bridge)) {
      syncAfterInput(bridge);
    } else {
      syncCursorStyle(bridge);
      state.needsSync = true;
      if (changed && !altHeld && state.hasPixels && (isEraser || tool === "pen" || tool === "eraser" || tool === "intersect_eraser")) {
        pullViewport(bridge);
        if (state.needsGlDraw) {
          if (useWebGL2) renderGlFrame();
          else renderFrame2D();
        }
      } else {
        state.needsGlDraw = true;
      }
    }
  };

  const onPointerMove = (e) => {
    const bridge = getBridge();
    const [vx, vy] = localPoint(e);

    if (state.activePointerId === null || state.activePointerType === "pen") {
      const moveInfo = pointerDeviceInfo(e);
      if (isStylusDevice(moveInfo.dev)) {
        state.penHoverActive = true;
      }
    }

    // Update active touch map for pinch/pan/rotate & single-finger tap travel tracking
    if (e.pointerType === "touch" && state.activeTouches.has(e.pointerId)) {
      const entry = state.activeTouches.get(e.pointerId);
      entry.x = vx;
      entry.y = vy;
      const travel = Math.hypot(vx - entry.startX, vy - entry.startY);
      if (state.touchMultiActive) {
        if (travel > state.touchMultiMaxTravel) {
          state.touchMultiMaxTravel = travel;
        }
        if (state.touchMultiMaxTravel > MULTI_TAP_MAX_TRAVEL_PX) {
          state.touchMultiTapEligible = false;
        }
        if (state.pinchActive && state.activeTouches.size >= 2) {
          const stats = computeTouchStats();
          if (stats && bridge) {
            if (!state.touchMultiTransformLocked) {
              const centroidDist = Math.hypot(
                stats.cx - state.pinchInitCx,
                stats.cy - state.pinchInitCy
              );
              const spanDelta = Math.abs(stats.dist - state.pinchInitDist);
              const scaleRatio =
                state.pinchInitDist >= MULTI_TAP_MIN_SCALE_SPAN_PX
                  ? Math.max(
                      stats.dist / state.pinchInitDist,
                      state.pinchInitDist / Math.max(1, stats.dist)
                    )
                  : 1;
              const rotDelta = Math.abs(wrapAngleRad(stats.angle - state.pinchInitAngle));
              const elapsed = performance.now() - state.touchMultiStartTime;
              if (
                !state.touchMultiTapEligible ||
                state.touchMultiMaxTravel > MULTI_TAP_MAX_TRAVEL_PX ||
                centroidDist > MULTI_TAP_MAX_CENTROID_PX ||
                spanDelta > MULTI_TAP_MAX_SPAN_DELTA_PX ||
                scaleRatio > 1 + MULTI_TAP_MAX_SCALE_DELTA ||
                rotDelta > MULTI_TAP_MAX_ROTATION_RAD ||
                elapsed > MULTI_TAP_MAX_DURATION_MS
              ) {
                state.touchMultiTransformLocked = true;
                state.touchMultiTapEligible = false;
              }
            }
            if (state.touchMultiTransformLocked) {
              const dx = stats.cx - state.pinchPrevCx;
              const dy = stats.cy - state.pinchPrevCy;
              const scale = stats.dist / Math.max(1, state.pinchPrevDist);
              const dAngle = wrapAngleRad(stats.angle - state.pinchPrevAngle);
              const [centerX, centerY] = viewportPaintCenter();
              const focalDx = stats.cx - centerX;
              const focalDy = stats.cy - centerY;
              bridge.gestureAt(
                GESTURE_PINCH_PAN_ROTATE,
                scale,
                dAngle,
                dx,
                dy,
                focalDx,
                focalDy
              );
              state.pinchPrevCx = stats.cx;
              state.pinchPrevCy = stats.cy;
              state.pinchPrevDist = stats.dist;
              state.pinchPrevAngle = stats.angle;
              state.needsSync = true;
              state.needsGlDraw = true;
              state.needsOverlayDraw = true;
            }
          }
        }
        e.preventDefault();
        return;
      }
      if (state.singleTouchTrack && state.singleTouchTrack.pointerId === e.pointerId) {
        if (travel > state.singleTouchTrack.maxTravel) {
          state.singleTouchTrack.maxTravel = travel;
        }
        if (state.singleTouchTrack.maxTravel > SINGLE_TAP_MAX_TRAVEL_PX) {
          state.singleTouchTrack.pendingDoubleTap = false;
          state.lastSingleTouchTap = null;
        }
      }
      if (!state.touchDrawingEnabled) {
        e.preventDefault();
        return;
      }
    }

    const nextHover = hoverPosInPaintArea(vx, vy);
    const inPaint = nextHover !== null;
    state.hoverViewPos = nextHover;
    if (!bridge) {
      syncCursorStyle(null);
      updateCompositorCursorAndHairlines();
      return;
    }

    // Active pan
    if (state.viewPanning && e.pointerId === state.activePointerId) {
      const dx = vx - state.lastDragX;
      const dy = vy - state.lastDragY;
      state.lastDragX = vx;
      state.lastDragY = vy;
      updateCompositorCursorAndHairlines();
      if (Math.abs(dx) > 0 || Math.abs(dy) > 0) {
        bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, 1, 0, dx, dy, 0, 0);
        state.needsSync = true;
        state.needsGlDraw = true;
        state.needsOverlayDraw = true;
      }
      return;
    }

    // Active rotate
    if (state.viewRotating && e.pointerId === state.activePointerId) {
      updateCompositorCursorAndHairlines();
      const [centerX, centerY] = viewportPaintCenter();
      if (Math.hypot(vx - centerX, vy - centerY) >= 4) {
        const angle = Math.atan2(vy - centerY, vx - centerX);
        if (state.rotateLastAngle !== null) {
          const dAngle = wrapAngleRad(angle - state.rotateLastAngle);
          if (Math.abs(dAngle) > 1e-6) {
            bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, 1, dAngle, 0, 0, 0, 0);
            state.needsSync = true;
            state.needsGlDraw = true;
            state.needsOverlayDraw = true;
          }
        }
        state.rotateLastAngle = angle;
      }
      return;
    }

    // Active drawing stroke (use coalesced events; update GPU-composited cursor immediately;
    // never pull pixels or redraw overlayCanvas here — rAF batches WebGL texSubImage2D once per frame)
    if (
      state.activeDrawing &&
      !state.textMultiClickActive &&
      e.pointerId === state.activePointerId
    ) {
      const isScene3dDrag =
        typeof bridge.isScene3dCameraDragging === "function" &&
        bridge.isScene3dCameraDragging();
      const events =
        !isScene3dDrag && typeof e.getCoalescedEvents === "function"
          ? e.getCoalescedEvents()
          : null;
      const list = events && events.length > 0 ? events : [e];
      const baseTs = nowMs();
      const parentInfo = pointerDeviceInfo(e, state.activePointerType);
      const parentIsPen =
        parentInfo.dev === DEVICE_STYLUS || parentInfo.dev === DEVICE_STYLUS_ERASER;
      if (parentIsPen) {
        state.activePointerType = "pen";
        state.activeStylusDev = parentInfo.dev;
      }
      // Firefox on Linux can report fallback W3C 0.5 (or 0.0) pressure on coalesced
      // events, and iPadOS Safari can report 0.0 pressure on coalesced sub-events
      // (including single-element coalesced lists) while the outer event holds real force.
      const parentHasRealNonHalf =
        parentIsPen &&
        state.stylusPressureEnabled &&
        (isIPadOS
          ? parentInfo.rawPressure > 0.0005
          : Math.abs(parentInfo.rawPressure - 0.5) > 0.005);
      let coalescedPressurePoisoned = false;
      if (parentHasRealNonHalf && list.length >= 1) {
        for (let i = 0; i < list.length; i++) {
          const cp = Number.isFinite(list[i].pressure) ? list[i].pressure : 0.0;
          if (
            (!isIPadOS && Math.abs(cp - 0.5) < 0.002) ||
            (parentInfo.rawPressure > 0.0005 && cp <= 0.0001)
          ) {
            coalescedPressurePoisoned = true;
            break;
          }
        }
      }
      const batchStartPressure =
        state.lastPenPressure !== null ? state.lastPenPressure : parentInfo.pressure;
      for (let i = 0; i < list.length; i++) {
        const ev = list[i];
        const [ex, ey] = localPoint(ev);
        state.hoverViewPos = [ex, ey];
        // Each coalesced crop sample can move or rotate the next viewport.
        if (activeTool() === "crop") pullViewport(bridge);
        const [cx, cy] = viewToCanvas(ex, ey);
        state.hoverCanvasPos = [cx, cy];
        const info = pointerDeviceInfo(ev, state.activePointerType);
        const dev = parentIsPen ? parentInfo.dev : info.dev;
        let pressure = info.pressure;
        if (coalescedPressurePoisoned) {
          const t = (i + 1) / list.length;
          pressure = clamp(
            batchStartPressure + (parentInfo.pressure - batchStartPressure) * t,
            0,
            1
          );
        } else if (
          parentIsPen &&
          state.stylusPressureEnabled &&
          info.rawPressure <= 0.0001 &&
          parentInfo.rawPressure > 0.0005
        ) {
          pressure = parentInfo.pressure;
        }
        const tiltX = Number.isFinite(ev.tiltX) && ev.tiltX !== 0 ? info.tiltX : parentInfo.tiltX;
        const tiltY = Number.isFinite(ev.tiltY) && ev.tiltY !== 0 ? info.tiltY : parentInfo.tiltY;
        const barrelRotationDeg =
          Number.isFinite(ev.twist) && ev.twist !== 0
            ? info.barrelRotationDeg
            : parentInfo.barrelRotationDeg;
        let mods = eventModifiers(ev, bridge);
        if (state.activePointerButton === 2) mods |= MOD_ALT | MOD_SECONDARY;
        const ts =
          list.length > 1
            ? baseTs - (list.length - 1 - i) * 0.5
            : baseTs;
        state.lastContactCanvasPos = [cx, cy];
        state.lastContactDev = dev;
        dispatchPointer(
          bridge,
          POINTER_MOVE,
          cx,
          cy,
          pressure,
          tiltX,
          tiltY,
          barrelRotationDeg,
          dev,
          mods,
          ts
        );
      }
      if (parentIsPen && state.stylusPressureEnabled) {
        if (
          (isIPadOS && parentInfo.rawPressure > 0.0005) ||
          (!isIPadOS && Math.abs(parentInfo.rawPressure - 0.5) > 0.002) ||
          state.lastPenPressure !== null
        ) {
          state.lastPenPressure = parentInfo.pressure;
        }
      }
      updateCompositorCursorAndHairlines();
      state.needsSync = true;
      state.needsGlDraw = true;
      return;
    }

    // Hover motion (when no active stroke) — zero-latency compositor cursor, no forced canvas redraw
    if (state.activePointerId === null) {
      syncCursorStyle(bridge);
      updateCompositorCursorAndHairlines();
      const [cx, cy] = viewToCanvas(vx, vy);
      state.hoverCanvasPos = inPaint ? [cx, cy] : null;
      const mods = eventModifiers(e, bridge);
      const dev =
        e.pointerType === "pen"
          ? DEVICE_STYLUS
          : e.pointerType === "touch"
            ? DEVICE_TOUCH
            : DEVICE_MOUSE;
      const hoverRot = dev === DEVICE_STYLUS && Number.isFinite(e.twist) ? Number(e.twist) : 0;
      dispatchPointer(bridge, POINTER_HOVER, cx, cy, 0, 0, 0, hoverRot, dev, mods, nowMs());
      state.needsSync = true;
    }
  };

  function finishPointer(e, isCancel) {
    const bridge = getBridge();
    const [vx, vy] = localPoint(e);

    if (isCancel && state.penHoverActive) {
      const cancelInfo = pointerDeviceInfo(e, state.activePointerType);
      if (isStylusDevice(cancelInfo.dev) || e.pointerType === "pen") {
        state.penHoverActive = false;
        armUiTouchGuardCooldown();
      }
    }

    let singleTouchTrack = null;
    let isQuickSingleTap = false;
    let singleTapUpTime = 0;

    if (e.pointerType === "touch") {
      const entry = state.activeTouches.get(e.pointerId);
      const finalTravel = entry ? Math.hypot(vx - entry.startX, vy - entry.startY) : 0;
      state.activeTouches.delete(e.pointerId);

      if (state.touchMultiActive) {
        if (finalTravel > state.touchMultiMaxTravel) {
          state.touchMultiMaxTravel = finalTravel;
        }
        if (state.touchMultiMaxTravel > MULTI_TAP_MAX_TRAVEL_PX) {
          state.touchMultiTapEligible = false;
        }
        if (isCancel) {
          state.touchMultiCancelled = true;
          state.touchMultiTapEligible = false;
        }
        if (state.activeTouches.size < 2) {
          state.pinchActive = false;
        } else {
          const stats = computeTouchStats();
          if (stats) {
            state.pinchPrevCx = stats.cx;
            state.pinchPrevCy = stats.cy;
            state.pinchPrevDist = stats.dist;
            state.pinchPrevAngle = stats.angle;
          }
        }
        try {
          if (container.hasPointerCapture(e.pointerId)) {
            container.releasePointerCapture(e.pointerId);
          }
        } catch {
          // Ignore
        }
        if (state.activeTouches.size === 0) {
          const now = performance.now();
          const elapsed = now - state.touchMultiStartTime;
          const count = state.maxTouchCount;
          const maxTravel = state.touchMultiMaxTravel;
          const cancelled = state.touchMultiCancelled;
          const tapEligible = state.touchMultiTapEligible;
          const transformLocked = state.touchMultiTransformLocked;
          state.touchMultiActive = false;
          state.maxTouchCount = 0;
          state.touchMultiMaxTravel = 0;
          state.touchMultiCancelled = false;
          state.touchMultiTapEligible = false;
          state.touchMultiTransformLocked = false;
          state.touchMultiEverReleasedFinger = false;
          state.pinchInitDist = 0;
          state.singleTouchTrack = null;
          state.lastSingleTouchTap = null;
          if (
            !cancelled &&
            !transformLocked &&
            tapEligible &&
            maxTravel <= MULTI_TAP_MAX_TRAVEL_PX &&
            elapsed >= 0 &&
            elapsed <= MULTI_TAP_MAX_DURATION_MS
          ) {
            if (count === 2) {
              triggerUnifiedUndo(bridge);
            } else if (count >= 3) {
              triggerUnifiedRedo(bridge);
            }
          } else {
            if (transformLocked) {
              state.lastMultiTouchTransformEndMs = now;
            }
            if (bridge) {
              bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, 1, 0, 0, 0, 0, 0);
              state.needsSync = true;
              state.needsGlDraw = true;
              state.needsOverlayDraw = true;
            }
          }
          updateCompositorCursorAndHairlines();
        } else {
          state.touchMultiEverReleasedFinger = true;
        }
        return;
      }

      if (state.singleTouchTrack && state.singleTouchTrack.pointerId === e.pointerId) {
        singleTouchTrack = state.singleTouchTrack;
        state.singleTouchTrack = null;
      }
      singleTapUpTime = performance.now();
      const tapTravel = singleTouchTrack
        ? Math.max(singleTouchTrack.maxTravel, finalTravel)
        : Infinity;
      const tapDuration = singleTouchTrack
        ? singleTapUpTime - singleTouchTrack.downTime
        : Infinity;
      isQuickSingleTap =
        !isCancel &&
        singleTouchTrack !== null &&
        state.maxTouchCount === 1 &&
        state.activeTouches.size === 0 &&
        tapDuration <= SINGLE_TAP_MAX_DURATION_MS &&
        tapTravel <= SINGLE_TAP_MAX_TRAVEL_PX;
      const triggeredDoubleTapUndo =
        isQuickSingleTap &&
        singleTouchTrack.pendingDoubleTap &&
        canTriggerSingleFingerDoubleTapUndo(
          bridge,
          singleTouchTrack.touchDrawAtDown,
          activeTool()
        );

      if (state.activeTouches.size === 0) {
        state.maxTouchCount = 0;
      }

      if (triggeredDoubleTapUndo) {
        const prevTap = state.lastSingleTouchTap;
        state.lastSingleTouchTap = null;
        try {
          if (container.hasPointerCapture(e.pointerId)) {
            container.releasePointerCapture(e.pointerId);
          }
        } catch {
          // Ignore
        }
        if (e.pointerId === state.activePointerId) {
          state.activePointerId = null;
        }
        state.hoverViewPos = hoverPosInPaintArea(vx, vy);
        if (state.hoverViewPos === null) {
          state.hoverCanvasPos = null;
        }
        if (state.viewPanning || state.viewRotating) {
          state.viewPanning = false;
          state.viewRotating = false;
          state.rotateLastAngle = null;
          state.lastContactCanvasPos = null;
          if (bridge) {
            bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, 1, 0, 0, 0, 0, 0);
          }
        }
        if (state.activeDrawing) {
          state.activeDrawing = false;
          state.lastPenPressure = null;
          state.lastContactCanvasPos = null;
          armUiTouchGuardCooldown();
          if (bridge) {
            const [cx, cy] = viewToCanvas(vx, vy);
            dispatchPointer(bridge, POINTER_CANCEL, cx, cy, 0, 0, 0, 0, DEVICE_TOUCH, 0, nowMs());
          }
        }
        if (
          bridge &&
          singleTouchTrack.touchDrawAtDown &&
          ((singleTouchTrack.toolAtDown === "bucket" &&
            readPixelRev(bridge) !== singleTouchTrack.pixelRevBefore) ||
            (singleTouchTrack.toolAtDown === "magic_wand" &&
              readOverlayRev(bridge) !== singleTouchTrack.overlayRevBefore))
        ) {
          bridge.gesture(GESTURE_TWO_FINGER_TAP_UNDO, 1, 0, 0, 0);
        }
        if (bridge && prevTap && prevTap.committedUndo) {
          bridge.gesture(GESTURE_TWO_FINGER_TAP_UNDO, 1, 0, 0, 0);
        }
        triggerUnifiedUndo(bridge);
        syncCursorStyle(bridge);
        updateCompositorCursorAndHairlines();
        return;
      }

      if (e.pointerId !== state.activePointerId) {
        try {
          if (container.hasPointerCapture(e.pointerId)) {
            container.releasePointerCapture(e.pointerId);
          }
        } catch {
          // Ignore
        }
        if (
          isQuickSingleTap &&
          canTriggerSingleFingerDoubleTapUndo(
            bridge,
            singleTouchTrack.touchDrawAtDown,
            activeTool()
          )
        ) {
          state.lastSingleTouchTap = {
            x: singleTouchTrack.startX,
            y: singleTouchTrack.startY,
            upTime: singleTapUpTime,
            committedUndo: false,
          };
        } else {
          state.lastSingleTouchTap = null;
        }
        return;
      }
    }

    if (e.pointerId !== state.activePointerId) return;
    try {
      if (container.hasPointerCapture(e.pointerId)) {
        container.releasePointerCapture(e.pointerId);
      }
    } catch {
      // Ignore
    }

    state.activePointerId = null;
    state.hoverViewPos = isCancel ? null : hoverPosInPaintArea(vx, vy);
    if (state.hoverViewPos === null) {
      state.hoverCanvasPos = null;
    }

    if (state.textMultiClickActive) {
      state.textMultiClickActive = false;
      state.lastContactCanvasPos = null;
      if (state.activeDrawing) {
        state.activeDrawing = false;
        armUiTouchGuardCooldown();
      }
      syncCursorStyle(bridge);
      return;
    }

    if (state.viewPanning || state.viewRotating) {
      state.viewPanning = false;
      state.viewRotating = false;
      state.rotateLastAngle = null;
      state.lastContactCanvasPos = null;
      if (state.activePointerType === "pen" || isStylusDevice(state.activeStylusDev)) {
        state.penHoverActive = false;
      }
      armUiTouchGuardCooldown();
      if (bridge) {
        bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, 1, 0, 0, 0, 0, 0);
        state.needsSync = true;
      }
      if (e.pointerType === "touch") {
        if (
          isQuickSingleTap &&
          canTriggerSingleFingerDoubleTapUndo(
            bridge,
            singleTouchTrack.touchDrawAtDown,
            activeTool()
          )
        ) {
          state.lastSingleTouchTap = {
            x: singleTouchTrack.startX,
            y: singleTouchTrack.startY,
            upTime: singleTapUpTime,
            committedUndo: false,
          };
        } else {
          state.lastSingleTouchTap = null;
        }
      }
      syncCursorStyle(bridge);
      updateCompositorCursorAndHairlines();
      return;
    }

    if (state.activeDrawing) {
      state.activeDrawing = false;
      const savedStylusDev = state.activeStylusDev;
      const savedPointerType = state.activePointerType;
      const savedContactPos = state.lastContactCanvasPos;
      state.lastPenPressure = null;
      state.lastContactCanvasPos = null;
      if (savedPointerType === "pen" || isStylusDevice(savedStylusDev)) {
        state.penHoverActive = false;
      }
      armUiTouchGuardCooldown();
      if (bridge) {
        const info = pointerDeviceInfo(e, savedPointerType);
        const dev =
          savedStylusDev === DEVICE_STYLUS || savedStylusDev === DEVICE_STYLUS_ERASER
            ? savedStylusDev
            : info.dev;
        const commitOnCancel =
          isCancel &&
          savedPointerType !== "touch" &&
          dev !== DEVICE_TOUCH &&
          typeof bridge.isFreehandStrokeActive === "function" &&
          bridge.isFreehandStrokeActive();
        if (activeTool() === "crop") pullViewport(bridge);
        const [cx, cy] =
          commitOnCancel && savedContactPos ? savedContactPos : viewToCanvas(vx, vy);
        const mods = eventModifiers(e, bridge);
        dispatchPointer(
          bridge,
          isCancel && !commitOnCancel ? POINTER_CANCEL : POINTER_UP,
          cx,
          cy,
          0,
          0,
          0,
          isCancel ? 0 : info.barrelRotationDeg,
          dev,
          mods,
          nowMs()
        );
        state.needsSync = true;
        state.needsGlDraw = true;
        scheduleThumbnailFlush();
      }
      if (e.pointerType === "touch") {
        if (
          isQuickSingleTap &&
          canTriggerSingleFingerDoubleTapUndo(
            bridge,
            singleTouchTrack.touchDrawAtDown,
            activeTool()
          )
        ) {
          state.lastSingleTouchTap = {
            x: singleTouchTrack.startX,
            y: singleTouchTrack.startY,
            upTime: singleTapUpTime,
            committedUndo: didSingleTapCommitUndo(bridge, singleTouchTrack),
          };
        } else {
          state.lastSingleTouchTap = null;
        }
      }
      syncCursorStyle(bridge);
      updateCompositorCursorAndHairlines();
    } else if (e.pointerType === "touch") {
      state.lastSingleTouchTap = null;
    }
  }

  function finalizeInterruptedPointer(bridge, pointerIdOrNull) {
    if (state.activePointerId === null) return;
    if (pointerIdOrNull !== null && state.activePointerId !== pointerIdOrNull) return;
    const interruptedId = state.activePointerId;
    try {
      if (container.hasPointerCapture(interruptedId)) {
        container.releasePointerCapture(interruptedId);
      }
    } catch {
      // Ignore
    }
    const wasDrawing = state.activeDrawing;
    const wasNav = state.viewPanning || state.viewRotating;
    const savedPointerType = state.activePointerType;
    const savedStylusDev = state.activeStylusDev;
    const savedContactPos = state.lastContactCanvasPos;
    const savedContactDev = state.lastContactDev;

    state.activePointerId = null;
    state.activeDrawing = false;
    state.activePointerType = "mouse";
    state.activeStylusDev = DEVICE_MOUSE;
    state.lastPenPressure = null;
    state.lastContactCanvasPos = null;
    state.lastContactDev = DEVICE_MOUSE;
    state.textMultiClickActive = false;
    state.viewPanning = false;
    state.viewRotating = false;
    state.rotateLastAngle = null;
    state.hoverViewPos = null;
    state.hoverCanvasPos = null;
    if (savedPointerType === "pen" || isStylusDevice(savedStylusDev)) {
      state.penHoverActive = false;
    }
    if (wasDrawing || wasNav) {
      armUiTouchGuardCooldown();
    }

    if (bridge) {
      if (wasDrawing) {
        const dev =
          savedStylusDev === DEVICE_STYLUS || savedStylusDev === DEVICE_STYLUS_ERASER
            ? savedStylusDev
            : savedContactDev;
        const commitFreehand =
          savedPointerType !== "touch" &&
          dev !== DEVICE_TOUCH &&
          typeof bridge.isFreehandStrokeActive === "function" &&
          bridge.isFreehandStrokeActive();
        const [cx, cy] = savedContactPos ? savedContactPos : [0, 0];
        dispatchPointer(
          bridge,
          commitFreehand ? POINTER_UP : POINTER_CANCEL,
          cx,
          cy,
          0,
          0,
          0,
          0,
          dev,
          0,
          nowMs()
        );
        state.needsSync = true;
        state.needsGlDraw = true;
        scheduleThumbnailFlush();
      } else if (wasNav) {
        bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, 1, 0, 0, 0, 0, 0);
        state.needsSync = true;
      }
    }

    syncCursorStyle(bridge);
    updateCompositorCursorAndHairlines();
  }

  const onPointerUp = (e) => finishPointer(e, false);
  const onPointerCancel = (e) => finishPointer(e, true);
  const onLostPointerCapture = (e) => {
    if (e.pointerId === state.activePointerId) {
      finalizeInterruptedPointer(getBridge(), e.pointerId);
    }
  };

  const onPointerLeave = (e) => {
    const leaveInfo = e ? pointerDeviceInfo(e) : null;
    if (state.penHoverActive && (!leaveInfo || isStylusDevice(leaveInfo.dev))) {
      state.penHoverActive = false;
      armUiTouchGuardCooldown();
    }
    if (state.activePointerId !== null) return;
    state.hoverViewPos = null;
    state.hoverCanvasPos = null;
    syncCursorStyle(getBridge());
    updateCompositorCursorAndHairlines();
    const bridge = getBridge();
    if (bridge) {
      bridge.pointerEvent(POINTER_CANCEL, 0, 0, 0, 0, 0, DEVICE_MOUSE, 0, nowMs());
      state.needsSync = true;
    }
  };

  const onWheel = (e) => {
    const bridge = getBridge();
    if (!bridge) return;
    e.preventDefault();

    let dx = e.deltaX || 0;
    let dy = e.deltaY || 0;
    if (e.deltaMode === 1) {
      dx *= 16;
      dy *= 16;
    } else if (e.deltaMode === 2) {
      dx *= 100;
      dy *= 100;
    }

    const [vx, vy] = localPoint(e);
    const [centerX, centerY] = viewportPaintCenter();
    const focalDx = vx - centerX;
    const focalDy = vy - centerY;

    if (e.ctrlKey || e.metaKey) {
      // Browser pinch-to-zoom (trackpad sends ctrlKey+wheel) or Ctrl/Cmd+wheel zoom
      const clamped = clamp(dy, -120, 120);
      const factor = Math.exp(-clamped * 0.008);
      if (Math.abs(factor - 1) > 1e-5) {
        bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, factor, 0, 0, 0, focalDx, focalDy);
        state.needsSync = true;
        state.needsGlDraw = true;
        state.needsOverlayDraw = true;
      }
    } else if (Math.abs(dy) > 1e-4) {
      const step = clamp(dy / 100, -3, 3);
      const factor = Math.pow(1.12, -step);
      bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, factor, 0, 0, 0, focalDx, focalDy);
      state.needsSync = true;
      state.needsGlDraw = true;
      state.needsOverlayDraw = true;
    } else if (Math.abs(dx) > 1e-4) {
      bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, 1, 0, -dx, 0, 0, 0);
      state.needsSync = true;
      state.needsGlDraw = true;
      state.needsOverlayDraw = true;
    }

    if (state.wheelFlushTimer) clearTimeout(state.wheelFlushTimer);
    state.wheelFlushTimer = setTimeout(() => {
      state.wheelFlushTimer = 0;
      const b = getBridge();
      if (b) {
        b.gestureAt(GESTURE_PINCH_PAN_ROTATE, 1, 0, 0, 0, 0, 0);
        state.needsSync = true;
      }
    }, 120);
  };

  // ===========================================================================
  // Keyboard, Spacebar Pan & Direct Canvas Text IME
  // ===========================================================================

  const onCompositionStart = () => {
    state.imeComposing = true;
  };

  const onCompositionUpdate = (e) => {
    const bridge = getBridge();
    if (!bridge || !isTextEditing(bridge)) return;
    const text = e.data || "";
    if (typeof bridge.textSetPreedit === "function") {
      bridge.textSetPreedit(text, text.length);
      syncAfterInput(bridge);
    }
  };

  const onCompositionEnd = (e) => {
    state.imeComposing = false;
    const bridge = getBridge();
    const committed = e.data || imeProxy.value || "";
    imeProxy.value = "";
    if (!bridge || !isTextEditing(bridge)) return;
    if (typeof bridge.textClearPreedit === "function") {
      bridge.textClearPreedit();
    }
    if (committed.length > 0 && typeof bridge.textInsert === "function") {
      bridge.textInsert(committed);
    }
    state.needsSync = true;
    state.needsOverlayDraw = true;
    scheduleThumbnailFlush();
  };

  const onImeInput = () => {
    if (state.imeComposing) return;
    const val = imeProxy.value;
    imeProxy.value = "";
    if (!val) return;
    const bridge = getBridge();
    if (!bridge || !isTextEditing(bridge)) return;
    if (typeof bridge.textInsert === "function") {
      const normalized = val.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
      bridge.textInsert(normalized);
      state.needsSync = true;
      state.needsOverlayDraw = true;
      scheduleThumbnailFlush();
    }
  };

  function handleTextKeyDown(e, bridge) {
    if (state.imeComposing || e.isComposing) return false;
    const mods = eventModifiers(e, bridge);
    const primary = e.ctrlKey || e.metaKey;
    const shift = e.shiftKey;
    const alt = e.altKey;
    let action = 0;

    if (e.code === "NumpadEnter" && !shift && !alt) {
      action = TEXT_ACTION_COMMIT;
    } else if (primary && alt) {
      if (e.key === "ArrowLeft") action = TEXT_ACTION_DECREASE_LETTER_SPACING;
      else if (e.key === "ArrowRight") action = TEXT_ACTION_INCREASE_LETTER_SPACING;
      else if (e.key === "ArrowUp") action = TEXT_ACTION_DECREASE_LINE_HEIGHT;
      else if (e.key === "ArrowDown") action = TEXT_ACTION_INCREASE_LINE_HEIGHT;
    } else if (primary && !alt) {
      const k = e.key.toLowerCase();
      if (e.key === "Enter") action = TEXT_ACTION_COMMIT;
      else if (shift && k === "z") action = TEXT_ACTION_REDO;
      else if (shift && (e.key === "<" || e.key === ",")) action = TEXT_ACTION_DECREASE_FONT_SIZE;
      else if (shift && (e.key === ">" || e.key === ".")) action = TEXT_ACTION_INCREASE_FONT_SIZE;
      else if (!shift && k === "a") action = TEXT_ACTION_SELECT_ALL;
      else if (!shift && k === "z") action = TEXT_ACTION_UNDO;
      else if (!shift && k === "y") action = TEXT_ACTION_REDO;
      else if (!shift && k === "b") action = TEXT_ACTION_TOGGLE_BOLD;
      else if (!shift && k === "i") action = TEXT_ACTION_TOGGLE_ITALIC;
      else if (!shift && k === "u") action = TEXT_ACTION_TOGGLE_UNDERLINE;
      else if (e.key === "Home") action = TEXT_ACTION_DOC_START;
      else if (e.key === "End") action = TEXT_ACTION_DOC_END;
    } else {
      switch (e.key) {
        case "ArrowLeft":
          action = TEXT_ACTION_LEFT;
          break;
        case "ArrowRight":
          action = TEXT_ACTION_RIGHT;
          break;
        case "ArrowUp":
          action = TEXT_ACTION_UP;
          break;
        case "ArrowDown":
          action = TEXT_ACTION_DOWN;
          break;
        case "Home":
          action = TEXT_ACTION_HOME;
          break;
        case "End":
          action = TEXT_ACTION_END;
          break;
        case "Backspace":
          action = TEXT_ACTION_BACKSPACE;
          break;
        case "Delete":
          action = TEXT_ACTION_DELETE;
          break;
        case "Enter":
          action = TEXT_ACTION_NEWLINE;
          break;
        case "Tab":
          action = TEXT_ACTION_TAB;
          break;
        case "Escape":
          action = TEXT_ACTION_CANCEL;
          break;
        default:
          break;
      }
    }

    if (action !== 0 && typeof bridge.textKeyAction === "function") {
      e.preventDefault();
      e.stopPropagation();
      bridge.textKeyAction(action, mods);
      syncAfterInput(bridge);
      scheduleThumbnailFlush();
      return true;
    }
    return false;
  }

  const onWindowKeyDown = (e) => {
    if (e.defaultPrevented) return;
    const bridge = getBridge();
    if (isEditableElement(document.activeElement, imeProxy)) return;

    if (isTextEditing(bridge)) {
      if (handleTextKeyDown(e, bridge)) return;
      return;
    }

    if (e.code === "Space" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      if (document.querySelector("dialog[open]")) return;
      if (!state.spacePressed) {
        state.spacePressed = true;
        syncCursorStyle(bridge);
        updateCompositorCursorAndHairlines();
      }
      e.preventDefault();
      return;
    }
  };

  const onWindowKeyUp = (e) => {
    if (e.code === "Space") {
      const wasPanning = state.viewPanning;
      if (state.spacePressed || state.viewPanning) {
        state.spacePressed = false;
        state.viewPanning = false;
        if (wasPanning) {
          armUiTouchGuardCooldown();
        }
        const bridge = getBridge();
        if (wasPanning && bridge) {
          bridge.gestureAt(GESTURE_PINCH_PAN_ROTATE, 1, 0, 0, 0, 0, 0);
          state.needsSync = true;
        }
        syncCursorStyle(bridge);
        updateCompositorCursorAndHairlines();
      }
    }
  };

  const onWindowBlur = () => {
    const bridge = getBridge();
    if (state.activeDrawing || state.viewPanning || state.viewRotating || state.penHoverActive) {
      armUiTouchGuardCooldown();
    }
    finalizeInterruptedPointer(bridge, null);
    state.penHoverActive = false;
    state.blockedTouchPointerIds.clear();
    state.blockedTouchIds.clear();
    if (state.spacePressed || state.viewPanning || state.viewRotating) {
      state.spacePressed = false;
      state.viewPanning = false;
      state.viewRotating = false;
      state.rotateLastAngle = null;
      syncCursorStyle(bridge);
      updateCompositorCursorAndHairlines();
    }
    state.activeTouches.clear();
    state.pinchActive = false;
    state.pinchInitDist = 0;
    state.touchMultiActive = false;
    state.touchMultiMaxTravel = 0;
    state.touchMultiCancelled = false;
    state.touchMultiTapEligible = false;
    state.touchMultiTransformLocked = false;
    state.touchMultiEverReleasedFinger = false;
    state.maxTouchCount = 0;
    state.singleTouchTrack = null;
    state.lastSingleTouchTap = null;
  };

  // Capture-phase window guard: suppress finger/palm touch on non-canvas UI while drawing,
  // panning/rotating, hovering a stylus over the canvas, or within the post-stroke cooldown.
  // Mouse and stylus/pen inputs are never blocked.
  const isInsideCanvas = (target) => target instanceof Node && container.contains(target);

  const onWindowPointerGuard = (e) => {
    if (e.pointerType !== "touch") {
      if (e.type === "pointerdown") {
        state.suppressSyntheticClickUntil = 0;
      }
      return;
    }
    const inCanvas = isInsideCanvas(e.target);
    if (state.blockedTouchPointerIds.has(e.pointerId)) {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.type === "pointerup" || e.type === "pointercancel") {
        state.blockedTouchPointerIds.delete(e.pointerId);
        state.suppressSyntheticClickUntil = Math.max(
          state.suppressSyntheticClickUntil,
          performance.now() + UI_TOUCH_GUARD_CLICK_SUPPRESS_MS
        );
      }
      return;
    }
    if (e.type === "pointerdown" && !inCanvas && isUiTouchGuardActiveNow()) {
      state.blockedTouchPointerIds.add(e.pointerId);
      e.preventDefault();
      e.stopImmediatePropagation();
      state.suppressSyntheticClickUntil = Math.max(
        state.suppressSyntheticClickUntil,
        performance.now() + UI_TOUCH_GUARD_CLICK_SUPPRESS_MS
      );
    }
  };

  const onWindowTouchGuard = (e) => {
    const changed = e.changedTouches;
    if (!changed || changed.length === 0) return;
    const inCanvas = isInsideCanvas(e.target);
    let shouldBlock = false;
    for (let i = 0; i < changed.length; i++) {
      const t = changed[i];
      if (t.touchType === "stylus") {
        if (e.type === "touchstart") {
          state.suppressSyntheticClickUntil = 0;
        }
        continue;
      }
      if (state.blockedTouchIds.has(t.identifier)) {
        shouldBlock = true;
        if (e.type === "touchend" || e.type === "touchcancel") {
          state.blockedTouchIds.delete(t.identifier);
        }
      } else if (e.type === "touchstart" && !inCanvas && isUiTouchGuardActiveNow()) {
        state.blockedTouchIds.add(t.identifier);
        shouldBlock = true;
      }
    }
    if (shouldBlock) {
      e.preventDefault();
      e.stopImmediatePropagation();
      state.suppressSyntheticClickUntil = Math.max(
        state.suppressSyntheticClickUntil,
        performance.now() + UI_TOUCH_GUARD_CLICK_SUPPRESS_MS
      );
    }
  };

  const onWindowClickGuard = (e) => {
    if (performance.now() < state.suppressSyntheticClickUntil && !isInsideCanvas(e.target)) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  };

  container.addEventListener("contextmenu", onContextMenu);
  container.addEventListener("touchstart", onCanvasTouchStart, { passive: false });
  container.addEventListener("touchmove", onCanvasTouchMove, { passive: false });
  container.addEventListener("gesturestart", onSafariGesture, { passive: false });
  container.addEventListener("gesturechange", onSafariGesture, { passive: false });
  container.addEventListener("gestureend", onSafariGesture, { passive: false });
  container.addEventListener("pointerenter", onPointerEnter);
  container.addEventListener("pointerdown", onPointerDown);
  container.addEventListener("pointermove", onPointerMove);
  container.addEventListener("pointerup", onPointerUp);
  container.addEventListener("pointercancel", onPointerCancel);
  container.addEventListener("lostpointercapture", onLostPointerCapture);
  container.addEventListener("pointerleave", onPointerLeave);
  container.addEventListener("wheel", onWheel, { passive: false });

  imeProxy.addEventListener("compositionstart", onCompositionStart);
  imeProxy.addEventListener("compositionupdate", onCompositionUpdate);
  imeProxy.addEventListener("compositionend", onCompositionEnd);
  imeProxy.addEventListener("input", onImeInput);

  const winTouchGuardOpts = { capture: true, passive: false };
  window.addEventListener("pointerdown", onWindowPointerGuard, winTouchGuardOpts);
  window.addEventListener("pointermove", onWindowPointerGuard, winTouchGuardOpts);
  window.addEventListener("pointerup", onWindowPointerGuard, winTouchGuardOpts);
  window.addEventListener("pointercancel", onWindowPointerGuard, winTouchGuardOpts);
  window.addEventListener("touchstart", onWindowTouchGuard, winTouchGuardOpts);
  window.addEventListener("touchmove", onWindowTouchGuard, winTouchGuardOpts);
  window.addEventListener("touchend", onWindowTouchGuard, winTouchGuardOpts);
  window.addEventListener("touchcancel", onWindowTouchGuard, winTouchGuardOpts);
  window.addEventListener("click", onWindowClickGuard, true);

  window.addEventListener("keydown", onWindowKeyDown);
  window.addEventListener("keyup", onWindowKeyUp);
  window.addEventListener("blur", onWindowBlur);
  window.addEventListener("resize", invalidateCanvasRect, { passive: true });
  window.addEventListener("scroll", invalidateCanvasRect, { capture: true, passive: true });

  // ===========================================================================
  // Reactive Bern Props & Theme Sync
  // ===========================================================================

  effect(() => {
    const firstRun = !state.effectInitialized;
    state.effectInitialized = true;

    const nextDark = Boolean(theme.dark());
    const darkChanged = nextDark !== state.isDark;
    state.isDark = nextDark;

    const dynamicColor = Boolean(props.systemDynamicColor());
    let chromeChanged = false;
    if (dynamicColor !== state.systemDynamicColor) {
      state.systemDynamicColor = dynamicColor;
      chromeChanged = true;
    }
    if (dynamicColor) {
      const nextChrome = themeCanvasChrome(theme);
      if (!sameCanvasChrome(nextChrome, state.dynamicChrome)) {
        state.dynamicChrome = nextChrome;
        chromeChanged = true;
      }
    }

    const cw = Number(props.canvasWidth());
    const ch = Number(props.canvasHeight());
    let dimsChanged = false;
    if (Number.isFinite(cw) && cw > 0) {
      const rw = Math.round(cw);
      if (rw !== state.canvasW) {
        state.canvasW = rw;
        dimsChanged = true;
      }
    }
    if (Number.isFinite(ch) && ch > 0) {
      const rh = Math.round(ch);
      if (rh !== state.canvasH) {
        state.canvasH = rh;
        dimsChanged = true;
      }
    }

    const propZoom = Math.max(0.05, Number(props.zoom()) || 1.0);
    const propRot = Number(props.rotationDeg()) || 0.0;
    const viewPropChanged =
      Math.abs(propZoom - state.lastPropZoom) > 1e-6 ||
      Math.abs(propRot - state.lastPropRot) > 1e-6;
    state.lastPropZoom = propZoom;
    state.lastPropRot = propRot;
    if (!state.overlay) {
      state.zoom = propZoom;
      state.rotationDeg = propRot;
    }

    const nextGrid = Boolean(props.showPixelGrid());
    const gridChanged = nextGrid !== state.propShowPixelGrid;
    state.propShowPixelGrid = nextGrid;

    const nextFilterMode =
      typeof props.canvasFilterMode === "function" ? Number(props.canvasFilterMode()) || 0 : 0;
    const filterModeChanged = nextFilterMode !== state.canvasFilterMode;
    state.canvasFilterMode = nextFilterMode;

    const nextBw = Boolean(props.monochromePreview());
    const bwChanged = nextBw !== state.blackWhitePreview;
    state.blackWhitePreview = nextBw;

    const nextMirror = Boolean(props.mirrorPreview());
    const mirrorChanged = nextMirror !== state.mirrorPreview;
    state.mirrorPreview = nextMirror;

    state.touchDrawingEnabled = Boolean(props.touchDrawingEnabled());
    state.stylusPressureEnabled = Boolean(props.stylusPressureEnabled());
    state.blockUiTouchWhileDrawing =
      typeof props.blockUiTouchWhileDrawing === "function"
        ? Boolean(props.blockUiTouchWhileDrawing())
        : true;

    const darkBrightness = props.darkBrightness();
    const brightnessChanged = darkBrightness !== state.lastDarkBrightness;
    state.lastDarkBrightness = darkBrightness;

    const nextModalOpen =
      typeof props.modalOpen === "function" ? Boolean(props.modalOpen()) : false;
    const modalChanged = nextModalOpen !== state.modalOpen;
    state.modalOpen = nextModalOpen;
    if (modalChanged) {
      if (nextModalOpen) {
        state.hoverViewPos = null;
        state.hoverCanvasPos = null;
        state.spacePressed = false;
        state.viewPanning = false;
        state.viewRotating = false;
      }
      syncCursorStyle(getBridge());
      updateCompositorCursorAndHairlines();
    }

    const rev = Number(props.revision());
    const revChanged = rev !== state.lastPropRev;
    state.lastPropRev = rev;

    if (
      firstRun ||
      revChanged ||
      viewPropChanged ||
      bwChanged ||
      mirrorChanged ||
      brightnessChanged ||
      dimsChanged ||
      !state.hasPixels
    ) {
      state.needsSync = true;
    }
    if (
      firstRun ||
      darkChanged ||
      chromeChanged ||
      dimsChanged ||
      viewPropChanged ||
      gridChanged ||
      filterModeChanged ||
      bwChanged ||
      mirrorChanged
    ) {
      state.needsGlDraw = true;
    }
    if (firstRun || darkChanged || chromeChanged || dimsChanged || viewPropChanged || mirrorChanged) {
      if (darkChanged || chromeChanged) rulerCacheKey = "";
      state.needsOverlayDraw = true;
      updateCompositorCursorAndHairlines();
    }
  });

  // ===========================================================================
  // 60/120fps requestAnimationFrame Loop
  // ===========================================================================

  let rafId = 0;
  let frameClockPaused = typeof document !== "undefined" && Boolean(document.hidden);

  function resetFrameClock(bridge) {
    if (bridge && typeof bridge.resetFrameClock === "function") {
      bridge.resetFrameClock();
    }
  }

  function onVisibilityChange() {
    const hidden = typeof document !== "undefined" && Boolean(document.hidden);
    frameClockPaused = hidden;
    resetFrameClock(getBridge());
  }
  if (typeof document !== "undefined") {
    document.addEventListener("visibilitychange", onVisibilityChange);
  }

  function hasRemoteBridgeChange(bridge) {
    if (typeof bridge.pixelRevision === "function" && bridge.pixelRevision() !== state.lastPixelRev) {
      return true;
    }
    if (typeof bridge.viewportRevision === "function" && bridge.viewportRevision() !== state.lastViewportRev) {
      return true;
    }
    if (typeof bridge.overlayRevision === "function" && bridge.overlayRevision() !== state.lastOverlayRev) {
      return true;
    }
    if (typeof bridge.revision === "function" && bridge.revision() !== state.lastBridgeRev) {
      return true;
    }
    return false;
  }

  function tick(now) {
    if (state.destroyed) return;
    rafId = requestAnimationFrame(tick);

    const dt = Math.min(100, Math.max(0, now - state.lastFrameTime));
    state.lastFrameTime = now;

    const bridge = getBridge();
    if (bridge) {
      reportRenderBackend(bridge);
      const hidden = typeof document !== "undefined" && Boolean(document.hidden);
      if (hidden) {
        if (!frameClockPaused) {
          frameClockPaused = true;
          resetFrameClock(bridge);
        }
      } else {
        if (frameClockPaused) {
          frameClockPaused = false;
          resetFrameClock(bridge);
        }
        bridge.frameTick(now);
      }
      // Continuous spray emission while holding pointer down
      if ((state.activeDrawing && (activeTool() === "spray" || activeTool() === "scatter")) || state.isSpraying) {
        if (typeof bridge.sprayTick === "function" && bridge.sprayTick(nowMs())) {
          state.needsSync = true;
          state.needsGlDraw = true;
        }
      }

      if (state.needsSync || !state.hasPixels || hasRemoteBridgeChange(bridge)) {
        pullViewport(bridge);
        maybeAutoFit(bridge);
      }

      if (syncTextEditingState(bridge)) {
        state.needsOverlayDraw = true;
      }
      syncCursorStyle(bridge);

      // Advance marching ants phase when a selection or selection preview is visible
      const hasAnts = Boolean(
        state.overlay &&
          ((Array.isArray(state.overlay.selection_polygons) &&
            state.overlay.selection_polygons.length > 0) ||
            state.overlay.selection_preview)
      );
      if (hasAnts) {
        state.marchingPhase = (state.marchingPhase + dt * 0.027) % 12;
        state.needsOverlayDraw = true;
      }
    }

    // Some browsers have no idle callback. Use a quiet frame after the
    // first paint, skipping frames with less than 4 ms of estimated slack.
    if (canPrepareBrush && !hasBrushIdle && !state.needsGlDraw && !state.needsOverlayDraw &&
        state.hasPixels && state.viewW > 0 && state.viewH > 0 && !state.activeDrawing &&
        !document.hidden && typeof bridge?.prepareBrushPreview === "function" &&
        dt > 4 && dt <= 25 && performance.now() - now <= Math.min(dt, 12) - 4) {
      canPrepareBrush = false;
      bridge.prepareBrushPreview();
    }

    if (state.needsGlDraw || state.needsOverlayDraw) {
      if (useWebGL2) {
        if (state.needsGlDraw) {
          renderGlFrame();
        }
        if (state.needsOverlayDraw) {
          renderOverlayFrame();
        }
      } else {
        renderFrame2D();
      }
    }

    if (canPrepareBrush && hasBrushIdle && brushIdle === null && state.hasPixels &&
        state.viewW > 0 && state.viewH > 0 &&
        typeof bridge?.prepareBrushPreview === "function" && !document.hidden) {
      brushIdle = window.requestIdleCallback((deadline) => {
        brushIdle = null;
        if (!canPrepareBrush || state.destroyed || state.activeDrawing || document.hidden ||
            getBridge() !== bridge || deadline.timeRemaining() < 4) return;
        canPrepareBrush = false;
        bridge.prepareBrushPreview();
      });
    }
  }

  syncCanvasSize();
  rafId = requestAnimationFrame(tick);

  // ===========================================================================
  // Cleanup
  // ===========================================================================

  onCleanup(() => {
    state.destroyed = true;
    mip2d.length = 0;
    stopBrushPreparation();
    if (typeof document !== "undefined") {
      document.removeEventListener("visibilitychange", onVisibilityChange);
    }
    resetFrameClock(getBridge());
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    if (state.resizeRafId) {
      cancelAnimationFrame(state.resizeRafId);
      state.resizeRafId = 0;
    }
    if (state.wheelFlushTimer) {
      clearTimeout(state.wheelFlushTimer);
      state.wheelFlushTimer = 0;
    }
    cancelThumbnailFlush();
    ro.disconnect();
    if (useWebGL2) {
      glCanvas.removeEventListener("webglcontextlost", onWebGLContextLost);
      glCanvas.removeEventListener("webglcontextrestored", onWebGLContextRestored);
      if (gl && !glState.lost) {
        if (glState.tex) gl.deleteTexture(glState.tex);
        if (glState.vao) gl.deleteVertexArray(glState.vao);
        if (glState.program) gl.deleteProgram(glState.program);
      }
    }
    container.removeEventListener("contextmenu", onContextMenu);
    container.removeEventListener("touchstart", onCanvasTouchStart);
    container.removeEventListener("touchmove", onCanvasTouchMove);
    container.removeEventListener("gesturestart", onSafariGesture);
    container.removeEventListener("gesturechange", onSafariGesture);
    container.removeEventListener("gestureend", onSafariGesture);
    container.removeEventListener("pointerenter", onPointerEnter);
    container.removeEventListener("pointerdown", onPointerDown);
    container.removeEventListener("pointermove", onPointerMove);
    container.removeEventListener("pointerup", onPointerUp);
    container.removeEventListener("pointercancel", onPointerCancel);
    container.removeEventListener("lostpointercapture", onLostPointerCapture);
    container.removeEventListener("pointerleave", onPointerLeave);
    container.removeEventListener("wheel", onWheel);
    imeProxy.removeEventListener("compositionstart", onCompositionStart);
    imeProxy.removeEventListener("compositionupdate", onCompositionUpdate);
    imeProxy.removeEventListener("compositionend", onCompositionEnd);
    imeProxy.removeEventListener("input", onImeInput);
    window.removeEventListener("pointerdown", onWindowPointerGuard, true);
    window.removeEventListener("pointermove", onWindowPointerGuard, true);
    window.removeEventListener("pointerup", onWindowPointerGuard, true);
    window.removeEventListener("pointercancel", onWindowPointerGuard, true);
    window.removeEventListener("touchstart", onWindowTouchGuard, true);
    window.removeEventListener("touchmove", onWindowTouchGuard, true);
    window.removeEventListener("touchend", onWindowTouchGuard, true);
    window.removeEventListener("touchcancel", onWindowTouchGuard, true);
    window.removeEventListener("click", onWindowClickGuard, true);
    state.blockedTouchPointerIds.clear();
    state.blockedTouchIds.clear();
    window.removeEventListener("keydown", onWindowKeyDown);
    window.removeEventListener("keyup", onWindowKeyUp);
    window.removeEventListener("blur", onWindowBlur);
    window.removeEventListener("resize", invalidateCanvasRect);
    window.removeEventListener("scroll", invalidateCanvasRect, true);
  });

  return container;
}
