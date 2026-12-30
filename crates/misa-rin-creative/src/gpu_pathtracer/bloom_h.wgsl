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
