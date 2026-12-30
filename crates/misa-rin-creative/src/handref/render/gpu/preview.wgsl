// Rust writes vec4-aligned uniforms. World-space inputs share the CPU camera/light convention.
struct Scene {
    eye: vec4f, right: vec4f, up: vec4f, back: vec4f,
    key: vec4f, key_color: vec4f, rim: vec4f, rim_color: vec4f,
    sky: vec4f, ground: vec4f,
    shadow_center: vec4f, shadow_right: vec4f, shadow_up: vec4f,
    skin: vec4f, settings: vec4f, line: vec4f,
}
struct Material { finish: vec4f, coat: vec4f, sheen: vec4f, flags: vec4f }
@group(0) @binding(0) var<uniform> scene: Scene;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_filter: sampler_comparison;
@group(1) @binding(0) var<uniform> mat: Material;
@group(1) @binding(1) var seam_tex: texture_2d<f32>;
@group(1) @binding(2) var seam_filter: sampler;

fn light_space(world: vec3f) -> vec4f {
    let p = world - scene.shadow_center.xyz;
    let z = (scene.shadow_right.w - dot(p, scene.key.xyz)) * scene.shadow_up.w;
    return vec4f(dot(p, scene.shadow_right.xyz), dot(p, scene.shadow_up.xyz), z, 1.0);
}

@vertex fn shadow_vertex(@location(0) position: vec3f) -> @builtin(position) vec4f {
    return light_space(position);
}

fn visibility(world: vec3f, normal: vec3f) -> f32 {
    let slope = 1.0 - abs(dot(normal, scene.key.xyz));
    let bias = (0.0015 + 0.00045 * slope) * scene.shadow_center.w;
    let p = light_space(world + bias * normal);
    let uv = p.xy * vec2f(0.5, -0.5) + 0.5;
    let z = p.z - (0.0002 + 0.00015 * slope);
    // Nine hardware PCF taps approximate the 5x5 Gaussian at preview resolution.
    var sum = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y)));
            let delta = vec2f(f32(x), f32(y)) * 1.5 / vec2f(textureDimensions(shadow_map));
            sum += w * textureSampleCompareLevel(shadow_map, shadow_filter, uv + delta, z);
        }
    }
    return sum * 0.0625;
}

struct Varying {
    @builtin(position) position: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) color: vec3f,
    @location(3) uv: vec2f,
    @location(4) part: f32,
}
fn to_view(dir: vec3f) -> vec3f {
    return vec3f(dot(dir, scene.right.xyz), dot(dir, scene.up.xyz), dot(dir, scene.back.xyz));
}
@vertex fn vertex_main(@location(0) position: vec3f, @location(1) normal: vec3f,
                       @location(2) color: vec3f, @location(3) uv: vec2f, @location(4) part: f32) -> Varying {
    let v = to_view(position - scene.eye.xyz);
    let pos = vec4f(v.x * scene.right.w, v.y * scene.up.w, -v.z - scene.eye.w, -v.z);
    return Varying(pos, position, normalize(normal), linear(color), uv, part);
}
fn toon_grad(ndl: f32) -> f32 {
    if (scene.settings.w >= 3.0) {
        return select(select(55.0/255.0, 150.0/255.0, ndl >= -1.0/3.0), 1.0, ndl >= 1.0/3.0);
    }
    return select(70.0/255.0, 1.0, ndl >= 0.0);
}
fn toon(geom: vec3f, shadow: f32, color: vec3f) -> vec3f {
    let key = scene.key_color.xyz * shadow * toon_grad(dot(geom, scene.key.xyz));
    let rim = scene.rim_color.xyz * toon_grad(dot(geom, scene.rim.xyz));
    let sky = mix(scene.ground.xyz, scene.sky.xyz, geom.y * 0.5 + 0.5);
    let diffuse = linear(vec3f(231,226,216)/255.0) * select(color, vec3f(1.0), mat.flags.x > 0.5);
    return saturate((key + rim + sky) * diffuse * 0.318309886);
}
fn seam_height(uv: vec2f) -> f32 {
    let size = vec2f(textureDimensions(seam_tex));
    let st = (saturate(uv) * (size - 1.0) + 0.5) / size;
    return textureSampleLevel(seam_tex, seam_filter, st, 0.0).r;
}
struct Surface {
    @location(0) color: vec4f,
    @location(1) normal_id: vec4f,
    @location(2) packed_depth: vec4f,
}
@fragment fn shade(in: Varying, @builtin(front_facing) front: bool) -> Surface {
    let dx = dpdx(in.world);
    let dy = dpdy(in.world);
    let u = dpdx(in.uv);
    let v = dpdy(in.uv);
    if (!front && mat.flags.y < 0.5) { discard; }
    let geom = normalize(select(-in.normal, in.normal, front));
    var out: Surface;
    if (scene.settings.x == 2.0) {
        // GLSL ES cannot textureLoad a comparison depth texture. Store the same
        // 24-bit value in a color attachment for portable occlusion tests.
        let depth = u32(round(saturate(in.position.z) * 16777215.0));
        let bytes = vec3u(depth, depth >> 8u, depth >> 16u) & vec3u(255u);
        out.packed_depth = vec4f(vec3f(bytes)/255.0,1.0);
        out.normal_id = vec4f(to_view(geom) * 0.5 + 0.5, max(1.0/255.0, 1.0 - in.part * (4.0/255.0)));
        if (scene.settings.z > 0.5) {
            out.color = vec4f(toon(geom, visibility(in.world, geom), in.color), 1.0);
        }
        return out;
    }
    let shadow = visibility(in.world, geom);
    if (scene.settings.x == 1.0) {
        let bright = dot(geom, scene.key.xyz) >= scene.settings.y && shadow >= 0.5;
        let color = select(vec3f(111,105,100), vec3f(236,231,222), bright) / 255.0;
        out.color = vec4f(color, 1.0);
        return out;
    }
    var albedo = select(in.color, scene.skin.xyz, mat.flags.x > 0.5);
    var n = geom;
    if (mat.flags.z > 0.5) {
        let h = seam_height(in.uv);
        albedo *= h;
        let grad = mat.coat.w * (vec2f(seam_height(in.uv+u), seam_height(in.uv+v)) - h);
        let tx = normalize(dx);
        let ty = normalize(dy);
        let r1 = cross(ty, geom);
        let r2 = cross(geom, tx);
        let det = dot(tx, r1);
        if (abs(det) > 1e-6) {
            n = normalize(geom * abs(det) - sign(det) * (grad.x * r1 + grad.y * r2));
        }
    }
    out.color = vec4f(lit(albedo, n, geom, normalize(scene.eye.xyz - in.world), shadow), 1.0);
    return out;
}
