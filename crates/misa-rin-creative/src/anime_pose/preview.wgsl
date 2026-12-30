struct Varyings {
    @builtin(position) clip:vec4f,
    @location(0) world:vec3f,
    @location(1) normal:vec3f,
    @location(2) head:vec4f,
    @location(3) uv:vec2f,
    @location(4) @interpolate(flat) tag:vec2f,
};
@vertex fn vs(@location(0) clip:vec4f, @location(1) pos:vec4f, @location(2) n:vec4f,
              @location(3) head:vec4f, @location(4) uv_tag:vec4f) -> Varyings {
    return Varyings(clip,pos.xyz,n.xyz,head,uv_tag.xy,uv_tag.zw);
}

struct Globals {
    camera_mode:vec4f,
    head_strength:vec4f,
    forward_edge:vec4f,
    pivot_light:vec4f,
    key_threshold:vec4f,
    key_sdf:vec4f,
    shadow_height:vec4f,
    rim:vec4f,
    rim2_dir:vec4f,
    rim2_color:vec4f,
    top_face:vec4f,
    bottom_body:vec4f,
    guides:vec4f,
    light_vp:mat4x4f,
    shadow:vec4f,
    notan_light:vec4f,
    notan_dark:vec4f,
}
@group(0) @binding(0) var<storage, read> g:Globals;
@group(0) @binding(1) var<storage, read> samples:array<f32>;
@group(0) @binding(2) var<storage, read> materials:array<vec4u>;
@group(0) @binding(3) var<storage, read> pixels:array<u32>;

fn fetch(i:u32) -> vec3f { return unpack4x8unorm(pixels[i]).rgb; }

fn texture_rgb(m:vec4u, uv:vec2f) -> vec3f {
    let sample_pos = fract(uv) * vec2f(m.yz-1u);
    let p = vec2u(sample_pos);
    let q = min(p+1u,m.yz-1u);
    let t = fract(sample_pos);
    let row0 = m.x + p.y*m.y;
    let row1 = m.x + q.y*m.y;
    return mix(mix(fetch(row0+p.x), fetch(row0+q.x),t.x),
               mix(fetch(row1+p.x), fetch(row1+q.x),t.x),t.y);
}

fn normalized(n:vec3f) -> vec3f {
    return n*inverseSqrt(max(dot(n,n),1e-20));
}

fn rgba(rgb:vec3f) -> vec4f {
    return vec4f(floor(clamp(rgb,vec3f(0.),vec3f(1.))*255.)/255.,1.);
}

// Mirror Scene3dShadowMap::sample_visibility_pcf_bilinear. Receiver
// bias is expressed in world texels. Border samples clamp independently.
fn shadow_visibility(world:vec3f,n:vec3f,ndl:f32) -> f32 {
    let dim = g.shadow.y;
    if dim == 0. {return 1.;}
    let slope=1.-clamp(ndl,0.,1.);
    let pos=world+n*(g.shadow.x*(1.35+1.85*slope))+g.key_threshold.xyz*(g.shadow.x*0.35);
    let clip=g.light_vp*vec4f(pos,1.);
    let uv=vec2f(0.5+clip.x*0.5,0.5-clip.y*0.5);
    if any(uv<vec2f(0.)) || any(uv>vec2f(1.)) || clip.z<0. || clip.z>1. {return 1.;}
    let z=clip.z-(0.0014+0.0028*slope);
    let center=uv*dim-0.5;
    let stride=u32(dim);
    var acc=0.;
    for(var y=-1;y<=1;y++) {
        for(var x=-1;x<=1;x++) {
            let pos2=clamp(center+vec2f(f32(x),f32(y))*1.25,vec2f(0.),vec2f(dim-1.));
            let a=vec2u(pos2);
            let b=min(a+1u,vec2u(stride-1u));
            let t=fract(pos2);
            let v=vec4f(samples[a.y*stride+a.x],samples[a.y*stride+b.x],
                        samples[b.y*stride+a.x],samples[b.y*stride+b.x]);
            let lit=select(vec4f(0.),vec4f(1.),v>=vec4f(z));
            let weight=select(0.25,0.5,y==0)*select(0.25,0.5,x==0);
            acc+=weight*mix(mix(lit.x,lit.y,t.x),mix(lit.z,lit.w,t.x),t.y);
        }
    }
    return acc;
}

