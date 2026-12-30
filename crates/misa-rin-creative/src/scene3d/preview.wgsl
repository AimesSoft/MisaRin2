struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) pos_u: vec4f,
    @location(1) normal_v: vec4f,
    @location(2) head: vec4f,
    @location(3) @interpolate(flat) tex: vec4f,
    @location(4) @interpolate(flat) base: vec4f,
}
@vertex fn vs(@location(0) clip: vec4f, @location(1) pos_u: vec4f,
              @location(2) normal_v: vec4f, @location(3) head: vec4f,
              @location(4) tex: vec4f, @location(5) base: vec4f) -> Varyings {
    return Varyings(clip, pos_u, normal_v, head, tex, base);
}

struct Globals {
    camera_mode: vec4f,
    head_strength: vec4f,
    forward_edge: vec4f,
    key_threshold: vec4f,
    key: vec4f,
    fill_dir: vec4f,
    fill: vec4f,
    shadow_ambient: vec4f,
    rim: vec4f,
    rim2_dir: vec4f,
    rim2_sdf: vec4f,
    tint: vec4f,
    glow: vec4f,
    outline: vec4f,
    paint_size_flags: vec4f,
}
@group(0) @binding(0) var<storage, read> g: Globals;
@group(0) @binding(1) var<storage, read> sdf: array<f32>;
@group(0) @binding(2) var<storage, read> pixels: array<u32>;
@group(0) @binding(3) var<storage, read> paint: array<u32>;

fn read_pixel(idx:u32, painted:bool) -> vec4f {
    if painted {
        let c=unpack4x8unorm(paint[idx]).bgra;
        return vec4f(c.rgb*c.a,c.a);
    }
    return unpack4x8unorm(pixels[idx]);
}

fn bilinear(start:u32, dim:vec2u, uv:vec2f, painted:bool) -> vec4f {
    let p=fract(uv)*vec2f(dim-1u);
    let a=vec2u(p);
    let b=min(a+1u,dim-1u);
    let t=fract(p);
    let r0=start+a.y*dim.x;
    let r1=start+b.y*dim.x;
    return mix(mix(read_pixel(r0+a.x,painted),read_pixel(r0+b.x,painted),t.x),
               mix(read_pixel(r1+a.x,painted),read_pixel(r1+b.x,painted),t.x),t.y);
}

fn normalized(n:vec3f) -> vec3f {
    return n*inverseSqrt(max(dot(n,n),1e-20));
}

