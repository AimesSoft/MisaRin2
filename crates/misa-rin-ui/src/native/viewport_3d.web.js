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

const MRCL_HEADER_BYTES = 64;
const MRCL_PARAMS_BYTES = 256;
const MRCL_FACE_BYTES = 16;
const MRCL_EDGE_BYTES = 32;
const MRCL_GROUP_BYTES = 16;
const MRCL_HINGE_BYTES = 32;
const MRCL_WEAVE_BYTES = 64;
const MRCL_CLOSURE_BYTES = 32;
const MRCL_PULL_BYTES = 16;
const MRCL_DYN_BYTES = 80;
const MRCL_PLANE_BYTES = 32;
const MRCL_GRIP_ITEM_BYTES = 16;
const MRCL_VERSION = 2;
const MRCL_DEFAULT_GRID_TABLE_SIZE = 16384;
const MRCL_GRID_HEADERS = 32768;
const MRCL_SEARCH_LANES = 4;
const MRCL_FLAG_DIRECTIONAL = 1 << 0;
const MRCL_FLAG_FOLLOW = 1 << 1;
const MRCL_FLAG_DRIVE_GRAB = 1 << 2;
const MRCL_FLAG_DRIVE_LIFT = 1 << 3;
const MRCL_FLAG_WOVEN = 1 << 4;
const MRCL_TOGETHER_FIRST = 16;
const MRCL_TOGETHER_REPEAT = 4;
const MRCL_SLEEVE_PASSES = 6;
const MRCL_PUSH_PASSES = 8;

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

const WGSL_COMMON = /* wgsl */ `
const PI: f32 = 3.14159265358979323846;
const TAU: f32 = 6.28318530717958647692;
const INDIRECT_RADIANCE_CLAMP: f32 = 6.0;
const GPU_BVH_LEAF_FLAG: u32 = 0x80000000u;
const GPU_BVH_INDEX_MASK: u32 = 0x7FFFFFFFu;
const SURFACE_TAG_SKY: u32 = 0u;
const SURFACE_TAG_MODEL: u32 = 1u;
const SURFACE_TAG_GROUND: u32 = 2u;
const GPU_GROUND_WATER_MIRROR: u32 = 0u;
const GPU_GROUND_WET_REFLECTIVE: u32 = 1u;
const GPU_GROUND_STUDIO_FLOOR: u32 = 2u;
const GPU_GROUND_MATTE_GROUND: u32 = 3u;
const GPU_GROUND_TRANSPARENT_SHADOW_CATCHER: u32 = 4u;
const GPU_SKY_STUDIO_SOFTBOX: u32 = 1u;

struct GpuBvhNode {
  bmin_x: f32,
  bmin_y: f32,
  bmin_z: f32,
  left_or_first: u32,
  bmax_x: f32,
  bmax_y: f32,
  bmax_z: f32,
  right_or_count: u32,
};

struct GpuTriangle {
  p0_u0: vec4<f32>,
  p1_v0: vec4<f32>,
  p2_u1: vec4<f32>,
  n_v1: vec4<f32>,
  e0_u2: vec4<f32>,
  e1_v2: vec4<f32>,
  flags_pad: vec4<u32>,
};

struct GpuAreaLight {
  dir_radius: vec4<f32>,
  rad_weight: vec4<f32>,
};

struct GpuPathTraceUniforms {
  u0: vec4<u32>,
  u1: vec4<u32>,
  cam_pos_fov: vec4<f32>,
  cam_right_dof: vec4<f32>,
  cam_up_focus: vec4<f32>,
  cam_fwd_ortho: vec4<f32>,
  counts: vec4<u32>,
  u_scale: f32,
  v_scale: f32,
  env_width: u32,
  env_height: u32,
  ground_y: f32,
  ground_material: u32,
  show_ground: u32,
  transparent_bg: u32,
  sky_mode: u32,
  atmosphere_density: f32,
  extent: f32,
  bevel_width: f32,
  mat_params: vec4<f32>,
  bloom_strength: f32,
  brightness: f32,
  contrast: f32,
  denoise_enabled: u32,
  misc: vec4<u32>,
  lights: array<GpuAreaLight, 3>,
};

struct AccumRad {
  diff_alpha: vec4<f32>,
  spec_shadow: vec4<f32>,
};

struct AccumGbuf {
  albedo_acnt: vec4<f32>,
  norm_depth: vec4<f32>,
  gbuf_meta: vec4<u32>,
};

struct DenoisePixel {
  diff_shadow: vec4<f32>,
  spec_alpha: vec4<f32>,
};

fn luma3(c: vec3<f32>) -> f32 {
  return c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722;
}

fn normalize_safe(v: vec3<f32>) -> vec3<f32> {
  let l2 = dot(v, v);
  if (l2 > 1e-12) {
    return v * inverseSqrt(l2);
  }
  return vec3<f32>(0.0, 1.0, 0.0);
}
`;

