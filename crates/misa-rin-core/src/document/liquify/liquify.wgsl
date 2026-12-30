struct Brush {
    size: vec4u, // image width, height, affected width and height
    tile: vec4u, // snapshot origin and extent
}
@group(0) @binding(0) var<uniform> p: Brush;
@group(0) @binding(1) var<storage,read> src: array<u32>;
@group(0) @binding(2) var<storage,read_write> dst: array<u32>;
var<private> missing: bool;

fn index(point:vec2i) -> u32 {
    let at=vec2u(clamp(point,vec2i(0),vec2i(p.size.xy)-vec2i(1)))-p.tile.xy;
    if any(at>=p.tile.zw) {
        missing=true;
        return 0u;
    }
    return at.y*p.tile.z+at.x;
}
fn cubic(a:vec4f,b:vec4f,c:vec4f,d:vec4f,t:f32)->vec4f {
    let x=(c-a)+((a*2.0-b*5.0+c*4.0-d)+((b-c)*3.0+d-a)*t)*t;
    return clamp(b+x*(0.5*t),min(b,c),max(b,c));
}
fn color(at:vec2i)->vec4f {
    let v=vec4f((vec4u(src[index(at)])>>vec4u(16,8,0,24))&vec4u(255));
    return vec4f(v.xyz*v.w,v.w);
}
fn row(at:vec2i,t:f32)->vec4f {
    return cubic(color(at-vec2i(1,0)),color(at),color(at+vec2i(1,0)),color(at+vec2i(2,0)),t);
}
fn resample(point:vec2f)->u32 {
    let at=vec2i(point);
    let f=fract(point);
    if all(f==vec2f(0)) {return src[index(at)];}
    let c=cubic(row(at-vec2i(0,1),f.x),row(at,f.x),row(at+vec2i(0,1),f.x),row(at+vec2i(0,2),f.x),f.y);
    // Cubic interpolation can land on a quantization boundary. Re-evaluate
    // borderline values using the CPU sampler to avoid fused-operation drift.
    if c.w<0.48 {return 0u;}
    let rgba=vec4f(c.xyz/c.w,c.w);
    let tolerance=vec4f(vec3f(0.001+0.10/c.w),0.001);
    if any(abs(fract(rgba)-vec4f(0.5))<tolerance) {missing=true;}
    if c.w<0.5 {return 0u;}
    let u=vec4u(floor(rgba+vec4f(0.5)));
    return (min(u.w,255u)<<24u)|(min(u.x,255u)<<16u)|(min(u.y,255u)<<8u)|min(u.z,255u);
}

@compute @workgroup_size(8,8)
fn deform(@builtin(global_invocation_id) id:vec3u) {
    if any(id.xy>=p.size.zw) { return; }
    let i=id.y*p.size.z+id.x;
    let base=p.tile.z*p.tile.w+i*2u;
    if src[base]==0xffffffffu {dst[i]=0u;return;}
    let point=bitcast<vec2f>(vec2u(src[base],src[base+1u]));
    let pixel=resample(point);
    // A missing tile is never clamped to the edge of the uploaded patch.
    dst[i]=select(pixel,1u,missing);
}
