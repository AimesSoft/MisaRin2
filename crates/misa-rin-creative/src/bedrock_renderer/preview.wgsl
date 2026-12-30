// Match the CPU's nearest texel, binary cutout and sRGB lookup tables.
struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) size: vec2f,
    @location(2) @interpolate(flat) light: vec4f,
    @location(3) @interpolate(flat) spec: vec4f,
};
@vertex fn vs(@location(0) clip: vec4f, @location(1) uv: vec4f,
              @location(2) light: vec4f, @location(3) spec: vec4f) -> Varyings {
    return Varyings(clip, uv.xy, uv.zw, light, spec);
}

@group(0) @binding(0) var<storage, read> skin: array<u32>;
@group(0) @binding(1) var<storage, read> linear: array<f32>;
@group(0) @binding(2) var<storage, read> srgb: array<u32>;

fn encode(c:f32) -> u32 {
    let i = u32(clamp(c,0.,1.) * f32(arrayLength(&srgb)*4u-1u) + 0.5);
    return (srgb[i/4u] >> ((i%4u)*8u)) & 255u;
}

@fragment fn fs(v:Varyings) -> @location(0) vec4f {
    var pixel = u32(v.light.w) | (u32(v.spec.w) << 16u);
    if all(v.size > vec2f(0.)) {
        let xy = vec2u(clamp(floor(v.uv), vec2f(0.), v.size - 1.));
        pixel = skin[xy.y * u32(v.size.x) + xy.x];
        if (pixel >> 24u) == 0u { discard; }
    }
    let alpha = pixel >> 24u;
    if alpha == 0u { return vec4f(0.); }
    let base = vec3f(linear[pixel & 255u],linear[(pixel >> 8u)&255u],linear[(pixel >> 16u)&255u]);
    let color = base*v.light.rgb + v.spec.rgb;
    return vec4f(vec4u(encode(color.r),encode(color.g),encode(color.b),alpha)) / 255.;
}