const WGSL_PATHTRACE =
  WGSL_COMMON +
  /* wgsl */ `
@group(0) @binding(0) var<uniform> U: GpuPathTraceUniforms;
@group(0) @binding(1) var<storage, read> bvh_nodes: array<GpuBvhNode>;
@group(0) @binding(2) var<storage, read> triangles: array<GpuTriangle>;
@group(0) @binding(3) var<storage, read> skin_pixels: array<u32>;
@group(0) @binding(4) var<storage, read> env_pixels: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read_write> accum_rad: array<AccumRad>;
@group(0) @binding(6) var<storage, read_write> accum_gbuf: array<AccumGbuf>;
@group(0) @binding(7) var<storage, read_write> denoise_out: array<DenoisePixel>;

struct Onb { t: vec3<f32>, b: vec3<f32> };
struct SkinSample { ok: bool, albedo: vec3<f32> };
struct SurfaceHit { hit: bool, t: f32, pos: vec3<f32>, geo_n: vec3<f32>, shade_n: vec3<f32>, albedo: vec3<f32> };
struct GroundEval { albedo: vec3<f32>, normal: vec3<f32>, roughness: f32, f0: vec3<f32>, fog_blend: f32, fog_color: vec3<f32> };
struct NeeResult { diff: vec3<f32>, spec: vec3<f32> };

fn pcg_hash(v: u32) -> u32 {
  let state = v * 747796405u + 2891336453u;
  let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
  return (word >> 22u) ^ word;
}

fn rng_init(x: u32, y: u32, sample_idx: u32, seed: u32) -> u32 {
  return pcg_hash(x * 1973593129u + y * 927700009u + sample_idx * 266991397u + seed * 747796405u);
}

fn rng_f32(state: ptr<function, u32>) -> f32 {
  let s = (*state) * 747796405u + 2891336453u;
  *state = s;
  let word = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
  let r = (word >> 22u) ^ word;
  return f32(r >> 8u) * (1.0 / 16777216.0);
}

fn build_onb(n: vec3<f32>) -> Onb {
  var s: f32 = -1.0;
  if (n.z >= 0.0) { s = 1.0; }
  let a = -1.0 / (s + n.z);
  let k = n.x * n.y * a;
  let t = vec3<f32>(1.0 + s * n.x * n.x * a, s * k, -s * n.x);
  let b = vec3<f32>(k, s + n.y * n.y * a, -n.y);
  return Onb(t, b);
}

fn sample_cosine_hemi(n: vec3<f32>, u1: f32, u2: f32) -> vec3<f32> {
  let r = sqrt(clamp(u1, 0.0, 0.999999));
  let phi = TAU * u2;
  let z = sqrt(max(0.0, 1.0 - r * r));
  let onb = build_onb(n);
  return normalize_safe(onb.t * (r * cos(phi)) + onb.b * (r * sin(phi)) + n * z);
}

fn sample_concentric_disk(u1: f32, u2: f32) -> vec2<f32> {
  let sx = 2.0 * u1 - 1.0;
  let sy = 2.0 * u2 - 1.0;
  if (sx == 0.0 && sy == 0.0) { return vec2<f32>(0.0); }
  var r: f32;
  var theta: f32;
  if (abs(sx) > abs(sy)) {
    r = sx;
    theta = (PI * 0.25) * (sy / sx);
  } else {
    r = sy;
    theta = (PI * 0.5) - (PI * 0.25) * (sx / sy);
  }
  return vec2<f32>(r * cos(theta), r * sin(theta));
}

fn sample_cone(axis: vec3<f32>, angular_radius: f32, u1: f32, u2: f32) -> vec3<f32> {
  if (angular_radius <= 1e-5) { return axis; }
  let cos_max = cos(angular_radius);
  let cos_theta = 1.0 - u1 * (1.0 - cos_max);
  let sin_theta = sqrt(max(0.0, 1.0 - cos_theta * cos_theta));
  let phi = TAU * u2;
  let onb = build_onb(axis);
  return normalize_safe(onb.t * (cos(phi) * sin_theta) + onb.b * (sin(phi) * sin_theta) + axis * cos_theta);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
  let m = clamp(1.0 - clamp(cos_theta, 0.0, 1.0), 0.0, 1.0);
  let m2 = m * m;
  return f0 + (vec3<f32>(1.0) - f0) * (m2 * m2 * m);
}

fn fresnel_schlick_s(cos_theta: f32, f0: f32) -> f32 {
  let m = clamp(1.0 - clamp(cos_theta, 0.0, 1.0), 0.0, 1.0);
  let m2 = m * m;
  return f0 + (1.0 - f0) * (m2 * m2 * m);
}

fn ggx_d(ndoth: f32, alpha: f32) -> f32 {
  let a2 = max(alpha * alpha, 1e-6);
  let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
  return a2 / max(PI * d * d, 1e-7);
}

fn smith_g1(ndotx: f32, alpha: f32) -> f32 {
  let a2 = alpha * alpha;
  return (2.0 * ndotx) / max(ndotx + sqrt(max(a2 + (1.0 - a2) * ndotx * ndotx, 1e-7)), 1e-7);
}

fn smith_g(ndotv: f32, ndotl: f32, alpha: f32) -> f32 {
  return smith_g1(ndotv, alpha) * smith_g1(ndotl, alpha);
}

fn sample_ggx_h(n: vec3<f32>, alpha: f32, u1: f32, u2: f32) -> vec3<f32> {
  let a2 = max(alpha * alpha, 1e-6);
  let u = clamp(u1, 1e-6, 0.999999);
  let ct = sqrt(max(0.0, (1.0 - u) / (1.0 + (a2 - 1.0) * u)));
  let st = sqrt(max(0.0, 1.0 - ct * ct));
  let phi = TAU * u2;
  let onb = build_onb(n);
  return normalize_safe(onb.t * (cos(phi) * st) + onb.b * (sin(phi) * st) + n * ct);
}

fn clamp_rad(v: vec3<f32>, max_luma: f32) -> vec3<f32> {
  let c = clamp(v, vec3<f32>(0.0), vec3<f32>(1e6));
  let peak = max(c.x, max(c.y, c.z));
  if (peak > max_luma && peak > 0.0) {
    return c * (max_luma / peak);
  }
  return c;
}

fn srgb_ch_to_lin(c: f32) -> f32 {
  if (c <= 0.04045) { return c / 12.92; }
  return pow(max((c + 0.055) / 1.055, 0.0), 2.4);
}

fn sample_skin_nearest(u: f32, v: f32) -> SkinSample {
  let sw = max(i32(U.counts.z), 1);
  let sh = max(i32(U.counts.w), 1);
  let tu = clamp(i32(floor(u * U.u_scale)), 0, sw - 1);
  let tv = clamp(i32(floor(v * U.v_scale)), 0, sh - 1);
  let packed = skin_pixels[tv * sw + tu];
  let a8 = (packed >> 24u) & 0xFFu;
  if (a8 < 128u) {
    return SkinSample(false, vec3<f32>(0.0));
  }
  let alb = vec3<f32>(
    srgb_ch_to_lin(f32(packed & 0xFFu) * (1.0 / 255.0)),
    srgb_ch_to_lin(f32((packed >> 8u) & 0xFFu) * (1.0 / 255.0)),
    srgb_ch_to_lin(f32((packed >> 16u) & 0xFFu) * (1.0 / 255.0))
  );
  return SkinSample(true, alb);
}

fn sample_env(dir: vec3<f32>) -> vec3<f32> {
  let d = normalize_safe(dir);
  var phi: f32 = 0.0;
  if (abs(d.x) + abs(d.z) > 1e-8) { phi = atan2(d.z, d.x); }
  let u = fract(phi / TAU + 1.0);
  let v = clamp(acos(clamp(d.y, -1.0, 1.0)) / PI, 0.0, 1.0);
  let ew = max(i32(U.env_width), 1);
  let eh = max(i32(U.env_height), 1);
  let fx = u * f32(ew);
  let fy = v * f32(max(eh - 1, 0));
  var x0 = i32(floor(fx)) % ew;
  if (x0 < 0) { x0 += ew; }
  let x1 = (x0 + 1) % ew;
  let y0 = clamp(i32(floor(fy)), 0, eh - 1);
  let y1 = min(y0 + 1, eh - 1);
  let tx = fract(fx);
  let ty = fract(fy);
  let c00 = env_pixels[y0 * ew + x0].xyz;
  let c10 = env_pixels[y0 * ew + x1].xyz;
  let c01 = env_pixels[y1 * ew + x0].xyz;
  let c11 = env_pixels[y1 * ew + x1].xyz;
  return mix(mix(c00, c10, tx), mix(c01, c11, tx), ty);
}

fn sample_horizon_color() -> vec3<f32> {
  return 0.25 * (
    sample_env(vec3<f32>(1.0, 0.03, 0.0)) +
    sample_env(vec3<f32>(-1.0, 0.03, 0.0)) +
    sample_env(vec3<f32>(0.0, 0.03, 1.0)) +
    sample_env(vec3<f32>(0.0, 0.03, -1.0))
  );
}

fn safe_inv_dir(d: vec3<f32>) -> vec3<f32> {
  var ix: f32 = 1e12;
  if (abs(d.x) > 1e-12) { ix = 1.0 / d.x; } else if (d.x < 0.0) { ix = -1e12; }
  var iy: f32 = 1e12;
  if (abs(d.y) > 1e-12) { iy = 1.0 / d.y; } else if (d.y < 0.0) { iy = -1e12; }
  var iz: f32 = 1e12;
  if (abs(d.z) > 1e-12) { iz = 1.0 / d.z; } else if (d.z < 0.0) { iz = -1e12; }
  return vec3<f32>(ix, iy, iz);
}

fn aabb_hit(bmin: vec3<f32>, bmax: vec3<f32>, ro: vec3<f32>, inv_d: vec3<f32>, t_min: f32, t_max: f32) -> bool {
  let t0 = (bmin - ro) * inv_d;
  let t1 = (bmax - ro) * inv_d;
  let ts = min(t0, t1);
  let tb = max(t0, t1);
  let te = max(t_min, max(ts.x, max(ts.y, ts.z)));
  let tx = min(t_max, min(tb.x, min(tb.y, tb.z)));
  return te <= tx;
}

fn compute_bevel_normal(tri: GpuTriangle, b1: f32, b2: f32) -> vec3<f32> {
  let mask = tri.flags_pad.x;
  let edge_bevel = U.mat_params.w;
  let bevel_w = U.bevel_width;
  let geo_n = tri.n_v1.xyz;
  if (mask == 0u || edge_bevel <= 1e-4 || bevel_w <= 1e-5) { return geo_n; }
  let p0 = tri.p0_u0.xyz;
  let p1 = tri.p1_v0.xyz;
  let p2 = tri.p2_u1.xyz;
  let tri_center = (p0 + p1 + p2) * (1.0 / 3.0);
  var w = array<f32, 3>(1.0 - b1 - b2, b1, b2);
  var ea = array<vec3<f32>, 3>(p1, p2, p0);
  var eb = array<vec3<f32>, 3>(p2, p0, p1);
  var opp = array<vec3<f32>, 3>(p0, p1, p2);
  var tilt = vec3<f32>(0.0);
  for (var k: u32 = 0u; k < 3u; k = k + 1u) {
    if ((mask & (1u << k)) != 0u) {
      let ev = eb[k] - ea[k];
      let elen = length(ev);
      if (elen > 1e-6) {
        let h = length(cross(ev, opp[k] - ea[k])) / elen;
        if (h > 1e-5) {
          let eff_w = min(bevel_w, h * 0.28);
          let dist = w[k] * h;
          if (dist < eff_w) {
            var out_dir = normalize_safe(cross(ev, geo_n));
            if (dot(out_dir, 0.5 * (ea[k] + eb[k]) - tri_center) < 0.0) { out_dir = -out_dir; }
            let t = 1.0 - dist / eff_w;
            tilt += out_dir * (t * t * (3.0 - 2.0 * t));
          }
        }
      }
    }
  }
  let t2 = dot(tilt, tilt);
  if (t2 <= 1e-8) { return geo_n; }
  let tl = sqrt(t2);
  if (tl > 1.0) { tilt /= tl; }
  return normalize_safe(geo_n + tilt * (0.325 * edge_bevel));
}

fn bvh_intersect(ro: vec3<f32>, rd: vec3<f32>, t_min: f32, t_max: f32) -> SurfaceHit {
  var empty: SurfaceHit;
  empty.hit = false;
  if (U.counts.y == 0u || U.counts.x == 0u) { return empty; }
  let inv_d = safe_inv_dir(rd);
  var stack: array<u32, 64>;
  var sp: i32 = 1;
  stack[0] = 0u;
  var best_t = t_max;
  var best_tri: i32 = -1;
  var best_b1: f32 = 0.0;
  var best_b2: f32 = 0.0;
  var best_albedo = vec3<f32>(0.58, 0.60, 0.64);
  while (sp > 0) {
    sp -= 1;
    let node = bvh_nodes[stack[sp]];
    if (!aabb_hit(vec3<f32>(node.bmin_x, node.bmin_y, node.bmin_z),
                  vec3<f32>(node.bmax_x, node.bmax_y, node.bmax_z), ro, inv_d, t_min, best_t)) {
      continue;
    }
    if ((node.right_or_count & GPU_BVH_LEAF_FLAG) != 0u) {
      let start = node.left_or_first;
      let cnt = node.right_or_count & GPU_BVH_INDEX_MASK;
      for (var i: u32 = 0u; i < cnt; i = i + 1u) {
        let ti = start + i;
        let tri = triangles[ti];
        let pvec = cross(rd, tri.e1_v2.xyz);
        let det = dot(tri.e0_u2.xyz, pvec);
        if (abs(det) < 1e-8) { continue; }
        let inv_det = 1.0 / det;
        let tvec = ro - tri.p0_u0.xyz;
        let b1 = dot(tvec, pvec) * inv_det;
        if (b1 < 0.0 || b1 > 1.0) { continue; }
        let qvec = cross(tvec, tri.e0_u2.xyz);
        let b2 = dot(rd, qvec) * inv_det;
        if (b2 < 0.0 || (b1 + b2) > 1.0) { continue; }
        let t = dot(tri.e1_v2.xyz, qvec) * inv_det;
        if (t <= t_min || t >= best_t) { continue; }
        let w0 = 1.0 - b1 - b2;
        let u = w0 * tri.p0_u0.w + b1 * tri.p2_u1.w + b2 * tri.e0_u2.w;
        let v = w0 * tri.p1_v0.w + b1 * tri.n_v1.w + b2 * tri.e1_v2.w;
        let ss = sample_skin_nearest(u, v);
        if (!ss.ok) { continue; }
        best_t = t; best_tri = i32(ti); best_b1 = b1; best_b2 = b2; best_albedo = ss.albedo;
      }
    } else if (sp + 2 <= 64) {
      stack[sp] = node.right_or_count & GPU_BVH_INDEX_MASK;
      stack[sp + 1] = node.left_or_first;
      sp += 2;
    }
  }
  if (best_tri < 0) { return empty; }
  let win = triangles[best_tri];
  var geo_n = win.n_v1.xyz;
  var shade_n = compute_bevel_normal(win, best_b1, best_b2);
  if (dot(geo_n, rd) > 0.0) { geo_n = -geo_n; shade_n = -shade_n; }
  if (dot(shade_n, geo_n) < 0.05) { shade_n = geo_n; }
  return SurfaceHit(true, best_t, ro + rd * best_t, geo_n, shade_n, best_albedo);
}

fn bvh_occluded(ro: vec3<f32>, rd: vec3<f32>, t_min: f32, t_max: f32) -> bool {
  if (U.counts.y == 0u || U.counts.x == 0u) { return false; }
  let inv_d = safe_inv_dir(rd);
  var stack: array<u32, 64>;
  var sp: i32 = 1;
  stack[0] = 0u;
  while (sp > 0) {
    sp -= 1;
    let node = bvh_nodes[stack[sp]];
    if (!aabb_hit(vec3<f32>(node.bmin_x, node.bmin_y, node.bmin_z),
                  vec3<f32>(node.bmax_x, node.bmax_y, node.bmax_z), ro, inv_d, t_min, t_max)) {
      continue;
    }
    if ((node.right_or_count & GPU_BVH_LEAF_FLAG) != 0u) {
      let start = node.left_or_first;
      let cnt = node.right_or_count & GPU_BVH_INDEX_MASK;
      for (var i: u32 = 0u; i < cnt; i = i + 1u) {
        let tri = triangles[start + i];
        let pvec = cross(rd, tri.e1_v2.xyz);
        let det = dot(tri.e0_u2.xyz, pvec);
        if (abs(det) < 1e-8) { continue; }
        let inv_det = 1.0 / det;
        let tvec = ro - tri.p0_u0.xyz;
        let b1 = dot(tvec, pvec) * inv_det;
        if (b1 < 0.0 || b1 > 1.0) { continue; }
        let qvec = cross(tvec, tri.e0_u2.xyz);
        let b2 = dot(rd, qvec) * inv_det;
        if (b2 < 0.0 || (b1 + b2) > 1.0) { continue; }
        let t = dot(tri.e1_v2.xyz, qvec) * inv_det;
        if (t <= t_min || t >= t_max) { continue; }
        let w0 = 1.0 - b1 - b2;
        let u = w0 * tri.p0_u0.w + b1 * tri.p2_u1.w + b2 * tri.e0_u2.w;
        let v = w0 * tri.p1_v0.w + b1 * tri.n_v1.w + b2 * tri.e1_v2.w;
        if (!sample_skin_nearest(u, v).ok) { continue; }
        return true;
      }
    } else if (sp + 2 <= 64) {
      stack[sp] = node.right_or_count & GPU_BVH_INDEX_MASK;
      stack[sp + 1] = node.left_or_first;
      sp += 2;
    }
  }
  return false;
}

fn hash21(x: i32, y: i32, seed: u32) -> f32 {
  let h = pcg_hash((bitcast<u32>(x) * 374761393u) ^ (bitcast<u32>(y) * 668265263u) ^ (seed * 1597334677u));
  return f32(h >> 8u) * (1.0 / 16777216.0);
}

fn vnoise2(x: f32, z: f32, seed: u32) -> f32 {
  let ix = i32(floor(x));
  let iz = i32(floor(z));
  let fx = x - f32(ix);
  let fz = z - f32(iz);
  let ux = fx * fx * (3.0 - 2.0 * fx);
  let uz = fz * fz * (3.0 - 2.0 * fz);
  let n00 = hash21(ix, iz, seed);
  let n10 = hash21(ix + 1, iz, seed);
  let n01 = hash21(ix, iz + 1, seed);
  let n11 = hash21(ix + 1, iz + 1, seed);
  return mix(mix(n00, n10, ux), mix(n01, n11, ux), uz);
}

fn fbm2(x_in: f32, z_in: f32, seed: u32) -> f32 {
  var x = x_in;
  var z = z_in;
  var sum: f32 = 0.0;
  var amp: f32 = 0.55;
  for (var oct: u32 = 0u; oct < 4u; oct = oct + 1u) {
    sum += amp * vnoise2(x, z, seed + oct * 1319u);
    let nx = x * 1.92 - z * 0.74 + 11.7;
    let nz = x * 0.74 + z * 1.92 - 7.3;
    x = nx; z = nz; amp *= 0.48;
  }
  return sum;
}

fn eval_ground(hit_pos: vec3<f32>, horizon_col: vec3<f32>) -> GroundEval {
  let inv_ext = 1.0 / max(U.extent, 1.0);
  let px = hit_pos.x * inv_ext;
  let pz = hit_pos.z * inv_ext;
  let radial = sqrt(px * px + pz * pz);
  let atmo = U.atmosphere_density;
  let seed = U.u1.z;
  if (U.ground_material == GPU_GROUND_WATER_MIRROR) {
    let wave_atten = 1.0 / (1.0 + radial * 0.14);
    let near_calm = smoothstep(0.15, 2.2, radial) * 0.55 + 0.45;
    let amp = 0.014 * wave_atten * near_calm;
    let dx = cos(px * 7.5 + pz * 2.1) * 0.45 + cos(px * 15.2 - pz * 9.8) * 0.30
      + sin(px * 27.0 + pz * 19.0) * 0.15
      + (vnoise2(px * 6.0 + 0.05, pz * 6.0, seed) - vnoise2(px * 6.0 - 0.05, pz * 6.0, seed)) * 1.4;
    let dz = cos(pz * 8.3 - px * 2.9) * 0.45 + sin(pz * 14.1 + px * 11.2) * 0.30
      + cos(pz * 25.0 - px * 17.5) * 0.15
      + (vnoise2(px * 6.0, pz * 6.0 + 0.05, seed) - vnoise2(px * 6.0, pz * 6.0 - 0.05, seed)) * 1.4;
    return GroundEval(
      vec3<f32>(0.016, 0.032, 0.048),
      normalize_safe(vec3<f32>(-dx * amp, 1.0, -dz * amp)),
      0.025,
      vec3<f32>(0.02),
      clamp(1.0 - exp(-radial * (0.015 + atmo * 0.055)), 0.0, 0.96),
      horizon_col
    );
  } else if (U.ground_material == GPU_GROUND_WET_REFLECTIVE) {
    let puddle = smoothstep(0.45, 0.62, fbm2(px * 1.15, pz * 1.15, seed + 313u));
    let micro = fbm2(px * 8.5, pz * 8.5, seed + 773u);
    let gx = fbm2((px + 0.04) * 8.5, pz * 8.5, seed + 773u) - micro;
    let gz = fbm2(px * 8.5, (pz + 0.04) * 8.5, seed + 773u) - micro;
    let bump = (1.0 - puddle) * 0.28 + puddle * 0.015;
    let slate = vec3<f32>(0.068, 0.072, 0.082) * (0.82 + 0.35 * micro);
    return GroundEval(
      slate * (1.0 - puddle * 0.52),
      normalize_safe(vec3<f32>(-gx * bump, 1.0, -gz * bump)),
      0.28 * (1.0 - puddle) + 0.03 * puddle,
      vec3<f32>(0.035 + 0.01 * puddle),
      clamp(1.0 - exp(-radial * (0.022 + atmo * 0.068)), 0.0, 0.98),
      horizon_col
    );
  } else if (U.ground_material == GPU_GROUND_STUDIO_FLOOR) {
    var base = vec3<f32>(0.13, 0.135, 0.145);
    if (U.sky_mode == GPU_SKY_STUDIO_SOFTBOX) { base = vec3<f32>(0.055, 0.060, 0.070); }
    return GroundEval(base, vec3<f32>(0.0, 1.0, 0.0), 0.14, vec3<f32>(0.04), smoothstep(2.2, 16.0, radial), horizon_col);
  } else if (U.ground_material == GPU_GROUND_MATTE_GROUND) {
    let grain = fbm2(px * 3.2, pz * 3.2, seed + 557u);
    return GroundEval(
      vec3<f32>(0.21, 0.23, 0.20) * (0.86 + 0.26 * grain),
      vec3<f32>(0.0, 1.0, 0.0),
      0.85,
      vec3<f32>(0.025),
      clamp(1.0 - exp(-radial * (0.035 + atmo * 0.085)), 0.0, 0.99),
      horizon_col
    );
  }
  return GroundEval(vec3<f32>(0.92), vec3<f32>(0.0, 1.0, 0.0), 0.9, vec3<f32>(0.02), 0.0, vec3<f32>(0.0));
}

fn eval_model_nee(hit: SurfaceHit, wo: vec3<f32>, ray_eps: f32, rng: ptr<function, u32>) -> NeeResult {
  let roughness = U.mat_params.x;
  let clearcoat = U.mat_params.y;
  let metallic = U.mat_params.z;
  let n = hit.shade_n;
  let ndotv = max(dot(n, wo), 1e-4);
  let alpha = max(roughness * roughness, 0.0025);
  let coat_alpha = 0.0064;
  let f0 = hit.albedo * metallic + vec3<f32>(0.04) * (1.0 - metallic);
  var diff_irrad = vec3<f32>(0.0);
  var spec_rad = vec3<f32>(0.0);
  let so = hit.pos + hit.geo_n * ray_eps;
  let lc = min(U.misc.x, 3u);
  for (var i: u32 = 0u; i < lc; i = i + 1u) {
    let l = U.lights[i];
    let wi = sample_cone(l.dir_radius.xyz, l.dir_radius.w, rng_f32(rng), rng_f32(rng));
    let ndotl = dot(n, wi);
    if (ndotl <= 1e-4 || dot(hit.geo_n, wi) <= 0.0) { continue; }
    if (bvh_occluded(so, wi, ray_eps, 1e6)) { continue; }
    let h = normalize_safe(wo + wi);
    let ndoth = max(dot(n, h), 0.0);
    let vdoth = max(dot(wo, h), 0.0);
    let f = fresnel_schlick(vdoth, f0);
    let spec_brdf = f * (ggx_d(ndoth, alpha) * smith_g(ndotv, ndotl, alpha) / max(4.0 * ndotv * ndotl, 1e-5));
    var coat_spec = vec3<f32>(0.0);
    var coat_atten: f32 = 1.0;
    if (clearcoat > 0.001) {
      let fc = fresnel_schlick_s(vdoth, 0.04) * clearcoat;
      coat_spec = vec3<f32>(fc * ggx_d(ndoth, coat_alpha) * smith_g(ndotv, ndotl, coat_alpha) / max(4.0 * ndotv * ndotl, 1e-5));
      coat_atten = 1.0 - fc * 0.5;
    }
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic) * coat_atten;
    let li = l.rad_weight.xyz * ndotl;
    diff_irrad += kd * (li * (1.0 / PI));
    spec_rad += (spec_brdf * coat_atten + coat_spec) * li;
  }
  return NeeResult(diff_irrad, spec_rad);
}

fn eval_ground_nee(hit_pos: vec3<f32>, g: GroundEval, wo: vec3<f32>, ray_eps: f32, rng: ptr<function, u32>) -> NeeResult {
  let n = g.normal;
  let ndotv = max(dot(n, wo), 1e-4);
  let alpha = max(g.roughness * g.roughness, 0.0006);
  let so = hit_pos + vec3<f32>(0.0, ray_eps, 0.0);
  var diff_rad = vec3<f32>(0.0);
  var spec_rad = vec3<f32>(0.0);
  let lc = min(U.misc.x, 3u);
  for (var i: u32 = 0u; i < lc; i = i + 1u) {
    let l = U.lights[i];
    let wi = sample_cone(l.dir_radius.xyz, l.dir_radius.w, rng_f32(rng), rng_f32(rng));
    let ndotl = dot(n, wi);
    if (ndotl <= 1e-4 || wi.y <= 0.0) { continue; }
    if (bvh_occluded(so, wi, ray_eps, 1e6)) { continue; }
    let h = normalize_safe(wo + wi);
    let ndoth = max(dot(n, h), 0.0);
    let vdoth = max(dot(wo, h), 0.0);
    let f = fresnel_schlick(vdoth, g.f0);
    let spec_brdf = f * (ggx_d(ndoth, alpha) * smith_g(ndotv, ndotl, alpha) / max(4.0 * ndotv * ndotl, 1e-5));
    let li = l.rad_weight.xyz * ndotl;
    diff_rad += g.albedo * (vec3<f32>(1.0) - f) * (li * (1.0 / PI));
    spec_rad += clamp_rad(spec_brdf * li, 18.0);
  }
  return NeeResult(diff_rad, spec_rad);
}

fn trace_indirect(ro_in: vec3<f32>, rd_in: vec3<f32>, ray_eps: f32, horizon_col: vec3<f32>, rng: ptr<function, u32>) -> vec3<f32> {
  let roughness = U.mat_params.x;
  let clearcoat = U.mat_params.y;
  let metallic = U.mat_params.z;
  var ro = ro_in;
  var rd = rd_in;
  var tp = vec3<f32>(1.0);
  var rad = vec3<f32>(0.0);
  var rem: u32 = 1u;
  if (U.u1.y > 1u) { rem = U.u1.y - 1u; }
  for (var b: u32 = 0u; b < rem; b = b + 1u) {
    let hit = bvh_intersect(ro, rd, ray_eps, 1e6);
    var max_t: f32 = 1e6;
    if (hit.hit) { max_t = hit.t; }
    var gt: f32 = -1.0;
    if (U.show_ground != 0u && U.ground_material != GPU_GROUND_TRANSPARENT_SHADOW_CATCHER && rd.y < -1e-5) {
      let t = (U.ground_y - ro.y) / rd.y;
      if (t > ray_eps && t < max_t) { gt = t; }
    }
    if (gt > 0.0) {
      let hp = ro + rd * gt;
      let g = eval_ground(hp, horizon_col);
      let wo = -rd;
      let gnee = eval_ground_nee(hp, g, wo, ray_eps, rng);
      let direct = (gnee.diff + gnee.spec) * (1.0 - g.fog_blend) + g.fog_color * g.fog_blend;
      rad += tp * clamp_rad(direct, INDIRECT_RADIANCE_CLAMP);
      if (b + 1u >= rem) { break; }
      let favg = fresnel_schlick(max(dot(g.normal, wo), 0.0), g.f0);
      let p_spec = clamp(max(favg.x, max(favg.y, favg.z)), 0.1, 0.92);
      if (rng_f32(rng) < p_spec) {
        let alpha = max(g.roughness * g.roughness, 0.0006);
        let h = sample_ggx_h(g.normal, alpha, rng_f32(rng), rng_f32(rng));
        let wi = reflect(-wo, h);
        if (wi.y <= 0.001) { break; }
        let f = fresnel_schlick(max(dot(wo, h), 1e-4), g.f0);
        tp *= (f / p_spec) * (1.0 - g.fog_blend);
        ro = hp + vec3<f32>(0.0, ray_eps, 0.0); rd = wi;
      } else {
        let wi = sample_cosine_hemi(g.normal, rng_f32(rng), rng_f32(rng));
        tp *= (g.albedo * (vec3<f32>(1.0) - favg) / (1.0 - p_spec)) * (1.0 - g.fog_blend);
        ro = hp + vec3<f32>(0.0, ray_eps, 0.0); rd = wi;
      }
    } else if (hit.hit) {
      let wo = -rd;
      let mnee = eval_model_nee(hit, wo, ray_eps, rng);
      rad += tp * clamp_rad(mnee.diff * hit.albedo + mnee.spec, INDIRECT_RADIANCE_CLAMP);
      if (b + 1u >= rem) { break; }
      let max_tp = max(tp.x, max(tp.y, tp.z));
      if (max_tp < 0.02) { break; }
      let rr = clamp(max_tp, 0.15, 0.95);
      if (b >= 1u) {
        if (rng_f32(rng) > rr) { break; }
        tp /= rr;
      }
      let n = hit.shade_n;
      let f0 = hit.albedo * metallic + vec3<f32>(0.04) * (1.0 - metallic);
      let fest = fresnel_schlick(max(dot(n, wo), 0.0), f0);
      let p_spec = clamp(max(fest.x, max(fest.y, fest.z)) + clearcoat * 0.25, 0.1, 0.9);
      if (rng_f32(rng) < p_spec) {
        let alpha = max(roughness * roughness, 0.0025);
        let h = sample_ggx_h(n, alpha, rng_f32(rng), rng_f32(rng));
        var wi = reflect(-wo, h);
        let gdot = dot(wi, hit.geo_n);
        if (gdot <= 0.002) { wi = normalize_safe(wi - hit.geo_n * (gdot - 0.02)); }
        let f = fresnel_schlick(max(dot(wo, h), 1e-4), f0);
        tp *= f / p_spec;
        ro = hit.pos + hit.geo_n * ray_eps; rd = wi;
      } else {
        let wi = sample_cosine_hemi(n, rng_f32(rng), rng_f32(rng));
        if (dot(wi, hit.geo_n) <= 0.001) { break; }
        tp *= hit.albedo * (1.0 - metallic) * (vec3<f32>(1.0) - fest) / (1.0 - p_spec);
        ro = hit.pos + hit.geo_n * ray_eps; rd = wi;
      }
    } else {
      rad += tp * clamp_rad(sample_env(rd), INDIRECT_RADIANCE_CLAMP * 2.5);
      break;
    }
  }
  return rad;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let px = gid.x;
  let py = gid.y;
  if (px >= U.u0.x || py >= U.u0.y) { return; }
  let idx = py * U.u0.x + px;

  var diff_sum = vec3<f32>(0.0);
  var alpha_sum: f32 = 0.0;
  var spec_sum = vec3<f32>(0.0);
  var sc_sum: f32 = 0.0;
  var alb_sum = vec3<f32>(0.0);
  var alb_cnt: f32 = 0.0;
  var norm_sum = vec3<f32>(0.0);
  var depth_sum: f32 = 0.0;
  var cnt: u32 = 0u;
  var cur_tag: u32 = SURFACE_TAG_SKY;

  if (U.u1.w == 0u) {
    diff_sum = accum_rad[idx].diff_alpha.xyz;
    alpha_sum = accum_rad[idx].diff_alpha.w;
    spec_sum = accum_rad[idx].spec_shadow.xyz;
    sc_sum = accum_rad[idx].spec_shadow.w;
    alb_sum = accum_gbuf[idx].albedo_acnt.xyz;
    alb_cnt = accum_gbuf[idx].albedo_acnt.w;
    norm_sum = accum_gbuf[idx].norm_depth.xyz;
    depth_sum = accum_gbuf[idx].norm_depth.w;
    cnt = accum_gbuf[idx].gbuf_meta.x;
    cur_tag = accum_gbuf[idx].gbuf_meta.y;
  }

  let ray_eps = clamp(U.extent * 1e-4, 1e-4, 0.02);
  let aspect = f32(U.u0.x) / f32(U.u0.y);
  let horizon_col = sample_horizon_color();
  let batch = max(U.u0.w, 1u);

  for (var s: u32 = 0u; s < batch; s = s + 1u) {
    let sidx = U.u0.z + s;
    var rng = rng_init(px, py, sidx, U.u1.z);
    var jx: f32 = 0.5;
    var jy: f32 = 0.5;
    if (sidx != 0u) { jx = rng_f32(&rng); jy = rng_f32(&rng); }
    let sx = (((f32(px) + jx) / f32(U.u0.x)) * 2.0 - 1.0) * aspect * U.cam_pos_fov.w;
    let sy = (1.0 - ((f32(py) + jy) / f32(U.u0.y)) * 2.0) * U.cam_pos_fov.w;

    var ro: vec3<f32>;
    var rd: vec3<f32>;
    if (U.cam_fwd_ortho.w > 0.0) {
      ro = U.cam_pos_fov.xyz + U.cam_right_dof.xyz * (sx * U.cam_fwd_ortho.w)
         + U.cam_up_focus.xyz * (sy * U.cam_fwd_ortho.w);
      rd = normalize_safe(U.cam_fwd_ortho.xyz);
    } else {
      let pdir = normalize_safe(U.cam_right_dof.xyz * sx + U.cam_up_focus.xyz * sy + U.cam_fwd_ortho.xyz);
      if (U.cam_right_dof.w > 1e-6) {
        let disk = sample_concentric_disk(rng_f32(&rng), rng_f32(&rng)) * U.cam_right_dof.w;
        let ft = U.cam_up_focus.w / max(dot(pdir, U.cam_fwd_ortho.xyz), 0.2);
        let fp = U.cam_pos_fov.xyz + pdir * ft;
        ro = U.cam_pos_fov.xyz + U.cam_right_dof.xyz * disk.x + U.cam_up_focus.xyz * disk.y;
        rd = normalize_safe(fp - ro);
      } else {
        ro = U.cam_pos_fov.xyz; rd = pdir;
      }
    }

    let hit = bvh_intersect(ro, rd, ray_eps, 1e6);
    var max_t: f32 = 1e6;
    if (hit.hit) { max_t = hit.t; }
    var gt: f32 = -1.0;
    if (U.show_ground != 0u && rd.y < -1e-5) {
      let t = (U.ground_y - ro.y) / rd.y;
      if (t > ray_eps && t < max_t) { gt = t; }
    }

    var s_diff = vec3<f32>(0.0);
    var s_spec = vec3<f32>(0.0);
    var s_alb = vec3<f32>(1.0);
    var s_norm = -rd;
    var s_depth: f32 = 1e5;
    var s_alpha: f32 = 0.0;
    var s_sc: f32 = 0.0;
    var s_tag: u32 = SURFACE_TAG_SKY;

    if (gt > 0.0) {
      let hp = ro + rd * gt;
      s_depth = gt; s_tag = SURFACE_TAG_GROUND;
      if (U.ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER && U.transparent_bg != 0u) {
        let so = hp + vec3<f32>(0.0, ray_eps, 0.0);
        var docc: f32 = 0.0;
        var wsum: f32 = 0.0;
        let lc = min(U.misc.x, 3u);
        for (var i: u32 = 0u; i < lc; i = i + 1u) {
          let l = U.lights[i];
          let w = max(luma3(l.rad_weight.xyz), 0.1);
          let wi = sample_cone(l.dir_radius.xyz, max(l.dir_radius.w, 0.05), rng_f32(&rng), rng_f32(&rng));
          if (wi.y > 0.0 && bvh_occluded(so, wi, ray_eps, U.extent * 16.0)) { docc += w; }
          wsum += w;
        }
        var dr: f32 = 0.0;
        if (wsum > 0.0) { dr = docc / wsum; }
        let aod = sample_cosine_hemi(vec3<f32>(0.0, 1.0, 0.0), rng_f32(&rng), rng_f32(&rng));
        var aoo: f32 = 0.0;
        if (bvh_occluded(so, aod, ray_eps, U.extent * 1.15)) { aoo = 1.0; }
        let radial = sqrt(hp.x * hp.x + hp.z * hp.z) / max(U.extent, 1.0);
        let dfade = 1.0 - smoothstep(2.4, 5.5, radial);
        s_sc = clamp((dr * 0.56 + aoo * 0.30) * dfade, 0.0, 0.85);
        s_norm = vec3<f32>(0.0, 1.0, 0.0); s_alpha = 0.0;
      } else {
        let g = eval_ground(hp, horizon_col);
        let wo = -rd;
        let gnee = eval_ground_nee(hp, g, wo, ray_eps, &rng);
        var gd = gnee.diff;
        var gs = gnee.spec;
        let fv = fresnel_schlick(max(dot(g.normal, wo), 0.0), g.f0);
        let fv_max = max(fv.x, max(fv.y, fv.z));
        var sp_p = clamp(fv_max, 0.15, 0.90);
        if (U.ground_material == GPU_GROUND_WATER_MIRROR) { sp_p = clamp(fv_max, 0.45, 0.96); }
        if (rng_f32(&rng) < sp_p) {
          let alpha = max(g.roughness * g.roughness, 0.0005);
          let h = sample_ggx_h(g.normal, alpha, rng_f32(&rng), rng_f32(&rng));
          var wi = reflect(-wo, h);
          if (wi.y <= 0.002) { wi = normalize_safe(vec3<f32>(wi.x, 0.02, wi.z)); }
          let f = fresnel_schlick(max(dot(wo, h), 1e-4), g.f0);
          let rr = trace_indirect(hp + vec3<f32>(0.0, ray_eps, 0.0), wi, ray_eps, horizon_col, &rng);
          var fb = f;
          if (U.ground_material == GPU_GROUND_WATER_MIRROR) { fb = max(f, vec3<f32>(0.12)); }
          gs += (rr * fb) / sp_p;
        } else {
          let wi = sample_cosine_hemi(g.normal, rng_f32(&rng), rng_f32(&rng));
          let br = trace_indirect(hp + vec3<f32>(0.0, ray_eps, 0.0), wi, ray_eps, horizon_col, &rng);
          gd += (g.albedo * (vec3<f32>(1.0) - fv) * br) / (1.0 - sp_p);
        }
        let keep = 1.0 - g.fog_blend;
        s_diff = gd * keep + g.fog_color * g.fog_blend;
        s_spec = gs * keep;
        s_norm = g.normal; s_alpha = 1.0;
      }
    } else if (hit.hit) {
      let wo = -rd;
      let mnee = eval_model_nee(hit, wo, ray_eps, &rng);
      var di = mnee.diff;
      var sr = mnee.spec;
      let roughness = U.mat_params.x;
      let clearcoat = U.mat_params.y;
      let metallic = U.mat_params.z;
      let n = hit.shade_n;
      let f0 = hit.albedo * metallic + vec3<f32>(0.04) * (1.0 - metallic);
      let ndotv = max(dot(n, wo), 1e-4);
      let fv = fresnel_schlick(ndotv, f0);
      let cf = fresnel_schlick_s(ndotv, 0.04) * clearcoat;
      let p_coat = clamp(cf * 0.85, 0.0, 0.35);
      let p_spec = clamp(max(fv.x, max(fv.y, fv.z)) * (0.45 + 0.55 * metallic), 0.08, 0.85 - p_coat);
      let p_diff = max(1.0 - p_coat - p_spec, 0.05);
      let r = rng_f32(&rng);
      if (r < p_coat && clearcoat > 0.001) {
        let h = sample_ggx_h(n, 0.0064, rng_f32(&rng), rng_f32(&rng));
        var wi = reflect(-wo, h);
        let gdot = dot(wi, hit.geo_n);
        if (gdot <= 0.002) { wi = normalize_safe(wi - hit.geo_n * (gdot - 0.02)); }
        let li = trace_indirect(hit.pos + hit.geo_n * ray_eps, wi, ray_eps, horizon_col, &rng);
        let fc = fresnel_schlick_s(max(dot(wo, h), 0.0), 0.04) * clearcoat;
        sr += clamp_rad(li * (fc / p_coat), INDIRECT_RADIANCE_CLAMP * 1.5);
      } else if (r < p_coat + p_spec) {
        let alpha = max(roughness * roughness, 0.0025);
        let h = sample_ggx_h(n, alpha, rng_f32(&rng), rng_f32(&rng));
        var wi = reflect(-wo, h);
        let gdot = dot(wi, hit.geo_n);
        if (gdot <= 0.002) { wi = normalize_safe(wi - hit.geo_n * (gdot - 0.02)); }
        let li = trace_indirect(hit.pos + hit.geo_n * ray_eps, wi, ray_eps, horizon_col, &rng);
        let f = fresnel_schlick(max(dot(wo, h), 0.0), f0);
        sr += clamp_rad(li * f * ((1.0 - cf * 0.5) / p_spec), INDIRECT_RADIANCE_CLAMP * 1.5);
      } else {
        let wi = sample_cosine_hemi(n, rng_f32(&rng), rng_f32(&rng));
        if (dot(wi, hit.geo_n) > 0.001) {
          let li = trace_indirect(hit.pos + hit.geo_n * ray_eps, wi, ray_eps, horizon_col, &rng);
          let kd = (vec3<f32>(1.0) - fv) * (1.0 - metallic) * (1.0 - cf * 0.5);
          di += clamp_rad(li * kd / p_diff, INDIRECT_RADIANCE_CLAMP);
        }
      }
      s_diff = di; s_spec = sr; s_alb = hit.albedo;
      s_norm = hit.geo_n; s_depth = hit.t; s_alpha = 1.0; s_tag = SURFACE_TAG_MODEL;
    } else if (U.transparent_bg == 0u) {
      s_spec = sample_env(rd); s_alpha = 1.0;
    }

    if (cnt == 0u) {
      cur_tag = s_tag;
    } else if (s_tag == SURFACE_TAG_MODEL && cur_tag != SURFACE_TAG_MODEL) {
      spec_sum += diff_sum;
      diff_sum = vec3<f32>(0.0);
      cur_tag = SURFACE_TAG_MODEL;
    }
    if (cur_tag == SURFACE_TAG_MODEL && s_tag != SURFACE_TAG_MODEL) {
      spec_sum += s_diff + s_spec;
    } else {
      diff_sum += s_diff;
      spec_sum += s_spec;
    }
    if (s_tag == SURFACE_TAG_MODEL) { alb_sum += s_alb; alb_cnt += 1.0; }
    norm_sum += s_norm; depth_sum += s_depth; alpha_sum += s_alpha; sc_sum += s_sc;
    cnt += 1u;
  }

  accum_rad[idx].diff_alpha = vec4<f32>(diff_sum, alpha_sum);
  accum_rad[idx].spec_shadow = vec4<f32>(spec_sum, sc_sum);
  accum_gbuf[idx].albedo_acnt = vec4<f32>(alb_sum, alb_cnt);
  accum_gbuf[idx].norm_depth = vec4<f32>(norm_sum, depth_sum);
  accum_gbuf[idx].gbuf_meta = vec4<u32>(cnt, cur_tag, 0u, 0u);

  var inv: f32 = 0.0;
  if (cnt > 0u) { inv = 1.0 / f32(cnt); }
  denoise_out[idx].diff_shadow = vec4<f32>(diff_sum * inv, clamp(sc_sum * inv, 0.0, 1.0));
  denoise_out[idx].spec_alpha = vec4<f32>(spec_sum * inv, clamp(alpha_sum * inv, 0.0, 1.0));
}
`;

