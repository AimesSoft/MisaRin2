@group(0) @binding(0) var<uniform> p: vec4u;
@group(0) @binding(1) var<storage, read> src: array<u32>;
@group(0) @binding(2) var<storage, read> flags: array<u32>;
@group(0) @binding(3) var<storage, read> axes: array<vec4f>;
@group(0) @binding(4) var<storage, read_write> dst: array<u32>;

const OUTSIDE = 1u;
const RECHECK = 2u;

fn tap(pos:vec2i) -> vec2u {
    let xy=vec2u(pos);
    if any(xy>=p.xy) {return vec2u(0);}
    let i=xy.y*p.x+xy.x;
    return vec2u(src[i], (flags[i/16u] >> (i%16u*2u)) & 3u);
}
fn premul(v:u32) -> vec4f {
    let c = vec4f((vec4u(v)>>vec4u(0,8,16,24))&vec4u(255));
    return vec4f(c.xyz*c.w,c.w);
}
fn soft_pixel(colors:vec4u, weights:vec4f) -> u32 {
    let c=premul(colors.x)*weights.x+premul(colors.y)*weights.y
        + premul(colors.z)*weights.z+premul(colors.w)*weights.w;
    if c.w < 0.499 {return 0u;}
    let rgb=c.xyz/c.w;
    // Use the f64 reference at a quantization boundary. A tiny weight
    // error can be amplified by division through a nearly transparent alpha.
    if abs(fract(c.w)-0.5)<0.001 || any(abs(fract(rgb)-vec3f(0.5))<vec3f(0.001+0.06/c.w)) {
        return RECHECK;
    }
    let u=vec4u(floor(vec4f(rgb,c.w)+vec4f(0.5)));
    return u.x | (u.y<<8u) | (u.z<<16u) | (u.w<<24u);
}
fn hard_pixel(colors:vec4u, weights:vec4f) -> u32 {
    let c=select(colors,vec4u(0), colors<vec4u(0x1000000u));
    var w=weights;
    for(var i=1u;i<4u;i++) {
        for(var j=0u;j<i;j++) {
            if c[i]==c[j] {
                w[j]+=w[i];
                w[i]=0.0;
                break;
            }
        }
    }
    var best=0u;
    for(var i=1u;i<4u;i++){if w[i]>w[best]{best=i;}}
    for(var i=0u;i<4u;i++){if i!=best && w[best]-w[i]<0.000004{return RECHECK;}}
    return c[best];
}
fn project(point:vec2u)->u32 {
    let row=axes[p.z+point.y];
    let col=axes[point.x];
    let raw=row.zw+col.zw;
    let f=fract(raw);
    let at=vec2i(row.xy+col.xy+floor(raw));
    let size=vec2i(p.xy);
    if any(at<vec2i(-1)) || any(at>size) {return OUTSIDE;}
    let edge=min(f,vec2f(1)-f);
    if (raw.x!=0.0 && edge.x<0.000001) || (raw.y!=0.0 && edge.y<0.000001) {
        return RECHECK;
    }
    // The reference leaves the destination untouched at x == -1 or
    // y == -1. Sampling transparent taps there would erase existing ink.
    if (at.x==-1 && f.x==0.0) || (at.y==-1 && f.y==0.0) {return OUTSIDE;}
    if any(at>=size) {return OUTSIDE;}
    if p.w!=0u {
        if (any(at<vec2i(0)) || any(at==size-vec2i(1))) && any(abs(f-vec2f(0.5))<vec2f(0.000001)) {
            return RECHECK;
        }
        let near=at+vec2i(floor(f+vec2f(0.5)));
        if any(near<vec2i(0)) || any(near>=size) {return OUTSIDE;}
    }
    let a=tap(at);
    let b=tap(at+vec2i(1,0));
    let c=tap(at+vec2i(0,1));
    let d=tap(at+vec2i(1,1));
    let style=a.y|b.y|c.y|d.y;
    if style==2u {return RECHECK;}
    let colors=vec4u(a.x,b.x,c.x,d.x);
    if all(colors==vec4u(a.x)) {return select(a.x,RECHECK,a.x==OUTSIDE);}
    let weights=vec4f(1.-f.x,f.x,1.-f.x,f.x)*vec4f(1.-f.y,1.-f.y,f.y,f.y);
    if (style&1u)!=0u {return soft_pixel(colors,weights);}
    return hard_pixel(colors,weights);
}
@compute @workgroup_size(8,8)
fn surface(@builtin(global_invocation_id) id:vec3u) {
    let i=id.y*p.z+id.x;
    if id.x>=p.z || i>=arrayLength(&dst) { return; }
    dst[i]=project(id.xy);
}
