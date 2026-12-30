struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) shade: vec2f,
    @location(2) @interpolate(flat) material: u32,
};
@vertex fn vs(@location(0) clip: vec4f, @location(1) uv: vec4f,
              @location(2) mat: vec4f) -> Varyings {
    return Varyings(clip,uv.xy,uv.zw,u32(mat.x));
}
struct Material { info:vec4u, transform:vec4f };
@group(0) @binding(0) var<storage,read> materials:array<Material>;
@group(0) @binding(1) var<storage,read> atlas:array<u32>;

fn rgb(color:u32)->vec3u {
    return vec3u(color,color >> 8u,color >> 16u) & vec3u(255u);
}
@fragment fn fs(v:Varyings)->@location(0) vec4f {
    let mat = materials[v.material];
    let t=mat.transform;
    let base=rgb(mat.info.x);
    var color=vec3f(base);
    if mat.info.w == 0xffffffffu {
        let factor=1. - clamp(v.uv.y*t.x + t.y,0.,1.);
        color=floor(mix(color,vec3f(rgb(mat.info.y)),factor) + 0.5);
    } else if mat.info.w > 0u {
        let size = mat.info.zw;
        let uv = fract(v.uv*t.xy+t.zw);
        let xy = min(vec2u(uv*vec2f(size)), size-1u);
        let pixel = atlas[mat.info.y + (size.y-1u-xy.y)*size.x + xy.x];
        let a=pixel >> 24u;
        color = vec3f((rgb(pixel)*a + base*(255u-a)+127u)/255u);
    }
    return vec4f(floor(color*v.shade.x + v.shade.y*255.)/255.,1.);
}
