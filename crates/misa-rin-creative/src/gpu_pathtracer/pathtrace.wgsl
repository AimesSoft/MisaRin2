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