const WGSL_ATROUS =
  WGSL_COMMON +
  /* wgsl */ `
@group(0) @binding(0) var<uniform> U: GpuPathTraceUniforms;
@group(0) @binding(1) var<uniform> step_u: vec4<u32>;
@group(0) @binding(2) var<storage, read> accum_gbuf: array<AccumGbuf>;
@group(0) @binding(3) var<storage, read> denoise_in: array<DenoisePixel>;
@group(0) @binding(4) var<storage, read_write> denoise_out: array<DenoisePixel>;

var<private> K5: array<f32, 5> = array<f32, 5>(1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 16.0);

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let px = i32(gid.x);
  let py = i32(gid.y);
  let w = i32(U.u0.x);
  let h = i32(U.u0.y);
  if (px >= w || py >= h) { return; }
  let idx = py * w + px;
  let cnt_p = accum_gbuf[idx].gbuf_meta.x;
  let tag_p = accum_gbuf[idx].gbuf_meta.y;
  let cur = denoise_in[idx];
  if (cnt_p == 0u || tag_p == SURFACE_TAG_SKY) {
    denoise_out[idx] = cur;
    return;
  }
  let step = i32(step_u.x);
  let inv_p = 1.0 / f32(cnt_p);
  let np = normalize_safe(accum_gbuf[idx].norm_depth.xyz * inv_p);
  let zp = accum_gbuf[idx].norm_depth.w * inv_p;
  let lp_d = luma3(cur.diff_shadow.xyz);
  let lp_s = luma3(cur.spec_alpha.xyz);
  let depth_scale = max(U.extent * 0.08, 0.25);
  let inv_dz = 1.0 / max(depth_scale * f32(step), 1e-4);
  let inv_dz_sc = 1.0 / max(depth_scale * 1.5 * f32(step), 1e-4);
  let inv_ld = 1.0 / 0.70;
  var sigma_s: f32 = 0.55;
  if (U.ground_material == GPU_GROUND_WATER_MIRROR) { sigma_s = 0.32; }
  let inv_ls = 1.0 / sigma_s;
  let do_sc = (step <= 2) && (U.transparent_bg != 0u)
    && (U.ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER)
    && (tag_p == SURFACE_TAG_GROUND);

  var sum_d = vec3<f32>(0.0);
  var wsum_d: f32 = 0.0;
  var sum_s = vec3<f32>(0.0);
  var wsum_s: f32 = 0.0;
  var sum_sc: f32 = 0.0;
  var wsum_sc: f32 = 0.0;

  for (var ky: i32 = -2; ky <= 2; ky = ky + 1) {
    let ny = py + ky * step;
    if (ny < 0 || ny >= h) { continue; }
    let wy = K5[ky + 2];
    let nrow = ny * w;
    for (var kx: i32 = -2; kx <= 2; kx = kx + 1) {
      let nx = px + kx * step;
      if (nx < 0 || nx >= w) { continue; }
      let q = nrow + nx;
      let cnt_q = accum_gbuf[q].gbuf_meta.x;
      if (cnt_q == 0u || accum_gbuf[q].gbuf_meta.y != tag_p) { continue; }
      let inv_q = 1.0 / f32(cnt_q);
      let zq = accum_gbuf[q].norm_depth.w * inv_q;
      let wk = wy * K5[kx + 2];
      let dq = denoise_in[q];
      if (do_sc) {
        let w_sc = wk * exp(-abs(zp - zq) * inv_dz_sc);
        sum_sc += dq.diff_shadow.w * w_sc;
        wsum_sc += w_sc;
      }
      let nq = normalize_safe(accum_gbuf[q].norm_depth.xyz * inv_q);
      let ndot = max(dot(np, nq), 0.0);
      if (ndot < 0.72) { continue; }
      let n2 = ndot * ndot;
      let n4 = n2 * n2;
      let n8 = n4 * n4;
      let wn = n8 * n8 * n8;
      let wz = exp(-abs(zp - zq) * inv_dz);
      let wbase = wk * wn * wz;
      let wd = wbase * exp(-abs(lp_d - luma3(dq.diff_shadow.xyz)) * inv_ld);
      let ws = wbase * exp(-abs(lp_s - luma3(dq.spec_alpha.xyz)) * inv_ls);
      sum_d += dq.diff_shadow.xyz * wd; wsum_d += wd;
      sum_s += dq.spec_alpha.xyz * ws; wsum_s += ws;
    }
  }
  var out_d = cur.diff_shadow.xyz;
  if (wsum_d > 1e-6) { out_d = sum_d / wsum_d; }
  var out_s = cur.spec_alpha.xyz;
  if (wsum_s > 1e-6) { out_s = sum_s / wsum_s; }
  var out_sc = cur.diff_shadow.w;
  if (do_sc && wsum_sc > 1e-6) { out_sc = sum_sc / wsum_sc; }
  denoise_out[idx].diff_shadow = vec4<f32>(out_d, out_sc);
  denoise_out[idx].spec_alpha = vec4<f32>(out_s, cur.spec_alpha.w);
}
`;

const WGSL_BLOOM_H =
  WGSL_COMMON +
  /* wgsl */ `
@group(0) @binding(0) var<uniform> U: GpuPathTraceUniforms;
@group(0) @binding(1) var<uniform> bloom_u: vec4<u32>;
@group(0) @binding(2) var<storage, read> accum_gbuf: array<AccumGbuf>;
@group(0) @binding(3) var<storage, read> denoise_final: array<DenoisePixel>;
@group(0) @binding(4) var<storage, read_write> bloom_h: array<vec4<f32>>;

var<private> G5: array<f32, 5> = array<f32, 5>(0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216);

fn load_hdr_pixel(x: i32, y: i32, w: i32, h: i32) -> vec3<f32> {
  let cx = clamp(x, 0, w - 1);
  let cy = clamp(y, 0, h - 1);
  let idx = cy * w + cx;
  if (accum_gbuf[idx].gbuf_meta.x == 0u) { return vec3<f32>(0.0); }
  let d = denoise_final[idx].diff_shadow.xyz;
  let s = denoise_final[idx].spec_alpha.xyz;
  if (accum_gbuf[idx].gbuf_meta.y == SURFACE_TAG_MODEL) {
    let ac = accum_gbuf[idx].albedo_acnt.w;
    var alb = vec3<f32>(1.0);
    if (ac > 0.5) { alb = accum_gbuf[idx].albedo_acnt.xyz / ac; }
    return d * alb + s;
  }
  return d + s;
}

fn extract_half(bx: i32, by: i32, w: i32, h: i32) -> vec3<f32> {
  let sx0 = min(bx * 2, w - 1);
  let sx1 = min(sx0 + 1, w - 1);
  let sy0 = min(by * 2, h - 1);
  let sy1 = min(sy0 + 1, h - 1);
  let avg = 0.25 * (
    load_hdr_pixel(sx0, sy0, w, h) + load_hdr_pixel(sx1, sy0, w, h) +
    load_hdr_pixel(sx0, sy1, w, h) + load_hdr_pixel(sx1, sy1, w, h)
  );
  let l = luma3(avg);
  let soft = clamp(l - 1.05 + 0.45, 0.0, 0.90);
  let soft_term = (soft * soft) / (1.80 + 1e-5);
  let contrib = max(l - 1.05, soft_term);
  if (l > 1e-5 && contrib > 0.0) {
    return avg * min(contrib / l, 4.0);
  }
  return vec3<f32>(0.0);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let bx = i32(gid.x);
  let by = i32(gid.y);
  let bw = i32(bloom_u.x);
  let bh = i32(bloom_u.y);
  if (bx >= bw || by >= bh) { return; }
  let w = i32(U.u0.x);
  let h = i32(U.u0.y);
  var acc = extract_half(bx, by, w, h) * G5[0];
  for (var o: i32 = 1; o < 5; o = o + 1) {
    let xl = max(bx - o, 0);
    let xr = min(bx + o, bw - 1);
    acc += (extract_half(xl, by, w, h) + extract_half(xr, by, w, h)) * G5[o];
  }
  bloom_h[by * bw + bx] = vec4<f32>(acc, 0.0);
}
`;

