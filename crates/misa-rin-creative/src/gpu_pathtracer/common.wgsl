const PI: f32 = 3.14159265358979323846;
const TAU: f32 = 6.28318530717958647692;
const INDIRECT_RADIANCE_CLAMP: f32 = 6.0;
const GPU_BVH_LEAF_FLAG: u32 = 0x80000000u;
const GPU_BVH_INDEX_MASK: u32 = 0x7FFFFFFFu;
const SURFACE_TAG_SKY: u32 = 0u;
const SURFACE_TAG_MODEL: u32 = 1u;
const SURFACE_TAG_GROUND: u32 = 2u;
const GPU_GROUND_WATER_MIRROR: u32 = 0u;
const GPU_GROUND_WET_REFLECTIVE: u32 = 1u;
const GPU_GROUND_STUDIO_FLOOR: u32 = 2u;
const GPU_GROUND_MATTE_GROUND: u32 = 3u;
const GPU_GROUND_TRANSPARENT_SHADOW_CATCHER: u32 = 4u;
const GPU_SKY_STUDIO_SOFTBOX: u32 = 1u;

struct GpuBvhNode {
  bmin_x: f32,
  bmin_y: f32,
  bmin_z: f32,
  left_or_first: u32,
  bmax_x: f32,
  bmax_y: f32,
  bmax_z: f32,
  right_or_count: u32,
};

struct GpuTriangle {
  p0_u0: vec4<f32>,
  p1_v0: vec4<f32>,
  p2_u1: vec4<f32>,
  n_v1: vec4<f32>,
  e0_u2: vec4<f32>,
  e1_v2: vec4<f32>,
  flags_pad: vec4<u32>,
};

struct GpuAreaLight {
  dir_radius: vec4<f32>,
  rad_weight: vec4<f32>,
};

struct GpuPathTraceUniforms {
  u0: vec4<u32>,
  u1: vec4<u32>,
  cam_pos_fov: vec4<f32>,
  cam_right_dof: vec4<f32>,
  cam_up_focus: vec4<f32>,
  cam_fwd_ortho: vec4<f32>,
  counts: vec4<u32>,
  u_scale: f32,
  v_scale: f32,
  env_width: u32,
  env_height: u32,
  ground_y: f32,
  ground_material: u32,
  show_ground: u32,
  transparent_bg: u32,
  sky_mode: u32,
  atmosphere_density: f32,
  extent: f32,
  bevel_width: f32,
  mat_params: vec4<f32>,
  bloom_strength: f32,
  brightness: f32,
  contrast: f32,
  denoise_enabled: u32,
  misc: vec4<u32>,
  lights: array<GpuAreaLight, 3>,
};

struct AccumRad {
  diff_alpha: vec4<f32>,
  spec_shadow: vec4<f32>,
};

struct AccumGbuf {
  albedo_acnt: vec4<f32>,
  norm_depth: vec4<f32>,
  gbuf_meta: vec4<u32>,
};

struct DenoisePixel {
  diff_shadow: vec4<f32>,
  spec_alpha: vec4<f32>,
};

fn luma3(c: vec3<f32>) -> f32 {
  return c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722;
}

fn normalize_safe(v: vec3<f32>) -> vec3<f32> {
  let l2 = dot(v, v);
  if (l2 > 1e-12) {
    return v * inverseSqrt(l2);
  }
  return vec3<f32>(0.0, 1.0, 0.0);
}
