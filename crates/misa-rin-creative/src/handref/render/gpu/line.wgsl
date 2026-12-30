// Two fullscreen passes match the CPU ridge tensor and sub-pixel peak detector at 1x.
@group(0) @binding(3) var normals: texture_2d<f32>;
@group(0) @binding(4) var depths: texture_2d<f32>;
@group(0) @binding(5) var tones: texture_2d<f32>;
@group(0) @binding(6) var ridges: texture_2d<f32>;
@group(0) @binding(7) var ridge_filter: sampler;

@vertex fn fullscreen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(2.0 * corner - 1.0, 0.0, 1.0);
}
fn bounds(p: vec2i) -> vec2i {
    return clamp(p, vec2i(0), vec2i(textureDimensions(normals)) - vec2i(1));
}
fn same(a: f32, b: f32) -> bool { return abs(a - b) < 2.5/255.0; }
fn fabric(a: f32) -> bool { return a > 0.0 && a < 1.0 - 22.0/255.0; }

fn difference(p: vec2i, delta: vec2i, id: f32) -> vec4f {
    let a = textureLoad(normals, bounds(p + delta), 0);
    let b = textureLoad(normals, bounds(p - delta), 0);
    let continuous = same(a.a, id) && same(b.a, id);
    return vec4f(a.xyz - b.xyz, select(0.0,1.0,continuous));
}
@fragment fn ridge_field(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let p = vec2i(frag.xy);
    let id = textureLoad(normals, p, 0).a;
    if (!fabric(id)) { return vec4f(0.0); }
    let across = difference(p,vec2i(2,2),id);
    let along = difference(p,vec2i(2,-2),id);
    let side = difference(p,vec2i(2,0),id);
    let vertical = difference(p,vec2i(0,2),id);
    if (across.a * along.a * side.a * vertical.a == 0.0) { return vec4f(0.0); }
    let dx = (across.xyz + along.xyz) * 0.5 + side.xyz;
    let dy = (across.xyz - along.xyz) * 0.5 + vertical.xyz;
    let a = dot(dx,dx);
    let b = dot(dx,dy);
    let c = dot(dy,dy);
    let axis = vec2f(a-c, 2.0*b);
    let lambda = 0.5*(a+c+length(axis));
    return vec4f(axis * (0.5/max(lambda,1e-6)) + 0.5, sqrt(lambda)*0.5, 1.0);
}
fn ridge_line(p: vec2i, radius: f32) -> f32 {
    let r = textureLoad(ridges, p, 0);
    let q = r.b * 2.0;
    let axis = r.xy * 2.0 - 1.0;
    let prominence = length(axis);
    if (q*q <= scene.line.x || r.a < 0.99 || prominence < 0.2) { return 0.0; }
    let cos2 = clamp(axis.x / prominence, -1.0, 1.0);
    let offset = sqrt(2.0 * vec2f(1.0 + cos2, 1.0 - cos2)) * vec2f(1.0, select(1.0, -1.0, axis.y < 0.0));
    let size = vec2f(textureDimensions(ridges));
    let center = vec2f(p) + 0.5;
    let left = textureSampleLevel(ridges, ridge_filter, (center - offset)/size, 0.0);
    let right = textureSampleLevel(ridges, ridge_filter, (center + offset)/size, 0.0);
    if (min(left.a, right.a) < 0.5) { return 0.0; }
    let l = left.b / left.a;
    let h = right.b / right.a;
    let bend = 2.0*(q - l - h);
    if (bend <= 0.0) { return 0.0; }
    let stroke = saturate(radius + 0.5 - 2.0*abs(h-l)/bend);
    return stroke * smoothstep(scene.line.x, scene.line.y, q*q)
        * smoothstep(0.04, 0.2, bend/q) * smoothstep(0.2, 0.6, prominence);
}
fn view_position(p: vec2i) -> vec3f {
    let bytes = round(textureLoad(depths,p,0).rgb * 255.0);
    let depth = dot(bytes, vec3f(1,256,65536)) / 16777215.0;
    let z = scene.eye.w / max(1e-7, 1.0 - depth);
    let xy = vec2f(p) + 0.5 - vec2f(textureDimensions(normals))*0.5;
    return vec3f(xy * vec2f(1,-1) * scene.back.w * z, -z);
}
@fragment fn composite(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let p = vec2i(frag.xy);
    let center = textureLoad(normals,p,0);
    let covered = center.a > 0.0;
    let n = center.xyz * 2.0 - 1.0;
    let pos = view_position(p);
    let is_cloth = fabric(center.a);
    var strength = 0.0;
    if (is_cloth) { strength = ridge_line(p, scene.line.z * 0.35); }
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if (x == 0 && y == 0) { continue; }
            let dir = vec2i(x,y);
            let step = scene.line.z * select(1.0, 0.70710678, x*y != 0);
            let radius = vec2f(0.5,0.35) * step;
            for (var j = 0; j < 2; j++) {
                let d = vec2i(radius) + vec2i(j);
                let w = select(vec2f(1.0),fract(radius),j == 1);
                if (d.x > 0 && w.x > strength) {
                    let other = textureLoad(normals,bounds(p + dir*d.x),0).a;
                    if (covered != (other > 0.0)) { strength = w.x; }
                }
                if (!covered || d.y <= 0 || w.y <= strength) { continue; }
                let neighbor = bounds(p + dir*d.y);
                let other = textureLoad(normals,neighbor,0);
                if (other.a == 0.0) { continue; }
                if (!same(center.a, other.a)) {
                    strength = w.y;
                } else {
                    let delta = view_position(neighbor) - pos;
                    let gap = dot(n, delta) / (-pos.z * scene.back.w);
                    let occlusion = select(0.0, smoothstep(1.0,2.5,gap), delta.z > 0.0);
                    let dn = other.xyz * 2.0 - 1.0 - n;
                    let crease = select(smoothstep(scene.line.x,scene.line.y,dot(dn,dn)), 0.0, is_cloth);
                    strength = max(strength, w.y * max(occlusion, crease));
                }
            }
        }
    }
    let ink = vec3f(29,27,26) / 255.0;
    let shaded = covered && scene.settings.z > 0.5;
    if (scene.line.w > 0.5 && !shaded) { return vec4f(ink,strength); }
    var paper = linear(vec3f(244,241,234)/255.0);
    if (shaded) { paper = mix(paper,textureLoad(tones,p,0).rgb,0.85); }
    return vec4f(srgb(mix(paper,linear(ink),strength)),1.0);
}
