struct Args {
    a: vec4u,
    b: vec4u,
}
@group(0) @binding(0) var<uniform> args: Args;
@group(0) @binding(1) var<storage, read> src: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<u32>;
@group(0) @binding(3) var<storage, read> lut: array<u32>;

fn unpack(p: u32) -> vec4u {
    return (vec4u(p) >> vec4u(16, 8, 0, 24)) & vec4u(255);
}
fn pack(p: vec4u) -> u32 {
    return (p.w << 24u) | (p.x << 16u) | (p.y << 8u) | p.z;
}
fn blur_pixel(index: u32) -> vec4u {
    let p = unpack(src[index]);
    if args.b.y == 0u { return p; }
    return vec4u((p.xyz * p.w + vec3u(127)) / 255u, p.w);
}

@compute @workgroup_size(64)
fn box_blur(@builtin(global_invocation_id) id: vec3u) {
    let w = args.a.x;
    let h = args.a.y;
    let radius = args.a.z;
    let vertical = args.a.w != 0u;
    let count = select(w, h, vertical);
    if id.x >= select(h, w, vertical) { return; }
    let stride = select(1u, w, vertical);
    let base = select(id.x*w, id.x, vertical);
    let start = id.y * args.b.x;
    let end = min(start + args.b.x, count);
    let divisor = 2u * radius + 1u;
    var sum = vec4u(0);
    for (var k = 0u; k < divisor; k++) {
        let x = clamp(start+k, radius, count-1u+radius) - radius;
        sum += blur_pixel(base+x*stride);
    }
    for (var x = start; x < end; x++) {
        var out = (sum + vec4u(radius)) / divisor;
        if args.b.z != 0u {
            let rgb = (out.xyz*255u + vec3u(out.w/2u)) / max(out.w, 1u);
            out = vec4u(min(rgb, vec3u(255)), out.w);
        }
        dst[base+x*stride] = pack(out);
        sum -= blur_pixel(base + (max(x,radius)-radius)*stride);
        sum += blur_pixel(base + min(x+radius+1u,count-1u)*stride);
    }
}

fn ink(p:u32) -> u32 {
    if args.a.w == 0u || args.b.x == 0u { return p; }
    let c = unpack(p);
    let luma = (299u*c.x + 587u*c.y + 114u*c.z + 500u)/1000u;
    return (p & 0xffffffu) | ((255u-luma) << 24u);
}

@compute @workgroup_size(8,8)
fn morphology(@builtin(global_invocation_id) id: vec3u) {
    let w = args.a.x;
    let h = args.a.y;
    if id.x >= w || id.y >= h { return; }
    let idx = id.y*w+id.x;
    var cur = ink(src[idx]);
    var best = cur;
    let grow = args.a.z != 0u;
    if (cur >> 24u) != select(0u,255u,grow) {
        for (var y = max(id.y,1u)-1u; y <= min(id.y+1u,h-1u); y++) {
            for (var x = max(id.x,1u)-1u; x <= min(id.x+1u,w-1u); x++) {
                let p = ink(src[y*w+x]);
                let a = p >> 24u;
                let b = best >> 24u;
                if select(a < b, a > b, grow) { best = p; }
            }
        }
    }
    let opaque = args.a.w != 0u;
    if opaque && args.b.y != 0u { best |= 0xff000000u; }
    dst[idx] = select(best,0u,!opaque && (best >> 24u)==0u);
}

fn in_rect(p:vec2u)->bool {
    return all(p>=args.b.xy) && all(p<args.b.zw);
}

@compute @workgroup_size(8,8)
fn brightness(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=args.a.x || id.y>=args.a.y {return;}
    let i = id.y * args.a.x + id.x;
    let p = unpack(src[i]);
    dst[i] = select(src[i],pack(vec4u(lut[p.x],lut[p.y],lut[p.z],p.w)),p.w>0u && in_rect(id.xy));
}

@compute @workgroup_size(8,8)
fn hue(@builtin(global_invocation_id) id:vec3u) {
    let i = id.y * args.a.x + id.x;
    if id.x >= args.a.x || i >= arrayLength(&src) {return;}
    let p = unpack(src[i]);
    if p.w == 0u || !in_rect(id.xy) {
        dst[i]=src[i];
        return;
    }
    let rgb = vec3f(p.xyz)/255.0;
    let hi = max(max(rgb.x,rgb.y),rgb.z);
    let lo = min(min(rgb.x,rgb.y),rgb.z);
    let d = hi-lo;
    var h = 0.0;
    if d>0.0 {
        if hi==rgb.x {h=(rgb.y-rgb.z)/d;}
        else if hi==rgb.y {h=(rgb.z-rgb.x)/d+2.0;}
        else {h=(rgb.x-rgb.y)/d+4.0;}
        h *= 60.0;
        if h<0.0 { h+=360.0; }
    }
    h = (h + bitcast<f32>(args.a.y)) % 360.0;
    if h<0.0 { h+=360.0; }
    h = (h+360.0)%360.0;
    let sat = clamp(d/max(hi,1e-10)+bitcast<f32>(args.a.z),0.0,1.0);
    let val = clamp(hi+bitcast<f32>(args.a.w),0.0,1.0);
    let c = val*sat;
    let x = c*(1.0-abs((h/60.0)%2.0-1.0));
    var color = vec3f(c,0,x);
    if h<60.0 { color=vec3f(c,x,0); }
    else if h<120.0 { color=vec3f(x,c,0); }
    else if h<180.0 { color=vec3f(0,c,x); }
    else if h<240.0 { color=vec3f(0,x,c); }
    else if h<300.0 { color=vec3f(x,0,c); }
    color = (color+vec3f(val-c))*255.0;
    let tie = any(abs(fract(color)-vec3f(0.5)) < vec3f(0.002));
    dst[i]=select(pack(vec4u(vec3u(floor(color+vec3f(0.5))),p.w)),0u,tie);
}
