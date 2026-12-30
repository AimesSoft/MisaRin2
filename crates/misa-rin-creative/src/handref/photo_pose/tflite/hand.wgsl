// NHWC, one scalar per invocation. Keep F32 accumulators even for F16 source models.
struct Params {
    src: vec4u, // w h c activation
    dst: vec4u, // w h c op
    kernel: vec4u, // w h stride_x stride_y
    offset: vec4u, // pad_left pad_top depth_multiplier pad_channel
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> input: array<f32>;
@group(0) @binding(2) var<storage, read> weights: array<f32>;
@group(0) @binding(3) var<storage, read> bias: array<f32>;
@group(0) @binding(4) var<storage, read_write> output: array<f32>;

fn activate(x: f32) -> f32 {
    switch p.src.w {
        case 1u: { return max(x, 0.0); }
        case 2u: { return clamp(x, -1.0, 1.0); }
        case 3u: { return clamp(x, 0.0, 6.0); }
        default: { return x; }
    }
}

fn index(x: u32, y: u32, c: u32) -> u32 {
    return (y * p.src.x + x) * p.src.z + c;
}

fn bilinear(x: u32, y: u32, c: u32) -> f32 {
    let adj = select(vec2u(0u), vec2u(1u), (p.dst.xy > vec2u(1u)) & vec2<bool>(p.offset.x == 1u));
    let scale = vec2f(p.src.xy - adj) / vec2f(p.dst.xy - adj);
    let offset = select(0.0, 0.5, p.offset.y == 1u);
    let f = (vec2f(f32(x), f32(y)) + offset) * scale - offset;
    let limit = vec2f(p.src.xy - vec2u(1u));
    let lo = vec2u(clamp(floor(f), vec2f(0.0), limit));
    let hi = vec2u(clamp(ceil(f), vec2f(0.0), limit));
    let t = fract(f);
    let a = mix(input[index(lo.x, lo.y, c)], input[index(hi.x, lo.y, c)], t.x);
    let b = mix(input[index(lo.x, hi.y, c)], input[index(hi.x, hi.y, c)], t.x);
    return mix(a, b, t.y);
}

@compute @workgroup_size(128)
fn hand(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    let pixel = i / p.dst.z;
    let c = i % p.dst.z;
    let x = pixel % p.dst.x;
    let y = pixel / p.dst.x;
    if y >= p.dst.y { return; }
    let op = p.dst.w;
    switch op {
        case 0u: { output[i] = activate(input[i] + weights[i]); return; }
        case 54u: { output[i] = select(input[i] * weights[c], input[i], input[i] >= 0.0); return; }
        case 34u: {
            let at = vec3u(x,y,c) - p.offset.xyw;
            var value = 0.0;
            if all(at < p.src.xyz) { value = input[index(at.x,at.y,at.z)]; }
            output[i] = value;
            return;
        }
        case 23u: { output[i] = bilinear(x, y, c); return; }
        default: {}
    }
    let kw = p.kernel.x;
    let kh = p.kernel.y;
    let oc = p.dst.z;
    let ic = p.src.z;
    var sum = -3.402823466e+38;
    if op != 17u { sum = bias[c]; }
    if op == 3u && kw == 1u && kh == 1u {
        let start = index(x * p.kernel.z, y * p.kernel.w, 0u);
        for (var k = 0u; k < ic; k++) {
            sum += input[start + k] * weights[c * ic + k];
        }
    } else {
        for (var ky = 0u; ky < kh; ky++) {
            let iy = y * p.kernel.w + ky - p.offset.y;
            if iy >= p.src.y { continue; }
            for (var kx = 0u; kx < kw; kx++) {
                let ix = x * p.kernel.z + kx - p.offset.x;
                if ix >= p.src.x { continue; }
                let pos = ky * kw + kx;
                if op == 4u {
                    sum += input[index(ix, iy, c / p.offset.z)] * weights[pos * oc + c];
                } else if op == 17u {
                    sum = max(sum, input[index(ix, iy, c)]);
                } else {
                    let start = index(ix, iy, 0u);
                    let base = (c * kw * kh + pos) * ic;
                    for (var k = 0u; k < ic; k++) {
                        sum += input[start + k] * weights[base + k];
                    }
                }
            }
        }
    }
    output[i] = activate(sum);
}
