// Co-located Web HTML5 Canvas 2D + native WebGPU (`navigator.gpu`) interactive 3D Viewport (`id: viewport_3d`).
// - When `viewportId === "bedrock:bake"`, `navigator.gpu` is available, and `globalThis.__misarinBridge`
//   publishes a valid `"MRPT"` v1 binary scene packet (`viewport3dGpuPacketRevision` / `viewport3dGpuPacket`),
//   renders progressive Monte Carlo path tracing directly on the browser GPU via WGSL Compute Shaders.
// - Automatically and seamlessly falls back to Canvas 2D (`viewport3dRevision` / `viewport3dMeta` /
//   `viewport3dRgba`) when WebGPU is unavailable, device is lost, multi-view is active, or for non-bake viewports.

const ORBIT_YAW_DEG_PER_PX = 0.6;
const ORBIT_PITCH_DEG_PER_PX = 0.5;

// Matches `RenderViewMode::SixView` 2x3 cell order in `bedrock_renderer.rs`:
// col = idx % 2, row = idx / 2 -> (0,0) 正面, (1,0) 底面, (0,1) 背面, (1,1) 左侧, (0,2) 顶面, (1,2) 右侧
const SIX_VIEW_LABELS = ["正面", "底面", "背面", "左侧", "顶面", "右侧"];

const MRPT_HEADER_BYTES = 64;
const MRPT_UNIFORMS_BYTES = 304;
const MRPT_VERSION = 1;

function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

function makeImageData(bytes, w, h) {
  const expected = w * h * 4;
  const isShared =
    typeof SharedArrayBuffer !== "undefined" && bytes.buffer instanceof SharedArrayBuffer;
  const clamped = isShared
    ? new Uint8ClampedArray(bytes.subarray(0, expected))
    : new Uint8ClampedArray(bytes.buffer, bytes.byteOffset, expected);
  return new ImageData(clamped, w, h);
}

function fillRoundedRect(ctx, x, y, w, h, r) {
  const rr = Math.min(r, w * 0.5, h * 0.5);
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.lineTo(x + w - rr, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + rr);
  ctx.lineTo(x + w, y + h - rr);
  ctx.quadraticCurveTo(x + w, y + h, x + w - rr, y + h);
  ctx.lineTo(x + rr, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - rr);
  ctx.lineTo(x, y + rr);
  ctx.quadraticCurveTo(x, y, x + rr, y);
  ctx.closePath();
  ctx.fill();
}

// ============================================================================
// WGSL Shaders (100% byte-aligned with `gpu_pt_abi.h` & `bedrock_pathtracer.rs`)
// ============================================================================

// Fetch lazily, after the WASM bridge has been installed. Native wgpu uses
// the same files, including the Rust-side layout and entry point tests.
function viewportShader(name) {
  const code = globalThis.__misarinBridge?.viewport3dGpuShader?.(name);
  if (!code) throw new Error(`Missing viewport shader ${name}`);
  return code;
}

const WGSL_BLIT = /* wgsl */ `
struct VsOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
  var pos = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(3.0, -1.0),
    vec2<f32>(-1.0, 3.0)
  );
  var uv = array<vec2<f32>, 3>(
    vec2<f32>(0.0, 1.0),
    vec2<f32>(2.0, 1.0),
    vec2<f32>(0.0, -1.0)
  );
  var out: VsOut;
  out.pos = vec4<f32>(pos[vid], 0.0, 1.0);
  out.uv = uv[vid];
  return out;
}

@group(0) @binding(0) var src_sampler: sampler;
@group(0) @binding(1) var src_tex: texture_2d<f32>;

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
  let c = textureSample(src_tex, src_sampler, in.uv);
  return vec4<f32>(c.rgb * c.a, c.a);
}
`;

// ============================================================================
// Zero-copy "MRPT" v1 binary packet parser
// ============================================================================

function parseMrptPacket(bytes) {
  if (!bytes || bytes.byteLength < MRPT_HEADER_BYTES) return null;
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (
    dv.getUint8(0) !== 0x4d || // 'M'
    dv.getUint8(1) !== 0x52 || // 'R'
    dv.getUint8(2) !== 0x50 || // 'P'
    dv.getUint8(3) !== 0x54    // 'T'
  ) {
    return null;
  }
  const version = dv.getUint32(4, true);
  if (version !== MRPT_VERSION) return null;

  const uOff = dv.getUint32(8, true);
  const uLen = dv.getUint32(12, true);
  const bvhOff = dv.getUint32(16, true);
  const bvhLen = dv.getUint32(20, true);
  const triOff = dv.getUint32(24, true);
  const triLen = dv.getUint32(28, true);
  const skinOff = dv.getUint32(32, true);
  const skinLen = dv.getUint32(36, true);
  const envOff = dv.getUint32(40, true);
  const envLen = dv.getUint32(44, true);
  const sceneHash = dv.getBigUint64(48, true);
  const envHash = dv.getBigUint64(56, true);

  const total = bytes.byteLength;
  if (
    uLen !== MRPT_UNIFORMS_BYTES ||
    uOff + uLen > total ||
    bvhOff + bvhLen > total ||
    triOff + triLen > total ||
    skinOff + skinLen > total ||
    envOff + envLen > total
  ) {
    return null;
  }

  const uniforms = bytes.subarray(uOff, uOff + uLen);
  const udv = new DataView(uniforms.buffer, uniforms.byteOffset, uniforms.byteLength);
  const width = udv.getUint32(0, true);
  const height = udv.getUint32(4, true);
  if (width === 0 || height === 0) return null;

  return {
    uniforms,
    bvh: bytes.subarray(bvhOff, bvhOff + bvhLen),
    tris: bytes.subarray(triOff, triOff + triLen),
    skin: bytes.subarray(skinOff, skinOff + skinLen),
    env: bytes.subarray(envOff, envOff + envLen),
    sceneHash,
    envHash,
    width,
    height,
    totalSamples: clamp(udv.getUint32(16, true) || 64, 1, 2048),
    transparentBg: udv.getUint32(140, true) !== 0,
    bloomStrength: udv.getFloat32(176, true),
    denoiseEnabled: udv.getUint32(188, true) !== 0,
    isMultiView: udv.getUint32(196, true) !== 0,
  };
}

// ============================================================================
// Shared WebGPU Device + Compiled Pipeline Cache (compiled once per page)
// ============================================================================

let sharedGpuPromise = null;
let sharedGpuState = null;

function resetSharedGpu(expectedDevice) {
  if (expectedDevice && sharedGpuState && sharedGpuState.device !== expectedDevice) {
    return;
  }
  sharedGpuState = null;
  sharedGpuPromise = null;
}

