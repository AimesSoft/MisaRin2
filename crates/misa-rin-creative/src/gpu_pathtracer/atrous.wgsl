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