@fragment fn fs(v:Varyings,@builtin(front_facing) front:bool) -> @location(0) vec4f {
    if v.tex.y==0. { return g.outline.bgra; }
    if g.tint.w==0. {return vec4f(0.);}
    let mode=g.camera_mode.w;
    let uv=vec2f(v.pos_u.w,v.normal_v.w);
    var color=vec3f(1.);
    if g.glow.w>0. && mode==1. {
        color=vec3f(0.96,0.965,0.975);
    } else if g.paint_size_flags.z>0. {
        let start=u32(v.tex.x)+(u32(v.tex.w)<<16u);
        color=clamp(bilinear(start,vec2u(v.tex.yz),uv,false).rgb*v.base.rgb,vec3f(0.),vec3f(1.));
    }
    color=floor(clamp(color*g.tint.xyz,vec3f(0.),vec3f(1.))*255.+0.5)/255.;
    if g.paint_size_flags.x>0. {
        let pm=bilinear(0u,vec2u(g.paint_size_flags.xy),uv,true);
        if pm.w>0.0001 {color=pm.rgb+color*(1.-pm.a);}
    }
    if g.glow.w==0. {return vec4f(color.bgr,g.tint.w);}
    let f=v.head.xyz;
    var face=0.;
    if g.paint_size_flags.w>0. && v.head.w>0.01 {
        face=smoothstep(0.45,0.82,v.head.w)*smoothstep(0.05,0.38,f.z)
            *(1.-smoothstep(0.78,1.02,abs(f.x)))*(1.-smoothstep(0.88,1.12,abs(f.y)));
    }
    let n=normalized(v.normal_v.xyz)*select(-1.,1.,front);
    var ns=n;
    if face>0.001 && g.head_strength.w>0.001 {
        let sphere=normalized(v.pos_u.xyz-g.head_strength.xyz);
        ns=normalized(mix(n,normalized(mix(sphere,g.forward_edge.xyz,0.28)),clamp(face*g.head_strength.w,0.,1.)));
    }
    let view=normalized(g.camera_mode.xyz-v.pos_u.xyz);
    let ndl=dot(ns,g.key_threshold.xyz);
    let fresnel=pow(1.-clamp(dot(ns,view),0.,1.),3.4);
    let rim=g.rim.rgb*fresnel*smoothstep(-0.15,0.45,ndl)*g.rim.w*g.key.w;
    let rim2=g.rim2_sdf.rgb*fresnel*smoothstep(-0.15,0.45,dot(ns,g.rim2_dir.xyz))*g.rim2_dir.w;
    let fill=g.fill.rgb*g.fill_dir.w;
    let ndl2=dot(ns,g.fill_dir.xyz);
    var mul:vec3f;
    var add:vec3f;
    if mode==0. {
        let threshold=g.key_threshold.w;
        var lit=smoothstep(threshold-0.06,threshold+0.06,ndl);
        if face>0.001 {
            let x=clamp(f.x*0.55+0.5,0.,1.);
            let face_uv=vec2f(select(1.-x,x,g.fill.w>0.),clamp(f.y*0.5+0.52,0.,1.));
            let size=g.rim2_sdf.w;
            var s=0.5;
            if size>0. {
                let p=vec2u(face_uv*(size-1.));
                s=sdf[p.y*u32(size)+p.x];
            }
            lit=mix(lit,smoothstep(g.forward_edge.w-0.045,g.forward_edge.w+0.045,s),face);
        }
        let dark=g.shadow_ambient.rgb*(0.90+0.16*(n.y*0.5+0.5));
        mul=mix(dark,g.key.rgb,lit*g.key.w)+fill*(smoothstep(threshold-0.08,threshold+0.14,ndl2)*0.45);
        add=rim*(1.-face*0.52)+rim2*(1.-face*0.45);
    } else if mode==1. {
        let soft=smoothstep(-0.7,0.85,select(-0.5,ndl,g.key.w>0.))*0.14+0.86;
        mul=vec3f(soft)+fill*(max(ndl2,0.)*0.15);
        add=-vec3f(0.06,0.07,0.09)*pow(1.-clamp(dot(n,view),0.,1.),2.5);
    } else if mode==2. {
        let cool=mix(g.shadow_ambient.rgb,vec3f(0.55,0.58,0.68),0.4);
        mul=mix(cool,g.key.rgb,smoothstep(0.32,0.68,ndl*0.5+0.5)*g.key.w)
            +fill*(smoothstep(0.28,0.72,ndl2*0.5+0.5)*0.42);
        add=vec3f(0.10,0.09,0.11)*clamp(-n.y,0.,1.)+rim*0.45+rim2*0.40;
    } else {
        let ambient=mix(g.shadow_ambient.rgb,vec3f(0.88,0.90,0.94),(n.y*0.5+0.5)*0.45)*(0.35+0.45*g.shadow_ambient.w);
        mul=ambient+g.key.rgb*(max(ndl,0.)*0.88*g.key.w)+fill*(max(dot(n,g.fill_dir.xyz),0.)*0.75);
        let spec=pow(max(0.,dot(n,normalized(g.key_threshold.xyz+view))),32.)*0.18;
        add=g.key.rgb*(spec*g.key.w)+rim*0.35+rim2*0.30;
    }
    return vec4f((color*max(mul,vec3f(0.))+add+g.glow.rgb).bgr,g.tint.w);
}
