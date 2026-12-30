// Keep these transfer functions and Khronos PBR Neutral curve in sync with camera.rs.
fn linear(color: vec3f) -> vec3f {
    let c = clamp(color, vec3f(0.0), vec3f(1.0));
    let high = pow((c + vec3f(0.055)) / 1.055, vec3f(2.4));
    return select(high, c / 12.92, c <= vec3f(0.04045));
}

fn srgb(color: vec3f) -> vec3f {
    let c = clamp(color, vec3f(0.0), vec3f(1.0));
    let high = 1.055 * pow(c, vec3f(1.0 / 2.4)) - vec3f(0.055);
    return select(high, c * 12.92, c <= vec3f(0.0031308));
}

fn neutral_tone_mapping(color: vec3f) -> vec3f {
    let x = min(color.r, min(color.g, color.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    let c = color - vec3f(offset);
    let peak = max(c.r, max(c.g, c.b));
    if peak < 0.76 {
        return max(c, vec3f(0.0));
    }
    let new_peak = 1.0 - 0.24 * 0.24 / (peak + 0.24 - 0.76);
    let g = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return max(mix(c * (new_peak / peak), vec3f(new_peak), g), vec3f(0.0));
}

// Six-panel studio lighting, matching ROOM_SOFTBOXES in lighting_shadow.rs.
fn softbox(cosine: f32, blur: f32, variance: f32, radiance: vec3f) -> vec3f {
    let width = variance + blur;
    let weight = exp((clamp(cosine, -1.0, 1.0) - 1.0) / width) * (variance / width);
    return radiance * weight;
}

fn room_radiance(dir: vec3f, roughness: f32) -> vec3f {
    let blur = roughness * roughness * roughness * 0.95;
    var rad = mix(vec3f(0.15, 0.145, 0.14), vec3f(0.36, 0.37, 0.39), dir.y * 0.5 + 0.5);
    rad += softbox(dir.y, blur, 0.11, vec3f(8.2, 8.1, 7.95));
    rad += softbox(dot(dir, vec3f(-0.8804509, 0.3423976, 0.3277234)), blur, 0.085, vec3f(4.8, 4.6, 4.32));
    rad += softbox(dot(dir, vec3f(0.9035079, 0.3142636, 0.2909848)), blur, 0.085, vec3f(3.9, 4.1, 4.35));
    rad += softbox(dot(dir, vec3f(0.0, 0.2195285, 0.9756060)), blur, 0.12, vec3f(2.7, 2.75, 2.85));
    rad += softbox(dot(dir, vec3f(-0.1611646, 0.4029115, -0.9009753)), blur, 0.095, vec3f(3.3, 3.32, 3.4));
    return rad + softbox(-dir.y, blur, 0.72, vec3f(0.36, 0.34, 0.32));
}

fn env_brdf(f0: f32, f90: f32, roughness: f32, ndv: f32) -> f32 {
    let r = vec4f(-1.0, -0.0275, -0.572, 0.022) * roughness + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a004 = min(r.x * r.x, exp2(-9.28 * ndv)) * r.x + r.y;
    return f0 * max(-1.04 * a004 + r.z, 0.0) + f90 * max(1.04 * a004 + r.w, 0.0);
}

// Both GGX and Charlie/Neubelt include the light cosine, as in raster_shade.rs.
fn ggx(ndl: f32, ndv: f32, ndh: f32, vdh: f32, r: f32, f0: f32, f90: f32) -> f32 {
    if ndl <= 0.0 {
        return 0.0;
    }
    let a2 = r * r * r * r;
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    let d = a2 / max(3.14159265 * denom * denom, 1e-6);
    let k = (r + 1.0) * (r + 1.0) * 0.125;
    let gv = ndv / (ndv * (1.0 - k) + k);
    let gl = ndl / (ndl * (1.0 - k) + k);
    let x = 1.0 - vdh;
    let fresnel = f0 + (f90 - f0) * x * x * x * x * x;
    return d * gv * gl * fresnel / max(4.0 * ndv * ndl, 1e-5) * ndl;
}

fn charlie_direct(ndl: f32, ndv: f32, ndh: f32, roughness: f32) -> f32 {
    let inv_alpha = 1.0 / (roughness * roughness);
    let sin2h = max(1.0 - ndh * ndh, 1e-4);
    let d = (2.0 + inv_alpha) * pow(sin2h, inv_alpha * 0.5) * (0.5 / 3.14159265);
    let visibility = min(1.0 / max(4.0 * (ndl + ndv - ndl * ndv), 1e-4), 1.0);
    return min(d * visibility * ndl, 4.0);
}

fn charlie_ibl(r: f32, ndv: f32) -> f32 {
    let rim = pow(clamp(1.0 - ndv, 0.0, 1.0), 1.5 + 2.5 * (1.0 - r));
    return clamp(0.045 * r * r + (0.32 + 0.18 * r) * rim, 0.0, 0.55);
}

fn direct_light(
    dir: vec3f, radiance: vec3f, n: vec3f, geom: vec3f, view: vec3f,
    diffuse: vec3f, finish: vec4f, coat: vec2f, base_atten: f32,
) -> vec3f {
    if all(radiance <= vec3f(0.0)) {
        return vec3f(0.0);
    }
    let ndl = dot(n, dir);
    let ndv = max(dot(n, view), 1e-4);
    let sum_dir = dir + view;
    let h = sum_dir * inverseSqrt(max(dot(sum_dir, sum_dir), 1e-20));
    let ndh = max(dot(n, h), 0.0);
    let vdh = max(dot(view, h), 0.0);
    let diff_n = max(ndl, 0.0);
    var diffuse_light = diffuse * diff_n;
    var specular = vec3f(ggx(ndl, ndv, ndh, vdh, finish.x, 0.04 * finish.y, min(finish.y, 1.0)));
    if finish.z > 0.0 && ndl > 0.0 {
        specular += mat.sheen.xyz * (finish.z * charlie_direct(ndl, ndv, ndh, finish.w));
    }
    if mat.coat.z > 0.0 {
        let wrapped = max((ndl + 0.55) / 1.55, 0.0);
        let terminator = max(wrapped - diff_n, 0.0);
        let back_dir = normalize(dir + n * 0.4);
        let transmission = clamp(dot(view, -back_dir), 0.0, 1.0);
        let transmitted = transmission * transmission * transmission * transmission * 0.35;
        diffuse_light += diffuse * vec3f(1.0, 0.36, 0.24) * (terminator + transmitted);
    }
    var result = (diffuse_light + specular) * base_atten;
    if coat.x > 0.0 {
        let cc = ggx(dot(geom, dir), max(dot(geom, view), 1e-4), max(dot(geom, h), 0.0),
                     vdh, coat.y, 0.04, 1.0);
        result += vec3f(coat.x * cc);
    }
    return result * radiance;
}

// Input albedo is linear. The seam bump affects the base layer only.
fn lit(albedo: vec3f, n: vec3f, geom: vec3f, view: vec3f, shadow: f32) -> vec3f {
    let finish = vec4f(clamp(mat.finish.x, 0.0525, 1.0), max(mat.finish.yz, vec2f(0.0)),
                       clamp(mat.finish.w, 0.07, 1.0));
    let coat = clamp(mat.coat.xy, vec2f(0.0, 0.0525), vec2f(1.0));
    let diffuse = albedo / 3.14159265;
    let ndv = clamp(dot(n, view), 1e-4, 1.0);
    let cc_ndv = clamp(dot(geom, view), 1e-4, 1.0);
    let cc_fresnel = coat.x * env_brdf(0.04, 1.0, coat.y, cc_ndv);
    let base_atten = max(1.0 - cc_fresnel, 0.0);
    var color = direct_light(scene.key.xyz, scene.key_color.xyz * shadow, n, geom, view,
                             diffuse, finish, coat, base_atten);
    color += direct_light(scene.rim.xyz, scene.rim_color.xyz, n, geom, view,
                          diffuse, finish, coat, base_atten);

    let hemi = mix(scene.ground.xyz, scene.sky.xyz, n.y * 0.5 + 0.5);
    let environment = scene.sky.w;
    let irradiance = room_radiance(n, 1.0) * (3.14159265 * 0.58 * environment);
    let dfg = env_brdf(0.04 * finish.y, min(finish.y, 1.0), finish.x, ndv);
    var indirect_diffuse = diffuse * (hemi + irradiance) * max(1.0 - dfg, 0.0);
    let reflected = normalize(reflect(-view, n));
    var indirect_spec = room_radiance(reflected, finish.x) * (environment * dfg);
    if finish.z > 0.0 {
        let sheen_ibl = finish.z * charlie_ibl(finish.w, ndv);
        indirect_spec += (irradiance + hemi * 0.5) * mat.sheen.xyz * (sheen_ibl / 3.14159265);
        indirect_diffuse *= max(1.0 - sheen_ibl * 0.5, 0.0);
    }
    color += (indirect_diffuse + indirect_spec) * base_atten;
    if coat.x > 0.0 {
        let reflected_cc = normalize(reflect(-view, geom));
        color += room_radiance(reflected_cc, coat.y) * (environment * cc_fresnel);
    }
    return srgb(neutral_tone_mapping(color));
}