const WGSL_TONEMAP =
  WGSL_COMMON +
  /* wgsl */ `
@group(0) @binding(0) var<uniform> U: GpuPathTraceUniforms;
@group(0) @binding(1) var<uniform> bloom_u: vec4<u32>;
@group(0) @binding(2) var<storage, read> accum_gbuf: array<AccumGbuf>;
@group(0) @binding(3) var<storage, read> denoise_final: array<DenoisePixel>;
@group(0) @binding(4) var<storage, read> bloom_h: array<vec4<f32>>;
@group(0) @binding(5) var out_tex: texture_storage_2d<rgba8unorm, write>;

var<private> G5: array<f32, 5> = array<f32, 5>(0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216);

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
  return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn lin_to_srgb_ch(v: f32) -> f32 {
  let x = clamp(v, 0.0, 1.0);
  if (x <= 0.0031308) { return 12.92 * x; }
  return 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

fn sample_bloom_h_row(x0: i32, x1: i32, tx: f32, y: i32, bw: i32, bh: i32) -> vec3<f32> {
  let cy = clamp(y, 0, bh - 1);
  let row = cy * bw;
  return mix(bloom_h[row + x0].xyz, bloom_h[row + x1].xyz, tx);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let px = i32(gid.x);
  let py = i32(gid.y);
  let w = i32(U.u0.x);
  let h = i32(U.u0.y);
  if (px >= w || py >= h) { return; }
  let idx = py * w + px;
  let cnt = accum_gbuf[idx].gbuf_meta.x;
  if (cnt == 0u) {
    textureStore(out_tex, vec2<i32>(px, py), vec4<f32>(0.0));
    return;
  }
  let tag = accum_gbuf[idx].gbuf_meta.y;
  let dp = denoise_final[idx];
  if (U.transparent_bg != 0u && tag == SURFACE_TAG_GROUND
      && U.ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER) {
    let sa = clamp(dp.diff_shadow.w, 0.0, 1.0);
    textureStore(out_tex, vec2<i32>(px, py), vec4<f32>(0.0, 0.0, 0.0, sa));
    return;
  }
  var a_f: f32 = 1.0;
  if (U.transparent_bg != 0u) { a_f = clamp(dp.spec_alpha.w, 0.0, 1.0); }
  if (a_f <= (0.5 / 255.0)) {
    textureStore(out_tex, vec2<i32>(px, py), vec4<f32>(0.0));
    return;
  }
  var hdr: vec3<f32>;
  if (tag == SURFACE_TAG_MODEL) {
    let ac = accum_gbuf[idx].albedo_acnt.w;
    var alb = vec3<f32>(1.0);
    if (ac > 0.5) { alb = accum_gbuf[idx].albedo_acnt.xyz / ac; }
    hdr = dp.diff_shadow.xyz * alb + dp.spec_alpha.xyz;
  } else {
    hdr = dp.diff_shadow.xyz + dp.spec_alpha.xyz;
  }
  if (U.transparent_bg == 0u && U.bloom_strength > 0.001 && w >= 4 && h >= 4) {
    let bw = i32(bloom_u.x);
    let bh = i32(bloom_u.y);
    let fx = clamp((f32(px) + 0.5) * 0.5 - 0.5, 0.0, f32(max(bw - 1, 0)));
    let fy = clamp((f32(py) + 0.5) * 0.5 - 0.5, 0.0, f32(max(bh - 1, 0)));
    let x0 = i32(floor(fx));
    let x1 = min(x0 + 1, bw - 1);
    let tx = fx - f32(x0);
    let y0 = i32(floor(fy));
    let y1 = min(y0 + 1, bh - 1);
    let ty = fy - f32(y0);
    var b0 = sample_bloom_h_row(x0, x1, tx, y0, bw, bh) * G5[0];
    var b1 = sample_bloom_h_row(x0, x1, tx, y1, bw, bh) * G5[0];
    for (var o: i32 = 1; o < 5; o = o + 1) {
      b0 += (sample_bloom_h_row(x0, x1, tx, y0 - o, bw, bh) + sample_bloom_h_row(x0, x1, tx, y0 + o, bw, bh)) * G5[o];
      b1 += (sample_bloom_h_row(x0, x1, tx, y1 - o, bw, bh) + sample_bloom_h_row(x0, x1, tx, y1 + o, bw, bh)) * G5[o];
    }
    hdr += mix(b0, b1, ty) * (U.bloom_strength * 0.42);
  }
  let exposed = max(hdr * U.brightness, vec3<f32>(0.0));
  let mapped = aces_filmic(exposed);
  var srgb = vec3<f32>(lin_to_srgb_ch(mapped.x), lin_to_srgb_ch(mapped.y), lin_to_srgb_ch(mapped.z));
  if (abs(U.contrast - 1.0) > 1e-4) {
    srgb = clamp((srgb - vec3<f32>(0.5)) * U.contrast + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
  }
  textureStore(out_tex, vec2<i32>(px, py), vec4<f32>(srgb, a_f));
}
`;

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
      ["WGSL_PATHTRACE", WGSL_PATHTRACE],
      ["WGSL_ATROUS", WGSL_ATROUS],
      ["WGSL_BLOOM_H", WGSL_BLOOM_H],
      ["WGSL_TONEMAP", WGSL_TONEMAP],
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
// WebGPU "MRCL" v2 Cloth Compute Shader & Controller (6th Platform Backend)
// 1:1 aligned with `cloth_wgsl.rs` & `gpu_cloth_abi.h` (<= 8 storage buffers/stage)
// ============================================================================