async function getSharedWebGpu() {
  if (sharedGpuState) return sharedGpuState;
  if (sharedGpuPromise) return sharedGpuPromise;

  sharedGpuPromise = (async () => {
    if (typeof navigator === "undefined" || !navigator.gpu) {
      throw new Error("navigator.gpu unavailable");
    }
    const adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
    if (!adapter) {
      throw new Error("No WebGPU adapter available");
    }
    const device = await adapter.requestDevice();
    if (!device) {
      throw new Error("requestDevice returned null");
    }

    const format = navigator.gpu.getPreferredCanvasFormat();
    device.lost.then(() => {
      resetSharedGpu(device);
    });

    // Validate all WGSL shader modules explicitly via getCompilationInfo().
    device.pushErrorScope("validation");
    const shaderSpecs = [
      ["WGSL_PATHTRACE", viewportShader("pathtrace")],
      ["WGSL_ATROUS", viewportShader("atrous")],
      ["WGSL_BLOOM_H", viewportShader("bloom_h")],
      ["WGSL_TONEMAP", viewportShader("tonemap")],
      ["WGSL_BLIT", WGSL_BLIT],
    ];
    const modules = {};
    for (const [name, code] of shaderSpecs) {
      modules[name] = device.createShaderModule({ label: name, code });
    }
    const compileInfos = await Promise.all(
      shaderSpecs.map(async ([name]) => {
        const info =
          typeof modules[name].getCompilationInfo === "function"
            ? await modules[name].getCompilationInfo()
            : { messages: [] };
        return [name, info?.messages || []];
      }),
    );
    const shaderScopeErr = await device.popErrorScope();
    for (const [name, msgs] of compileInfos) {
      const errs = msgs.filter((m) => m.type === "error");
      if (errs.length > 0) {
        const detail = errs
          .map((m) => `${name}:${m.lineNum}:${m.linePos} ${m.message}`)
          .join("; ");
        device.destroy?.();
        throw new Error(`WGSL compilation failed: ${detail}`);
      }
    }
    if (shaderScopeErr) {
      device.destroy?.();
      throw new Error(`Shader module validation failed: ${shaderScopeErr.message}`);
    }

    // Validate all compute & render pipelines inside an explicit validation error scope.
    device.pushErrorScope("validation");
    const ptPipeline = device.createComputePipeline({
      layout: "auto",
      compute: { module: modules.WGSL_PATHTRACE, entryPoint: "main" },
    });
    const atrousPipeline = device.createComputePipeline({
      layout: "auto",
      compute: { module: modules.WGSL_ATROUS, entryPoint: "main" },
    });
    const bloomHPipeline = device.createComputePipeline({
      layout: "auto",
      compute: { module: modules.WGSL_BLOOM_H, entryPoint: "main" },
    });
    const tonemapPipeline = device.createComputePipeline({
      layout: "auto",
      compute: { module: modules.WGSL_TONEMAP, entryPoint: "main" },
    });
    const blitPipeline = device.createRenderPipeline({
      layout: "auto",
      vertex: { module: modules.WGSL_BLIT, entryPoint: "vs_main" },
      fragment: {
        module: modules.WGSL_BLIT,
        entryPoint: "fs_main",
        targets: [{ format }],
      },
      primitive: { topology: "triangle-list" },
    });
    const blitSampler = device.createSampler({
      magFilter: "linear",
      minFilter: "linear",
    });
    const pipeErr = await device.popErrorScope();
    if (pipeErr) {
      device.destroy?.();
      throw new Error(`Pipeline validation failed: ${pipeErr.message}`);
    }

    sharedGpuState = {
      device,
      format,
      ptPipeline,
      atrousPipeline,
      bloomHPipeline,
      tonemapPipeline,
      blitPipeline,
      blitSampler,
    };
    return sharedGpuState;
  })().catch((err) => {
    resetSharedGpu(null);
    throw err;
  });

  return sharedGpuPromise;
}

// ============================================================================
// WebGPU Progressive Path Tracer Controller
// ============================================================================

