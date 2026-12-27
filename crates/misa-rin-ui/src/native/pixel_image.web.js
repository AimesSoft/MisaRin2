// Co-located Web HTML5 Canvas 2D Pixel Thumbnail View (`id: pixel_image`).
// Loads `props.src` (WASM `data:image/png;base64,...`) into an `Image()`, caches it by URL,
// and renders onto a physical-pixel `<canvas>` (`Math.round(rect * dpr)`):
// - When downscaling (`srcW > dstW || srcH > dstH`): runs exact premultiplied-alpha Box/Area
//   averaging over the decoded RGBA pixels so 1px fine lines never fragment.
// - When upscaling or 1:1 (`dstW >= srcW && dstH >= srcH`): renders with `image-rendering:
//   pixelated` and `ctx.imageSmoothingEnabled = false` to preserve crisp pixel art.
// Includes integer-aligned physical checkerboard tiles and a crisp 1px border (`rgb(62, 62, 72)`).

const MAX_PHYSICAL_DIM = 1024;

function buildBoxSpans(srcLen, dstLen) {
  const start = new Int32Array(dstLen);
  const end = new Int32Array(dstLen);
  const wFirst = new Float64Array(dstLen);
  const wLast = new Float64Array(dstLen);
  for (let d = 0; d < dstLen; d += 1) {
    const p0 = d * srcLen;
    const p1 = (d + 1) * srcLen;
    const s = Math.floor(p0 / dstLen);
    const e = Math.floor((p1 - 1) / dstLen);
    start[d] = s;
    end[d] = e;
    if (s === e) {
      wFirst[d] = p1 - p0;
      wLast[d] = 0;
    } else {
      wFirst[d] = (s + 1) * dstLen - p0;
      wLast[d] = p1 - e * dstLen;
    }
  }
  return { start, end, wFirst, wLast };
}