@fragment fn fs(v:Varyings) -> @location(0) vec4f {
    if v.tag.x == -2. {
        return rgba(mix(g.top_face.rgb,g.bottom_body.rgb,floor(v.clip.y)/g.shadow_height.w));
    }
    if v.tag.x == -1. {return rgba(vec3f(0.15,0.13,0.17));}
    let m = materials[u32(v.tag.x)];
    var albedo = vec3f(0.965,0.945,0.933);
    if m.w != 0u { albedo = mix(albedo,texture_rgb(m,v.uv),0.88); }

    let f = v.head.xyz;
    let face = smoothstep(0.45,0.82,v.head.w)*smoothstep(0.05,0.38,f.z)
        *(1.-smoothstep(0.78,1.02,abs(f.x)))*(1.-smoothstep(0.88,1.12,abs(f.y)));
    let n = normalized(v.normal);
    let sphere = normalized(v.world-g.head_strength.xyz);
    let anime = normalized(mix(sphere,g.forward_edge.xyz,0.28));
    let ns = normalized(mix(n,anime,face*g.head_strength.w));
    let view = normalized(g.camera_mode.xyz-v.world);
    let ndl = dot(ns,g.key_threshold.xyz);
    let fresnel = pow(1.-clamp(dot(ns,view),0.,1.),3.4);
    let rim = g.rim.rgb*fresnel*smoothstep(-0.15,0.45,ndl)*g.rim.w;
    var rim2=vec3f(0.);
    if g.rim2_dir.w>0.001 {
        rim2 = g.rim2_color.rgb*fresnel*smoothstep(-0.15,0.45,dot(ns,g.rim2_dir.xyz))*g.rim2_dir.w;
    }
    var col:vec3f;
    if g.camera_mode.w == 0. {
        let u = clamp(f.x*0.55+0.5,0.,1.);
        let uv = vec2f(select(1.-u,u,g.pivot_light.w>0.),clamp(f.y*0.5+0.52,0.,1.));
        let size = g.key_sdf.w;
        var threshold = 0.5;
        if size>0. {
            let p = vec2u(uv*(size-1.));
            threshold = samples[p.y*u32(size)+p.x];
        }
        let face_lit = smoothstep(g.forward_edge.w-0.045,g.forward_edge.w+0.045,threshold);
        let body_lit = smoothstep(g.key_threshold.w-0.06,g.key_threshold.w+0.06,ndl);
        let dark = albedo*g.shadow_height.rgb*(0.90+0.16*(n.y*0.5+0.5));
        col = mix(dark, albedo*g.key_sdf.rgb, mix(body_lit,face_lit,face))
            + rim*(1.-face*0.52) + rim2*(1.-face*0.45);
    } else if g.camera_mode.w == 1. {
        let soft = smoothstep(-0.7,0.85,ndl)*0.14+0.86;
        let edge = pow(1.-clamp(dot(n,view),0.,1.),2.5);
        col = vec3f(0.95,0.955,0.97)*soft-vec3f(0.06,0.07,0.09)*edge;
    } else if g.camera_mode.w == 3. {
        let geom=dot(n,g.key_threshold.xyz);
        let lit=geom>=g.shadow.z && shadow_visibility(v.world,n,geom)>=0.5;
        col=select(g.notan_dark.rgb,g.notan_light.rgb,lit);
    } else {
        let term = smoothstep(0.32,0.68,ndl*0.5+0.5);
        let cool = albedo*mix(g.shadow_height.rgb,vec3f(0.55,0.58,0.68),0.4);
        let bounce = vec3f(0.10,0.09,0.11)*clamp(-n.y,0.,1.);
        col=mix(cool,albedo*g.key_sdf.rgb,term) + bounce + rim*0.45 + rim2*0.40;
    }
    if g.top_face.w>0. && face>0.04 {
        let lines=vec4f(1.)-smoothstep(vec4f(0.008,0.011,0.007,0.007),
                        vec4f(0.018,0.022,0.017,0.017),abs(vec4f(f.y)-g.guides));
        let pri = max(1.-smoothstep(0.011,0.022,abs(f.x)),lines.y);
        let sec = max(lines.x,max(lines.z,lines.w));
        col=mix(col,vec3f(0.28,0.55,0.85),sec*face*0.55);
        col=mix(col,vec3f(0.88,0.28,0.44),pri*face*0.82);
    }
    if g.bottom_body.w>0. && v.head.w<0.35 && v.tag.y==0. {
        let rx=abs(v.world.x-g.pivot_light.x);
        let torso=(1.-smoothstep(0.0035,0.007,rx))*smoothstep(0.15,0.55,abs(n.z));
        let dy=abs(vec3f(v.world.y-g.pivot_light.y)-vec3f(0.23,0.04,-0.12));
        let rings=(1.-smoothstep(0.003,0.006,min(dy.x,min(dy.y,dy.z))))*(1.-smoothstep(0.19,0.26,rx));
        col=mix(col,vec3f(0.24,0.50,0.78),max(torso*0.65,rings*0.42)*0.55);
    }
    if g.camera_mode.w==3. {return vec4f(col,1.);}
    return rgba(col);
}