function createWebGpuController(gpuCanvas, { onReady, onFallback, onProgress }) {
  const g = {
    supported: typeof navigator !== "undefined" && Boolean(navigator.gpu),
    initStarted: false,
    ready: false,
    failed: false,
    disposed: false,
    active: false,
    hasFrame: false,

    device: null,
    ctx: null,
    format: "bgra8unorm",

    ptPipeline: null,
    atrousPipeline: null,
    bloomHPipeline: null,
    tonemapPipeline: null,
    blitPipeline: null,
    blitSampler: null,

    uniformBuf: null,
    stepBufs: [],
    bloomParamsBuf: null,

    bvhBuf: null,
    trisBuf: null,
    skinBuf: null,
    envBuf: null,
    cachedSceneHash: null,
    cachedEnvHash: null,

    accumRadBuf: null,
    accumGbufBuf: null,
    denoiseABuf: null,
    denoiseBBuf: null,
    bloomHBuf: null,
    outTex: null,
    outTexView: null,

    fbW: 0,
    fbH: 0,
    bloomW: 0,
    bloomH: 0,

    // Cached BindGroups (rebuilt on scene/env/framebuffer change)
    bgPt: null,
    bgAtrous: [null, null, null],
    bgBloomH: null,
    bgTonemap: null,
    bgBlit: null,
    bindGroupsDirty: true,

    // Progressive state
    fetchedPacketRev: 0,
    uniformBytes: new Uint8Array(MRPT_UNIFORMS_BYTES),
    uniformDv: null,
    width: 0,
    height: 0,
    totalSamples: 64,
    accumSamples: 0,
    lastReportedSamples: 0,
    needsReset: true,
    transparentBg: false,
    bloomStrength: 0,
    denoiseEnabled: true,
    isMultiView: false,
  };
  g.uniformDv = new DataView(g.uniformBytes.buffer);

  function markFailed(reason) {
    if (g.failed) return;
    if (reason) {
      console.error("[viewport_3d/webgpu] Falling back to Canvas 2D:", reason);
    }
    g.failed = true;
    g.ready = false;
    g.active = false;
    g.hasFrame = false;
    gpuCanvas.style.display = "none";
    onFallback?.();
  }

  function createStorageBuf(data, minBytes) {
    const size = Math.max(minBytes, ((data.byteLength + 15) & ~15));
    const buf = g.device.createBuffer({
      size,
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
    });
    if (data.byteLength > 0) {
      g.device.queue.writeBuffer(buf, 0, data.buffer, data.byteOffset, data.byteLength);
    }
    return buf;
  }

  function destroyFrameBuffers() {
    g.accumRadBuf?.destroy();
    g.accumGbufBuf?.destroy();
    g.denoiseABuf?.destroy();
    g.denoiseBBuf?.destroy();
    g.bloomHBuf?.destroy();
    g.outTex?.destroy();
    g.accumRadBuf = null;
    g.accumGbufBuf = null;
    g.denoiseABuf = null;
    g.denoiseBBuf = null;
    g.bloomHBuf = null;
    g.outTex = null;
    g.outTexView = null;
    g.fbW = 0;
    g.fbH = 0;
    g.bindGroupsDirty = true;
  }

  function ensureFrameBuffers(w, h) {
    if (g.fbW === w && g.fbH === h && g.outTex) return true;
    const pixels = w * h;
    const maxBinding = g.device.limits?.maxStorageBufferBindingSize || 134217728;
    if (pixels <= 0 || pixels * 48 > maxBinding) {
      return false;
    }
    destroyFrameBuffers();
    const bw = Math.max(1, Math.floor(w / 2));
    const bh = Math.max(1, Math.floor(h / 2));

    g.accumRadBuf = g.device.createBuffer({
      size: pixels * 32,
      usage: GPUBufferUsage.STORAGE,
    });
    g.accumGbufBuf = g.device.createBuffer({
      size: pixels * 48,
      usage: GPUBufferUsage.STORAGE,
    });
    g.denoiseABuf = g.device.createBuffer({
      size: pixels * 32,
      usage: GPUBufferUsage.STORAGE,
    });
    g.denoiseBBuf = g.device.createBuffer({
      size: pixels * 32,
      usage: GPUBufferUsage.STORAGE,
    });
    g.bloomHBuf = g.device.createBuffer({
      size: bw * bh * 16,
      usage: GPUBufferUsage.STORAGE,
    });
    g.outTex = g.device.createTexture({
      size: { width: w, height: h },
      format: "rgba8unorm",
      usage: GPUTextureUsage.STORAGE_BINDING | GPUTextureUsage.TEXTURE_BINDING,
    });
    g.outTexView = g.outTex.createView();

    const bp = new Uint32Array([bw, bh, 0, 0]);
    g.device.queue.writeBuffer(g.bloomParamsBuf, 0, bp);

    g.fbW = w;
    g.fbH = h;
    g.bloomW = bw;
    g.bloomH = bh;
    g.bindGroupsDirty = true;
    return true;
  }

  function rebuildBindGroups() {
    if (!g.bvhBuf || !g.trisBuf || !g.skinBuf || !g.envBuf || !g.outTexView) return false;
    const dev = g.device;
    const finalDenoiseBuf = g.denoiseEnabled ? g.denoiseBBuf : g.denoiseABuf;

    dev.pushErrorScope("validation");
    g.bgPt = dev.createBindGroup({
      layout: g.ptPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: g.uniformBuf } },
        { binding: 1, resource: { buffer: g.bvhBuf } },
        { binding: 2, resource: { buffer: g.trisBuf } },
        { binding: 3, resource: { buffer: g.skinBuf } },
        { binding: 4, resource: { buffer: g.envBuf } },
        { binding: 5, resource: { buffer: g.accumRadBuf } },
        { binding: 6, resource: { buffer: g.accumGbufBuf } },
        { binding: 7, resource: { buffer: g.denoiseABuf } },
      ],
    });

    // 3 ping-pong rounds: (0: A->B step=1), (1: B->A step=2), (2: A->B step=4)
    const pairs = [
      [g.denoiseABuf, g.denoiseBBuf],
      [g.denoiseBBuf, g.denoiseABuf],
      [g.denoiseABuf, g.denoiseBBuf],
    ];
    for (let r = 0; r < 3; r++) {
      g.bgAtrous[r] = dev.createBindGroup({
        layout: g.atrousPipeline.getBindGroupLayout(0),
        entries: [
          { binding: 0, resource: { buffer: g.uniformBuf } },
          { binding: 1, resource: { buffer: g.stepBufs[r] } },
          { binding: 2, resource: { buffer: g.accumGbufBuf } },
          { binding: 3, resource: { buffer: pairs[r][0] } },
          { binding: 4, resource: { buffer: pairs[r][1] } },
        ],
      });
    }

    g.bgBloomH = dev.createBindGroup({
      layout: g.bloomHPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: g.uniformBuf } },
        { binding: 1, resource: { buffer: g.bloomParamsBuf } },
        { binding: 2, resource: { buffer: g.accumGbufBuf } },
        { binding: 3, resource: { buffer: finalDenoiseBuf } },
        { binding: 4, resource: { buffer: g.bloomHBuf } },
      ],
    });

    g.bgTonemap = dev.createBindGroup({
      layout: g.tonemapPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: g.uniformBuf } },
        { binding: 1, resource: { buffer: g.bloomParamsBuf } },
        { binding: 2, resource: { buffer: g.accumGbufBuf } },
        { binding: 3, resource: { buffer: finalDenoiseBuf } },
        { binding: 4, resource: { buffer: g.bloomHBuf } },
        { binding: 5, resource: g.outTexView },
      ],
    });

    g.bgBlit = dev.createBindGroup({
      layout: g.blitPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: g.blitSampler },
        { binding: 1, resource: g.outTexView },
      ],
    });

    dev
      .popErrorScope()
      .then((err) => {
        if (err && !g.disposed) {
          markFailed(`BindGroup validation failed: ${err.message}`);
        }
      })
      .catch(() => {});

    g.bindGroupsDirty = false;
    return true;
  }

  let uncapturedHandler = null;

  async function initAsync() {
    if (!g.supported || g.disposed || g.initStarted) return;
    g.initStarted = true;
    try {
      const shared = await getSharedWebGpu();
      if (!shared || g.disposed) return;

      const {
        device,
        format,
        ptPipeline,
        atrousPipeline,
        bloomHPipeline,
        tonemapPipeline,
        blitPipeline,
        blitSampler,
      } = shared;

      const ctx = gpuCanvas.getContext("webgpu");
      if (!ctx) {
        markFailed("webgpu canvas context unavailable");
        return;
      }

      ctx.configure({
        device,
        format,
        alphaMode: "premultiplied",
      });

      device.lost.then((info) => {
        if (!g.disposed) markFailed(`GPU device lost: ${info?.message || info?.reason || ""}`);
      });
      uncapturedHandler = (ev) => {
        if (!g.disposed) {
          markFailed(`Uncaptured WebGPU error: ${ev?.error?.message || ev?.error || "unknown"}`);
        }
      };
      device.addEventListener?.("uncapturederror", uncapturedHandler);

      g.ptPipeline = ptPipeline;
      g.atrousPipeline = atrousPipeline;
      g.bloomHPipeline = bloomHPipeline;
      g.tonemapPipeline = tonemapPipeline;
      g.blitPipeline = blitPipeline;
      g.blitSampler = blitSampler;

      g.uniformBuf = device.createBuffer({
        size: MRPT_UNIFORMS_BYTES,
        usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
      });
      g.bloomParamsBuf = device.createBuffer({
        size: 16,
        usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
      });

      const steps = [1, 2, 4];
      g.stepBufs = steps.map((s) => {
        const b = device.createBuffer({
          size: 16,
          usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
        });
        device.queue.writeBuffer(b, 0, new Uint32Array([s, 0, 0, 0]));
        return b;
      });

      g.device = device;
      g.ctx = ctx;
      g.format = format;
      g.ready = true;
      onReady?.();
    } catch (err) {
      markFailed(err?.message || String(err));
    }
  }

  function applyPacket(packet) {
    if (!g.ready || g.failed || !packet) return false;
    if (packet.isMultiView) {
      g.isMultiView = true;
      g.active = false;
      gpuCanvas.style.display = "none";
      return false;
    }
    try {
      const denoiseChanged = g.denoiseEnabled !== packet.denoiseEnabled;
      if (g.cachedSceneHash !== packet.sceneHash || !g.bvhBuf) {
        g.bvhBuf?.destroy();
        g.trisBuf?.destroy();
        g.skinBuf?.destroy();
        g.bvhBuf = createStorageBuf(packet.bvh, 32);
        g.trisBuf = createStorageBuf(packet.tris, 112);
        g.skinBuf = createStorageBuf(packet.skin, 16);
        g.cachedSceneHash = packet.sceneHash;
        g.bindGroupsDirty = true;
      }
      if (g.cachedEnvHash !== packet.envHash || !g.envBuf) {
        g.envBuf?.destroy();
        g.envBuf = createStorageBuf(packet.env, 16);
        g.cachedEnvHash = packet.envHash;
        g.bindGroupsDirty = true;
      }
      if (!ensureFrameBuffers(packet.width, packet.height)) {
        markFailed();
        return false;
      }

      g.uniformBytes.set(packet.uniforms);
      g.width = packet.width;
      g.height = packet.height;
      g.totalSamples = packet.totalSamples;
      g.transparentBg = packet.transparentBg;
      g.bloomStrength = packet.bloomStrength;
      g.denoiseEnabled = packet.denoiseEnabled;
      g.isMultiView = false;
      g.accumSamples = 0;
      g.lastReportedSamples = 0;
      g.needsReset = true;
      if (denoiseChanged) g.bindGroupsDirty = true;

      if (gpuCanvas.width !== g.width || gpuCanvas.height !== g.height) {
        gpuCanvas.width = g.width;
        gpuCanvas.height = g.height;
        g.hasFrame = false;
      }

      g.active = true;
      return true;
    } catch (err) {
      markFailed(err?.message || String(err));
      return false;
    }
  }

  function stepRender(isDragging) {
    if (!g.ready || g.failed || !g.active || g.width <= 0 || g.height <= 0) return false;
    if (g.accumSamples >= g.totalSamples && !g.needsReset) return false;
    try {
      if (g.bindGroupsDirty && !rebuildBindGroups()) return false;

      const checkScope = g.needsReset;
      if (checkScope) {
        g.device.pushErrorScope("validation");
      }

      const remaining = Math.max(1, g.totalSamples - g.accumSamples);
      const batch =
        g.accumSamples === 0 || isDragging ? 1 : Math.min(4, remaining);

      g.uniformDv.setUint32(8, g.accumSamples, true);
      g.uniformDv.setUint32(12, batch, true);
      g.uniformDv.setUint32(28, g.needsReset ? 1 : 0, true);
      g.device.queue.writeBuffer(g.uniformBuf, 0, g.uniformBytes);

      const gx = Math.ceil(g.width / 8);
      const gy = Math.ceil(g.height / 8);
      const encoder = g.device.createCommandEncoder();

      // Stage 1: Progressive PathTrace Batch
      {
        const pass = encoder.beginComputePass();
        pass.setPipeline(g.ptPipeline);
        pass.setBindGroup(0, g.bgPt);
        pass.dispatchWorkgroups(gx, gy, 1);
        pass.end();
      }

      // Stage 2: 3-round A-Trous Albedo-Demodulated Edge-Preserving Denoiser
      if (g.denoiseEnabled) {
        for (let r = 0; r < 3; r++) {
          const pass = encoder.beginComputePass();
          pass.setPipeline(g.atrousPipeline);
          pass.setBindGroup(0, g.bgAtrous[r]);
          pass.dispatchWorkgroups(gx, gy, 1);
          pass.end();
        }
      }

      // Stage 3: Half-Res Bloom Extract + Horizontal 9-tap Blur
      if (!g.transparentBg && g.bloomStrength > 0.001 && g.width >= 4 && g.height >= 4) {
        const pass = encoder.beginComputePass();
        pass.setPipeline(g.bloomHPipeline);
        pass.setBindGroup(0, g.bgBloomH);
        pass.dispatchWorkgroups(Math.ceil(g.bloomW / 8), Math.ceil(g.bloomH / 8), 1);
        pass.end();
      }

      // Stage 4: Bloom V Blur + ACES Filmic + Brightness/Contrast + sRGB -> outTex
      {
        const pass = encoder.beginComputePass();
        pass.setPipeline(g.tonemapPipeline);
        pass.setBindGroup(0, g.bgTonemap);
        pass.dispatchWorkgroups(gx, gy, 1);
        pass.end();
      }

      // Stage 5: Fullscreen Blit -> Premultiplied WebGPU Canvas
      {
        const texView = g.ctx.getCurrentTexture().createView();
        const rpass = encoder.beginRenderPass({
          colorAttachments: [
            {
              view: texView,
              clearValue: { r: 0, g: 0, b: 0, a: 0 },
              loadOp: "clear",
              storeOp: "store",
            },
          ],
        });
        rpass.setPipeline(g.blitPipeline);
        rpass.setBindGroup(0, g.bgBlit);
        rpass.draw(3, 1, 0, 0);
        rpass.end();
      }

      g.device.queue.submit([encoder.finish()]);

      g.accumSamples += batch;
      g.needsReset = false;
      g.hasFrame = true;
      const curSamples = g.accumSamples;
      const totalSamples = g.totalSamples;
      const done = curSamples >= totalSamples;
      const shouldReport =
        g.lastReportedSamples === 0 ||
        done ||
        curSamples - g.lastReportedSamples >= 8;
      if (shouldReport) {
        g.lastReportedSamples = curSamples;
      }

      if (checkScope) {
        const reportRev = g.fetchedPacketRev;
        g.device
          .popErrorScope()
          .then((err) => {
            if (g.disposed) return;
            if (err) {
              markFailed(`Render pass validation failed: ${err.message}`);
            } else if (shouldReport && g.fetchedPacketRev === reportRev && g.accumSamples <= curSamples) {
              onProgress?.(curSamples, totalSamples, done);
            }
          })
          .catch(() => {});
      } else if (shouldReport) {
        onProgress?.(curSamples, totalSamples, done);
      }
      return true;
    } catch (err) {
      markFailed(err?.message || String(err));
      return false;
    }
  }

  function layoutOverlay(dx, dy, dw, dh) {
    gpuCanvas.style.left = `${dx}px`;
    gpuCanvas.style.top = `${dy}px`;
    gpuCanvas.style.width = `${dw}px`;
    gpuCanvas.style.height = `${dh}px`;
    gpuCanvas.style.display = "block";
  }

  function hideOverlay() {
    gpuCanvas.style.display = "none";
  }

  function dispose() {
    g.disposed = true;
    g.active = false;
    g.hasFrame = false;
    if (g.device && uncapturedHandler) {
      g.device.removeEventListener?.("uncapturederror", uncapturedHandler);
      uncapturedHandler = null;
    }
    try {
      g.ctx?.unconfigure?.();
    } catch {
      // Ignore
    }
    destroyFrameBuffers();
    g.bvhBuf?.destroy();
    g.trisBuf?.destroy();
    g.skinBuf?.destroy();
    g.envBuf?.destroy();
    g.uniformBuf?.destroy();
    g.bloomParamsBuf?.destroy();
    for (const b of g.stepBufs) b?.destroy();
    g.stepBufs = [];
    // Keep the shared GPUDevice & compiled pipelines alive across modal reopens.
    g.device = null;
    g.ctx = null;
  }

  return {
    state: g,
    ensureInit: () => {
      if (g.supported && !g.initStarted && !g.failed && !g.disposed) {
        initAsync();
      }
    },
    applyPacket,
    stepRender,
    layoutOverlay,
    hideOverlay,
    dispose,
  };
}