const WGSL_CLOTH = /* wgsl */ `
const NO_VERTEX: u32 = 0xFFFFFFFFu;
const FREE_BOUND: u32 = 0xFFFFFFFFu;
const EDGE_EDGE: u32 = 0x80000000u;
const GRID_TABLE: u32 = 16384u;
const GRID_HEADERS: u32 = 32768u;
const SEARCH_LANES: u32 = 4u;

const CROWDED: u32 = 1u;
const TANGLED: u32 = 2u;
const TOUCHED: u32 = 4u;

const TAU: f32 = 6.283185307179586;
const PI: f32 = 3.141592653589793;
const GRIP_PRESSURE: f32 = 3000.0;
const PARALLEL_SIN: f32 = 0.05;
const FOLDED_RATIO: f32 = 0.85;
const FIXED_POS: f32 = 1e8;
const FIXED_SPEED: f32 = 1e5;
const SHARE_GAP: f32 = 0.9;
const DRIFT_RATIO: f32 = 0.2;
const GRAZING_SIN: f32 = 0.2;
const SUBSTEP_REF: f32 = 0.0016666667;

struct ClothParams {
  gravity: vec3f,
  h: f32,

  drag: f32,
  tension: f32,
  compression: f32,
  bend_scale: f32,

  crease: f32,
  thickness: f32,
  friction: f32,
  floor_y: f32,

  internal_damping: f32,
  self_distance: f32,
  recovery: f32,
  grip_travel_limit: f32,

  stool_z: f32,
  stool_radius: f32,
  stool_round: f32,
  stool_from: f32,

  stool_to: f32,
  board_x: f32,
  board_y: f32,
  board_z: f32,

  board_round: f32,
  shank_length: f32,
  density: f32,
  release_force: f32,

  vertex_count: u32,
  edge_count: u32,
  hinge_count: u32,
  closure_count: u32,

  edge_group_count: u32,
  hinge_group_count: u32,
  collar_start: u32,
  substeps: u32,

  cell_size: f32,
  grid_table_size: u32,
  self_collision_enabled: u32,
  has_floor: u32,

  release_step: f32,
  release_steps: f32,
  stretch_iters: u32,
  substep_index: u32,

  grip_goal: vec3f,
  grip_count: u32,

  slack: f32,
  untangle: f32,
  longest_edge: f32,
  travel: f32,

  search_interval: f32,
  vertex_cell: f32,
  face_cell: f32,
  edge_cell: f32,

  placket_gap: f32,
  compressed_gap: f32,
  face_count: u32,
  pull_count: u32,

  weave_count: u32,
  contact_capacity: u32,
  crossing_capacity: u32,
  sim_flags: u32,
};

struct DispatchRange {
  start: u32,
  count: u32,
  substep: u32,
  flags: u32,
};

struct ClothEdge {
  v0: u32,
  v1: u32,
  opp0: u32,
  opp1: u32,
  rest_len: f32,
  inv_mass0: f32,
  inv_mass1: f32,
  stiffness: f32,
};

struct ClothHinge {
  e0: u32,
  e1: u32,
  w0: u32,
  w1: u32,
  compliance_ratio: f32,
  yield_mult: f32,
  rest_angle: f32,
  pad0: f32,
};

struct ClothWeaveElement {
  v0: u32,
  v1: u32,
  v2: u32,
  lambda_u: f32,
  du0: f32,
  du1: f32,
  du2: f32,
  lambda_v: f32,
  dv0: f32,
  dv1: f32,
  dv2: f32,
  lambda_s: f32,
  alpha: vec4f,
};

struct ClothClosure {
  button_v: u32,
  eye_v: u32,
  left_v: u32,
  right_v: u32,
  down_v: u32,
  up_v: u32,
  slot_half: f32,
  slot_radius: f32,
};

struct ClothPlane {
  normal: vec3f,
  offset: f32,
  sweep: vec3f,
  active: f32,
};

struct ClothVertexDyn {
  anchor: vec3f,
  backstop: f32,
  anchor_normal: vec3f,
  leash: f32,
  carried: vec3f,
  pad0: f32,
  slide: vec3f,
  pad1: f32,
  push: vec3f,
  pad2: f32,
};

struct ClothGripItem {
  vertex_idx: u32,
  weight: f32,
  pad0: u32,
  pad1: u32,
};

struct ClothMove {
  led: vec4f,
  own: vec4f,
};

struct Gap {
  normal: vec3f,
  distance: f32,
  weight: vec4f,
  valid: bool,
};

struct Hit {
  normal: vec3f,
  s: f32,
  weight: vec3f,
  valid: bool,
};

@group(0) @binding(0) var<uniform> params: ClothParams;
@group(0) @binding(1) var<uniform> range: DispatchRange;
@group(0) @binding(2) var<storage, read_write> pos: array<vec4f>;
@group(0) @binding(3) var<storage, read_write> prev_pos: array<vec4f>;
@group(0) @binding(4) var<storage, read_write> vel: array<vec4f>;
@group(0) @binding(5) var<storage, read> rest_pos: array<vec4f>;
@group(0) @binding(6) var<storage, read> faces: array<vec4u>;
@group(0) @binding(7) var<storage, read> edges: array<ClothEdge>;
@group(0) @binding(8) var<storage, read> hinges: array<ClothHinge>;
@group(0) @binding(9) var<storage, read_write> weave_elems: array<ClothWeaveElement>;
@group(0) @binding(10) var<storage, read> closures: array<ClothClosure>;
@group(0) @binding(11) var<storage, read> button_pulls: array<vec4u>;
@group(0) @binding(12) var<storage, read> dyn: array<ClothVertexDyn>;
@group(0) @binding(13) var<storage, read> planes: array<ClothPlane>;
@group(0) @binding(14) var<storage, read> grip_items: array<ClothGripItem>;
@group(0) @binding(15) var<storage, read_write> grip_state: array<vec4f>;
@group(0) @binding(16) var<storage, read_write> led: array<vec4f>;
@group(0) @binding(17) var<storage, read_write> moves: array<ClothMove>;
@group(0) @binding(18) var<storage, read_write> searched: array<vec4f>;
@group(0) @binding(19) var<storage, read_write> grid: array<atomic<u32>>;
@group(0) @binding(20) var<storage, read_write> balls: array<vec4f>;
@group(0) @binding(21) var<storage, read_write> flags: array<atomic<u32>>;
@group(0) @binding(22) var<storage, read_write> contacts: array<vec4u>;
@group(0) @binding(23) var<storage, read_write> crossings: array<vec2u>;
@group(0) @binding(24) var<storage, read_write> counts: array<atomic<u32>>;
@group(0) @binding(25) var<storage, read_write> sep_start: array<f32>;
@group(0) @binding(26) var<storage, read_write> gap_start: array<vec4f>;
@group(0) @binding(27) var<storage, read_write> touching: array<vec4f>;
@group(0) @binding(28) var<storage, read_write> sum: array<atomic<i32>>;
@group(0) @binding(29) var<storage, read_write> bound: array<atomic<u32>>;

fn limited_vec(dv: vec3f, lim: f32) -> vec3f {
  return dv * min(1.0, lim / max(1e-9, length(dv)));
}

fn within_sphere(p: vec3f, center: vec3f, radius: f32) -> vec3f {
  let away = p - center;
  return center + away * min(1.0, radius / max(length(away), 1e-12));
}

fn grip_travel() -> f32 {
  return min(0.5 * params.self_distance, params.travel / max(params.search_interval, 1.0));
}

fn grip_step(center: vec3f) -> vec3f {
  let offset = (params.grip_goal - center) * (1.0 - exp(-100.0 * params.h));
  return limited_vec(offset, min(grip_travel(), params.grip_travel_limit));
}

fn apply_rest(p: vec3f, from_p: vec3f, normal: vec3f, depth: f32, drift: vec3f) -> vec3f {
  let out_p = p + normal * depth;
  let moved = out_p - from_p - drift;
  let sl = moved - normal * dot(moved, normal);
  let dist = length(sl);
  if (dist <= 1e-12) { return out_p; }
  return out_p - sl * min(1.0, params.friction * depth / dist);
}

fn on_board(p: vec3f, prev_p: vec3f, top: f32, drift: vec3f) -> vec3f {
  let r = params.board_round;
  let delta = p - vec3f(0.0, top - params.board_y, params.stool_z);
  let q = abs(delta) - vec3f(params.board_x, params.board_y, params.board_z) + r;
  let outside = max(q, vec3f(0.0));
  let d = length(outside);
  let nearest = max(q.x, max(q.y, q.z));
  let depth = params.thickness + r - d - min(nearest, 0.0);
  if (depth <= 0.0) { return p; }
  var n = vec3f(0.0, 1.0, 0.0);
  if (d > 0.0) { n = outside / d; }
  else if (nearest == q.x) { n = vec3f(1.0, 0.0, 0.0); }
  else if (nearest == q.z) { n = vec3f(0.0, 0.0, 1.0); }
  let sgn = select(vec3f(-1.0), vec3f(1.0), delta >= vec3f(0.0));
  return apply_rest(p, prev_p, n * sgn, depth, drift);
}

fn board_correction(p: vec3f, substep: u32) -> vec3f {
  if (params.board_round > 0.0) {
    let top = mix(params.stool_from, params.stool_to, f32(substep) / max(1.0, f32(params.substeps)));
    if (top > params.floor_y && abs(p.y - top + params.board_y) < params.board_y + params.thickness) {
      return on_board(p, p, top, vec3f(0.0)) - p;
    }
  }
  return vec3f(0.0);
}

fn cell_of(p: vec3f, size: f32) -> vec3i {
  return vec3i(floor(p / max(size, 1e-4)));
}

fn bucket_of(c: vec3i) -> u32 {
  return ((u32(c.x) * 92837111u) ^ (u32(c.y) * 689287499u) ^ (u32(c.z) * 283923481u)) & (GRID_TABLE - 1u);
}

fn neighbor_offset(k: u32) -> vec3i {
  return vec3i(vec3u(k % 3u, (k / 3u) % 3u, k / 9u)) - vec3i(1);
}

fn enroll_item(item: u32, cell: vec3i, radius: f32) {
  let bucket = bucket_of(cell);
  let prev = atomicExchange(&grid[bucket], item + 1u);
  atomicStore(&grid[GRID_HEADERS + item], prev);
  if (radius > 0.0) {
    atomicMax(&grid[GRID_TABLE + bucket], bitcast<u32>(radius));
  }
}

fn first_in(cell: vec3i) -> u32 {
  return atomicLoad(&grid[bucket_of(cell)]);
}

fn next_of(n: u32) -> u32 {
  return atomicLoad(&grid[GRID_HEADERS + n - 1u]);
}

fn in_reach(center: vec3f, cell: vec3i, size: f32, radius: f32) -> bool {
  let d = max(abs(center - (vec3f(cell) + 0.5) * size) - 0.5 * size, vec3f(0.0));
  let reach = radius + bitcast<f32>(atomicLoad(&grid[GRID_TABLE + bucket_of(cell)]));
  return dot(d, d) <= reach * reach;
}

fn near_ball(own: vec4f, ball: vec4f, reach: f32, cell: vec3i, size: f32) -> bool {
  let d = own.xyz - ball.xyz;
  let far = own.w + ball.w + reach;
  return dot(d, d) <= far * far && all(cell_of(ball.xyz, size) == cell);
}

fn is_crowded(v: u32) -> bool {
  return (atomicLoad(&flags[v]) & CROWDED) != 0u;
}

fn is_tangled(v: u32) -> bool {
  return (atomicLoad(&flags[v]) & TANGLED) != 0u;
}

fn apart_move(a: u32, b: u32) -> f32 {
  let p = moves[a].own.xyz;
  let q = moves[b].own.xyz;
  return distance(moves[a].led.xyz, moves[b].led.xyz) + max(distance(p, q), max(length(p), length(q)));
}

fn face_gap(p: vec3f, a: vec3f, b: vec3f, c: vec3f, inside: bool) -> Gap {
  var out: Gap;
  let u = b - a;
  let v = c - a;
  let w = p - a;
  let n = cross(u, v);
  let l = length(n);
  if (l < 1e-9) { return out; }
  out.normal = n / l;
  let beta = dot(cross(w, v), out.normal) / l;
  let gamma = dot(cross(u, w), out.normal) / l;
  out.weight = vec4f(1.0, beta + gamma - 1.0, -beta, -gamma);
  out.distance = dot(w, out.normal);
  out.valid = !inside || (beta >= 0.0 && gamma >= 0.0 && beta + gamma <= 1.0);
  return out;
}

fn edge_gap(a: vec3f, b: vec3f, p: vec3f, q: vec3f, inside: bool) -> Gap {
  var out: Gap;
  let u = b - a;
  let v = q - p;
  let r = a - p;
  let uu = dot(u, u);
  let vv = dot(v, v);
  let uv = dot(u, v);
  let n = cross(u, v);
  let n2 = dot(n, n);
  if (n2 <= PARALLEL_SIN * PARALLEL_SIN * uu * vv) { return out; }
  let s = (uv * dot(v, r) - vv * dot(u, r)) / n2;
  let t = (uu * dot(v, r) - uv * dot(u, r)) / n2;
  out.normal = n / sqrt(n2);
  out.distance = dot(r, out.normal);
  out.weight = vec4f(1.0 - s, s, t - 1.0, -t);
  out.valid = !inside || (s >= 0.0 && s <= 1.0 && t >= 0.0 && t <= 1.0);
  return out;
}

fn measure_gap(ee: bool, a: vec3f, b: vec3f, c: vec3f, d: vec3f, inside: bool) -> Gap {
  if (ee) { return edge_gap(a, b, c, d, inside); }
  return face_gap(a, b, c, d, inside);
}

fn segment_distance(a: vec3f, b: vec3f, p: vec3f, q: vec3f) -> f32 {
  let u = b - a;
  let v = q - p;
  let r = a - p;
  let uu = dot(u, u);
  let vv = dot(v, v);
  let uv = dot(u, v);
  let ur = dot(u, r);
  let vr = dot(v, r);
  let n2 = uu * vv - uv * uv;
  var s = 0.0;
  if (n2 > 1e-6 * uu * vv) { s = clamp((uv * vr - ur * vv) / n2, 0.0, 1.0); }
  var t = select(0.0, (uv * s + vr) / max(vv, 1e-18), vv > 1e-18);
  if (t < 0.0 || t > 1.0) {
    t = clamp(t, 0.0, 1.0);
    s = select(0.0, clamp((uv * t - ur) / max(uu, 1e-18), 0.0, 1.0), uu > 1e-18);
  }
  return length(r + u * s - v * t);
}

fn point_segment_distance(p: vec3f, a: vec3f, b: vec3f) -> f32 {
  let u = b - a;
  let uu = dot(u, u);
  let t = select(0.0, clamp(dot(p - a, u) / max(uu, 1e-18), 0.0, 1.0), uu > 1e-18);
  return length(p - a - u * t);
}

fn triangle_distance(p: vec3f, a: vec3f, b: vec3f, c: vec3f) -> f32 {
  let g = face_gap(p, a, b, c, true);
  if (g.valid) { return abs(g.distance); }
  return min(point_segment_distance(p, a, b), min(point_segment_distance(p, b, c), point_segment_distance(p, c, a)));
}

fn separation_dist(ee: bool, a: vec3f, b: vec3f, c: vec3f, d: vec3f) -> f32 {
  if (ee) { return segment_distance(a, b, c, d); }
  return triangle_distance(a, b, c, d);
}

fn spread_dist(ee: bool, a: vec3f, b: vec3f, c: vec3f, d: vec3f) -> f32 {
  let first = max(distance(a, c), distance(a, d));
  return max(first, select(distance(a, b), max(distance(b, c), distance(b, d)), ee));
}

fn pierce_tri(a: vec3f, b: vec3f, p: vec3f, q: vec3f, r: vec3f) -> Hit {
  var out: Hit;
  let u = q - p;
  let v = r - p;
  let n = cross(u, v);
  let l = length(n);
  if (l < 1e-9) { return out; }
  out.normal = n / l;
  let da = dot(out.normal, a - p);
  let db = dot(out.normal, b - p);
  if (da * db >= 0.0) { return out; }
  out.s = da / (da - db);
  let w = mix(a, b, out.s) - p;
  let kq = dot(cross(w, v), out.normal) / l;
  let kr = dot(cross(u, w), out.normal) / l;
  out.weight = vec3f(1.0 - kq - kr, kq, kr);
  out.valid = kq >= 0.0 && kr >= 0.0 && kq + kr <= 1.0;
  return out;
}

fn accumulate_sum(v: u32, by: vec3f, unit: f32) {
  let q = vec3i(round(by * unit));
  atomicAdd(&sum[v * 4u], q.x);
  atomicAdd(&sum[v * 4u + 1u], q.y);
  atomicAdd(&sum[v * 4u + 2u], q.z);
  atomicAdd(&sum[v * 4u + 3u], 1);
}

fn collect_sum(v: u32, unit: f32) -> vec3f {
  if (atomicLoad(&sum[v * 4u + 3u]) == 0) { return vec3f(0.0); }
  let q = vec3i(
    atomicExchange(&sum[v * 4u], 0),
    atomicExchange(&sum[v * 4u + 1u], 0),
    atomicExchange(&sum[v * 4u + 2u], 0)
  );
  let n = atomicExchange(&sum[v * 4u + 3u], 0);
  return vec3f(q) / (unit * f32(max(n, 1)));
}

@compute @workgroup_size(64)
fn cloth_init_frame(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  atomicStore(&flags[i], select(0u, TOUCHED, planes[i].active > 0.5));
  atomicStore(&bound[i], FREE_BOUND);
  atomicStore(&sum[i * 4u + 0u], 0);
  atomicStore(&sum[i * 4u + 1u], 0);
  atomicStore(&sum[i * 4u + 2u], 0);
  atomicStore(&sum[i * 4u + 3u], 0);
}

@compute @workgroup_size(1)
fn cloth_pull_fabric(@builtin(global_invocation_id) id: vec3u) {
  if (id.x != 0u || params.grip_count == 0u) { return; }
  var center = vec3f(0.0);
  var motion = vec3f(0.0);
  for (var i = 0u; i < params.grip_count; i++) {
    let v = grip_items[i].vertex_idx;
    let w = grip_items[i].weight;
    if (v < params.vertex_count) {
      center += pos[v].xyz * w;
      motion += vel[v].xyz * w;
    }
  }
  let delta = grip_step(center);
  let lim = GRIP_PRESSURE * params.friction * params.h / max(params.density, 1e-4);
  let dv = limited_vec(delta / max(params.h, 1e-6) - motion, lim);
  grip_state[0] = vec4f(dv, lim);
  for (var i = 0u; i < params.grip_count; i++) {
    let v = grip_items[i].vertex_idx;
    let w = grip_items[i].weight;
    if (v < params.vertex_count && pos[v].w > 0.0 && w > 0.0) {
      vel[v] = vec4f(vel[v].xyz + dv, 0.0);
    }
  }
}

@compute @workgroup_size(1)
fn cloth_hold_fabric(@builtin(global_invocation_id) id: vec3u) {
  if (id.x != 0u || params.grip_count == 0u) { return; }
  var start_p = vec3f(0.0);
  var now_p = vec3f(0.0);
  for (var i = 0u; i < params.grip_count; i++) {
    let v = grip_items[i].vertex_idx;
    let w = grip_items[i].weight;
    if (v < params.vertex_count) {
      start_p += prev_pos[v].xyz * w;
      now_p += pos[v].xyz * w;
    }
  }
  let applied = grip_state[0];
  let dv = (start_p + grip_step(start_p) - now_p) / max(params.h, 1e-6);
  let total = limited_vec(applied.xyz + dv, applied.w);
  let corr = (total - applied.xyz) * params.h;
  grip_state[0] = vec4f(total, applied.w);
  for (var i = 0u; i < params.grip_count; i++) {
    let v = grip_items[i].vertex_idx;
    let w = grip_items[i].weight;
    if (v < params.vertex_count && pos[v].w > 0.0 && w > 0.0) {
      pos[v] = vec4f(pos[v].xyz + corr, pos[v].w);
    }
  }
}

@compute @workgroup_size(64)
fn cloth_follow_anchors(@builtin(global_invocation_id) id: vec3u) {
  if (id.x < params.vertex_count) {
    led[id.x] = vec4f(dyn[id.x].carried, 0.0);
  }
}

@compute @workgroup_size(64)
fn cloth_follow_drag(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let base = dyn[i].carried;
  let disp = within_sphere(vel[i].xyz * params.h, base, grip_travel());
  led[i] = vec4f(select(base, disp, pos[i].w > 0.0), 0.0);
}

@compute @workgroup_size(64)
fn cloth_transport(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let e = edges[range.start + id.x];
  let wsum = e.inv_mass0 + e.inv_mass1;
  if (wsum <= 1e-12) { return; }
  let edge_v = pos[e.v0].xyz - pos[e.v1].xyz;
  let next_v = edge_v + led[e.v0].xyz - led[e.v1].xyz;
  let l = length(next_v);
  let extra = l - max(length(edge_v), e.rest_len);
  if (extra <= 0.0 || l <= 1e-12) { return; }
  let corr = next_v * (extra / (l * wsum));
  if (e.inv_mass0 > 0.0) { led[e.v0] = vec4f(led[e.v0].xyz - corr * e.inv_mass0, led[e.v0].w); }
  if (e.inv_mass1 > 0.0) { led[e.v1] = vec4f(led[e.v1].xyz + corr * e.inv_mass1, led[e.v1].w); }
}

@compute @workgroup_size(64)
fn cloth_predict_moves(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let together = led[i].xyz * params.search_interval;
  let own = vel[i].xyz * params.h * params.search_interval - together;
  let sc = min(1.0, params.travel / max(length(own), 1e-12));
  moves[i] = ClothMove(vec4f(together, 0.0), vec4f(own * sc, 0.0));
  searched[i] = pos[i];
}

@compute @workgroup_size(1)
fn cloth_clear_counts() {
  atomicStore(&counts[0], 0u);
  atomicStore(&counts[1], 0u);
}

@compute @workgroup_size(64)
fn cloth_clear_hash(@builtin(global_invocation_id) id: vec3u) {
  if (id.x < range.count) {
    atomicStore(&grid[id.x], 0u);
  }
}

@compute @workgroup_size(64)
fn cloth_build_hash(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  atomicAnd(&flags[i], TOUCHED);
  enroll_item(i, cell_of(pos[i].xyz, params.vertex_cell), 0.0);
}

@compute @workgroup_size(64)
fn cloth_find_crowded(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  if (rest_pos[i].w <= 0.0 || i >= params.collar_start) {
    atomicOr(&flags[i], CROWDED);
    return;
  }
  let p = pos[i].xyz;
  let home = cell_of(p, params.vertex_cell);
  let half2 = params.longest_edge * params.longest_edge * 0.5;
  for (var k = 0u; k < 27u; k++) {
    for (var n = first_in(home + neighbor_offset(k)); n != 0u; n = next_of(n)) {
      let j = n - 1u;
      let d = p - pos[j].xyz;
      let d2 = dot(d, d);
      let r = (rest_pos[i].xyz - rest_pos[j].xyz) * max(rest_pos[i].w, rest_pos[j].w);
      if (j < params.collar_start && d2 >= FOLDED_RATIO * FOLDED_RATIO * dot(r, r)) { continue; }
      let reach = params.self_distance + params.slack + apart_move(i, j);
      if (d2 <= reach * reach + half2) {
        atomicOr(&flags[i], CROWDED);
        return;
      }
    }
  }
}

@compute @workgroup_size(64)
fn cloth_grid_faces(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.face_count) { return; }
  let f = faces[id.x].xyz;
  if (is_crowded(f.x) || is_crowded(f.y) || is_crowded(f.z)) {
    let a = pos[f.x].xyz;
    let b = pos[f.y].xyz;
    let c = pos[f.z].xyz;
    let center = (a + b + c) / 3.0;
    let rad = max(distance(a, center), max(distance(b, center), distance(c, center)));
    balls[id.x] = vec4f(center, rad);
    enroll_item(id.x, cell_of(center, params.face_cell), rad);
  }
}

@compute @workgroup_size(64)
fn cloth_find_crossings(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x / SEARCH_LANES;
  if (i >= params.edge_count) { return; }
  let e = edges[i];
  if (!is_crowded(e.v0) && !is_crowded(e.v1)) { return; }
  let pa = pos[e.v0].xyz;
  let pb = pos[e.v1].xyz;
  let own = vec4f((pa + pb) * 0.5, distance(pa, pb) * 0.5);
  let home = cell_of(own.xyz, params.face_cell);
  for (var k = id.x % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
    let cell = home + neighbor_offset(k);
    if (!in_reach(own.xyz, cell, params.face_cell, own.w)) { continue; }
    for (var n = first_in(cell); n != 0u; n = next_of(n)) {
      let item = n - 1u;
      if (!near_ball(own, balls[item], 0.0, cell, params.face_cell)) { continue; }
      let f = faces[item].xyz;
      if (any(f == vec3u(e.v0)) || any(f == vec3u(e.v1)) ||
          !pierce_tri(pa, pb, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz).valid) {
        continue;
      }
      let at = atomicAdd(&counts[1], 1u);
      if (at < params.crossing_capacity) { crossings[at] = vec2u(i, item); }
      atomicOr(&flags[f.x], TANGLED);
      atomicOr(&flags[f.y], TANGLED);
      atomicOr(&flags[f.z], TANGLED);
      atomicOr(&flags[e.v0], TANGLED);
      atomicOr(&flags[e.v1], TANGLED);
    }
  }
}

@compute @workgroup_size(64)
fn cloth_find_face_contacts(@builtin(global_invocation_id) id: vec3u) {
  let p = id.x / SEARCH_LANES;
  if (p >= params.vertex_count || !is_crowded(p)) { return; }
  let own = vec4f(pos[p].xyz, 0.0);
  let widest = params.self_distance + params.slack + 2.0 * params.travel;
  let home = cell_of(own.xyz, params.face_cell);
  for (var k = id.x % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
    let cell = home + neighbor_offset(k);
    if (!in_reach(own.xyz, cell, params.face_cell, widest)) { continue; }
    for (var n = first_in(cell); n != 0u; n = next_of(n)) {
      let item = n - 1u;
      if (!near_ball(own, balls[item], widest, cell, params.face_cell)) { continue; }
      let f = faces[item].xyz;
      if (any(f == vec3u(p))) { continue; }
      let reach = params.self_distance + params.slack + max(apart_move(p, f.x), max(apart_move(p, f.y), apart_move(p, f.z)));
      if (triangle_distance(own.xyz, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz) <= reach) {
        if (!(is_tangled(p) && is_tangled(f.x) && is_tangled(f.y) && is_tangled(f.z))) {
          let at = atomicAdd(&counts[0], 1u);
          if (at < params.contact_capacity) { contacts[at] = vec4u(p, f); }
        }
      }
    }
  }
}

@compute @workgroup_size(64)
fn cloth_grid_edges(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.edge_count) { return; }
  let e = edges[id.x];
  if (is_crowded(e.v0) || is_crowded(e.v1)) {
    let a = pos[e.v0].xyz;
    let b = pos[e.v1].xyz;
    let ball = vec4f((a + b) * 0.5, distance(a, b) * 0.5);
    balls[id.x] = ball;
    enroll_item(id.x, cell_of(ball.xyz, params.edge_cell), ball.w);
  }
}

@compute @workgroup_size(64)
fn cloth_find_edge_contacts(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x / SEARCH_LANES;
  if (i >= params.edge_count) { return; }
  let e = edges[i];
  if (!is_crowded(e.v0) && !is_crowded(e.v1)) { return; }
  let own = balls[i];
  let widest = params.self_distance + params.slack + 2.0 * params.travel;
  let home = cell_of(own.xyz, params.edge_cell);
  for (var k = id.x % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
    let cell = home + neighbor_offset(k);
    if (!in_reach(own.xyz, cell, params.edge_cell, own.w + widest)) { continue; }
    for (var n = first_in(cell); n != 0u; n = next_of(n)) {
      let item = n - 1u;
      if (item <= i || !near_ball(own, balls[item], widest, cell, params.edge_cell)) { continue; }
      let f = edges[item];
      if (f.v0 == e.v0 || f.v1 == e.v0 || f.v0 == e.v1 || f.v1 == e.v1) { continue; }
      let reach = params.self_distance + params.slack +
                  max(max(apart_move(e.v0, f.v0), apart_move(e.v0, f.v1)),
                      max(apart_move(e.v1, f.v0), apart_move(e.v1, f.v1)));
      if (segment_distance(pos[e.v0].xyz, pos[e.v1].xyz, pos[f.v0].xyz, pos[f.v1].xyz) <= reach) {
        if (!(is_tangled(e.v0) && is_tangled(e.v1) && is_tangled(f.v0) && is_tangled(f.v1))) {
          let at = atomicAdd(&counts[0], 1u);
          if (at < params.contact_capacity) {
            contacts[at] = vec4u(e.v0 | EDGE_EDGE, e.v1, f.v0, f.v1);
          }
        }
      }
    }
  }
}

@compute @workgroup_size(1)
fn cloth_limit_counts() {
  let c = min(atomicLoad(&counts[0]), params.contact_capacity);
  let p = min(atomicLoad(&counts[1]), params.crossing_capacity);
  atomicStore(&counts[0], c);
  atomicStore(&counts[1], p);
}

@compute @workgroup_size(64)
fn cloth_integrate(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let at = pos[i];
  prev_pos[i] = at;
  if (at.w <= 0.0) {
    let left = f32(params.substeps - range.substep);
    pos[i] = vec4f(dyn[i].anchor - dyn[i].carried * left, 0.0);
    return;
  }
  let v = (vel[i].xyz + (params.gravity + dyn[i].push) * params.h) * params.drag;
  vel[i] = vec4f(v, 0.0);
  pos[i] = vec4f(at.xyz + v * params.h, at.w);
}

@compute @workgroup_size(64)
fn cloth_release_buttons(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.pull_count) { return; }
  let pair = button_pulls[id.x];
  let eye = pos[pair.x];
  let btn = pos[pair.y];
  let axis = (eye.xyz - pos[pair.z].xyz) - (btn.xyz - pos[pair.w].xyz);
  let phase = (params.release_step + f32(range.substep) - 0.5) / max(params.release_steps, 1.0);
  let dir = axis / max(length(axis), 1e-9);
  let speed = dot(vel[pair.x].xyz - vel[pair.y].xyz, dir);
  let force = dir * params.release_force * sin(PI * phase) * clamp(1.0 - speed / 0.65, 0.0, 1.0);
  let disp = force * params.h * params.h;
  if (eye.w > 0.0) { pos[pair.x] = vec4f(eye.xyz + disp * eye.w, eye.w); }
  if (btn.w > 0.0) { pos[pair.y] = vec4f(btn.xyz - disp * btn.w, btn.w); }
}

@compute @workgroup_size(64)
fn cloth_solve_weave(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let k = range.start + id.x;
  let e = weave_elems[k];
  let prev = select(vec3f(e.lambda_u, e.lambda_v, e.lambda_s), vec3f(0.0), range.flags != 0u);
  let a = pos[e.v0];
  let b = pos[e.v1];
  let c = pos[e.v2];
  let w = vec3f(a.w, b.w, c.w);
  let edu = vec3f(e.du0, e.du1, e.du2);
  let edv = vec3f(e.dv0, e.dv1, e.dv2);
  let u = (b.xyz - a.xyz) * edu.y + (c.xyz - a.xyz) * edu.z;
  let v = (b.xyz - a.xyz) * edv.y + (c.xyz - a.xyz) * edv.z;
  let l = max(vec2f(length(u), length(v)), vec2f(1e-7));
  let s = dot(u, v);

  let uu = dot(edu * w, edu);
  let vv = dot(edv * w, edv);
  let uv = dot(edu * w, edv);
  let uv_entry = uv * s / (l.x * l.y);
  let us = uu * s / l.x + uv * l.x;
  let vs = vv * s / l.y + uv * l.y;
  let ss = uu * l.y * l.y + vv * l.x * l.x + 2.0 * uv * s;

  let h_ratio = SUBSTEP_REF / max(params.h, 1e-6);
  let alpha = e.alpha * (h_ratio * h_ratio);

  let gp = vec3f(
    uu * prev.x + uv_entry * prev.y + us * prev.z,
    uv_entry * prev.x + vv * prev.y + vs * prev.z,
    us * prev.x + vs * prev.y + ss * prev.z
  );
  let rhs = vec3f(vec2f(1.0) - l, -s) + gp;
  let coupling = vec2f(us, vs);
  let z = ss + alpha.z;
  if (z <= 1e-12) { return; }
  let diag = vec2f(uu, vv) - coupling * coupling / z;
  let off = uv_entry - us * vs / z;
  let f = rhs.xy - coupling * (rhs.z / z);
  let trial = f / max(diag + select(alpha.ww, alpha.xy, f < vec2f(0.0)), vec2f(1e-12));
  let tens = (f - off * trial.yx) < vec2f(0.0);
  let d = diag + select(alpha.ww, alpha.xy, tens);
  let det2 = d.x * d.y - off * off;
  if (abs(det2) <= 1e-20) { return; }
  let yarn = (f * d.yx - off * f.yx) / det2;
  let total = vec3f(yarn, (rhs.z - dot(coupling, yarn)) / z);
  weave_elems[k].lambda_u = total.x;
  weave_elems[k].lambda_v = total.y;
  weave_elems[k].lambda_s = total.z;
  let dlam = total - prev;
  let du_v = u * (dlam.x / l.x) + v * dlam.z;
  let dv_v = v * (dlam.y / l.y) + u * dlam.z;
  if (a.w > 0.0) { pos[e.v0] = vec4f(a.xyz + (du_v * edu.x + dv_v * edv.x) * a.w, a.w); }
  if (b.w > 0.0) { pos[e.v1] = vec4f(b.xyz + (du_v * edu.y + dv_v * edv.y) * b.w, b.w); }
  if (c.w > 0.0) { pos[e.v2] = vec4f(c.xyz + (du_v * edu.z + dv_v * edv.z) * c.w, c.w); }
}

@compute @workgroup_size(64)
fn cloth_solve_stretch(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let e = edges[range.start + id.x];
  let p0 = pos[e.v0];
  let p1 = pos[e.v1];
  let d = p0.xyz - p1.xyz;
  let l = length(d);
  let limit_only = range.flags != 0u;
  let rest = select(e.rest_len, e.rest_len + 2.0 * params.grip_travel_limit, limit_only);
  if (l < 1e-9 || (limit_only && l <= rest)) { return; }
  let comp = select(max(params.compression / max(e.stiffness, 1e-4), params.tension), params.tension, l > e.rest_len);
  let denom = l * (e.inv_mass0 + e.inv_mass1 + comp);
  if (denom <= 1e-12) { return; }
  let s = d * ((rest - l) / denom);
  if (e.inv_mass0 > 0.0) { pos[e.v0] = vec4f(p0.xyz + s * e.inv_mass0, p0.w); }
  if (e.inv_mass1 > 0.0) { pos[e.v1] = vec4f(p1.xyz - s * e.inv_mass1, p1.w); }
}

@compute @workgroup_size(64)
fn cloth_solve_bend(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let h = hinges[range.start + id.x];
  let a = pos[h.e0];
  let b = pos[h.e1];
  let p = pos[h.w0];
  let r = pos[h.w1];
  let e = b.xyz - a.xyz;
  let l = length(e);
  let n0 = cross(p.xyz - a.xyz, p.xyz - b.xyz);
  let n1 = cross(r.xyz - b.xyz, r.xyz - a.xyz);
  let l0 = length(n0);
  let l1 = length(n1);
  if (l0 < 1e-12 || l1 < 1e-12 || l < 1e-9) { return; }
  let u0 = n0 / l0;
  let u1 = n1 / l1;
  let axis = e / l;
  let turned = atan2(dot(cross(u1, u0), axis), clamp(dot(u0, u1), -1.0, 1.0)) - h.rest_angle;
  let cf = abs(h.rest_angle) > TAU * 0.25 && h.e0 < params.collar_start && h.e1 < params.collar_start && h.w0 < params.collar_start && h.w1 < params.collar_start;
  let angle = select(turned - TAU * round(turned / TAU), turned, cf);
  let g2 = u0 * (l / l0);
  let g3 = u1 * (l / l1);
  let g0 = u0 * (dot(p.xyz - b.xyz, axis) / l0) + u1 * (dot(r.xyz - b.xyz, axis) / l1);
  let g1 = u0 * (-dot(p.xyz - a.xyz, axis) / l0) + u1 * (-dot(r.xyz - a.xyz, axis) / l1);
  let y = max(1.0, abs(angle) / max(params.crease * h.yield_mult, 1e-5));
  let denom = a.w * dot(g0, g0) + b.w * dot(g1, g1) + p.w * dot(g2, g2) + r.w * dot(g3, g3) + h.compliance_ratio * params.bend_scale * y * y;
  if (denom <= 1e-12) { return; }
  let s = -angle / denom;
  if (a.w > 0.0) { pos[h.e0] = vec4f(a.xyz + g0 * (a.w * s), a.w); }
  if (b.w > 0.0) { pos[h.e1] = vec4f(b.xyz + g1 * (b.w * s), b.w); }
  if (p.w > 0.0) { pos[h.w0] = vec4f(p.xyz + g2 * (p.w * s), p.w); }
  if (r.w > 0.0) { pos[h.w1] = vec4f(r.xyz + g3 * (r.w * s), r.w); }
}

@compute @workgroup_size(64)
fn cloth_solve_buttons(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.closure_count) { return; }
  let f = closures[id.x];
  let btn = pos[f.button_v];
  let eye = pos[f.eye_v];
  let av = pos[f.up_v].xyz - pos[f.down_v].xyz;
  let al = length(av);
  if (al < 1e-9) { return; }
  let along = av / al;
  let nv = cross(pos[f.right_v].xyz - pos[f.left_v].xyz, along);
  let nl = length(nv);
  if (nl < 1e-9) { return; }
  let normal = nv / nl;
  let delta = btn.xyz - eye.xyz;
  let height = dot(delta, normal);
  let oa = clamp(dot(delta, along), -f.slot_half, f.slot_half);
  let rad = delta - height * normal - oa * along;
  let pull = rad * max(0.0, 1.0 - f.slot_radius / max(length(rad), 1e-9)) + normal * min(0.0, height + params.shank_length);
  let denom = btn.w + eye.w + params.tension;
  if (denom <= 1e-12) { return; }
  let corr = pull / denom;
  if (btn.w > 0.0) { pos[f.button_v] = vec4f(btn.xyz - corr * btn.w, btn.w); }
  if (eye.w > 0.0) { pos[f.eye_v] = vec4f(eye.xyz + corr * eye.w, eye.w); }
}

@compute @workgroup_size(64)
fn cloth_constrain(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let at = pos[i];
  if (at.w <= 0.0) { return; }
  let left = f32(params.substeps - range.substep);
  var anchor = dyn[i].anchor;
  if (params.has_floor != 0u) { anchor -= dyn[i].carried * left; }
  var p = at.xyz;
  let away = p - anchor;
  let far = length(away);
  if (dyn[i].leash > 0.0 && far > dyn[i].leash) { p = anchor + away * (dyn[i].leash / far); }
  if (dyn[i].backstop < 10.0) {
    let along = dot(p - anchor, dyn[i].anchor_normal);
    if (along < -dyn[i].backstop) { p += dyn[i].anchor_normal * (-dyn[i].backstop - along); }
  }
  let sd = dot(p - anchor, dyn[i].slide);
  if (sd < 0.0) { p += dyn[i].slide * (-sd); }
  let t = f32(range.substep) / max(1.0, f32(params.substeps));
  let top = mix(params.stool_from, params.stool_to, t);
  var hit = false;
  if (top > params.floor_y) {
    let drift = vec3f(0.0, (params.stool_to - params.stool_from) / max(1.0, f32(params.substeps)), 0.0);
    let hb = params.board_round > 0.0;
    if (hb) {
      let np = on_board(p, prev_pos[i].xyz, top, drift);
      if (any(np != p)) { hit = true; }
      p = np;
    }
    let ctop = select(top, top - 2.0 * params.board_y, hb);
    let r = select(params.stool_round, 0.0, hb);
    let axis = vec2f(p.x, p.z - params.stool_z);
    let d = length(axis);
    let out2 = axis / max(d, 1e-9);
    let q = vec2f(d - params.stool_radius + r, p.y - ctop + r);
    let corner = length(max(q, vec2f(0.0)));
    let depth = params.thickness - (corner + min(max(q.x, q.y), 0.0) - r);
    if (depth > 0.0) {
      let n2 = select(select(vec2f(0.0, 1.0), vec2f(1.0, 0.0), q.x > q.y), max(q, vec2f(0.0)) / corner, corner > 0.0);
      p = apply_rest(p, prev_pos[i].xyz, vec3f(out2.x * n2.x, n2.y, out2.y * n2.x), depth, drift);
      hit = true;
    }
  }
  if (params.has_floor != 0u) {
    let sunk = params.floor_y + params.thickness - p.y;
    if (sunk > 0.0) {
      p = apply_rest(p, prev_pos[i].xyz, vec3f(0.0, 1.0, 0.0), sunk, vec3f(0.0));
      hit = true;
    }
  }
  let pl = planes[i];
  if (pl.active > 0.5) {
    let depth = params.thickness - (dot(pl.normal, p) + pl.offset + (1.0 - t) * dot(pl.normal, pl.sweep));
    if (depth > 0.0) {
      p = apply_rest(p, prev_pos[i].xyz, pl.normal, depth, pl.sweep / max(1.0, f32(params.substeps)));
      hit = true;
    }
  }
  if (hit) { atomicOr(&flags[i], TOUCHED); }
  pos[i] = vec4f(p, at.w);
}

@compute @workgroup_size(64)
fn cloth_measure_start(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let a = prev_pos[v.x].xyz;
    let b = prev_pos[v.y].xyz;
    let p = prev_pos[v.z].xyz;
    let q = prev_pos[v.w].xyz;
    sep_start[c] = separation_dist(ee, a, b, p, q);
    let g = measure_gap(ee, a, b, p, q, false);
    gap_start[c] = vec4f(g.normal, g.distance);
  }
}

@compute @workgroup_size(64)
fn cloth_follow_together(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let apart = spread_dist(ee, led[v.x].xyz, led[v.y].xyz, led[v.z].xyz, led[v.w].xyz);
    let room = sep_start[c] * DRIFT_RATIO;
    if (apart <= room) { continue; }
    let pinned = vec4f(
      select(0.0, 1.0, prev_pos[v.x].w == 0.0),
      select(0.0, 1.0, prev_pos[v.y].w == 0.0),
      select(0.0, 1.0, prev_pos[v.z].w == 0.0),
      select(0.0, 1.0, prev_pos[v.w].w == 0.0)
    );
    let fixed = dot(pinned, vec4f(1.0));
    let share = select(vec4f(0.25), pinned / max(fixed, 1.0), fixed > 0.0);
    let together = led[v.x].xyz * share.x + led[v.y].xyz * share.y + led[v.z].xyz * share.z + led[v.w].xyz * share.w;
    let ratio = 1.0 - room / apart;
    if (pinned.x == 0.0) { accumulate_sum(v.x, (together - led[v.x].xyz) * ratio, FIXED_POS); }
    if (pinned.y == 0.0) { accumulate_sum(v.y, (together - led[v.y].xyz) * ratio, FIXED_POS); }
    if (pinned.z == 0.0) { accumulate_sum(v.z, (together - led[v.z].xyz) * ratio, FIXED_POS); }
    if (pinned.w == 0.0) { accumulate_sum(v.w, (together - led[v.w].xyz) * ratio, FIXED_POS); }
  }
}

@compute @workgroup_size(64)
fn cloth_apply_together(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  var movement = led[i].xyz + collect_sum(i, FIXED_POS);
  movement += board_correction(prev_pos[i].xyz + movement, range.substep);
  led[i] = vec4f(movement.x, max(movement.y, params.floor_y - prev_pos[i].y), movement.z, 0.0);
}

@compute @workgroup_size(64)
fn cloth_bound_moves(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    touching[c] = vec4f(0.0);
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let drift = spread_dist(ee, led[v.x].xyz, led[v.y].xyz, led[v.z].xyz, led[v.w].xyz);
    let room = u32(max(sep_start[c] - drift, 0.0) * SHARE_GAP * 0.5 * FIXED_POS);
    atomicMin(&bound[v.x], room);
    atomicMin(&bound[v.y], room);
    atomicMin(&bound[v.z], room);
    atomicMin(&bound[v.w], room);
  }
}

@compute @workgroup_size(64)
fn cloth_untangle(@builtin(global_invocation_id) id: vec3u) {
  let total_p = atomicLoad(&counts[1]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_p; c += stride) {
    let pair = crossings[c];
    let e = edges[pair.x];
    let f = faces[pair.y].xyz;
    let a = pos[e.v0];
    let b = pos[e.v1];
    let hit = pierce_tri(a.xyz, b.xyz, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz);
    if (!hit.valid) { continue; }
    let n = hit.normal;
    let along = normalize(b.xyz - a.xyz);
    let en = dot(along, n);
    let steep = select(en, select(GRAZING_SIN, -GRAZING_SIN, en < 0.0), abs(en) < GRAZING_SIN);
    var g = vec3f(0.0);
    let opps = vec2u(e.opp0, e.opp1);
    for (var side = 0u; side < 2u; side++) {
      let o = opps[side];
      if (o == NO_VERTEX) { continue; }
      let m = cross(along, pos[o].xyz - a.xyz);
      var r = cross(m, n);
      let l = length(r);
      if (l < 1e-9) { continue; }
      r *= select(1.0, -1.0, dot(r, cross(m, along)) < 0.0) / l;
      g += r - n * (2.0 * dot(along, r) / steep);
    }
    let l = length(g);
    let wf = vec3f(pos[f.x].w, pos[f.y].w, pos[f.z].w);
    let total = a.w * (1.0 - hit.s) * (1.0 - hit.s) + b.w * hit.s * hit.s + dot(wf, hit.weight * hit.weight);
    if (l < 1e-9 || total <= 0.0) { continue; }
    let by = g * (params.untangle / (l * total));
    accumulate_sum(e.v0, by * (a.w * (1.0 - hit.s)), FIXED_POS);
    accumulate_sum(e.v1, by * (b.w * hit.s), FIXED_POS);
    accumulate_sum(f.x, -by * (wf.x * hit.weight.x), FIXED_POS);
    accumulate_sum(f.y, -by * (wf.y * hit.weight.y), FIXED_POS);
    accumulate_sum(f.z, -by * (wf.z * hit.weight.z), FIXED_POS);
  }
}

@compute @workgroup_size(64)
fn cloth_solve_self_collision(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let w = vec4f(pos[v.x].w, pos[v.y].w, pos[v.z].w, pos[v.w].w);
    if (led[v.x].w + led[v.y].w + led[v.z].w + led[v.w].w == 4.0 && all(touching[c] == vec4f(0.0))) {
      continue;
    }
    var gap = measure_gap(ee, pos[v.x].xyz, pos[v.y].xyz, pos[v.z].xyz, pos[v.w].xyz, true);
    if (!gap.valid) { continue; }
    let before = gap_start[c];
    if (dot(before.xyz, before.xyz) == 0.0) { continue; }
    if ((dot(gap.normal, before.xyz) < 0.0) != (before.w < 0.0)) {
      gap.normal = -gap.normal;
      gap.distance = -gap.distance;
    }
    let total = dot(w, gap.weight * gap.weight);
    if (total <= 0.0) { continue; }
    let rw = vec4f(rest_pos[v.x].w, rest_pos[v.y].w, rest_pos[v.z].w, rest_pos[v.w].w);
    let mask = select(vec4f(0.0), vec4f(1.0), rw <= vec4f(0.0));
    let overlap = max(dot(abs(gap.weight), mask) - 1.0, 0.0);
    let button = dot(abs(gap.weight), max(-rw, vec4f(0.0)));
    let movable = dot(abs(gap.weight), select(vec4f(0.0), vec4f(1.0), w > vec4f(0.0)));
    var spacing = params.self_distance;
    if (movable < 1.0) {
      let rsep = separation_dist(ee, rest_pos[v.x].xyz, rest_pos[v.y].xyz, rest_pos[v.z].xyz, rest_pos[v.w].xyz);
      spacing = mix(min(params.self_distance, rsep), params.self_distance, movable * movable);
    }
    let free_g = mix(spacing, params.placket_gap + button, overlap);
    let limit_g = mix(spacing, params.compressed_gap + button, overlap);
    let rec = abs(before.w) + params.recovery;
    let elastic = (free_g - gap.distance) * total / (total + params.compression * overlap);
    let depth = min(rec - gap.distance, max(limit_g - gap.distance, elastic));
    if (depth <= 0.0) { continue; }
    touching[c] = gap.weight;
    if (w.x > 0.0) { accumulate_sum(v.x, gap.normal * (w.x * gap.weight.x * depth / total), FIXED_POS); }
    if (w.y > 0.0) { accumulate_sum(v.y, gap.normal * (w.y * gap.weight.y * depth / total), FIXED_POS); }
    if (w.z > 0.0) { accumulate_sum(v.z, gap.normal * (w.z * gap.weight.z * depth / total), FIXED_POS); }
    if (w.w > 0.0) { accumulate_sum(v.w, gap.normal * (w.w * gap.weight.w * depth / total), FIXED_POS); }
  }
}

@compute @workgroup_size(64)
fn cloth_apply_pushes(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let by = collect_sum(i, FIXED_POS);
  let room = atomicLoad(&bound[i]);
  let at = pos[i];
  if (at.w <= 0.0) { return; }
  let interval_u = max(u32(params.search_interval), 1u);
  let share = (f32((range.substep - 1u) % interval_u) + 1.0) / max(params.search_interval, 1.0);
  let start_p = searched[i].xyz + moves[i].led.xyz * share;
  let own = moves[i].own.xyz;
  let cand = at.xyz + by;
  let proposed = cand + board_correction(cand, range.substep);
  let gone = clamp(dot(proposed - start_p, own) / max(dot(own, own), 1e-12), 0.0, share);
  var p = within_sphere(proposed, start_p + own * gone, params.slack * 0.5);
  if (room != FREE_BOUND) {
    p = within_sphere(p, prev_pos[i].xyz + led[i].xyz, f32(room) / FIXED_POS);
  }
  led[i].w = select(0.0, 1.0, all(p == at.xyz));
  pos[i] = vec4f(p, at.w);
}

@compute @workgroup_size(64)
fn cloth_sweep_drag(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let gap = gap_start[c];
    let drift = spread_dist(ee, dyn[v.x].carried, dyn[v.y].carried, dyn[v.z].carried, dyn[v.w].carried);
    let room = max(0.0, sep_start[c] - drift) * SHARE_GAP * 0.5;
    let normal_room = (abs(gap.w) - drift) * SHARE_GAP * 0.5;
    var radial = vec4f(1.0);
    var projected = vec4f(1.0);
    for (var k = 0u; k < 4u; k++) {
      let vi = v[k];
      let disp = pos[vi].xyz - prev_pos[vi].xyz - dyn[vi].carried;
      let tr = length(disp);
      let side = select(-1.0, 1.0, k == 0u || (k == 1u && ee));
      let closing = -side * sign(gap.w) * dot(disp, gap.xyz);
      if (tr > room && tr > 1e-12) { radial[k] = room / tr; }
      if (normal_room > 0.0 && closing > normal_room) { projected[k] = normal_room / closing; }
    }
    let use_n = normal_room > 0.0 && dot(projected, vec4f(1.0)) > dot(radial, vec4f(1.0));
    let safe = select(radial, projected, use_n);
    for (var k = 0u; k < 4u; k++) {
      if (safe[k] < 1.0) {
        atomicMax(&sum[4u * v[k]], i32(ceil((1.0 - safe[k]) * FIXED_POS)));
      }
    }
  }
}

@compute @workgroup_size(64)
fn cloth_limit_drag(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let undo = atomicExchange(&sum[4u * i], 0);
  if (undo <= 0 || pos[i].w <= 0.0) { return; }
  let base = prev_pos[i].xyz + dyn[i].carried;
  pos[i] = vec4f(mix(pos[i].xyz, base, clamp(f32(undo) / FIXED_POS, 0.0, 1.0)), pos[i].w);
}

@compute @workgroup_size(64)
fn cloth_update_velocity(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  vel[i] = vec4f((pos[i].xyz - prev_pos[i].xyz) / max(params.h, 1e-6), 0.0);
}

@compute @workgroup_size(64)
fn cloth_damp_contacts(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let k = touching[c];
    if (all(k == vec4f(0.0))) { continue; }
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let w = vec4f(pos[v.x].w, pos[v.y].w, pos[v.z].w, pos[v.w].w);
    let total = dot(w, k * k);
    if (total <= 0.0) { continue; }
    var relative = vel[v.x].xyz * k.x + vel[v.y].xyz * k.y + vel[v.z].xyz * k.z + vel[v.w].xyz * k.w;
    let rw = vec4f(rest_pos[v.x].w, rest_pos[v.y].w, rest_pos[v.z].w, rest_pos[v.w].w);
    if (dot(abs(k), select(vec4f(0.0), vec4f(1.0), rw <= vec4f(0.0))) > 1.0) {
      let n = measure_gap(ee, pos[v.x].xyz, pos[v.y].xyz, pos[v.z].xyz, pos[v.w].xyz, false).normal;
      let impact = dot(relative, n);
      let sl = relative - n * impact;
      relative = n * impact + sl * min(1.0, params.friction * abs(impact) / max(length(sl), 1e-9));
    }
    if (w.x > 0.0) { accumulate_sum(v.x, -relative * (w.x * k.x / total), FIXED_SPEED); }
    if (w.y > 0.0) { accumulate_sum(v.y, -relative * (w.y * k.y / total), FIXED_SPEED); }
    if (w.z > 0.0) { accumulate_sum(v.z, -relative * (w.z * k.z / total), FIXED_SPEED); }
    if (w.w > 0.0) { accumulate_sum(v.w, -relative * (w.w * k.w / total), FIXED_SPEED); }
  }
}

@compute @workgroup_size(64)
fn cloth_apply_damping(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  if (atomicLoad(&sum[i * 4u + 3u]) != 0) {
    atomicOr(&flags[i], TOUCHED);
  }
  let dv = collect_sum(i, FIXED_SPEED);
  if (pos[i].w > 0.0) {
    vel[i] = vec4f(vel[i].xyz + dv, 0.0);
  }
  atomicStore(&bound[i], FREE_BOUND);
}

@compute @workgroup_size(64)
fn cloth_damp_internal(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let e = edges[range.start + id.x];
  let wsum = e.inv_mass0 + e.inv_mass1;
  if (wsum <= 1e-12) { return; }
  let v0 = vel[e.v0].xyz;
  let v1 = vel[e.v1].xyz;
  let s = (v0 - v1) * (params.internal_damping / wsum);
  if (e.inv_mass0 > 0.0) { vel[e.v0] = vec4f(v0 - s * e.inv_mass0, 0.0); }
  if (e.inv_mass1 > 0.0) { vel[e.v1] = vec4f(v1 + s * e.inv_mass1, 0.0); }
}
`;