function renderBoxDownscaledImageData(ctx, srcRgba, srcW, srcH, dstW, dstH, checker, cell, drawBorder) {
  const imgData = ctx.createImageData(dstW, dstH);
  const out = imgData.data;

  const xSpans = buildBoxSpans(srcW, dstW);
  const ySpans = buildBoxSpans(srcH, dstH);
  const totalW = srcW * srcH;
  const halfTotalW = Math.floor(totalW / 2);

  const accR = new Float64Array(dstW);
  const accG = new Float64Array(dstW);
  const accB = new Float64Array(dstW);
  const accA = new Float64Array(dstW);

  for (let ly = 0; ly < dstH; ly += 1) {
    const dstRowOff = ly * dstW * 4;
    const rowIsBorder = drawBorder && (ly === 0 || ly === dstH - 1);
    if (rowIsBorder) {
      for (let lx = 0; lx < dstW; lx += 1) {
        const dOff = dstRowOff + lx * 4;
        out[dOff] = 62;
        out[dOff + 1] = 62;
        out[dOff + 2] = 72;
        out[dOff + 3] = 255;
      }
      continue;
    }

    accR.fill(0);
    accG.fill(0);
    accB.fill(0);
    accA.fill(0);

    const ysStart = ySpans.start[ly];
    const ysEnd = ySpans.end[ly];
    const ysWFirst = ySpans.wFirst[ly];
    const ysWLast = ySpans.wLast[ly];

    for (let sy = ysStart; sy <= ysEnd; sy += 1) {
      const wy = sy === ysStart ? ysWFirst : sy === ysEnd ? ysWLast : dstH;
      const srcRowOff = sy * srcW * 4;
      for (let lx = 0; lx < dstW; lx += 1) {
        const xsStart = xSpans.start[lx];
        const xsEnd = xSpans.end[lx];
        let hr = 0;
        let hg = 0;
        let hb = 0;
        let ha = 0;

        const o0 = srcRowOff + xsStart * 4;
        const a0 = srcRgba[o0 + 3];
        if (a0 !== 0) {
          const wa = a0 * xSpans.wFirst[lx];
          hr += srcRgba[o0] * wa;
          hg += srcRgba[o0 + 1] * wa;
          hb += srcRgba[o0 + 2] * wa;
          ha += wa;
        }

        if (xsEnd > xsStart) {
          if (xsEnd > xsStart + 1) {
            let mr = 0;
            let mg = 0;
            let mb = 0;
            let ma = 0;
            for (let sx = xsStart + 1; sx < xsEnd; sx += 1) {
              const om = srcRowOff + sx * 4;
              const am = srcRgba[om + 3];
              if (am !== 0) {
                mr += srcRgba[om] * am;
                mg += srcRgba[om + 1] * am;
                mb += srcRgba[om + 2] * am;
                ma += am;
              }
            }
            hr += mr * dstW;
            hg += mg * dstW;
            hb += mb * dstW;
            ha += ma * dstW;
          }
          const o1 = srcRowOff + xsEnd * 4;
          const a1 = srcRgba[o1 + 3];
          if (a1 !== 0) {
            const wa = a1 * xSpans.wLast[lx];
            hr += srcRgba[o1] * wa;
            hg += srcRgba[o1 + 1] * wa;
            hb += srcRgba[o1 + 2] * wa;
            ha += wa;
          }
        }

        accR[lx] += hr * wy;
        accG[lx] += hg * wy;
        accB[lx] += hb * wy;
        accA[lx] += ha * wy;
      }
    }

    const cy = Math.floor(ly / cell);
    for (let lx = 0; lx < dstW; lx += 1) {
      const dOff = dstRowOff + lx * 4;
      if (drawBorder && (lx === 0 || lx === dstW - 1)) {
        out[dOff] = 62;
        out[dOff + 1] = 62;
        out[dOff + 2] = 72;
        out[dOff + 3] = 255;
        continue;
      }

      const sumA = accA[lx];
      const outA = Math.min(255, Math.floor((sumA + halfTotalW) / totalW));
      if (outA === 0 || sumA === 0) {
        if (checker) {
          const even = ((Math.floor(lx / cell) + cy) & 1) === 0;
          if (even) {
            out[dOff] = 252;
            out[dOff + 1] = 252;
            out[dOff + 2] = 252;
            out[dOff + 3] = 255;
          } else {
            out[dOff] = 200;
            out[dOff + 1] = 200;
            out[dOff + 2] = 206;
            out[dOff + 3] = 255;
          }
        }
      } else {
        const halfA = Math.floor(sumA / 2);
        const r = Math.min(255, Math.floor((accR[lx] + halfA) / sumA));
        const g = Math.min(255, Math.floor((accG[lx] + halfA) / sumA));
        const b = Math.min(255, Math.floor((accB[lx] + halfA) / sumA));
        if (outA === 255) {
          out[dOff] = r;
          out[dOff + 1] = g;
          out[dOff + 2] = b;
          out[dOff + 3] = 255;
        } else if (checker) {
          const even = ((Math.floor(lx / cell) + cy) & 1) === 0;
          const bgR = even ? 252 : 200;
          const bgG = even ? 252 : 200;
          const bgB = even ? 252 : 206;
          const invA = 255 - outA;
          out[dOff] = Math.floor((r * outA + bgR * invA + 127) / 255);
          out[dOff + 1] = Math.floor((g * outA + bgG * invA + 127) / 255);
          out[dOff + 2] = Math.floor((b * outA + bgB * invA + 127) / 255);
          out[dOff + 3] = 255;
        } else {
          out[dOff] = r;
          out[dOff + 1] = g;
          out[dOff + 2] = b;
          out[dOff + 3] = outA;
        }
      }
    }
  }

  return imgData;
}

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
    srcRgba: null,
    srcRgbaSeq: -1,
    srcCanvas: null,
    srcCtx: null,
    cachedDownscaled: null,
    cachedSeq: -1,
    cachedDstW: 0,
    cachedDstH: 0,
    cachedChecker: false,
    cachedCell: -1,
    checker: true,
    checkerCell: 4,
    physW: 0,
    physH: 0,
    dpr: Math.max(window.devicePixelRatio || 1, 1),
    disposed: false,
  };

  function ensureSourceRgba() {
    if (!state.img || state.srcW <= 0 || state.srcH <= 0) {
      return null;
    }
    if (state.srcRgba && state.srcRgbaSeq === state.loadSeq) {
      return state.srcRgba;
    }
    try {
      if (!state.srcCanvas) {
        state.srcCanvas = document.createElement("canvas");
        state.srcCtx = state.srcCanvas.getContext("2d", { willReadFrequently: true });
      }
      if (!state.srcCtx) {
        return null;
      }
      if (state.srcCanvas.width !== state.srcW || state.srcCanvas.height !== state.srcH) {
        state.srcCanvas.width = state.srcW;
        state.srcCanvas.height = state.srcH;
      }
      state.srcCtx.clearRect(0, 0, state.srcW, state.srcH);
      state.srcCtx.imageSmoothingEnabled = false;
      state.srcCtx.drawImage(state.img, 0, 0, state.srcW, state.srcH);
      const data = state.srcCtx.getImageData(0, 0, state.srcW, state.srcH).data;
      state.srcRgba = data;
      state.srcRgbaSeq = state.loadSeq;
      return data;
    } catch {
      state.srcRgba = null;
      state.srcRgbaSeq = state.loadSeq;
      return null;
    }
  }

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

    const baseCell = Math.max(2, Number.isFinite(state.checkerCell) ? state.checkerCell : 4);
    const cell = Math.max(2, Math.round(baseCell * state.dpr));
    const drawBorder = state.checker && dstW >= 4 && dstH >= 4;
    const useBoxDownscale = state.srcW > dstW || state.srcH > dstH;

    if (useBoxDownscale) {
      if (
        state.cachedDownscaled &&
        state.cachedSeq === state.loadSeq &&
        state.cachedDstW === dstW &&
        state.cachedDstH === dstH &&
        state.cachedChecker === state.checker &&
        state.cachedCell === cell
      ) {
        ctx.putImageData(state.cachedDownscaled, dstX, dstY);
        return;
      }

      const srcRgba = ensureSourceRgba();
      if (srcRgba) {
        const imgData = renderBoxDownscaledImageData(
          ctx,
          srcRgba,
          state.srcW,
          state.srcH,
          dstW,
          dstH,
          state.checker,
          cell,
          drawBorder
        );
        state.cachedDownscaled = imgData;
        state.cachedSeq = state.loadSeq;
        state.cachedDstW = dstW;
        state.cachedDstH = dstH;
        state.cachedChecker = state.checker;
        state.cachedCell = cell;
        ctx.putImageData(imgData, dstX, dstY);
        return;
      }
    }

    if (state.checker) {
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

    if (useBoxDownscale) {
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "high";
    } else {
      ctx.imageSmoothingEnabled = false;
    }
    ctx.drawImage(state.img, 0, 0, state.srcW, state.srcH, dstX, dstY, dstW, dstH);

    if (drawBorder) {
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
      state.srcRgba = null;
      state.cachedDownscaled = null;
      return true;
    }

    state.srcRgba = null;
    state.cachedDownscaled = null;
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
    state.srcRgba = null;
    state.cachedDownscaled = null;
    state.srcCanvas = null;
    state.srcCtx = null;
    ro.disconnect();
    window.removeEventListener("resize", syncSize);
  });
}
