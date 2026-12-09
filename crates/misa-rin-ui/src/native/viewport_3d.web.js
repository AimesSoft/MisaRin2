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
    activePointerId: null,
    lastClientX: 0,
    lastClientY: 0,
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
    } else if (state.dragging) {
      canvas.style.cursor = "grabbing";
    } else {
      canvas.style.cursor = "grab";
    }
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
    if (e.button !== 0) return;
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
    if (e.pointerId !== state.activePointerId) return;
    try {
      if (canvas.hasPointerCapture(e.pointerId)) {
        canvas.releasePointerCapture(e.pointerId);
      }
    } catch {
      // Ignore
    }
    state.dragging = false;
    state.activePointerId = null;
    updateCursor();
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
    canvas.removeEventListener("wheel", onWheel);
    canvas.removeEventListener("dblclick", onDblClick);
    webgpu?.dispose();
    if (gpuCanvas.parentNode === host) {
      host.removeChild(gpuCanvas);
    }
  });
}