// Binding types for `@group(0) @binding(0..29)` in `WGSL_CLOTH`.
const CLOTH_BINDING_KINDS = [
  "uniform", // 0: params
  "dynamic-uniform", // 1: range
  "storage", // 2: pos
  "storage", // 3: prev_pos
  "storage", // 4: vel
  "read-only-storage", // 5: rest_pos
  "read-only-storage", // 6: faces
  "read-only-storage", // 7: edges
  "read-only-storage", // 8: hinges
  "storage", // 9: weave_elems
  "read-only-storage", // 10: closures
  "read-only-storage", // 11: button_pulls
  "read-only-storage", // 12: dyn
  "read-only-storage", // 13: planes
  "read-only-storage", // 14: grip_items
  "storage", // 15: grip_state
  "storage", // 16: led
  "storage", // 17: moves
  "storage", // 18: searched
  "storage", // 19: grid
  "storage", // 20: balls
  "storage", // 21: flags
  "storage", // 22: contacts
  "storage", // 23: crossings
  "storage", // 24: counts
  "storage", // 25: sep_start
  "storage", // 26: gap_start
  "storage", // 27: touching
  "storage", // 28: sum
  "storage", // 29: bound
];

// Declarative 37-kernel table (each kernel binds <= 8 storage buffers).
const CLOTH_KERNEL_SPECS = {
  initFrame: { entry: "cloth_init_frame", bindings: [0, 13, 21, 28, 29] },
  pull: { entry: "cloth_pull_fabric", bindings: [0, 2, 4, 14, 15] },
  hold: { entry: "cloth_hold_fabric", bindings: [0, 2, 3, 14, 15] },
  followAnchors: { entry: "cloth_follow_anchors", bindings: [0, 12, 16] },
  followDrag: { entry: "cloth_follow_drag", bindings: [0, 2, 4, 12, 16] },
  transport: { entry: "cloth_transport", bindings: [1, 2, 7, 16] },
  predictMoves: { entry: "cloth_predict_moves", bindings: [0, 2, 4, 16, 17, 18] },
  clearCounts: { entry: "cloth_clear_counts", bindings: [24] },
  clearHash: { entry: "cloth_clear_hash", bindings: [1, 19] },
  buildHash: { entry: "cloth_build_hash", bindings: [0, 2, 19, 21] },
  findCrowded: { entry: "cloth_find_crowded", bindings: [0, 2, 5, 17, 19, 21] },
  gridFaces: { entry: "cloth_grid_faces", bindings: [0, 2, 6, 19, 20, 21] },
  findCrossings: { entry: "cloth_find_crossings", bindings: [0, 2, 6, 7, 19, 20, 21, 23, 24] },
  findFaceContacts: {
    entry: "cloth_find_face_contacts",
    bindings: [0, 2, 6, 17, 19, 20, 21, 22, 24],
  },
  gridEdges: { entry: "cloth_grid_edges", bindings: [0, 2, 7, 19, 20, 21] },
  findEdgeContacts: {
    entry: "cloth_find_edge_contacts",
    bindings: [0, 2, 7, 17, 19, 20, 21, 22, 24],
  },
  limitCounts: { entry: "cloth_limit_counts", bindings: [0, 24] },
  integrate: { entry: "cloth_integrate", bindings: [0, 1, 2, 3, 4, 12] },
  releaseButtons: { entry: "cloth_release_buttons", bindings: [0, 1, 2, 4, 11] },
  weave: { entry: "cloth_solve_weave", bindings: [0, 1, 2, 9] },
  stretch: { entry: "cloth_solve_stretch", bindings: [0, 1, 2, 7] },
  bend: { entry: "cloth_solve_bend", bindings: [0, 1, 2, 8] },
  buttons: { entry: "cloth_solve_buttons", bindings: [0, 2, 10] },
  constrain: { entry: "cloth_constrain", bindings: [0, 1, 2, 3, 12, 13, 21] },
  measureStart: { entry: "cloth_measure_start", bindings: [1, 3, 22, 24, 25, 26] },
  followTogether: { entry: "cloth_follow_together", bindings: [1, 3, 16, 22, 24, 25, 28] },
  applyTogether: { entry: "cloth_apply_together", bindings: [0, 1, 3, 16, 28] },
  boundMoves: { entry: "cloth_bound_moves", bindings: [1, 16, 22, 24, 25, 27, 29] },
  untangle: { entry: "cloth_untangle", bindings: [0, 1, 2, 6, 7, 23, 24, 28] },
  selfColl: {
    entry: "cloth_solve_self_collision",
    bindings: [0, 1, 2, 5, 16, 22, 24, 26, 27, 28],
  },
  applyPushes: { entry: "cloth_apply_pushes", bindings: [0, 1, 2, 3, 16, 17, 18, 28, 29] },
  sweepDrag: { entry: "cloth_sweep_drag", bindings: [1, 2, 3, 12, 22, 24, 25, 26, 28] },
  limitDrag: { entry: "cloth_limit_drag", bindings: [0, 2, 3, 12, 28] },
  updateVel: { entry: "cloth_update_velocity", bindings: [0, 2, 3, 4] },
  dampContacts: { entry: "cloth_damp_contacts", bindings: [0, 1, 2, 4, 5, 22, 24, 27, 28] },
  applyDamping: { entry: "cloth_apply_damping", bindings: [0, 2, 4, 21, 28, 29] },
  dampInternal: { entry: "cloth_damp_internal", bindings: [0, 1, 4, 7] },
};