// ============================================================================
// Viewport Mount
// ============================================================================

export function mount({ host, props, actions, theme, effect, onCleanup }) {
  host.style.width = "100%";
  host.style.height = "100%";
  host.style.position = "relative";
  host.style.overflow = "hidden";

  const canvas = document.createElement("canvas");
  canvas.style.cssText =
    "width:100%;height:100%;display:block;touch-action:none;user-select:none;-webkit-user-select:none;";
  const ctx = canvas.getContext("2d");

  const gpuCanvas = document.createElement("canvas");
  gpuCanvas.style.cssText =
    "position:absolute;left:0;top:0;width:0;height:0;display:none;pointer-events:none;user-select:none;-webkit-user-select:none;";

  const srcCanvas = document.createElement("canvas");
  const srcCtx = srcCanvas.getContext("2d");

  const state = {
    viewW: 0,
    viewH: 0,
    hasMeasured: false,
    dpr: Math.min(Math.max(window.devicePixelRatio || 1, 1), 3),
    viewportId: "",
    fetchedRev: 0,
    lastPropRev: -1,
    sixView: false,
    isDark: true,
    frameW: 0,
    frameH: 0,
    dragging: false,
    panning: false,
    rolling: false,
    pointerCaptured: false,
    activePointerId: null,
    lastClientX: 0,
    lastClientY: 0,
    lastRollAngle: 0,
    activeTouches: new Map(),
    multiTouchActive: false,
    prevTouchCx: 0,
    prevTouchCy: 0,
    prevTouchDist: 0,
    prevTouchAngle: 0,
    lastPtrU: 0.5,
    lastPtrV: 0.5,
    reportedW: 0,
    reportedH: 0,
    disposed: false,
  };

  let webgpu = null;

  function isWebGpuTargetViewport() {
    return state.viewportId === "bedrock:bake" && !state.sixView;
  }

  function isWebGpuPendingInit() {
    return Boolean(
      webgpu &&
        isWebGpuTargetViewport() &&
        webgpu.state.supported &&
        !webgpu.state.ready &&
        !webgpu.state.failed,
    );
  }

  function isWebGpuActive() {
    return Boolean(
      webgpu &&
        isWebGpuTargetViewport() &&
        webgpu.state.ready &&
        !webgpu.state.failed &&
        webgpu.state.active &&
        !webgpu.state.isMultiView,
    );
  }

  function updateCursor() {
    if (state.sixView) {
      canvas.style.cursor = "default";
    } else if (state.dragging || state.panning || state.rolling || state.pointerCaptured) {
      canvas.style.cursor = "grabbing";
    } else {
      canvas.style.cursor = "grab";
    }
  }

  function wrapAngleRad(delta) {
    let d = delta;
    while (d > Math.PI) d -= Math.PI * 2;
    while (d < -Math.PI) d += Math.PI * 2;
    return d;
  }

  function seedMultiTouch() {
    if (state.activeTouches.size < 2) {
      state.multiTouchActive = false;
      return;
    }
    const pts = Array.from(state.activeTouches.values());
    const a = pts[0];
    const b = pts[1];
    state.prevTouchCx = (a.x + b.x) * 0.5;
    state.prevTouchCy = (a.y + b.y) * 0.5;
    state.prevTouchDist = Math.hypot(b.x - a.x, b.y - a.y);
    state.prevTouchAngle = Math.atan2(b.y - a.y, b.x - a.x);
    state.multiTouchActive = true;
  }

  function pointerModifiersMask(e) {
    return (
      (e.shiftKey ? 1 : 0) |
      (e.ctrlKey ? 2 : 0) |
      (e.altKey ? 4 : 0) |
      (e.metaKey ? 8 : 0)
    );
  }

  function computeDrawSize() {
    const rect = canvas.getBoundingClientRect();
    const vw = state.viewW > 1 ? state.viewW : Math.max(rect.width, 1);
    const vh = state.viewH > 1 ? state.viewH : Math.max(rect.height, 1);
    const targetW = isWebGpuActive() ? webgpu.state.width : state.frameW;
    const targetH = isWebGpuActive() ? webgpu.state.height : state.frameH;
    if (targetW > 0 && targetH > 0) {
      const scale = Math.min(vw / targetW, vh / targetH);
      return {
        dw: Math.max(1, targetW * scale),
        dh: Math.max(1, targetH * scale),
      };
    }
    return { dw: vw, dh: vh };
  }

  function computeNormalizedUV(clientX, clientY) {
    const rect = canvas.getBoundingClientRect();
    const x = clientX - rect.left;
    const y = clientY - rect.top;
    const vw = state.viewW > 1 ? state.viewW : Math.max(rect.width, 1);
    const vh = state.viewH > 1 ? state.viewH : Math.max(rect.height, 1);
    const targetW = isWebGpuActive() ? webgpu.state.width : state.frameW;
    const targetH = isWebGpuActive() ? webgpu.state.height : state.frameH;
    let dx = 0;
    let dy = 0;
    let dw = vw;
    let dh = vh;
    if (targetW > 0 && targetH > 0) {
      const scale = Math.min(vw / targetW, vh / targetH);
      dw = Math.max(1, targetW * scale);
      dh = Math.max(1, targetH * scale);
      dx = (vw - dw) * 0.5;
      dy = (vh - dh) * 0.5;
    }
    return {
      u: clamp((x - dx) / dw, 0, 1),
      v: clamp((y - dy) / dh, 0, 1),
    };
  }

  function reportResizeIfNeeded(force) {
    if (!state.hasMeasured || !state.viewportId || state.viewW < 2 || state.viewH < 2) return;
    const bridge = globalThis.__misarinBridge;
    if (!bridge || typeof bridge.viewport3dResize !== "function") return;
    const rw = clamp(Math.round(state.viewW * state.dpr), 64, 1600);
    const rh = clamp(Math.round(state.viewH * state.dpr), 64, 1600);
    if (!force && rw === state.reportedW && rh === state.reportedH) {
      return;
    }
    state.reportedW = rw;
    state.reportedH = rh;
    bridge.viewport3dResize(state.viewportId, rw, rh);
  }

  function stepCpuBakeIfNeeded(maxSamples) {
    if (state.viewportId !== "bedrock:bake") return false;
    if (isWebGpuActive() || isWebGpuPendingInit()) return false;
    const bridge = globalThis.__misarinBridge;
    if (!bridge || typeof bridge.viewport3dStepCpuBake !== "function") return false;
    return Number(bridge.viewport3dStepCpuBake(state.viewportId, maxSamples)) > 0;
  }

  function refreshGpuPacketIfNeeded(force) {
    if (!webgpu || webgpu.state.failed) return false;
    if (!isWebGpuTargetViewport()) {
      if (webgpu.state.active) {
        webgpu.state.active = false;
        webgpu.hideOverlay();
        return true;
      }
      return false;
    }
    if (!webgpu.state.ready) {
      webgpu.ensureInit();
      return false;
    }
    const bridge = globalThis.__misarinBridge;
    if (
      !bridge ||
      typeof bridge.viewport3dGpuPacketRevision !== "function" ||
      typeof bridge.viewport3dGpuPacket !== "function"
    ) {
      return false;
    }
    const pktRev = Number(bridge.viewport3dGpuPacketRevision(state.viewportId)) || 0;
    if (pktRev === 0) {
      if (webgpu.state.active) {
        webgpu.state.active = false;
        webgpu.hideOverlay();
        return true;
      }
      return false;
    }
    if (!force && pktRev === webgpu.state.fetchedPacketRev) {
      return false;
    }
    const raw = bridge.viewport3dGpuPacket(state.viewportId);
    const parsed = parseMrptPacket(raw);
    webgpu.state.fetchedPacketRev = pktRev;
    if (!parsed) {
      webgpu.state.active = false;
      webgpu.hideOverlay();
      return true;
    }
    return webgpu.applyPacket(parsed);
  }

  function refreshFrameIfNeeded(force) {
    if (!state.viewportId) {
      if (state.frameW !== 0 || state.frameH !== 0 || state.fetchedRev !== 0) {
        state.frameW = 0;
        state.frameH = 0;
        state.fetchedRev = 0;
        return true;
      }
      return false;
    }
    const bridge = globalThis.__misarinBridge;
    if (!bridge || typeof bridge.viewport3dRevision !== "function") return false;
    const curRev = Number(bridge.viewport3dRevision(state.viewportId)) || 0;
    if (!force && curRev === state.fetchedRev && (curRev === 0 || state.frameW > 0)) {
      return false;
    }
    const meta =
      typeof bridge.viewport3dMeta === "function"
        ? bridge.viewport3dMeta(state.viewportId)
        : null;
    const w = meta && meta.length >= 2 ? Number(meta[0]) : 0;
    const h = meta && meta.length >= 2 ? Number(meta[1]) : 0;
    if (w > 0 && h > 0 && typeof bridge.viewport3dRgba === "function" && srcCtx) {
      const bytes = bridge.viewport3dRgba(state.viewportId);
      if (bytes && bytes.length >= w * h * 4) {
        if (srcCanvas.width !== w || srcCanvas.height !== h) {
          srcCanvas.width = w;
          srcCanvas.height = h;
        }
        srcCtx.putImageData(makeImageData(bytes, w, h), 0, 0);
        state.frameW = w;
        state.frameH = h;
        state.fetchedRev = curRev;
        return true;
      }
    }
    state.frameW = 0;
    state.frameH = 0;
    state.fetchedRev = curRev;
    return true;
  }

  function draw() {
    if (!ctx || state.viewW <= 0 || state.viewH <= 0) return;
    const w = state.viewW;
    const h = state.viewH;
    const dpr = state.dpr;
    const useGpu = isWebGpuActive();

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, 0, w, h);
    ctx.clip();

    ctx.fillStyle = state.isDark ? "#1c1d22" : "#e8eaee";
    ctx.fillRect(0, 0, w, h);

    let gridX = 0;
    let gridY = 0;
    let gridW = w;
    let gridH = h;

    const targetW = useGpu ? webgpu.state.width : state.frameW;
    const targetH = useGpu ? webgpu.state.height : state.frameH;
    const showGpuOverlay = Boolean(useGpu && webgpu.state.hasFrame);

    if (targetW > 0 && targetH > 0) {
      const scale = Math.min(w / targetW, h / targetH);
      const dw = targetW * scale;
      const dh = targetH * scale;
      const dx = (w - dw) * 0.5;
      const dy = (h - dh) * 0.5;
      gridX = dx;
      gridY = dy;
      gridW = dw;
      gridH = dh;

      ctx.save();
      ctx.beginPath();
      ctx.rect(dx, dy, dw, dh);
      ctx.clip();

      const tile = 8;
      ctx.fillStyle = state.isDark ? "#222226" : "#eceef2";
      ctx.fillRect(dx, dy, dw, dh);
      ctx.fillStyle = state.isDark ? "#2a2a2e" : "#dadce0";
      const col0 = Math.floor(Math.max(0, dx) / tile);
      const col1 = Math.ceil(Math.min(w, dx + dw) / tile);
      const row0 = Math.floor(Math.max(0, dy) / tile);
      const row1 = Math.ceil(Math.min(h, dy + dh) / tile);
      for (let r = row0; r < row1; r++) {
        for (let c = col0; c < col1; c++) {
          if (((r + c) & 1) === 0) {
            ctx.fillRect(c * tile, r * tile, tile, tile);
          }
        }
      }

      if (showGpuOverlay) {
        webgpu.layoutOverlay(dx, dy, dw, dh);
      } else {
        webgpu?.hideOverlay();
        if (state.frameW > 0 && state.frameH > 0) {
          ctx.imageSmoothingEnabled = false;
          ctx.drawImage(srcCanvas, dx, dy, dw, dh);
        }
      }
      ctx.restore();
    } else {
      webgpu?.hideOverlay();
    }

    if (!useGpu && state.sixView && gridW > 16 && gridH > 16) {
      const cellW = gridW / 2;
      const cellH = gridH / 3;
      ctx.save();
      ctx.font =
        '600 10px -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif';
      ctx.textBaseline = "middle";
      ctx.textAlign = "left";
      for (let idx = 0; idx < SIX_VIEW_LABELS.length; idx++) {
        const col = idx % 2;
        const row = Math.floor(idx / 2);
        const label = SIX_VIEW_LABELS[idx];
        const cx = gridX + col * cellW;
        const cy = gridY + row * cellH;
        const textW = ctx.measureText(label).width;
        const padX = 6;
        const pillW = Math.ceil(textW + padX * 2);
        const pillH = 18;
        const bx = cx + 6;
        const by = cy + 6;
        ctx.fillStyle = "rgba(16, 18, 24, 0.66)";
        fillRoundedRect(ctx, bx, by, pillW, pillH, 4);
        ctx.fillStyle = "rgba(245, 247, 252, 0.94)";
        ctx.fillText(label, bx + padX, by + pillH * 0.5 + 0.5);
      }
      ctx.restore();
    }

    ctx.restore();
  }

  webgpu = createWebGpuController(gpuCanvas, {
    onReady: () => {
      if (state.disposed) return;
      refreshGpuPacketIfNeeded(true);
      if (isWebGpuActive()) {
        webgpu.stepRender(state.dragging);
      }
      draw();
    },
    onFallback: () => {
      if (state.disposed) return;
      stepCpuBakeIfNeeded(1);
      refreshFrameIfNeeded(true);
      draw();
    },
    onProgress: (cur, total, done) => {
      if (state.disposed || !state.viewportId) return;
      const bridge = globalThis.__misarinBridge;
      if (bridge && typeof bridge.viewport3dReportGpuProgress === "function") {
        bridge.viewport3dReportGpuProgress(state.viewportId, cur, total, done ? 1 : 0);
      }
    },
  });

  const onPointerDown = (e) => {
    if (e.pointerType === "touch") {
      state.activeTouches.set(e.pointerId, { x: e.clientX, y: e.clientY });
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch {
        // Ignore
      }
      if (state.activeTouches.size >= 2) {
        const bridge = globalThis.__misarinBridge;
        if (
          state.pointerCaptured &&
          state.viewportId &&
          bridge &&
          typeof bridge.viewport3dPointer === "function"
        ) {
          bridge.viewport3dPointer(state.viewportId, 3, state.lastPtrU, state.lastPtrV, 0, 0);
        }
        state.pointerCaptured = false;
        state.dragging = false;
        state.panning = false;
        state.rolling = false;
        seedMultiTouch();
        updateCursor();
        return;
      }
    }
    const isRollTrigger = !state.sixView && e.button === 0 && e.altKey;
    if (isRollTrigger) {
      e.preventDefault();
      const rect = canvas.getBoundingClientRect();
      state.pointerCaptured = false;
      state.dragging = false;
      state.panning = false;
      state.rolling = true;
      state.activePointerId = e.pointerId;
      state.lastRollAngle = Math.atan2(
        e.clientY - (rect.top + rect.height * 0.5),
        e.clientX - (rect.left + rect.width * 0.5),
      );
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch {
        // Ignore
      }
      updateCursor();
      return;
    }
    const isPanTrigger =
      !state.sixView && (e.button === 1 || e.button === 2 || (e.button === 0 && e.shiftKey));
    if (isPanTrigger) {
      e.preventDefault();
      state.pointerCaptured = false;
      state.dragging = false;
      state.rolling = false;
      state.panning = true;
      state.activePointerId = e.pointerId;
      state.lastClientX = e.clientX;
      state.lastClientY = e.clientY;
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch {
        // Ignore
      }
      updateCursor();
      return;
    }
    if (e.button !== 0) return;
    const bridge = globalThis.__misarinBridge;
    if (
      !state.sixView &&
      state.viewportId &&
      bridge &&
      typeof bridge.viewport3dPointer === "function"
    ) {
      const { u, v } = computeNormalizedUV(e.clientX, e.clientY);
      const mods = pointerModifiersMask(e);
      if (Number(bridge.viewport3dPointer(state.viewportId, 0, u, v, 0, mods)) !== 0) {
        state.pointerCaptured = true;
        state.dragging = false;
        state.panning = false;
        state.rolling = false;
        state.activePointerId = e.pointerId;
        state.lastClientX = e.clientX;
        state.lastClientY = e.clientY;
        state.lastPtrU = u;
        state.lastPtrV = v;
        try {
          canvas.setPointerCapture(e.pointerId);
        } catch {
          // Ignore
        }
        if (refreshFrameIfNeeded(false)) {
          draw();
        }
        updateCursor();
        return;
      }
    }
    state.pointerCaptured = false;
    state.panning = false;
    state.rolling = false;
    state.dragging = true;
    state.activePointerId = e.pointerId;
    state.lastClientX = e.clientX;
    state.lastClientY = e.clientY;
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch {
      // Ignore
    }
    updateCursor();
  };

  const onPointerMove = (e) => {
    if (e.pointerType === "touch" && state.activeTouches.has(e.pointerId)) {
      state.activeTouches.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (state.multiTouchActive && state.activeTouches.size >= 2) {
        const pts = Array.from(state.activeTouches.values());
        const a = pts[0];
        const b = pts[1];
        const cx = (a.x + b.x) * 0.5;
        const cy = (a.y + b.y) * 0.5;
        const dist = Math.hypot(b.x - a.x, b.y - a.y);
        const angle = Math.atan2(b.y - a.y, b.x - a.x);
        const dx = cx - state.prevTouchCx;
        const dy = cy - state.prevTouchCy;
        const dAngleRad = wrapAngleRad(angle - state.prevTouchAngle);
        const factor =
          state.prevTouchDist > 4 && dist > 4 ? dist / state.prevTouchDist : 1.0;
        state.prevTouchCx = cx;
        state.prevTouchCy = cy;
        state.prevTouchDist = dist;
        state.prevTouchAngle = angle;

        const bridge = globalThis.__misarinBridge;
        if (state.viewportId && bridge) {
          if (Math.abs(factor - 1.0) > 1e-4 && typeof bridge.viewport3dZoom === "function") {
            bridge.viewport3dZoom(state.viewportId, factor);
          }
          if (
            !state.sixView &&
            (Math.abs(dx) > 1e-4 || Math.abs(dy) > 1e-4) &&
            typeof bridge.viewport3dPan === "function"
          ) {
            const { dw, dh } = computeDrawSize();
            bridge.viewport3dPan(state.viewportId, dx / dw, dy / dh);
          }
          if (
            !state.sixView &&
            Math.abs(dAngleRad) > 1e-4 &&
            typeof bridge.viewport3dRoll === "function"
          ) {
            bridge.viewport3dRoll(state.viewportId, (dAngleRad * 180) / Math.PI);
          }
          if (refreshFrameIfNeeded(false)) {
            draw();
          }
        }
        return;
      }
    }
    if (state.rolling && e.pointerId === state.activePointerId) {
      const rect = canvas.getBoundingClientRect();
      const angle = Math.atan2(
        e.clientY - (rect.top + rect.height * 0.5),
        e.clientX - (rect.left + rect.width * 0.5),
      );
      const dAngleRad = wrapAngleRad(angle - state.lastRollAngle);
      state.lastRollAngle = angle;
      if (state.sixView || !state.viewportId || Math.abs(dAngleRad) <= 1e-5) return;
      const bridge = globalThis.__misarinBridge;
      if (bridge && typeof bridge.viewport3dRoll === "function") {
        bridge.viewport3dRoll(state.viewportId, (dAngleRad * 180) / Math.PI);
        if (refreshFrameIfNeeded(false)) {
          draw();
        }
      }
      return;
    }
    if (state.panning && e.pointerId === state.activePointerId) {
      const dx = e.clientX - state.lastClientX;
      const dy = e.clientY - state.lastClientY;
      state.lastClientX = e.clientX;
      state.lastClientY = e.clientY;
      if (state.sixView || !state.viewportId) return;
      if (Math.abs(dx) <= 1e-4 && Math.abs(dy) <= 1e-4) return;
      const bridge = globalThis.__misarinBridge;
      if (bridge && typeof bridge.viewport3dPan === "function") {
        const { dw, dh } = computeDrawSize();
        bridge.viewport3dPan(state.viewportId, dx / dw, dy / dh);
        if (refreshFrameIfNeeded(false)) {
          draw();
        }
      }
      return;
    }
    if (state.pointerCaptured && e.pointerId === state.activePointerId) {
      state.lastClientX = e.clientX;
      state.lastClientY = e.clientY;
      const { u, v } = computeNormalizedUV(e.clientX, e.clientY);
      state.lastPtrU = u;
      state.lastPtrV = v;
      const bridge = globalThis.__misarinBridge;
      if (state.viewportId && bridge && typeof bridge.viewport3dPointer === "function") {
        const mods = pointerModifiersMask(e);
        if (Number(bridge.viewport3dPointer(state.viewportId, 1, u, v, 0, mods)) !== 0) {
          if (refreshFrameIfNeeded(false)) {
            draw();
          }
        }
      }
      return;
    }
    if (!state.dragging || e.pointerId !== state.activePointerId) return;
    const dx = e.clientX - state.lastClientX;
    const dy = e.clientY - state.lastClientY;
    state.lastClientX = e.clientX;
    state.lastClientY = e.clientY;
    if (state.sixView || !state.viewportId) return;
    if (Math.abs(dx) <= 1e-4 && Math.abs(dy) <= 1e-4) return;
    const bridge = globalThis.__misarinBridge;
    if (bridge && typeof bridge.viewport3dOrbit === "function") {
      bridge.viewport3dOrbit(
        state.viewportId,
        dx * ORBIT_YAW_DEG_PER_PX,
        dy * ORBIT_PITCH_DEG_PER_PX,
      );
      const gpuUpdated = refreshGpuPacketIfNeeded(false);
      if (isWebGpuActive()) {
        const hadFrame = webgpu.state.hasFrame;
        const stepped = webgpu.stepRender(true);
        if (gpuUpdated || (stepped && !hadFrame)) draw();
      } else {
        stepCpuBakeIfNeeded(1);
        if (refreshFrameIfNeeded(false)) {
          draw();
        }
      }
    }
  };

  const onPointerUp = (e) => {
    if (e.pointerType === "touch") {
      state.activeTouches.delete(e.pointerId);
      if (state.multiTouchActive) {
        if (state.activeTouches.size < 2) {
          state.multiTouchActive = false;
        } else {
          seedMultiTouch();
        }
        try {
          if (canvas.hasPointerCapture(e.pointerId)) {
            canvas.releasePointerCapture(e.pointerId);
          }
        } catch {
          // Ignore
        }
        updateCursor();
        return;
      }
    }
    if (e.pointerId !== state.activePointerId) return;
    if (state.pointerCaptured) {
      const phase = e.type === "pointercancel" ? 3 : 2;
      const uv =
        phase === 3
          ? { u: state.lastPtrU, v: state.lastPtrV }
          : computeNormalizedUV(e.clientX, e.clientY);
      state.lastPtrU = uv.u;
      state.lastPtrV = uv.v;
      state.pointerCaptured = false;
      const bridge = globalThis.__misarinBridge;
      if (state.viewportId && bridge && typeof bridge.viewport3dPointer === "function") {
        const mods = pointerModifiersMask(e);
        if (Number(bridge.viewport3dPointer(state.viewportId, phase, uv.u, uv.v, 0, mods)) !== 0) {
          if (refreshFrameIfNeeded(false)) {
            draw();
          }
        }
      }
    }
    try {
      if (canvas.hasPointerCapture(e.pointerId)) {
        canvas.releasePointerCapture(e.pointerId);
      }
    } catch {
      // Ignore
    }
    state.dragging = false;
    state.panning = false;
    state.rolling = false;
    state.activePointerId = null;
    updateCursor();
  };

  const onContextMenu = (e) => {
    e.preventDefault();
  };

  const onWheel = (e) => {
    e.preventDefault();
    if (!state.viewportId) return;
    const bridge = globalThis.__misarinBridge;
    if (!bridge || typeof bridge.viewport3dZoom !== "function") return;
    const factor =
      e.deltaMode === 1
        ? Math.pow(1.12, clamp(-e.deltaY / 3, -6, 6))
        : Math.exp(clamp(-e.deltaY, -300, 300) * 0.0018);
    if (Number.isFinite(factor) && factor > 0) {
      bridge.viewport3dZoom(state.viewportId, factor);
      const gpuUpdated = refreshGpuPacketIfNeeded(false);
      if (isWebGpuActive()) {
        const hadFrame = webgpu.state.hasFrame;
        const stepped = webgpu.stepRender(true);
        if (gpuUpdated || (stepped && !hadFrame)) draw();
      } else {
        stepCpuBakeIfNeeded(1);
        if (refreshFrameIfNeeded(false)) {
          draw();
        }
      }
    }
  };

  const onDblClick = (e) => {
    e.preventDefault();
    const bridge = globalThis.__misarinBridge;
    if (
      !state.sixView &&
      state.viewportId &&
      bridge &&
      typeof bridge.viewport3dPointer === "function"
    ) {
      const { u, v } = computeNormalizedUV(e.clientX, e.clientY);
      const mods = pointerModifiersMask(e);
      if (Number(bridge.viewport3dPointer(state.viewportId, 0, u, v, 0, mods)) !== 0) {
        bridge.viewport3dPointer(state.viewportId, 2, u, v, 0, mods);
        if (refreshFrameIfNeeded(false)) {
          draw();
        }
        return;
      }
    }
    if (state.viewportId && bridge && typeof bridge.viewport3dReset === "function") {
      bridge.viewport3dReset(state.viewportId);
    }
    actions.resetCamera?.();
    const gpuUpdated = refreshGpuPacketIfNeeded(false);
    if (isWebGpuActive()) {
      const hadFrame = webgpu.state.hasFrame;
      const stepped = webgpu.stepRender(false);
      if (gpuUpdated || (stepped && !hadFrame)) draw();
    } else {
      stepCpuBakeIfNeeded(1);
      if (refreshFrameIfNeeded(false)) {
        draw();
      }
    }
  };

  function syncSize() {
    const rect = host.getBoundingClientRect();
    if (!rect || rect.width < 2 || rect.height < 2) {
      return;
    }
    const w = Math.max(1, rect.width);
    const h = Math.max(1, rect.height);
    const dpr = Math.min(Math.max(window.devicePixelRatio || 1, 1), 3);
    const pxW = Math.max(1, Math.round(w * dpr));
    const pxH = Math.max(1, Math.round(h * dpr));
    if (
      !state.hasMeasured ||
      Math.abs(w - state.viewW) > 0.25 ||
      Math.abs(h - state.viewH) > 0.25 ||
      dpr !== state.dpr ||
      canvas.width !== pxW ||
      canvas.height !== pxH
    ) {
      state.isDark = Boolean(theme.dark());
      state.hasMeasured = true;
      state.viewW = w;
      state.viewH = h;
      state.dpr = dpr;
      canvas.width = pxW;
      canvas.height = pxH;
      reportResizeIfNeeded(false);
      refreshGpuPacketIfNeeded(false);
      if (isWebGpuActive()) {
        webgpu.stepRender(state.dragging);
      }
      draw();
    }
  }

  host.appendChild(canvas);
  host.appendChild(gpuCanvas);

  const ro = new ResizeObserver(() => syncSize());
  ro.observe(host);

  canvas.addEventListener("pointerdown", onPointerDown);
  canvas.addEventListener("pointermove", onPointerMove);
  canvas.addEventListener("pointerup", onPointerUp);
  canvas.addEventListener("pointercancel", onPointerUp);
  canvas.addEventListener("contextmenu", onContextMenu);
  canvas.addEventListener("wheel", onWheel, { passive: false });
  canvas.addEventListener("dblclick", onDblClick);

  effect(() => {
    state.isDark = Boolean(theme.dark());
    const nextVpId = String(props.viewportId?.() ?? "");
    const nextPropRev = Number(props.revision?.() ?? 0);
    const nextSixView = Boolean(props.sixView?.());

    const vpChanged = nextVpId !== state.viewportId;
    const propRevChanged = nextPropRev !== state.lastPropRev;
    state.viewportId = nextVpId;
    state.lastPropRev = nextPropRev;
    state.sixView = nextSixView;

    syncSize();
    if (vpChanged) {
      reportResizeIfNeeded(true);
    }
    refreshGpuPacketIfNeeded(vpChanged || propRevChanged);
    if (isWebGpuActive()) {
      webgpu.stepRender(state.dragging);
    } else {
      refreshFrameIfNeeded(vpChanged || propRevChanged);
    }
    updateCursor();
    draw();
  });

  syncSize();
  updateCursor();
  draw();

  // Lightweight requestAnimationFrame loop: drives progressive WebGPU path-trace accumulation
  // and falls back to progressive CPU stepping / polling 2D RGBA frame revisions.
  let rafId = 0;
  function pollFrame() {
    if (state.disposed) return;
    if (!document.hidden && state.viewportId) {
      const gpuPacketChanged = refreshGpuPacketIfNeeded(false);
      if (isWebGpuActive()) {
        const hadFrame = webgpu.state.hasFrame;
        const stepped = webgpu.stepRender(state.dragging);
        if (gpuPacketChanged || (stepped && !hadFrame)) {
          draw();
        }
      } else {
        if (gpuPacketChanged) {
          draw();
        }
        stepCpuBakeIfNeeded(1);
        const bridge = globalThis.__misarinBridge;
        if (bridge && typeof bridge.viewport3dRevision === "function") {
          const curRev = Number(bridge.viewport3dRevision(state.viewportId)) || 0;
          if (curRev !== state.fetchedRev && refreshFrameIfNeeded(false)) {
            draw();
          }
        }
      }
    }
    rafId = window.requestAnimationFrame(pollFrame);
  }
  rafId = window.requestAnimationFrame(pollFrame);

  onCleanup(() => {
    state.disposed = true;
    if (rafId) {
      window.cancelAnimationFrame(rafId);
      rafId = 0;
    }
    ro.disconnect();
    canvas.removeEventListener("pointerdown", onPointerDown);
    canvas.removeEventListener("pointermove", onPointerMove);
    canvas.removeEventListener("pointerup", onPointerUp);
    canvas.removeEventListener("pointercancel", onPointerUp);
    canvas.removeEventListener("contextmenu", onContextMenu);
    canvas.removeEventListener("wheel", onWheel);
    canvas.removeEventListener("dblclick", onDblClick);
    webgpu?.dispose();
    if (gpuCanvas.parentNode === host) {
      host.removeChild(gpuCanvas);
    }
  });
}
