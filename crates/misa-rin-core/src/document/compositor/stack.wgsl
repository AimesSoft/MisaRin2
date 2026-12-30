// The static buffer holds the cached background, then upper layers, then the
// packed clipping alpha of the background. The active patch is tightly packed.
struct Params {
    rect: vec4u, // first canvas index, canvas width, patch width, patch pixels
    view: vec4u, // canvas pixels, layer count, also write RGBA, unused
    layers: array<vec4u,2>, // one u32 per layer (opacity, clip, blend mode)
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage,read> stack: array<u32>;
@group(0) @binding(2) var<storage,read> source_pixels: array<u32>;
@group(0) @binding(3) var<storage,read_write> pixels: array<u32>;

fn rgb(v: u32) -> vec3u {
    return vec3u(v >> 16u, v >> 8u, v) & vec3u(255u);
}

fn argb(a: u32, c: vec3u) -> u32 {
    return (a << 24u) | (c.x << 16u) | (c.y << 8u) | c.z;
}

// For an opaque background these modes have denominator 255 or 255^2, so
// the exact rational result cannot be a rounding tie with the CPU f64 path.
fn blend(s: vec3u, d: vec3u, mode: u32) -> vec3u {
    let m = vec3u(255u);
    let full = vec3u(65025u);
    switch mode {
        case 1u: { return s*d; } // Multiply
        case 3u: { return min(s,d)*255u; }
        case 5u: { return (max(s+d,m)-m)*255u; }
        case 7u: { return max(s,d)*255u; }
        case 8u: { return full-(m-s)*(m-d); } // Screen
        case 10u: { return min(s+d,m)*255u; }
        case 12u, 14u: { // Overlay, HardLight
            let test = select(s, d, mode==12u);
            return select(full-2u*(m-s)*(m-d), 2u*s*d, test<vec3u(128u));
        }
        case 16u: { return (clamp(d+2u*s, m, 2u*m)-m)*255u; }
        case 17u: { return select(max(d,2u*s-m), min(d,2u*s), s<vec3u(128u))*255u; }
        case 19u: { return (max(d,s)-min(d,s))*255u; }
        case 20u: { return (s+d)*255u-2u*s*d; }
        case 21u: { return (max(d,s)-s)*255u; }
        default: { return s*255u; }
    }
}

fn over(dst: u32, src: u32, sa: u32, mode: u32) -> u32 {
    if sa == 0u { return dst; }
    let d = rgb(dst);
    let s = rgb(src);
    if mode != 0u {
        let x = blend(s,d,mode)*sa + d*((255u-sa)*255u);
        return argb(255u,(x+vec3u(32512u))/65025u);
    }
    let da = ((dst >> 24u)*(255u-sa) + 127u)/255u;
    let a = sa + da;
    return argb(a,(s*sa + d*da + vec3u(a >> 1u))/a);
}

@compute @workgroup_size(128)
fn compose(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x + gid.y * 65535u * 128u;
    if i >= p.rect.w { return; }
    let pos = p.rect.x + (i/p.rect.z) * p.rect.y + (i%p.rect.z);
    var dst = stack[pos];
    var clip = (stack[p.view.x*p.view.y + pos/4u] >> (8u*(pos%4u))) & 255u;
    for(var n=0u; n<p.view.y; n++) {
        let spec = p.layers[n/4u][n%4u];
        var src = source_pixels[i];
        if n!=0u { src = stack[n*p.view.x + pos]; }
        var a = ((src >> 24u)*(spec & 255u)+127u)/255u;
        if (spec & 256u)!=0u { a=(a*clip+127u)/255u; } else { clip=a; }
        dst=over(dst,src,a,spec >> 16u);
    }
    let a=dst >> 24u;
    let color=rgb(dst);
    pixels[i]=argb(a,(color*a+vec3u(127u))/255u);
    if p.view.z!=0u { pixels[p.rect.w+i]=argb(a,color.zyx); }
}