function readMrclGroups(dv, baseOff, groupCount) {
  const out = [];
  for (let i = 0; i < groupCount; i++) {
    const go = baseOff + i * MRCL_GROUP_BYTES;
    const start = dv.getUint32(go, true);
    const count = dv.getUint32(go + 4, true);
    if (count > 0) out.push({ start, count });
  }
  return out;
}

function parseMrclPacket(bytes) {
  if (!bytes || bytes.byteLength < MRCL_HEADER_BYTES + MRCL_PARAMS_BYTES) return null;
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (
    dv.getUint8(0) !== 0x4d || // 'M'
    dv.getUint8(1) !== 0x52 || // 'R'
    dv.getUint8(2) !== 0x43 || // 'C'
    dv.getUint8(3) !== 0x4c // 'L'
  ) {
    return null;
  }
  const version = dv.getUint32(4, true);
  if (version !== MRCL_VERSION) return null;

  const vertexCount = dv.getUint32(8, true);
  const edgeCount = dv.getUint32(12, true);
  const edgeGroupCount = dv.getUint32(16, true);
  const hingeCount = dv.getUint32(20, true);
  const hingeGroupCount = dv.getUint32(24, true);
  const closureCount = dv.getUint32(28, true);
  const faceCount = dv.getUint32(32, true);
  const weaveCount = dv.getUint32(36, true);
  const weaveGroupCount = dv.getUint32(40, true);
  const pullCount = dv.getUint32(44, true);
  const grounded = dv.getUint32(48, true) !== 0;
  if (vertexCount === 0) return null;

  let off = MRCL_HEADER_BYTES;
  const paramsOff = off;
  off += MRCL_PARAMS_BYTES;
  const posOff = off;
  const posLen = vertexCount * 16;
  off += posLen;
  const velOff = off;
  const velLen = vertexCount * 16;
  off += velLen;
  const restOff = off;
  const restLen = vertexCount * 16;
  off += restLen;
  const facesOff = off;
  const facesLen = faceCount * MRCL_FACE_BYTES;
  off += facesLen;
  const edgesOff = off;
  const edgesLen = edgeCount * MRCL_EDGE_BYTES;
  off += edgesLen;
  const edgeGroupsOff = off;
  const edgeGroupsLen = edgeGroupCount * MRCL_GROUP_BYTES;
  off += edgeGroupsLen;
  const hingesOff = off;
  const hingesLen = hingeCount * MRCL_HINGE_BYTES;
  off += hingesLen;
  const hingeGroupsOff = off;
  const hingeGroupsLen = hingeGroupCount * MRCL_GROUP_BYTES;
  off += hingeGroupsLen;
  const weaveOff = off;
  const weaveLen = weaveCount * MRCL_WEAVE_BYTES;
  off += weaveLen;
  const weaveGroupsOff = off;
  const weaveGroupsLen = weaveGroupCount * MRCL_GROUP_BYTES;
  off += weaveGroupsLen;
  const closuresOff = off;
  const closuresLen = closureCount * MRCL_CLOSURE_BYTES;
  off += closuresLen;
  const pullsOff = off;
  const pullsLen = pullCount * MRCL_PULL_BYTES;
  off += pullsLen;

  if (off > bytes.byteLength) return null;

  const paramsBytes = new Uint8Array(MRCL_PARAMS_BYTES);
  paramsBytes.set(bytes.subarray(paramsOff, paramsOff + MRCL_PARAMS_BYTES));
  const pdv = new DataView(paramsBytes.buffer);

  const substeps = clamp(pdv.getUint32(140, true) || 10, 1, 24);
  let gridTableSize = pdv.getUint32(148, true) || MRCL_DEFAULT_GRID_TABLE_SIZE;
  if (gridTableSize !== MRCL_DEFAULT_GRID_TABLE_SIZE) {
    gridTableSize = MRCL_DEFAULT_GRID_TABLE_SIZE;
  }
  const selfCollisionEnabled = pdv.getUint32(152, true) !== 0;
  const hasFloor = pdv.getUint32(156, true) !== 0 || grounded;
  const releaseStep = Math.max(0, pdv.getFloat32(160, true) || 0);
  const releaseSteps = Math.max(0, pdv.getFloat32(164, true) || 0);
  const stretchIters = clamp(pdv.getUint32(168, true) || 2, 1, 8);
  const internalDamping = pdv.getFloat32(48, true);
  const gripCount = pdv.getUint32(188, true);
  const searchInterval = Math.max(1, Math.floor(pdv.getFloat32(208, true) || 1));
  const contactCap = Math.max(
    pdv.getUint32(244, true) || 0,
    hasFloor ? Math.max(1 << 17, 36 * vertexCount) : 1 << 17,
  );
  const crossingCap = Math.max(pdv.getUint32(248, true) || 0, Math.max(1 << 12, edgeCount));
  const simFlags = pdv.getUint32(252, true);

  pdv.setUint32(140, substeps, true);
  pdv.setUint32(148, gridTableSize, true);
  pdv.setUint32(156, hasFloor ? 1 : 0, true);
  pdv.setUint32(168, stretchIters, true);
  pdv.setUint32(232, faceCount, true);
  pdv.setUint32(236, pullCount, true);
  pdv.setUint32(240, weaveCount, true);
  pdv.setUint32(244, contactCap, true);
  pdv.setUint32(248, crossingCap, true);

  return {
    vertexCount,
    faceCount,
    edgeCount,
    hingeCount,
    weaveCount,
    closureCount,
    pullCount,
    grounded: hasFloor,
    substeps,
    stretchIters,
    gridTableSize,
    selfCollisionEnabled,
    internalDamping,
    gripCount,
    searchInterval,
    releaseStep,
    releaseSteps,
    contactCap,
    crossingCap,
    simFlags,
    params: paramsBytes,
    posInvMass: bytes.subarray(posOff, posOff + posLen),
    velXyz0: bytes.subarray(velOff, velOff + velLen),
    restPos: bytes.subarray(restOff, restOff + restLen),
    faces: bytes.subarray(facesOff, facesOff + facesLen),
    edges: bytes.subarray(edgesOff, edgesOff + edgesLen),
    edgeGroups: readMrclGroups(dv, edgeGroupsOff, edgeGroupCount),
    hinges: bytes.subarray(hingesOff, hingesOff + hingesLen),
    hingeGroups: readMrclGroups(dv, hingeGroupsOff, hingeGroupCount),
    weaveElements: bytes.subarray(weaveOff, weaveOff + weaveLen),
    weaveGroups: readMrclGroups(dv, weaveGroupsOff, weaveGroupCount),
    closures: bytes.subarray(closuresOff, closuresOff + closuresLen),
    buttonPulls: bytes.subarray(pullsOff, pullsOff + pullsLen),
  };
}

let sharedClothGpuPromise = null;
let sharedClothGpuState = null;

function resetSharedClothGpu(expectedDevice) {
  if (expectedDevice && sharedClothGpuState && sharedClothGpuState.device !== expectedDevice) {
    return;
  }
  sharedClothGpuState = null;
  sharedClothGpuPromise = null;
}

function makeClothKernelPipeline(device, module, spec) {
  const CS = GPUShaderStage.COMPUTE;
  const entries = spec.bindings.map((binding) => {
    const kind = CLOTH_BINDING_KINDS[binding];
    if (kind === "dynamic-uniform") {
      return {
        binding,
        visibility: CS,
        buffer: { type: "uniform", hasDynamicOffset: true, minBindingSize: 16 },
      };
    }
    return {
      binding,
      visibility: CS,
      buffer: { type: kind },
    };
  });
  const bgl = device.createBindGroupLayout({ entries });
  const layout = device.createPipelineLayout({ bindGroupLayouts: [bgl] });
  const pipeline = device.createComputePipeline({
    layout,
    compute: { module, entryPoint: spec.entry },
  });
  return {
    pipeline,
    bgl,
    bindings: spec.bindings,
    hasRange: spec.bindings.includes(1),
  };
}

async function getSharedClothWebGpu() {
  if (sharedClothGpuState) return sharedClothGpuState;
  if (sharedClothGpuPromise) return sharedClothGpuPromise;

  sharedClothGpuPromise = (async () => {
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
    device.lost.then(() => {
      resetSharedClothGpu(device);
    });

    device.pushErrorScope("validation");
    const module = device.createShaderModule({ label: "WGSL_CLOTH", code: WGSL_CLOTH });
    const info =
      typeof module.getCompilationInfo === "function"
        ? await module.getCompilationInfo()
        : { messages: [] };
    const shaderErr = await device.popErrorScope();
    const errs = (info?.messages || []).filter((m) => m.type === "error");
    if (errs.length > 0 || shaderErr) {
      device.destroy?.();
      throw new Error("Cloth WGSL compilation failed");
    }

    device.pushErrorScope("validation");
    const kernels = {};
    for (const [key, spec] of Object.entries(CLOTH_KERNEL_SPECS)) {
      kernels[key] = makeClothKernelPipeline(device, module, spec);
    }

    const pipeErr = await device.popErrorScope();
    if (pipeErr) {
      device.destroy?.();
      throw new Error(`Cloth pipeline validation failed: ${pipeErr.message}`);
    }

    sharedClothGpuState = {
      device,
      uniformAlign: Math.max(256, device.limits?.minUniformBufferOffsetAlignment || 256),
      kernels,
    };
    return sharedClothGpuState;
  })().catch((err) => {
    resetSharedClothGpu(null);
    throw err;
  });

  return sharedClothGpuPromise;
}

function writeBufferSafe(device, buf, bytes) {
  if (!bytes || bytes.byteLength === 0) return;
  const isShared =
    typeof SharedArrayBuffer !== "undefined" && bytes.buffer instanceof SharedArrayBuffer;
  if (isShared) {
    device.queue.writeBuffer(buf, 0, new Uint8Array(bytes));
  } else {
    device.queue.writeBuffer(buf, 0, bytes.buffer, bytes.byteOffset, bytes.byteLength);
  }
}

function reallocBufferIfNeeded(dev, curBuf, curCap, neededBytes, usage) {
  const bytes = Math.max(16, neededBytes);
  if (curBuf && curCap >= bytes) {
    return { buf: curBuf, cap: curCap };
  }
  curBuf?.destroy();
  return {
    buf: dev.createBuffer({ size: bytes, usage }),
    cap: bytes,
  };
}

