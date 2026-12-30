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
