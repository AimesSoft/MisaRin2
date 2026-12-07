// Co-located Web HTML5 Canvas 2D Zero-Bilinear Pixel Thumbnail View (`id: pixel_image`).
// Loads `props.src` (WASM `data:image/png;base64,...`) into an `Image()`, caches it by URL,
// and renders onto a physical-pixel `<canvas>` (`Math.round(rect * dpr)`) with
// `image-rendering: pixelated`, `ctx.imageSmoothingEnabled = false`, integer-aligned
// physical checkerboard tiles, and a crisp 1-physical-pixel border (`rgb(62, 62, 72)`).

const MAX_PHYSICAL_DIM = 1024;

export function mount({ host, props, actions, theme, effect, onCleanup }) {
  void actions;
  void theme;

  host.style.width = "100%";
  host.style.height = "100%";
  host.style.position = "relative";
  host.style.overflow = "hidden";
  host.style.pointerEvents = "none";

  const canvas = document.createElement("canvas");
  canvas.style.cssText =
    "width:100%;height:100%;display:block;pointer-events:none;user-select:none;-webkit-user-select:none;";
  canvas.style.imageRendering = "pixelated";
  const ctx = canvas.getContext("2d");

  const state = {
    lastSrc: "",
    loadSeq: 0,
    img: null,
    srcW: 0,
    srcH: 0,
    checker: true,
    checkerCell: 4,
    physW: 0,
    physH: 0,
    dpr: Math.max(window.devicePixelRatio || 1, 1),
    disposed: false,
  };

  function draw() {
    if (!ctx || state.physW <= 0 || state.physH <= 0) {
      return;
    }

    const physW = state.physW;
    const physH = state.physH;
    ctx.clearRect(0, 0, physW, physH);

    if (!state.img || state.srcW <= 0 || state.srcH <= 0) {
      return;
    }

    const fitScale = Math.min(physW / state.srcW, physH / state.srcH);
    const dstW = Math.min(physW, Math.max(1, Math.round(state.srcW * fitScale)));
    const dstH = Math.min(physH, Math.max(1, Math.round(state.srcH * fitScale)));
    const dstX = Math.floor((physW - dstW) / 2);
    const dstY = Math.floor((physH - dstH) / 2);

    if (state.checker) {
      const baseCell = Math.max(2, Number.isFinite(state.checkerCell) ? state.checkerCell : 4);
      const cell = Math.max(2, Math.round(baseCell * state.dpr));

      ctx.fillStyle = "rgb(200, 200, 206)";
      ctx.fillRect(dstX, dstY, dstW, dstH);

      ctx.fillStyle = "rgb(252, 252, 252)";
      const cols = Math.ceil(dstW / cell);
      const rows = Math.ceil(dstH / cell);
      for (let cy = 0; cy < rows; cy += 1) {
        const y0 = cy * cell;
        const h = Math.min(cell, dstH - y0);
        for (let cx = 0; cx < cols; cx += 1) {
          if (((cx + cy) & 1) === 0) {
            const x0 = cx * cell;
            const w = Math.min(cell, dstW - x0);
            ctx.fillRect(dstX + x0, dstY + y0, w, h);
          }
        }
      }
    }

    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(state.img, 0, 0, state.srcW, state.srcH, dstX, dstY, dstW, dstH);

    if (state.checker && dstW >= 4 && dstH >= 4) {
      ctx.fillStyle = "rgb(62, 62, 72)";
      ctx.fillRect(dstX, dstY, dstW, 1);
      ctx.fillRect(dstX, dstY + dstH - 1, dstW, 1);
      ctx.fillRect(dstX, dstY + 1, 1, dstH - 2);
      ctx.fillRect(dstX + dstW - 1, dstY + 1, 1, dstH - 2);
    }
  }

  function syncSize() {
    const rect = host.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) {
      return;
    }
    const dpr = Math.max(window.devicePixelRatio || 1, 1);
    const physW = Math.min(MAX_PHYSICAL_DIM, Math.max(1, Math.round(rect.width * dpr)));
    const physH = Math.min(MAX_PHYSICAL_DIM, Math.max(1, Math.round(rect.height * dpr)));
    if (
      physW !== state.physW ||
      physH !== state.physH ||
      Math.abs(dpr - state.dpr) > 1e-4 ||
      canvas.width !== physW ||
      canvas.height !== physH
    ) {
      state.physW = physW;
      state.physH = physH;
      state.dpr = dpr;
      canvas.width = physW;
      canvas.height = physH;
      draw();
    }
  }

  function loadSourceIfNeeded(nextSrc) {
    if (nextSrc === state.lastSrc) {
      return false;
    }
    state.lastSrc = nextSrc;
    state.loadSeq += 1;
    const seq = state.loadSeq;

    if (!nextSrc) {
      state.img = null;
      state.srcW = 0;
      state.srcH = 0;
      return true;
    }

    const img = new Image();
    img.decoding = "async";
    img.onload = () => {
      if (state.disposed || seq !== state.loadSeq) return;
      state.img = img;
      state.srcW = img.naturalWidth || img.width || 0;
      state.srcH = img.naturalHeight || img.height || 0;
      syncSize();
      draw();
    };
    img.onerror = () => {
      if (state.disposed || seq !== state.loadSeq) return;
      state.img = null;
      state.srcW = 0;
      state.srcH = 0;
      draw();
    };
    img.src = nextSrc;
    return true;
  }

  const ro = new ResizeObserver(() => syncSize());
  ro.observe(host);
  window.addEventListener("resize", syncSize);

  effect(() => {
    const nextSrc = String(props.src?.() ?? "");
    const nextChecker = Boolean(props.checker?.());
    const nextCell = Number(props.checkerCell?.() ?? 4);

    const srcChanged = loadSourceIfNeeded(nextSrc);
    const optChanged = nextChecker !== state.checker || nextCell !== state.checkerCell;
    state.checker = nextChecker;
    state.checkerCell = nextCell;

    if (srcChanged || optChanged) {
      draw();
    }
  });

  host.appendChild(canvas);
  syncSize();
  draw();

  onCleanup(() => {
    state.disposed = true;
    state.loadSeq += 1;
    state.img = null;
    ro.disconnect();
    window.removeEventListener("resize", syncSize);
  });
}