function createWebGpuClothController({ onPositionsReady }) {
  const c = {
    supported: typeof navigator !== "undefined" && Boolean(navigator.gpu),
    initStarted: false,
    ready: false,
    failed: false,
    disposed: false,
    busy: false,
    fetchedPacketRev: 0,

    shared: null,
    paramsBuf: null,
    rangeBuf: null,
    rangeCap: 0,
    posBuf: null,
    prevPosBuf: null,
    velBuf: null,
    restPosBuf: null,
    facesBuf: null,
    edgesBuf: null,
    hingesBuf: null,
    weaveBuf: null,
    closuresBuf: null,
    pullsBuf: null,
    dynBuf: null,
    planesBuf: null,
    gripBuf: null,
    gripStateBuf: null,
    ledBuf: null,
    movesBuf: null,
    searchedBuf: null,
    gridBuf: null,
    ballsBuf: null,
    flagsBuf: null,
    contactsBuf: null,
    crossingsBuf: null,
    countsBuf: null,
    sepStartBuf: null,
    gapStartBuf: null,
    touchingBuf: null,
    sumBuf: null,
    boundBuf: null,
    readbackBuf: null,

    capVertices: 0,
    capFaces: 0,
    capEdges: 0,
    capHinges: 0,
    capWeave: 0,
    capClosures: 0,
    capPulls: 0,
    capGridBytes: 0,
    capBallsBytes: 0,
    capContact: 0,
    capCrossing: 0,
  };

  function failSilently() {
    c.failed = true;
    c.ready = false;
    c.busy = false;
  }

  function destroyBuffers() {
    const allBufKeys = [
      "paramsBuf",
      "rangeBuf",
      "posBuf",
      "prevPosBuf",
      "velBuf",
      "restPosBuf",
      "facesBuf",
      "edgesBuf",
      "hingesBuf",
      "weaveBuf",
      "closuresBuf",
      "pullsBuf",
      "dynBuf",
      "planesBuf",
      "gripBuf",
      "gripStateBuf",
      "ledBuf",
      "movesBuf",
      "searchedBuf",
      "gridBuf",
      "ballsBuf",
      "flagsBuf",
      "contactsBuf",
      "crossingsBuf",
      "countsBuf",
      "sepStartBuf",
      "gapStartBuf",
      "touchingBuf",
      "sumBuf",
      "boundBuf",
      "readbackBuf",
    ];
    for (const k of allBufKeys) {
      c[k]?.destroy();
      c[k] = null;
    }
    c.rangeCap = 0;
    c.capVertices = 0;
    c.capFaces = 0;
    c.capEdges = 0;
    c.capHinges = 0;
    c.capWeave = 0;
    c.capClosures = 0;
    c.capPulls = 0;
    c.capGridBytes = 0;
    c.capBallsBytes = 0;
    c.capContact = 0;
    c.capCrossing = 0;
  }

  async function initAsync() {
    if (!c.supported || c.disposed || c.initStarted || c.failed) return;
    c.initStarted = true;
    try {
      const shared = await getSharedClothWebGpu();
      if (!shared || c.disposed) return;
      c.shared = shared;
      c.paramsBuf = shared.device.createBuffer({
        size: MRCL_PARAMS_BYTES,
        usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
      });
      c.gripBuf = shared.device.createBuffer({
        size: MRCL_GRIP_ITEM_BYTES * 64,
        usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
      });
      c.gripStateBuf = shared.device.createBuffer({
        size: 16,
        usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
      });
      c.countsBuf = shared.device.createBuffer({
        size: 16,
        usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
      });
      c.ready = true;
    } catch {
      failSilently();
    }
  }

  function ensureBuffers(packet, totalRangeSlots) {
    const dev = c.shared.device;
    const align = c.shared.uniformAlign;
    const ST = GPUBufferUsage.STORAGE;
    const DST = GPUBufferUsage.COPY_DST;
    const SRC = GPUBufferUsage.COPY_SRC;

    const vCap = Math.max(packet.vertexCount, 1);
    if (vCap > c.capVertices || !c.posBuf) {
      c.posBuf?.destroy();
      c.prevPosBuf?.destroy();
      c.velBuf?.destroy();
      c.restPosBuf?.destroy();
      c.dynBuf?.destroy();
      c.planesBuf?.destroy();
      c.ledBuf?.destroy();
      c.movesBuf?.destroy();
      c.searchedBuf?.destroy();
      c.flagsBuf?.destroy();
      c.sumBuf?.destroy();
      c.boundBuf?.destroy();
      c.readbackBuf?.destroy();

      const vBytes = vCap * 16;
      c.posBuf = dev.createBuffer({ size: vBytes, usage: ST | DST | SRC });
      c.prevPosBuf = dev.createBuffer({ size: vBytes, usage: ST | DST });
      c.velBuf = dev.createBuffer({ size: vBytes, usage: ST | DST });
      c.restPosBuf = dev.createBuffer({ size: vBytes, usage: ST | DST });
      c.dynBuf = dev.createBuffer({ size: vCap * MRCL_DYN_BYTES, usage: ST | DST });
      c.planesBuf = dev.createBuffer({ size: vCap * MRCL_PLANE_BYTES, usage: ST | DST });
      c.ledBuf = dev.createBuffer({ size: vBytes, usage: ST | DST });
      c.movesBuf = dev.createBuffer({ size: vCap * 32, usage: ST | DST });
      c.searchedBuf = dev.createBuffer({ size: vBytes, usage: ST | DST });
      c.flagsBuf = dev.createBuffer({ size: Math.max(16, vCap * 4), usage: ST | DST });
      c.sumBuf = dev.createBuffer({ size: vBytes, usage: ST | DST });
      c.boundBuf = dev.createBuffer({ size: Math.max(16, vCap * 4), usage: ST | DST });
      c.readbackBuf = dev.createBuffer({ size: vBytes, usage: GPUBufferUsage.MAP_READ | DST });
      c.capVertices = vCap;
    }

    let r = reallocBufferIfNeeded(
      dev,
      c.facesBuf,
      c.capFaces,
      Math.max(1, packet.faceCount) * MRCL_FACE_BYTES,
      ST | DST,
    );
    c.facesBuf = r.buf;
    c.capFaces = r.cap;

    r = reallocBufferIfNeeded(
      dev,
      c.edgesBuf,
      c.capEdges,
      Math.max(1, packet.edgeCount) * MRCL_EDGE_BYTES,
      ST | DST,
    );
    c.edgesBuf = r.buf;
    c.capEdges = r.cap;

    r = reallocBufferIfNeeded(
      dev,
      c.hingesBuf,
      c.capHinges,
      Math.max(1, packet.hingeCount) * MRCL_HINGE_BYTES,
      ST | DST,
    );
    c.hingesBuf = r.buf;
    c.capHinges = r.cap;

    r = reallocBufferIfNeeded(
      dev,
      c.weaveBuf,
      c.capWeave,
      Math.max(1, packet.weaveCount) * MRCL_WEAVE_BYTES,
      ST | DST,
    );
    c.weaveBuf = r.buf;
    c.capWeave = r.cap;

    r = reallocBufferIfNeeded(
      dev,
      c.closuresBuf,
      c.capClosures,
      Math.max(1, packet.closureCount) * MRCL_CLOSURE_BYTES,
      ST | DST,
    );
    c.closuresBuf = r.buf;
    c.capClosures = r.cap;

    r = reallocBufferIfNeeded(
      dev,
      c.pullsBuf,
      c.capPulls,
      Math.max(1, packet.pullCount) * MRCL_PULL_BYTES,
      ST | DST,
    );
    c.pullsBuf = r.buf;
    c.capPulls = r.cap;

    const maxPrim = Math.max(packet.vertexCount, packet.faceCount, packet.edgeCount, 1);
    r = reallocBufferIfNeeded(
      dev,
      c.gridBuf,
      c.capGridBytes,
      (MRCL_GRID_HEADERS + maxPrim) * 4,
      ST | DST,
    );
    c.gridBuf = r.buf;
    c.capGridBytes = r.cap;

    const maxBall = Math.max(packet.faceCount, packet.edgeCount, 1);
    r = reallocBufferIfNeeded(dev, c.ballsBuf, c.capBallsBytes, maxBall * 16, ST);
    c.ballsBuf = r.buf;
    c.capBallsBytes = r.cap;

    if (packet.contactCap > c.capContact || !c.contactsBuf) {
      c.contactsBuf?.destroy();
      c.sepStartBuf?.destroy();
      c.gapStartBuf?.destroy();
      c.touchingBuf?.destroy();
      const cc = Math.max(packet.contactCap, 1 << 17);
      c.contactsBuf = dev.createBuffer({ size: cc * 16, usage: ST });
      c.sepStartBuf = dev.createBuffer({ size: cc * 4, usage: ST });
      c.gapStartBuf = dev.createBuffer({ size: cc * 16, usage: ST });
      c.touchingBuf = dev.createBuffer({ size: cc * 16, usage: ST });
      c.capContact = cc;
    }

    if (packet.crossingCap > c.capCrossing || !c.crossingsBuf) {
      c.crossingsBuf?.destroy();
      const xc = Math.max(packet.crossingCap, 1 << 12);
      c.crossingsBuf = dev.createBuffer({ size: xc * 8, usage: ST });
      c.capCrossing = xc;
    }

    const reqRangeBytes = Math.max(align, totalRangeSlots * align);
    if (reqRangeBytes > c.rangeCap || !c.rangeBuf) {
      c.rangeBuf?.destroy();
      c.rangeBuf = dev.createBuffer({
        size: reqRangeBytes,
        usage: GPUBufferUsage.UNIFORM | DST,
      });
      c.rangeCap = reqRangeBytes;
    }
  }

  async function runPacket(viewportId, packet) {
    if (!c.ready || c.failed || c.disposed || c.busy || !packet) return;
    c.busy = true;
    try {
      const sh = c.shared;
      const dev = sh.device;
      const align = sh.uniformAlign;
      const vCount = packet.vertexCount;
      const substeps = packet.substeps;
      const vGroups = Math.ceil(vCount / 64);
      const stridedThreads = Math.max(64, vGroups * 64);
      const sGroups = stridedThreads / 64;

      const driveGrab =
        (packet.simFlags & MRCL_FLAG_DRIVE_GRAB) !== 0 && packet.gripCount > 0;
      const driveLift = (packet.simFlags & MRCL_FLAG_DRIVE_LIFT) !== 0;
      const hasDrive = driveGrab || driveLift;
      const follow = (packet.simFlags & MRCL_FLAG_FOLLOW) !== 0;
      const directional = (packet.simFlags & MRCL_FLAG_DIRECTIONAL) !== 0;
      const woven = (packet.simFlags & MRCL_FLAG_WOVEN) !== 0 && packet.weaveCount > 0;
      const grounded = packet.grounded;
      const interval = Math.max(1, packet.searchInterval);
      let relCur = Math.floor(packet.releaseStep);
      const relLim = Math.floor(packet.releaseSteps);

      // Build unified dispatch command list + dynamic uniform table in one dry-run pass
      const rangeEntries = [];
      const cmdList = [];
      const usedKeys = new Set();

      const emit = (key, groups, rangeTuple) => {
        if (groups <= 0) return;
        usedKeys.add(key);
        let dynOff = -1;
        if (rangeTuple) {
          dynOff = rangeEntries.length * align;
          rangeEntries.push(rangeTuple);
        }
        cmdList.push({ key, groups, dynOff });
      };

      const emitStretchSweep = (s, reverse, limitOnly) => {
        const ng = packet.edgeGroups.length;
        const flag = limitOnly ? 1 : 0;
        for (let gi = 0; gi < ng; gi++) {
          const grp = packet.edgeGroups[reverse ? ng - 1 - gi : gi];
          emit("stretch", Math.ceil(grp.count / 64), [grp.start, grp.count, s, flag]);
        }
      };

      const emitWeaveSweep = (s, reverse, firstPass) => {
        const ng = packet.weaveGroups.length;
        const flag = firstPass ? 1 : 0;
        for (let gi = 0; gi < ng; gi++) {
          const grp = packet.weaveGroups[reverse ? ng - 1 - gi : gi];
          emit("weave", Math.ceil(grp.count / 64), [grp.start, grp.count, s, flag]);
        }
      };

      emit("initFrame", vGroups, null);

      for (let s0 = 0; s0 < substeps; s0++) {
        const s = s0 + 1;

        if (driveGrab) {
          emit("pull", 1, null);
        } else if (!hasDrive && (s0 === 0 || !grounded || !follow)) {
          emit("followAnchors", vGroups, null);
        }

        if (packet.selfCollisionEnabled && s0 % interval === 0) {
          if (hasDrive) {
            emit("followDrag", vGroups, null);
            const ng = packet.edgeGroups.length;
            for (let dir = 0; dir < 2; dir++) {
              for (let gi = 0; gi < ng; gi++) {
                const grp = packet.edgeGroups[dir === 1 ? ng - 1 - gi : gi];
                emit("transport", Math.ceil(grp.count / 64), [grp.start, grp.count, s, 0]);
              }
            }
          }

          emit("predictMoves", vGroups, null);
          emit("clearCounts", 1, null);
          emit(
            "clearHash",
            Math.ceil(MRCL_DEFAULT_GRID_TABLE_SIZE / 64),
            [0, MRCL_DEFAULT_GRID_TABLE_SIZE, s, 0],
          );
          emit("buildHash", vGroups, null);
          emit("findCrowded", vGroups, null);
          emit("clearHash", Math.ceil(MRCL_GRID_HEADERS / 64), [0, MRCL_GRID_HEADERS, s, 0]);

          if (packet.faceCount > 0) {
            emit("gridFaces", Math.ceil(packet.faceCount / 64), null);
            if (packet.edgeCount > 0) {
              emit(
                "findCrossings",
                Math.ceil((MRCL_SEARCH_LANES * packet.edgeCount) / 64),
                null,
              );
            }
            emit(
              "findFaceContacts",
              Math.ceil((MRCL_SEARCH_LANES * vCount) / 64),
              null,
            );
          }

          emit("clearHash", Math.ceil(MRCL_GRID_HEADERS / 64), [0, MRCL_GRID_HEADERS, s, 0]);

          if (packet.edgeCount > 0) {
            emit("gridEdges", Math.ceil(packet.edgeCount / 64), null);
            emit(
              "findEdgeContacts",
              Math.ceil((MRCL_SEARCH_LANES * packet.edgeCount) / 64),
              null,
            );
          }

          emit("limitCounts", 1, null);
        }

        emit("integrate", vGroups, [0, vCount, s, 0]);

        if (packet.pullCount > 0 && relCur < relLim) {
          emit("releaseButtons", Math.ceil(packet.pullCount / 64), [0, packet.pullCount, s, 0]);
          relCur += 1;
        }

        const reverse = directional && (s0 & 1) !== 0;
        if (woven) {
          emitWeaveSweep(s, false, true);
        } else {
          emitStretchSweep(s, reverse, false);
        }

        for (const grp of packet.hingeGroups) {
          emit("bend", Math.ceil(grp.count / 64), [grp.start, grp.count, s, 0]);
        }

        if (woven) {
          emitWeaveSweep(s, true, false);
        } else {
          emitStretchSweep(s, !reverse, false);
        }

        if (driveGrab || woven) {
          if (driveGrab) emit("hold", 1, null);
          if (woven) emitWeaveSweep(s, false, false);
          else emitStretchSweep(s, false, false);

          if (driveGrab) emit("hold", 1, null);
          if (woven) emitWeaveSweep(s, true, false);
          else emitStretchSweep(s, true, false);
        }

        if (driveGrab && !woven) {
          emit("hold", 1, null);
          emitStretchSweep(s, false, true);
        }

        if (packet.closureCount > 0) {
          emit("buttons", Math.ceil(packet.closureCount / 64), null);
        }

        emit("constrain", vGroups, [0, vCount, s, 0]);

        if (packet.selfCollisionEnabled) {
          emit("measureStart", sGroups, [0, stridedThreads, s, 0]);

          const togetherIters = grounded
            ? s0 === 0
              ? MRCL_TOGETHER_FIRST
              : MRCL_TOGETHER_REPEAT
            : MRCL_SLEEVE_PASSES;
          for (let k = 0; follow && k < togetherIters; k++) {
            emit("followTogether", sGroups, [0, stridedThreads, s, 0]);
            emit("applyTogether", vGroups, [0, vCount, s, 0]);
          }

          emit("boundMoves", sGroups, [0, stridedThreads, s, 0]);
          emit("untangle", sGroups, [0, stridedThreads, s, 0]);

          for (let k = 0; k < MRCL_PUSH_PASSES; k++) {
            emit("selfColl", sGroups, [0, stridedThreads, s, 0]);
            emit("applyPushes", vGroups, [0, vCount, s, 0]);
          }

          if (hasDrive) {
            emit("sweepDrag", sGroups, [0, stridedThreads, s, 0]);
            emit("limitDrag", vGroups, null);
          }
        }

        emit("updateVel", vGroups, null);

        if (packet.selfCollisionEnabled) {
          emit("dampContacts", sGroups, [0, stridedThreads, s, 0]);
          emit("applyDamping", vGroups, null);
        }

        if (packet.internalDamping > 0.0) {
          for (const grp of packet.edgeGroups) {
            emit("dampInternal", Math.ceil(grp.count / 64), [grp.start, grp.count, s, 0]);
          }
        }
      }

      ensureBuffers(packet, rangeEntries.length);

      const rangeBytes = new Uint8Array(Math.max(align, rangeEntries.length * align));
      const rangeDv = new DataView(rangeBytes.buffer);
      for (let i = 0; i < rangeEntries.length; i++) {
        const base = i * align;
        const [start, count, substep, flags] = rangeEntries[i];
        rangeDv.setUint32(base + 0, start, true);
        rangeDv.setUint32(base + 4, count, true);
        rangeDv.setUint32(base + 8, substep, true);
        rangeDv.setUint32(base + 12, flags, true);
      }

      // Initialize per-vertex dyn anchors from initial pos so pinned vertices (inv_mass == 0)
      // stay locked at their authored positions and backstop/leash remain disabled.
      const dynFloats = new Float32Array(vCount * 20);
      const posDv = new DataView(
        packet.posInvMass.buffer,
        packet.posInvMass.byteOffset,
        packet.posInvMass.byteLength,
      );
      for (let i = 0; i < vCount; i++) {
        const po = i * 16;
        const bo = i * 20;
        dynFloats[bo + 0] = posDv.getFloat32(po + 0, true);
        dynFloats[bo + 1] = posDv.getFloat32(po + 4, true);
        dynFloats[bo + 2] = posDv.getFloat32(po + 8, true);
        dynFloats[bo + 3] = 100.0; // backstop >= 10 disables backstop plane
        dynFloats[bo + 5] = 1.0; // anchor_normal = (0, 1, 0)
      }
      const planesZeros = new Float32Array(vCount * 8);
      const ledZeros = new Float32Array(vCount * 4);
      const movesZeros = new Float32Array(vCount * 8);
      const countsZeros = new Uint32Array(4);

      writeBufferSafe(dev, c.paramsBuf, packet.params);
      writeBufferSafe(dev, c.rangeBuf, rangeBytes);
      writeBufferSafe(dev, c.posBuf, packet.posInvMass);
      writeBufferSafe(dev, c.prevPosBuf, packet.posInvMass);
      writeBufferSafe(dev, c.searchedBuf, packet.posInvMass);
      writeBufferSafe(dev, c.velBuf, packet.velXyz0);
      writeBufferSafe(dev, c.restPosBuf, packet.restPos);
      writeBufferSafe(dev, c.facesBuf, packet.faces);
      writeBufferSafe(dev, c.edgesBuf, packet.edges);
      writeBufferSafe(dev, c.hingesBuf, packet.hinges);
      writeBufferSafe(dev, c.weaveBuf, packet.weaveElements);
      writeBufferSafe(dev, c.closuresBuf, packet.closures);
      writeBufferSafe(dev, c.pullsBuf, packet.buttonPulls);
      dev.queue.writeBuffer(c.dynBuf, 0, dynFloats);
      dev.queue.writeBuffer(c.planesBuf, 0, planesZeros);
      dev.queue.writeBuffer(c.ledBuf, 0, ledZeros);
      dev.queue.writeBuffer(c.movesBuf, 0, movesZeros);
      dev.queue.writeBuffer(c.countsBuf, 0, countsZeros);

      dev.pushErrorScope("validation");

      const bindingResources = [
        { buffer: c.paramsBuf }, // 0
        { buffer: c.rangeBuf, offset: 0, size: 16 }, // 1
        { buffer: c.posBuf }, // 2
        { buffer: c.prevPosBuf }, // 3
        { buffer: c.velBuf }, // 4
        { buffer: c.restPosBuf }, // 5
        { buffer: c.facesBuf }, // 6
        { buffer: c.edgesBuf }, // 7
        { buffer: c.hingesBuf }, // 8
        { buffer: c.weaveBuf }, // 9
        { buffer: c.closuresBuf }, // 10
        { buffer: c.pullsBuf }, // 11
        { buffer: c.dynBuf }, // 12
        { buffer: c.planesBuf }, // 13
        { buffer: c.gripBuf }, // 14
        { buffer: c.gripStateBuf }, // 15
        { buffer: c.ledBuf }, // 16
        { buffer: c.movesBuf }, // 17
        { buffer: c.searchedBuf }, // 18
        { buffer: c.gridBuf }, // 19
        { buffer: c.ballsBuf }, // 20
        { buffer: c.flagsBuf }, // 21
        { buffer: c.contactsBuf }, // 22
        { buffer: c.crossingsBuf }, // 23
        { buffer: c.countsBuf }, // 24
        { buffer: c.sepStartBuf }, // 25
        { buffer: c.gapStartBuf }, // 26
        { buffer: c.touchingBuf }, // 27
        { buffer: c.sumBuf }, // 28
        { buffer: c.boundBuf }, // 29
      ];

      const bindGroups = {};
      for (const key of usedKeys) {
        const k = sh.kernels[key];
        bindGroups[key] = dev.createBindGroup({
          layout: k.bgl,
          entries: k.bindings.map((binding) => ({
            binding,
            resource: bindingResources[binding],
          })),
        });
      }

      const encoder = dev.createCommandEncoder();
      const pass = encoder.beginComputePass();

      for (const cmd of cmdList) {
        const k = sh.kernels[cmd.key];
        pass.setPipeline(k.pipeline);
        if (k.hasRange) {
          pass.setBindGroup(0, bindGroups[cmd.key], [cmd.dynOff]);
        } else {
          pass.setBindGroup(0, bindGroups[cmd.key]);
        }
        pass.dispatchWorkgroups(cmd.groups, 1, 1);
      }

      pass.end();
      const copyBytes = vCount * 16;
      encoder.copyBufferToBuffer(c.posBuf, 0, c.readbackBuf, 0, copyBytes);
      dev.queue.submit([encoder.finish()]);

      const valErr = await dev.popErrorScope();
      if (valErr || c.disposed) {
        if (valErr) failSilently();
        return;
      }

      await c.readbackBuf.mapAsync(GPUMapMode.READ, 0, copyBytes);
      if (c.disposed) {
        try {
          c.readbackBuf.unmap();
        } catch {
          // Ignore
        }
        return;
      }

      const mapped = new Float32Array(c.readbackBuf.getMappedRange(0, copyBytes));
      const outXyz = new Float32Array(vCount * 3);
      let allFinite = true;
      for (let i = 0; i < vCount; i++) {
        const x = mapped[i * 4 + 0];
        const y = mapped[i * 4 + 1];
        const z = mapped[i * 4 + 2];
        if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) {
          allFinite = false;
          break;
        }
        outXyz[i * 3 + 0] = x;
        outXyz[i * 3 + 1] = y;
        outXyz[i * 3 + 2] = z;
      }
      c.readbackBuf.unmap();

      if (allFinite && !c.disposed) {
        onPositionsReady?.(viewportId, outXyz);
      }
    } catch {
      failSilently();
    } finally {
      c.busy = false;
    }
  }

  function dispose() {
    c.disposed = true;
    c.busy = false;
    destroyBuffers();
    c.shared = null;
  }

  return {
    state: c,
    ensureInit: () => {
      if (c.supported && !c.initStarted && !c.failed && !c.disposed) {
        initAsync();
      }
    },
    runPacket,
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
  let clothGpu = null;

  function isWebGpuTargetViewport() {
    return state.viewportId === "bedrock:bake" && !state.sixView;
  }

  function isClothWebGpuTargetViewport() {
    return state.viewportId === "handref:studio" || state.viewportId.startsWith("handref:");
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

  function pollClothGpuIfNeeded(force) {
    if (!clothGpu || !clothGpu.state.supported || clothGpu.state.failed) return;
    if (!isClothWebGpuTargetViewport()) return;
    const bridge = globalThis.__misarinBridge;
    if (
      !bridge ||
      typeof bridge.viewport3dClothPacketRevision !== "function" ||
      typeof bridge.viewport3dClothPacket !== "function" ||
      typeof bridge.viewport3dSubmitClothPositions !== "function"
    ) {
      return;
    }
    const pktRev = Number(bridge.viewport3dClothPacketRevision(state.viewportId)) || 0;
    if (pktRev === 0) return;
    if (!clothGpu.state.ready) {
      clothGpu.ensureInit();
      return;
    }
    if (clothGpu.state.busy) return;
    if (!force && pktRev === clothGpu.state.fetchedPacketRev) return;
    const raw = bridge.viewport3dClothPacket(state.viewportId);
    const parsed = parseMrclPacket(raw);
    clothGpu.state.fetchedPacketRev = pktRev;
    if (!parsed) return;
    clothGpu.runPacket(state.viewportId, parsed);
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

  clothGpu = createWebGpuClothController({
    onPositionsReady: (vpId, positions) => {
      if (state.disposed || vpId !== state.viewportId) return;
      const bridge = globalThis.__misarinBridge;
      if (bridge && typeof bridge.viewport3dSubmitClothPositions === "function") {
        const applied = Number(bridge.viewport3dSubmitClothPositions(vpId, positions)) !== 0;
        if (applied && refreshFrameIfNeeded(false)) {
          draw();
        }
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
      if (clothGpu) {
        clothGpu.state.fetchedPacketRev = 0;
      }
      reportResizeIfNeeded(true);
    }
    refreshGpuPacketIfNeeded(vpChanged || propRevChanged);
    pollClothGpuIfNeeded(vpChanged);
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
        pollClothGpuIfNeeded(false);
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
    clothGpu?.dispose();
    if (gpuCanvas.parentNode === host) {
      host.removeChild(gpuCanvas);
    }
  });
}
