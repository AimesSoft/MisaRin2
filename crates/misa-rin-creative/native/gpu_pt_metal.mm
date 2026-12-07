// MisaRin2 macOS 原生 Metal Compute 路径追踪后端
// 零第三方依赖：仅使用系统内置 Metal.framework + Foundation.framework 与统一内存

#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

#include "gpu_pt_abi.h"

#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

// Objective-C++ (.mm) ARC 展开表依赖系统 libc++ 的 ___gxx_personality_v0；
// 声明 Mach-O LC_LINKER_OPTION 以便未显式设置 cc::Build::cpp(true) 时也能直接链接系统 libc++。
__asm__(".linker_option \"-lc++\"");

namespace {

constexpr float kPiF = 3.14159265358979323846f;
constexpr float kTauF = 6.28318530717958647692f;

static inline float clamp_f(float v, float lo, float hi) noexcept {
    return (v < lo) ? lo : ((v > hi) ? hi : v);
}

static inline uint32_t min_u32(uint32_t a, uint32_t b) noexcept {
    return (a < b) ? a : b;
}

static inline uint32_t max_u32(uint32_t a, uint32_t b) noexcept {
    return (a > b) ? a : b;
}

static inline size_t max_size(size_t a, size_t b) noexcept {
    return (a > b) ? a : b;
}

// 传递给 MSL 内核的轻量辅助参数（32 bytes = 2 x float4）
struct MetalExtraParams {
    float    horizon_color[3];
    uint32_t atrous_step;
    uint32_t bloom_mode; // 0=combine_hdr, 1=downsample_extract, 2=blur_h, 3=blur_v
    uint32_t bloom_w;
    uint32_t bloom_h;
    uint32_t use_bloom;
};

static_assert(sizeof(MetalExtraParams) == 32, "MetalExtraParams must be 32 bytes");

// 与 CPU HdrEnvMap::sample_dir 完全一致的球面双线性查询，用于在上传环境贴图时提取地平线色
static void sample_env_cpu(
    const float* env_rgba32f,
    uint32_t env_w,
    uint32_t env_h,
    float dx,
    float dy,
    float dz,
    float out_rgb[3]
) noexcept {
    if (!env_rgba32f || env_w == 0 || env_h == 0) {
        out_rgb[0] = out_rgb[1] = out_rgb[2] = 0.0f;
        return;
    }
    const float len = sqrtf(dx * dx + dy * dy + dz * dz);
    if (len <= 1e-8f) {
        out_rgb[0] = out_rgb[1] = out_rgb[2] = 0.0f;
        return;
    }
    dx /= len;
    dy /= len;
    dz /= len;

    const float phi = atan2f(dz, dx);
    float u = fmodf(phi / kTauF, 1.0f);
    if (u < 0.0f) {
        u += 1.0f;
    }
    const float cy = clamp_f(dy, -1.0f, 1.0f);
    const float v = clamp_f(acosf(cy) / kPiF, 0.0f, 1.0f);

    const float fx = u * static_cast<float>(env_w);
    const float fy = v * static_cast<float>(env_h > 1 ? env_h - 1 : 0);
    const uint32_t x0 = static_cast<uint32_t>(floorf(fx)) % env_w;
    const uint32_t x1 = (x0 + 1u) % env_w;
    const uint32_t y0 = min_u32(static_cast<uint32_t>(floorf(fy)), env_h - 1u);
    const uint32_t y1 = min_u32(y0 + 1u, env_h - 1u);
    const float tx = fx - floorf(fx);
    const float ty = fy - floorf(fy);

    const float* c00 = env_rgba32f + (static_cast<size_t>(y0) * env_w + x0) * 4u;
    const float* c10 = env_rgba32f + (static_cast<size_t>(y0) * env_w + x1) * 4u;
    const float* c01 = env_rgba32f + (static_cast<size_t>(y1) * env_w + x0) * 4u;
    const float* c11 = env_rgba32f + (static_cast<size_t>(y1) * env_w + x1) * 4u;

    for (int ch = 0; ch < 3; ++ch) {
        const float top = c00[ch] + (c10[ch] - c00[ch]) * tx;
        const float bot = c01[ch] + (c11[ch] - c01[ch]) * tx;
        out_rgb[ch] = top + (bot - top) * ty;
    }
}

static void compute_horizon_color_from_env(
    const float* env_rgba32f,
    uint32_t env_w,
    uint32_t env_h,
    float out_horizon[3]
) noexcept {
    float c0[3], c1[3], c2[3], c3[3];
    sample_env_cpu(env_rgba32f, env_w, env_h, 1.0f, 0.03f, 0.0f, c0);
    sample_env_cpu(env_rgba32f, env_w, env_h, -1.0f, 0.03f, 0.0f, c1);
    sample_env_cpu(env_rgba32f, env_w, env_h, 0.0f, 0.03f, 1.0f, c2);
    sample_env_cpu(env_rgba32f, env_w, env_h, 0.0f, 0.03f, -1.0f, c3);
    for (int ch = 0; ch < 3; ++ch) {
        out_horizon[ch] = (c0[ch] + c1[ch] + c2[ch] + c3[ch]) * 0.25f;
    }
}

// 内嵌完整 Metal Shading Language (MSL) Compute 路径追踪与电影级后处理管线
static const char* const kMetalPathTracerShaderSource = R"MSL(
#include <metal_stdlib>
using namespace metal;

constant float PI_F  = 3.14159265358979323846f;
constant float TAU_F = 6.28318530717958647692f;
constant float INDIRECT_RADIANCE_CLAMP = 6.0f;

constant uint GPU_BVH_LEAF_FLAG  = 0x80000000u;
constant uint GPU_BVH_INDEX_MASK = 0x7FFFFFFFu;

constant uint GPU_GROUND_WATER_MIRROR               = 0u;
constant uint GPU_GROUND_WET_REFLECTIVE             = 1u;
constant uint GPU_GROUND_STUDIO_FLOOR               = 2u;
constant uint GPU_GROUND_MATTE_GROUND               = 3u;
constant uint GPU_GROUND_TRANSPARENT_SHADOW_CATCHER = 4u;

constant uint GPU_SKY_STUDIO_SOFTBOX = 1u;

constant uint SURFACE_TAG_SKY    = 0u;
constant uint SURFACE_TAG_MODEL  = 1u;
constant uint SURFACE_TAG_GROUND = 2u;

struct GpuBvhNode {
    packed_float3 bmin;
    uint left_or_first;
    packed_float3 bmax;
    uint right_or_count;
};

struct GpuTriangle {
    packed_float3 p0;
    float u0;
    packed_float3 p1;
    float v0;
    packed_float3 p2;
    float u1;
    packed_float3 normal;
    float v1;
    packed_float3 e0;
    float u2;
    packed_float3 e1;
    float v2;
    uint edge_flags;
    uint pad0;
    uint pad1;
    uint pad2;
};

struct GpuAreaLight {
    packed_float3 dir;
    float angular_radius;
    packed_float3 radiance;
    float weight;
};

struct GpuPathTraceUniforms {
    uint width;
    uint height;
    uint sample_offset;
    uint batch_samples;

    uint total_samples;
    uint max_bounces;
    uint seed;
    uint reset_accum;

    packed_float3 cam_pos;
    float fov_tan_half;

    packed_float3 cam_right;
    float dof_radius;

    packed_float3 cam_up;
    float focus_dist;

    packed_float3 cam_forward;
    float ortho_scale;

    uint tri_count;
    uint bvh_count;
    uint skin_width;
    uint skin_height;

    float u_scale;
    float v_scale;
    uint env_width;
    uint env_height;

    float ground_y;
    uint ground_material;
    uint show_ground;
    uint transparent_bg;

    uint sky_mode;
    float atmosphere_density;
    float extent;
    float bevel_width;

    float surface_roughness;
    float surface_clearcoat;
    float surface_metallic;
    float edge_bevel;

    float bloom_strength;
    float brightness;
    float contrast;
    uint denoise_enabled;

    uint light_count;
    uint is_multi_view;
    uint view_index;
    uint pad_l0;

    GpuAreaLight lights[3];
};

struct MetalExtraParams {
    packed_float3 horizon_color;
    uint atrous_step;
    uint bloom_mode;
    uint bloom_w;
    uint bloom_h;
    uint use_bloom;
};

static_assert(sizeof(GpuBvhNode) == 32, "GpuBvhNode must be 32 bytes in MSL");
static_assert(sizeof(GpuTriangle) == 112, "GpuTriangle must be 112 bytes in MSL");
static_assert(sizeof(GpuAreaLight) == 32, "GpuAreaLight must be 32 bytes in MSL");
static_assert(sizeof(GpuPathTraceUniforms) == 304, "GpuPathTraceUniforms must be 304 bytes in MSL");
static_assert(sizeof(MetalExtraParams) == 32, "MetalExtraParams must be 32 bytes in MSL");

// ============================================================================
// PRNG 与数学工具（与 Rust bedrock_pathtracer.rs 100% 对齐）
// ============================================================================

inline uint pcg_hash(uint input) {
    uint state = input * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

inline uint rng_from_pixel(uint x, uint y, uint sample_idx, uint seed) {
    uint s = x * 1973593129u
           + y * 927700009u
           + sample_idx * 266991397u
           + seed * 747796405u;
    return pcg_hash(s);
}

inline uint rng_next_u32(thread uint& state) {
    state = state * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

inline float rng_next_f32(thread uint& state) {
    return float(rng_next_u32(state) >> 8u) * (1.0f / 16777216.0f);
}

inline float3 normalize_or_zero(float3 v) {
    float len_sq = dot(v, v);
    return (len_sq > 1e-12f) ? (v * rsqrt(len_sq)) : float3(0.0f);
}

inline float max_elem(float3 v) {
    return max(v.x, max(v.y, v.z));
}

inline float luminance(float3 c) {
    return c.x * 0.2126f + c.y * 0.7152f + c.z * 0.0722f;
}

inline float smoothstep_f(float edge0, float edge1, float x) {
    float t = clamp((x - edge0) / max(edge1 - edge0, 1e-6f), 0.0f, 1.0f);
    return t * t * (3.0f - 2.0f * t);
}

inline float3 clamp_radiance(float3 v, float max_luma) {
    if (!isfinite(v.x) || !isfinite(v.y) || !isfinite(v.z)) {
        return float3(0.0f);
    }
    v = max(v, float3(0.0f));
    float peak = max_elem(v);
    if (peak > max_luma && peak > 0.0f) {
        return v * (max_luma / peak);
    }
    return v;
}

inline void build_orthonormal_basis(float3 n, thread float3& t, thread float3& b) {
    float s = (n.z >= 0.0f) ? 1.0f : -1.0f;
    float a = -1.0f / (s + n.z);
    float bb = n.x * n.y * a;
    t = float3(1.0f + s * n.x * n.x * a, s * bb, -s * n.x);
    b = float3(bb, s + n.y * n.y * a, -n.y);
}

inline float3 sample_cosine_hemisphere(float3 n, float u1, float u2) {
    float r = sqrt(clamp(u1, 0.0f, 0.999999f));
    float phi = TAU_F * u2;
    float x = r * cos(phi);
    float y = r * sin(phi);
    float z = sqrt(max(1.0f - r * r, 0.0f));
    float3 t, b;
    build_orthonormal_basis(n, t, b);
    return normalize_or_zero(t * x + b * y + n * z);
}

inline float2 sample_concentric_disk(float u1, float u2) {
    float sx = 2.0f * u1 - 1.0f;
    float sy = 2.0f * u2 - 1.0f;
    if (sx == 0.0f && sy == 0.0f) {
        return float2(0.0f);
    }
    float r, theta;
    if (abs(sx) > abs(sy)) {
        r = sx;
        theta = (PI_F * 0.25f) * (sy / sx);
    } else {
        r = sy;
        theta = (PI_F * 0.5f) - (PI_F * 0.25f) * (sx / sy);
    }
    return float2(r * cos(theta), r * sin(theta));
}

inline float3 sample_cone_direction(float3 axis, float angular_radius, float u1, float u2) {
    if (angular_radius <= 1e-5f) {
        return axis;
    }
    float cos_max = cos(angular_radius);
    float cos_theta = 1.0f - u1 * (1.0f - cos_max);
    float sin_theta = sqrt(max(1.0f - cos_theta * cos_theta, 0.0f));
    float phi = TAU_F * u2;
    float3 t, b;
    build_orthonormal_basis(axis, t, b);
    return normalize_or_zero(t * (cos(phi) * sin_theta) + b * (sin(phi) * sin_theta) + axis * cos_theta);
}

inline float3 fresnel_schlick(float cos_theta, float3 f0) {
    float m = clamp(1.0f - clamp(cos_theta, 0.0f, 1.0f), 0.0f, 1.0f);
    float m2 = m * m;
    float m5 = m2 * m2 * m;
    return f0 + (float3(1.0f) - f0) * m5;
}

inline float fresnel_schlick_scalar(float cos_theta, float f0) {
    float m = clamp(1.0f - clamp(cos_theta, 0.0f, 1.0f), 0.0f, 1.0f);
    float m2 = m * m;
    return f0 + (1.0f - f0) * (m2 * m2 * m);
}

inline float ggx_d(float ndoth, float alpha) {
    float a2 = max(alpha * alpha, 1e-6f);
    float d = ndoth * ndoth * (a2 - 1.0f) + 1.0f;
    return a2 / max(PI_F * d * d, 1e-7f);
}

inline float smith_g1_ggx(float ndotx, float alpha) {
    float a2 = alpha * alpha;
    float ndotx2 = ndotx * ndotx;
    return 2.0f * ndotx / max(ndotx + sqrt(max(a2 + (1.0f - a2) * ndotx2, 1e-7f)), 1e-7f);
}

inline float smith_g_ggx(float ndotv, float ndotl, float alpha) {
    return smith_g1_ggx(ndotv, alpha) * smith_g1_ggx(ndotl, alpha);
}

inline float3 sample_ggx_half_vector(float3 n, float alpha, float u1, float u2) {
    float a2 = max(alpha * alpha, 1e-6f);
    float u = clamp(u1, 1e-6f, 0.999999f);
    float cos_theta = sqrt(max((1.0f - u) / (1.0f + (a2 - 1.0f) * u), 0.0f));
    float sin_theta = sqrt(max(1.0f - cos_theta * cos_theta, 0.0f));
    float phi = TAU_F * u2;
    float3 t, b;
    build_orthonormal_basis(n, t, b);
    return normalize_or_zero(t * (cos(phi) * sin_theta) + b * (sin(phi) * sin_theta) + n * cos_theta);
}

inline float srgb_to_linear_ch(float c) {
    return (c <= 0.04045f) ? (c / 12.92f) : pow((c + 0.055f) / 1.055f, 2.4f);
}

inline float3 srgb_u8_to_linear(uchar4 px) {
    return float3(
        srgb_to_linear_ch(float(px.r) * (1.0f / 255.0f)),
        srgb_to_linear_ch(float(px.g) * (1.0f / 255.0f)),
        srgb_to_linear_ch(float(px.b) * (1.0f / 255.0f))
    );
}

inline float linear_to_srgb_ch(float v) {
    float x = clamp(v, 0.0f, 1.0f);
    return (x <= 0.0031308f) ? (12.92f * x) : (1.055f * pow(x, 1.0f / 2.4f) - 0.055f);
}

inline float3 aces_filmic(float3 x) {
    const float a = 2.51f;
    const float b = 0.03f;
    const float c = 2.43f;
    const float d = 0.59f;
    const float e = 0.14f;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), float3(0.0f), float3(1.0f));
}

// ============================================================================
// HDR 全景环境贴图双线性查询 + 2D 程序化地面噪声
// ============================================================================

inline float3 sample_env_dir(
    float3 dir,
    device const float4* envBuf,
    uint env_w,
    uint env_h
) {
    if (env_w == 0u || env_h == 0u) {
        return float3(0.0f);
    }
    float3 d = normalize_or_zero(dir);
    float phi = (abs(d.x) + abs(d.z) > 1e-7f) ? atan2(d.z, d.x) : 0.0f;
    float u = phi / TAU_F;
    u = u - floor(u);
    float v = clamp(acos(clamp(d.y, -1.0f, 1.0f)) / PI_F, 0.0f, 1.0f);

    float fx = u * float(env_w);
    float fy = v * float(env_h > 1u ? env_h - 1u : 0u);
    uint x0 = uint(floor(fx)) % env_w;
    uint x1 = (x0 + 1u) % env_w;
    uint y0 = min(uint(floor(fy)), env_h - 1u);
    uint y1 = min(y0 + 1u, env_h - 1u);
    float tx = fx - floor(fx);
    float ty = fy - floor(fy);

    float3 c00 = envBuf[y0 * env_w + x0].xyz;
    float3 c10 = envBuf[y0 * env_w + x1].xyz;
    float3 c01 = envBuf[y1 * env_w + x0].xyz;
    float3 c11 = envBuf[y1 * env_w + x1].xyz;

    float3 top = mix(c00, c10, tx);
    float3 bot = mix(c01, c11, tx);
    return mix(top, bot, ty);
}

inline float hash21(int x, int y, uint seed) {
    uint h = (uint(x) * 374761393u)
           ^ (uint(y) * 668265263u)
           ^ (seed * 1597334677u);
    h = pcg_hash(h);
    return float(h >> 8u) * (1.0f / 16777216.0f);
}

inline float value_noise_2d(float x, float z, uint seed) {
    int ix = int(floor(x));
    int iz = int(floor(z));
    float fx = x - float(ix);
    float fz = z - float(iz);
    float ux = fx * fx * (3.0f - 2.0f * fx);
    float uz = fz * fz * (3.0f - 2.0f * fz);
    float n00 = hash21(ix, iz, seed);
    float n10 = hash21(ix + 1, iz, seed);
    float n01 = hash21(ix, iz + 1, seed);
    float n11 = hash21(ix + 1, iz + 1, seed);
    float nx0 = mix(n00, n10, ux);
    float nx1 = mix(n01, n11, ux);
    return mix(nx0, nx1, uz);
}

inline float fbm_2d(float x, float z, uint seed) {
    float sum = 0.0f;
    float amp = 0.55f;
    for (uint oct = 0u; oct < 4u; ++oct) {
        sum += amp * value_noise_2d(x, z, seed + oct * 1319u);
        float nx = x * 1.92f - z * 0.74f + 11.7f;
        float nz = x * 0.74f + z * 1.92f - 7.3f;
        x = nx;
        z = nz;
        amp *= 0.48f;
    }
    return sum;
}

// ============================================================================
// BVH 迭代遍历 + 严格最近邻 Alpha 测试 + 0.02 格微倒角法线
// ============================================================================

struct SurfaceHit {
    float t;
    float3 position;
    float3 geo_normal;
    float3 shading_normal;
    float3 albedo;
};

inline float3 safe_inv_dir(float3 d) {
    return float3(
        (abs(d.x) > 1e-12f) ? (1.0f / d.x) : ((d.x >= 0.0f) ? 1e12f : -1e12f),
        (abs(d.y) > 1e-12f) ? (1.0f / d.y) : ((d.y >= 0.0f) ? 1e12f : -1e12f),
        (abs(d.z) > 1e-12f) ? (1.0f / d.z) : ((d.z >= 0.0f) ? 1e12f : -1e12f)
    );
}

inline bool aabb_hit_dist(
    float3 bmin,
    float3 bmax,
    float3 origin,
    float3 inv_dir,
    float t_min,
    float t_max,
    thread float& out_enter
) {
    float3 t0 = (bmin - origin) * inv_dir;
    float3 t1 = (bmax - origin) * inv_dir;
    float3 tsmaller = min(t0, t1);
    float3 tbigger = max(t0, t1);
    float t_enter = max(t_min, max(tsmaller.x, max(tsmaller.y, tsmaller.z)));
    float t_exit = min(t_max, min(tbigger.x, min(tbigger.y, tbigger.z)));
    out_enter = t_enter;
    return t_enter <= t_exit;
}

inline uchar4 sample_skin_nearest_u8(
    float u,
    float v,
    device const uchar4* skinBuf,
    uint skin_w,
    uint skin_h,
    float u_scale,
    float v_scale
) {
    if (skin_w == 0u || skin_h == 0u) {
        return uchar4(200, 203, 209, 255);
    }
    int tu = clamp(int(floor(u * u_scale)), 0, int(skin_w) - 1);
    int tv = clamp(int(floor(v * v_scale)), 0, int(skin_h) - 1);
    return skinBuf[uint(tv) * skin_w + uint(tu)];
}

inline bool moller_trumbore(
    float3 origin,
    float3 dir,
    float3 p0,
    float3 e0,
    float3 e1,
    float t_min,
    float t_max,
    thread float& out_t,
    thread float& out_b1,
    thread float& out_b2
) {
    float3 pvec = cross(dir, e1);
    float det = dot(e0, pvec);
    if (abs(det) < 1e-8f) {
        return false;
    }
    float inv_det = 1.0f / det;
    float3 tvec = origin - p0;
    float b1 = dot(tvec, pvec) * inv_det;
    if (b1 < 0.0f || b1 > 1.0f) {
        return false;
    }
    float3 qvec = cross(tvec, e0);
    float b2 = dot(dir, qvec) * inv_det;
    if (b2 < 0.0f || (b1 + b2) > 1.0f) {
        return false;
    }
    float t = dot(e1, qvec) * inv_det;
    if (t > t_min && t < t_max) {
        out_t = t;
        out_b1 = b1;
        out_b2 = b2;
        return true;
    }
    return false;
}

inline float3 compute_bevel_shading_normal(
    GpuTriangle tri,
    float b1,
    float b2,
    float bevel_width,
    float edge_bevel
) {
    float3 n = float3(tri.normal);
    uint mask = tri.edge_flags & 7u;
    if (mask == 0u || edge_bevel <= 1e-4f || bevel_width <= 1e-5f) {
        return n;
    }
    float3 p0 = float3(tri.p0);
    float3 p1 = float3(tri.p1);
    float3 p2 = float3(tri.p2);
    float3 centroid = (p0 + p1 + p2) * (1.0f / 3.0f);

    float w[3] = { 1.0f - b1 - b2, b1, b2 };
    float3 ea_arr[3] = { p1, p2, p0 };
    float3 eb_arr[3] = { p2, p0, p1 };
    float3 opp_arr[3] = { p0, p1, p2 };

    float3 tilt = float3(0.0f);
    for (uint k = 0u; k < 3u; ++k) {
        if ((mask & (1u << k)) != 0u) {
            float3 ea = ea_arr[k];
            float3 eb = eb_arr[k];
            float3 opp = opp_arr[k];
            float3 ev = eb - ea;
            float elen = length(ev);
            if (elen > 1e-6f) {
                float h = length(cross(ev, opp - ea)) / elen;
                if (h > 1e-5f) {
                    float eff_w = min(bevel_width, h * 0.28f);
                    float dist = w[k] * h;
                    if (dist < eff_w) {
                        float3 out_dir = normalize_or_zero(cross(ev, n));
                        float3 mid = (ea + eb) * 0.5f;
                        if (dot(out_dir, mid - centroid) < 0.0f) {
                            out_dir = -out_dir;
                        }
                        float tt = 1.0f - dist / eff_w;
                        float smooth = tt * tt * (3.0f - 2.0f * tt);
                        tilt += out_dir * smooth;
                    }
                }
            }
        }
    }

    float tilt_sq = dot(tilt, tilt);
    if (tilt_sq <= 1e-8f) {
        return n;
    }
    float max_tilt = 0.325f * edge_bevel; // tan(18 deg) ~= 0.325
    float tilt_len = sqrt(tilt_sq);
    if (tilt_len > 1.0f) {
        tilt /= tilt_len;
    }
    return normalize_or_zero(n + tilt * max_tilt);
}

inline bool bvh_intersect(
    float3 origin,
    float3 dir,
    float t_min,
    float t_max,
    constant GpuPathTraceUniforms& u,
    device const GpuBvhNode* bvhBuf,
    device const GpuTriangle* triBuf,
    device const uchar4* skinBuf,
    thread SurfaceHit& out_hit
) {
    if (u.bvh_count == 0u || u.tri_count == 0u) {
        return false;
    }
    float3 inv_dir = safe_inv_dir(dir);
    float root_enter = 0.0f;
    if (!aabb_hit_dist(float3(bvhBuf[0].bmin), float3(bvhBuf[0].bmax), origin, inv_dir, t_min, t_max, root_enter)) {
        return false;
    }

    uint stack[64];
    int sp = 0;
    uint cur = 0u;

    float best_t = t_max;
    uint best_tri = 0xFFFFFFFFu;
    float best_b1 = 0.0f;
    float best_b2 = 0.0f;
    uchar4 best_px = uchar4(200, 203, 209, 255);

    while (true) {
        GpuBvhNode node = bvhBuf[cur];
        bool is_leaf = (node.right_or_count & GPU_BVH_LEAF_FLAG) != 0u;
        if (is_leaf) {
            uint first = node.left_or_first;
            uint count = node.right_or_count & GPU_BVH_INDEX_MASK;
            uint end_idx = min(first + count, u.tri_count);
            for (uint ti = first; ti < end_idx; ++ti) {
                GpuTriangle tri = triBuf[ti];
                float t, b1, b2;
                if (moller_trumbore(origin, dir, float3(tri.p0), float3(tri.e0), float3(tri.e1), t_min, best_t, t, b1, b2)) {
                    float w0 = 1.0f - b1 - b2;
                    float tu = w0 * tri.u0 + b1 * tri.u1 + b2 * tri.u2;
                    float tv = w0 * tri.v0 + b1 * tri.v1 + b2 * tri.v2;
                    uchar4 px = sample_skin_nearest_u8(tu, tv, skinBuf, u.skin_width, u.skin_height, u.u_scale, u.v_scale);
                    if (px.a < 128u) {
                        continue; // 穿透外层透明像素
                    }
                    best_t = t;
                    best_tri = ti;
                    best_b1 = b1;
                    best_b2 = b2;
                    best_px = px;
                }
            }
            if (sp == 0) {
                break;
            }
            cur = stack[--sp];
        } else {
            uint left_idx = node.left_or_first;
            uint right_idx = node.right_or_count & GPU_BVH_INDEX_MASK;
            float t_left = 0.0f;
            float t_right = 0.0f;
            bool hit_left = (left_idx < u.bvh_count) &&
                aabb_hit_dist(float3(bvhBuf[left_idx].bmin), float3(bvhBuf[left_idx].bmax), origin, inv_dir, t_min, best_t, t_left);
            bool hit_right = (right_idx < u.bvh_count) &&
                aabb_hit_dist(float3(bvhBuf[right_idx].bmin), float3(bvhBuf[right_idx].bmax), origin, inv_dir, t_min, best_t, t_right);

            if (hit_left && hit_right) {
                if (t_left <= t_right) {
                    if (sp < 64) {
                        stack[sp++] = right_idx;
                    }
                    cur = left_idx;
                } else {
                    if (sp < 64) {
                        stack[sp++] = left_idx;
                    }
                    cur = right_idx;
                }
            } else if (hit_left) {
                cur = left_idx;
            } else if (hit_right) {
                cur = right_idx;
            } else {
                if (sp == 0) {
                    break;
                }
                cur = stack[--sp];
            }
        }
    }

    if (best_tri == 0xFFFFFFFFu) {
        return false;
    }

    GpuTriangle hit_tri = triBuf[best_tri];
    float3 geo_n = float3(hit_tri.normal);
    float3 shade_n = compute_bevel_shading_normal(hit_tri, best_b1, best_b2, u.bevel_width, u.edge_bevel);
    if (dot(geo_n, dir) > 0.0f) {
        geo_n = -geo_n;
        shade_n = -shade_n;
    }
    if (dot(shade_n, geo_n) < 0.05f) {
        shade_n = geo_n;
    }

    out_hit.t = best_t;
    out_hit.position = origin + dir * best_t;
    out_hit.geo_normal = geo_n;
    out_hit.shading_normal = shade_n;
    out_hit.albedo = srgb_u8_to_linear(best_px);
    return true;
}

inline bool bvh_occluded(
    float3 origin,
    float3 dir,
    float t_min,
    float t_max,
    constant GpuPathTraceUniforms& u,
    device const GpuBvhNode* bvhBuf,
    device const GpuTriangle* triBuf,
    device const uchar4* skinBuf
) {
    if (u.bvh_count == 0u || u.tri_count == 0u) {
        return false;
    }
    float3 inv_dir = safe_inv_dir(dir);
    float root_enter = 0.0f;
    if (!aabb_hit_dist(float3(bvhBuf[0].bmin), float3(bvhBuf[0].bmax), origin, inv_dir, t_min, t_max, root_enter)) {
        return false;
    }

    uint stack[64];
    int sp = 0;
    uint cur = 0u;

    while (true) {
        GpuBvhNode node = bvhBuf[cur];
        bool is_leaf = (node.right_or_count & GPU_BVH_LEAF_FLAG) != 0u;
        if (is_leaf) {
            uint first = node.left_or_first;
            uint count = node.right_or_count & GPU_BVH_INDEX_MASK;
            uint end_idx = min(first + count, u.tri_count);
            for (uint ti = first; ti < end_idx; ++ti) {
                GpuTriangle tri = triBuf[ti];
                float t, b1, b2;
                if (moller_trumbore(origin, dir, float3(tri.p0), float3(tri.e0), float3(tri.e1), t_min, t_max, t, b1, b2)) {
                    float w0 = 1.0f - b1 - b2;
                    float tu = w0 * tri.u0 + b1 * tri.u1 + b2 * tri.u2;
                    float tv = w0 * tri.v0 + b1 * tri.v1 + b2 * tri.v2;
                    uchar4 px = sample_skin_nearest_u8(tu, tv, skinBuf, u.skin_width, u.skin_height, u.u_scale, u.v_scale);
                    if (px.a >= 128u) {
                        return true;
                    }
                }
            }
            if (sp == 0) {
                break;
            }
            cur = stack[--sp];
        } else {
            uint left_idx = node.left_or_first;
            uint right_idx = node.right_or_count & GPU_BVH_INDEX_MASK;
            float tl = 0.0f, tr = 0.0f;
            bool hl = (left_idx < u.bvh_count) &&
                aabb_hit_dist(float3(bvhBuf[left_idx].bmin), float3(bvhBuf[left_idx].bmax), origin, inv_dir, t_min, t_max, tl);
            bool hr = (right_idx < u.bvh_count) &&
                aabb_hit_dist(float3(bvhBuf[right_idx].bmin), float3(bvhBuf[right_idx].bmax), origin, inv_dir, t_min, t_max, tr);
            if (hl && hr) {
                if (sp < 64) {
                    stack[sp++] = right_idx;
                }
                cur = left_idx;
            } else if (hl) {
                cur = left_idx;
            } else if (hr) {
                cur = right_idx;
            } else {
                if (sp == 0) {
                    break;
                }
                cur = stack[--sp];
            }
        }
    }
    return false;
}

// ============================================================================
// 5 种物理地面材质评估（水镜 / 湿润水洼 / 影棚无影台 / 自然雾地 / 透明阴影）
// ============================================================================

struct GroundEval {
    float3 albedo;
    float3 normal;
    float roughness;
    float3 f0;
    float fog_blend;
    float3 fog_color;
};

inline GroundEval evaluate_ground_material(
    float3 hit_pos,
    constant GpuPathTraceUniforms& u,
    float3 horizon_color
) {
    float inv_ext = 1.0f / max(u.extent, 1.0f);
    float px = hit_pos.x * inv_ext;
    float pz = hit_pos.z * inv_ext;
    float radial = sqrt(px * px + pz * pz);
    float atmo = u.atmosphere_density;

    GroundEval g;
    if (u.ground_material == GPU_GROUND_WATER_MIRROR) {
        float wave_atten = 1.0f / (1.0f + radial * 0.14f);
        float near_calm = smoothstep_f(0.15f, 2.2f, radial) * 0.55f + 0.45f;
        float amp = 0.014f * wave_atten * near_calm;
        float dx = cos(px * 7.5f + pz * 2.1f) * 0.45f
                 + cos(px * 15.2f - pz * 9.8f) * 0.30f
                 + sin(px * 27.0f + pz * 19.0f) * 0.15f
                 + (value_noise_2d(px * 6.0f + 0.05f, pz * 6.0f, u.seed)
                    - value_noise_2d(px * 6.0f - 0.05f, pz * 6.0f, u.seed)) * 1.4f;
        float dz = cos(pz * 8.3f - px * 2.9f) * 0.45f
                 + sin(pz * 14.1f + px * 11.2f) * 0.30f
                 + cos(pz * 25.0f - px * 17.5f) * 0.15f
                 + (value_noise_2d(px * 6.0f, pz * 6.0f + 0.05f, u.seed)
                    - value_noise_2d(px * 6.0f, pz * 6.0f - 0.05f, u.seed)) * 1.4f;
        g.albedo = float3(0.016f, 0.032f, 0.048f);
        g.normal = normalize(float3(-dx * amp, 1.0f, -dz * amp));
        g.roughness = 0.025f;
        g.f0 = float3(0.02f);
        g.fog_blend = clamp(1.0f - exp(-radial * (0.015f + atmo * 0.055f)), 0.0f, 0.96f);
        g.fog_color = horizon_color;
    } else if (u.ground_material == GPU_GROUND_WET_REFLECTIVE) {
        float puddle_n = fbm_2d(px * 1.15f, pz * 1.15f, u.seed + 313u);
        float puddle = smoothstep_f(0.45f, 0.62f, puddle_n);
        float micro = fbm_2d(px * 8.5f, pz * 8.5f, u.seed + 773u);
        const float eps = 0.04f;
        float gx = fbm_2d((px + eps) * 8.5f, pz * 8.5f, u.seed + 773u) - micro;
        float gz = fbm_2d(px * 8.5f, (pz + eps) * 8.5f, u.seed + 773u) - micro;
        float bump_amp = (1.0f - puddle) * 0.28f + puddle * 0.015f;
        float3 slate_base = float3(0.068f, 0.072f, 0.082f) * (0.82f + 0.35f * micro);
        g.albedo = slate_base * (1.0f - puddle * 0.52f);
        g.normal = normalize(float3(-gx * bump_amp, 1.0f, -gz * bump_amp));
        g.roughness = 0.28f * (1.0f - puddle) + 0.03f * puddle;
        g.f0 = float3(0.035f + 0.01f * puddle);
        g.fog_blend = clamp(1.0f - exp(-radial * (0.022f + atmo * 0.068f)), 0.0f, 0.98f);
        g.fog_color = horizon_color;
    } else if (u.ground_material == GPU_GROUND_STUDIO_FLOOR) {
        g.albedo = (u.sky_mode == GPU_SKY_STUDIO_SOFTBOX)
            ? float3(0.055f, 0.060f, 0.070f)
            : float3(0.13f, 0.135f, 0.145f);
        g.normal = float3(0.0f, 1.0f, 0.0f);
        g.roughness = 0.14f;
        g.f0 = float3(0.04f);
        g.fog_blend = smoothstep_f(2.2f, 16.0f, radial);
        g.fog_color = horizon_color;
    } else if (u.ground_material == GPU_GROUND_MATTE_GROUND) {
        float grain = fbm_2d(px * 3.2f, pz * 3.2f, u.seed + 557u);
        g.albedo = float3(0.21f, 0.23f, 0.20f) * (0.86f + 0.26f * grain);
        g.normal = float3(0.0f, 1.0f, 0.0f);
        g.roughness = 0.85f;
        g.f0 = float3(0.025f);
        g.fog_blend = clamp(1.0f - exp(-radial * (0.035f + atmo * 0.085f)), 0.0f, 0.99f);
        g.fog_color = horizon_color;
    } else {
        g.albedo = float3(0.92f);
        g.normal = float3(0.0f, 1.0f, 0.0f);
        g.roughness = 0.9f;
        g.f0 = float3(0.02f);
        g.fog_blend = 0.0f;
        g.fog_color = float3(0.0f);
    }
    return g;
}

// ============================================================================
// NEE 直接光采样与多反弹路径追踪核心
// ============================================================================

inline void eval_model_nee(
    SurfaceHit hit,
    float3 wo,
    constant GpuPathTraceUniforms& u,
    device const GpuBvhNode* bvhBuf,
    device const GpuTriangle* triBuf,
    device const uchar4* skinBuf,
    float ray_eps,
    thread uint& rng,
    thread float3& out_diff_irrad,
    thread float3& out_spec_rad
) {
    float3 n = hit.shading_normal;
    float ndotv = max(dot(n, wo), 1e-4f);
    float roughness = u.surface_roughness;
    float metallic = u.surface_metallic;
    float clearcoat = u.surface_clearcoat;
    float alpha = max(roughness * roughness, 0.0025f);
    const float coat_alpha = 0.08f * 0.08f;
    float3 f0 = hit.albedo * metallic + float3(0.04f) * (1.0f - metallic);

    float3 diff_irrad = float3(0.0f);
    float3 spec_rad = float3(0.0f);
    float3 shadow_origin = hit.position + hit.geo_normal * ray_eps;

    uint lcnt = min(u.light_count, 3u);
    for (uint li_idx = 0u; li_idx < lcnt; ++li_idx) {
        GpuAreaLight light = u.lights[li_idx];
        float3 wi = sample_cone_direction(float3(light.dir), light.angular_radius, rng_next_f32(rng), rng_next_f32(rng));
        float ndotl = dot(n, wi);
        if (ndotl <= 1e-4f || dot(hit.geo_normal, wi) <= 0.0f) {
            continue;
        }
        if (bvh_occluded(shadow_origin, wi, ray_eps, 1e6f, u, bvhBuf, triBuf, skinBuf)) {
            continue;
        }

        float3 h = normalize_or_zero(wo + wi);
        float ndoth = max(dot(n, h), 0.0f);
        float vdoth = max(dot(wo, h), 0.0f);

        float3 f = fresnel_schlick(vdoth, f0);
        float d = ggx_d(ndoth, alpha);
        float g = smith_g_ggx(ndotv, ndotl, alpha);
        float3 spec_brdf = f * (d * g / max(4.0f * ndotv * ndotl, 1e-5f));

        float3 coat_spec = float3(0.0f);
        float coat_atten = 1.0f;
        if (clearcoat > 0.001f) {
            float fc = fresnel_schlick_scalar(vdoth, 0.04f) * clearcoat;
            float dc = ggx_d(ndoth, coat_alpha);
            float gc = smith_g_ggx(ndotv, ndotl, coat_alpha);
            coat_spec = float3(fc * dc * gc / max(4.0f * ndotv * ndotl, 1e-5f));
            coat_atten = 1.0f - fc * 0.5f;
        }

        float3 kd = (float3(1.0f) - f) * (1.0f - metallic) * coat_atten;
        float3 li = float3(light.radiance) * ndotl;
        diff_irrad += kd * (li * (1.0f / PI_F));
        spec_rad += (spec_brdf * coat_atten + coat_spec) * li;
    }

    out_diff_irrad = diff_irrad;
    out_spec_rad = spec_rad;
}

inline void eval_ground_nee(
    float3 hit_pos,
    GroundEval g,
    float3 wo,
    constant GpuPathTraceUniforms& u,
    device const GpuBvhNode* bvhBuf,
    device const GpuTriangle* triBuf,
    device const uchar4* skinBuf,
    float ray_eps,
    thread uint& rng,
    thread float3& out_diff_rad,
    thread float3& out_spec_rad
) {
    float3 n = g.normal;
    float ndotv = max(dot(n, wo), 1e-4f);
    float alpha = max(g.roughness * g.roughness, 0.0006f);
    float3 shadow_origin = hit_pos + float3(0.0f, ray_eps, 0.0f);

    float3 diff_rad = float3(0.0f);
    float3 spec_rad = float3(0.0f);

    uint lcnt = min(u.light_count, 3u);
    for (uint li_idx = 0u; li_idx < lcnt; ++li_idx) {
        GpuAreaLight light = u.lights[li_idx];
        float3 wi = sample_cone_direction(float3(light.dir), light.angular_radius, rng_next_f32(rng), rng_next_f32(rng));
        float ndotl = dot(n, wi);
        if (ndotl <= 1e-4f || wi.y <= 0.0f) {
            continue;
        }
        if (bvh_occluded(shadow_origin, wi, ray_eps, 1e6f, u, bvhBuf, triBuf, skinBuf)) {
            continue;
        }

        float3 h = normalize_or_zero(wo + wi);
        float ndoth = max(dot(n, h), 0.0f);
        float vdoth = max(dot(wo, h), 0.0f);
        float3 f = fresnel_schlick(vdoth, g.f0);
        float d = ggx_d(ndoth, alpha);
        float gt = smith_g_ggx(ndotv, ndotl, alpha);
        float3 spec_brdf = f * (d * gt / max(4.0f * ndotv * ndotl, 1e-5f));
        float3 kd = float3(1.0f) - f;
        float3 li = float3(light.radiance) * ndotl;
        diff_rad += g.albedo * kd * (li * (1.0f / PI_F));
        spec_rad += clamp_radiance(spec_brdf * li, 18.0f);
    }

    out_diff_rad = diff_rad;
    out_spec_rad = spec_rad;
}

inline float3 trace_indirect_radiance(
    float3 ray_origin,
    float3 ray_dir,
    constant GpuPathTraceUniforms& u,
    float3 horizon_color,
    device const GpuBvhNode* bvhBuf,
    device const GpuTriangle* triBuf,
    device const uchar4* skinBuf,
    device const float4* envBuf,
    float ray_eps,
    thread uint& rng
) {
    float3 throughput = float3(1.0f);
    float3 radiance = float3(0.0f);
    uint remaining_bounces = max((u.max_bounces > 1u) ? (u.max_bounces - 1u) : 1u, 1u);
    remaining_bounces = min(remaining_bounces, 8u);

    for (uint bounce = 0u; bounce < remaining_bounces; ++bounce) {
        SurfaceHit model_hit;
        bool has_model = bvh_intersect(ray_origin, ray_dir, ray_eps, 1e6f, u, bvhBuf, triBuf, skinBuf, model_hit);
        float max_t = has_model ? model_hit.t : 1e6f;

        bool has_ground = false;
        float ground_t = 0.0f;
        if (u.show_ground != 0u
            && u.ground_material != GPU_GROUND_TRANSPARENT_SHADOW_CATCHER
            && ray_dir.y < -1e-5f) {
            float t = (u.ground_y - ray_origin.y) / ray_dir.y;
            if (t > ray_eps && t < max_t) {
                has_ground = true;
                ground_t = t;
            }
        }

        if (has_ground) {
            float3 hit_pos = ray_origin + ray_dir * ground_t;
            GroundEval g = evaluate_ground_material(hit_pos, u, horizon_color);
            float3 wo = -ray_dir;
            float3 gd, gs;
            eval_ground_nee(hit_pos, g, wo, u, bvhBuf, triBuf, skinBuf, ray_eps, rng, gd, gs);
            float3 direct = (gd + gs) * (1.0f - g.fog_blend) + g.fog_color * g.fog_blend;
            radiance += throughput * clamp_radiance(direct, INDIRECT_RADIANCE_CLAMP);

            if (bounce + 1u >= remaining_bounces) {
                break;
            }
            float3 f_avg = fresnel_schlick(max(dot(g.normal, wo), 0.0f), g.f0);
            float p_spec = clamp(max_elem(f_avg), 0.1f, 0.92f);
            if (rng_next_f32(rng) < p_spec) {
                float alpha = max(g.roughness * g.roughness, 0.0006f);
                float3 h = sample_ggx_half_vector(g.normal, alpha, rng_next_f32(rng), rng_next_f32(rng));
                float3 wi = reflect(-wo, h);
                if (wi.y <= 0.001f) {
                    break;
                }
                float vdoth = max(dot(wo, h), 1e-4f);
                float3 f = fresnel_schlick(vdoth, g.f0);
                throughput *= (f / p_spec) * (1.0f - g.fog_blend);
                ray_origin = hit_pos + float3(0.0f, ray_eps, 0.0f);
                ray_dir = wi;
            } else {
                float3 wi = sample_cosine_hemisphere(g.normal, rng_next_f32(rng), rng_next_f32(rng));
                throughput *= (g.albedo * (float3(1.0f) - f_avg) / (1.0f - p_spec)) * (1.0f - g.fog_blend);
                ray_origin = hit_pos + float3(0.0f, ray_eps, 0.0f);
                ray_dir = wi;
            }
        } else if (has_model) {
            float3 wo = -ray_dir;
            float3 diff_irrad, spec_rad;
            eval_model_nee(model_hit, wo, u, bvhBuf, triBuf, skinBuf, ray_eps, rng, diff_irrad, spec_rad);
            float3 direct = diff_irrad * model_hit.albedo + spec_rad;
            radiance += throughput * clamp_radiance(direct, INDIRECT_RADIANCE_CLAMP);

            if (bounce + 1u >= remaining_bounces) {
                break;
            }
            float max_tp = max_elem(throughput);
            if (max_tp < 0.02f) {
                break;
            }
            float rr = clamp(max_tp, 0.15f, 0.95f);
            if (bounce >= 1u) {
                if (rng_next_f32(rng) > rr) {
                    break;
                }
                throughput /= rr;
            }

            float3 n = model_hit.shading_normal;
            float metallic = u.surface_metallic;
            float clearcoat = u.surface_clearcoat;
            float3 f0 = model_hit.albedo * metallic + float3(0.04f) * (1.0f - metallic);
            float3 f_est = fresnel_schlick(max(dot(n, wo), 0.0f), f0);
            float p_spec = clamp(max_elem(f_est) + clearcoat * 0.25f, 0.1f, 0.9f);
            if (rng_next_f32(rng) < p_spec) {
                float alpha = max(u.surface_roughness * u.surface_roughness, 0.0025f);
                float3 h = sample_ggx_half_vector(n, alpha, rng_next_f32(rng), rng_next_f32(rng));
                float3 wi = reflect(-wo, h);
                float gn_dot = dot(wi, model_hit.geo_normal);
                if (gn_dot <= 0.002f) {
                    wi = normalize_or_zero(wi - model_hit.geo_normal * (gn_dot - 0.02f));
                }
                float vdoth = max(dot(wo, h), 1e-4f);
                float3 f = fresnel_schlick(vdoth, f0);
                throughput *= f / p_spec;
                ray_origin = model_hit.position + model_hit.geo_normal * ray_eps;
                ray_dir = wi;
            } else {
                float3 wi = sample_cosine_hemisphere(n, rng_next_f32(rng), rng_next_f32(rng));
                if (dot(wi, model_hit.geo_normal) <= 0.001f) {
                    break;
                }
                throughput *= model_hit.albedo * (1.0f - metallic) * (float3(1.0f) - f_est) / (1.0f - p_spec);
                ray_origin = model_hit.position + model_hit.geo_normal * ray_eps;
                ray_dir = wi;
            }
        } else {
            float3 env_rad = sample_env_dir(ray_dir, envBuf, u.env_width, u.env_height);
            radiance += throughput * clamp_radiance(env_rad, INDIRECT_RADIANCE_CLAMP * 2.5f);
            break;
        }
    }

    return radiance;
}

struct SampleOutput {
    float3 diffuse_irrad;
    float3 specular;
    float3 albedo;
    float3 normal;
    float depth;
    float alpha;
    float shadow_catch;
    uint tag;
};

inline SampleOutput trace_primary_sample(
    float3 ray_origin,
    float3 ray_dir,
    constant GpuPathTraceUniforms& u,
    float3 horizon_color,
    device const GpuBvhNode* bvhBuf,
    device const GpuTriangle* triBuf,
    device const uchar4* skinBuf,
    device const float4* envBuf,
    float ray_eps,
    thread uint& rng
) {
    SurfaceHit model_hit;
    bool has_model = bvh_intersect(ray_origin, ray_dir, ray_eps, 1e6f, u, bvhBuf, triBuf, skinBuf, model_hit);
    float max_t = has_model ? model_hit.t : 1e6f;

    bool has_ground = false;
    float ground_t = 0.0f;
    if (u.show_ground != 0u && ray_dir.y < -1e-5f) {
        float t = (u.ground_y - ray_origin.y) / ray_dir.y;
        if (t > ray_eps && t < max_t) {
            has_ground = true;
            ground_t = t;
        }
    }

    SampleOutput out;

    // Case A: 命中地面
    if (has_ground) {
        float3 hit_pos = ray_origin + ray_dir * ground_t;

        if (u.ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER && u.transparent_bg != 0u) {
            float3 shadow_origin = hit_pos + float3(0.0f, ray_eps, 0.0f);
            float direct_occ = 0.0f;
            float weight_sum = 0.0f;
            uint lcnt = min(u.light_count, 3u);
            for (uint li_idx = 0u; li_idx < lcnt; ++li_idx) {
                GpuAreaLight light = u.lights[li_idx];
                float w = max(luminance(float3(light.radiance)), 0.1f);
                float3 wi = sample_cone_direction(float3(light.dir), max(light.angular_radius, 0.05f), rng_next_f32(rng), rng_next_f32(rng));
                if (wi.y > 0.0f && bvh_occluded(shadow_origin, wi, ray_eps, u.extent * 16.0f, u, bvhBuf, triBuf, skinBuf)) {
                    direct_occ += w;
                }
                weight_sum += w;
            }
            float direct_ratio = (weight_sum > 0.0f) ? (direct_occ / weight_sum) : 0.0f;

            float3 ao_dir = sample_cosine_hemisphere(float3(0.0f, 1.0f, 0.0f), rng_next_f32(rng), rng_next_f32(rng));
            float ao_occ = bvh_occluded(shadow_origin, ao_dir, ray_eps, u.extent * 1.15f, u, bvhBuf, triBuf, skinBuf) ? 1.0f : 0.0f;

            float radial = sqrt(hit_pos.x * hit_pos.x + hit_pos.z * hit_pos.z) / max(u.extent, 1.0f);
            float dist_fade = 1.0f - smoothstep_f(2.4f, 5.5f, radial);
            float shadow_alpha = clamp((direct_ratio * 0.56f + ao_occ * 0.30f) * dist_fade, 0.0f, 0.85f);

            out.diffuse_irrad = float3(0.0f);
            out.specular = float3(0.0f);
            out.albedo = float3(1.0f);
            out.normal = float3(0.0f, 1.0f, 0.0f);
            out.depth = ground_t;
            out.alpha = 0.0f;
            out.shadow_catch = shadow_alpha;
            out.tag = SURFACE_TAG_GROUND;
            return out;
        }

        GroundEval g = evaluate_ground_material(hit_pos, u, horizon_color);
        float3 wo = -ray_dir;
        float3 diff_rad, spec_rad;
        eval_ground_nee(hit_pos, g, wo, u, bvhBuf, triBuf, skinBuf, ray_eps, rng, diff_rad, spec_rad);

        float3 f_view = fresnel_schlick(max(dot(g.normal, wo), 0.0f), g.f0);
        float spec_prob = (u.ground_material == GPU_GROUND_WATER_MIRROR)
            ? clamp(max_elem(f_view), 0.45f, 0.96f)
            : clamp(max_elem(f_view), 0.15f, 0.90f);

        if (rng_next_f32(rng) < spec_prob) {
            float alpha = max(g.roughness * g.roughness, 0.0005f);
            float3 h = sample_ggx_half_vector(g.normal, alpha, rng_next_f32(rng), rng_next_f32(rng));
            float3 wi = reflect(-wo, h);
            if (wi.y <= 0.002f) {
                wi = normalize_or_zero(float3(wi.x, 0.02f, wi.z));
            }
            float vdoth = max(dot(wo, h), 1e-4f);
            float3 f = fresnel_schlick(vdoth, g.f0);
            float3 refl_rad = trace_indirect_radiance(
                hit_pos + float3(0.0f, ray_eps, 0.0f), wi, u, horizon_color,
                bvhBuf, triBuf, skinBuf, envBuf, ray_eps, rng
            );
            float3 f_boost = (u.ground_material == GPU_GROUND_WATER_MIRROR) ? max(f, float3(0.12f)) : f;
            spec_rad += (refl_rad * f_boost) / spec_prob;
        } else {
            float3 wi = sample_cosine_hemisphere(g.normal, rng_next_f32(rng), rng_next_f32(rng));
            float3 bounce_rad = trace_indirect_radiance(
                hit_pos + float3(0.0f, ray_eps, 0.0f), wi, u, horizon_color,
                bvhBuf, triBuf, skinBuf, envBuf, ray_eps, rng
            );
            diff_rad += (g.albedo * (float3(1.0f) - f_view) * bounce_rad) / (1.0f - spec_prob);
        }

        float keep = 1.0f - g.fog_blend;
        diff_rad = diff_rad * keep + g.fog_color * g.fog_blend;
        spec_rad *= keep;

        out.diffuse_irrad = diff_rad;
        out.specular = spec_rad;
        out.albedo = float3(1.0f);
        out.normal = g.normal;
        out.depth = ground_t;
        out.alpha = 1.0f;
        out.shadow_catch = 0.0f;
        out.tag = SURFACE_TAG_GROUND;
        return out;
    }

    // Case B: 命中角色模型
    if (has_model) {
        float3 wo = -ray_dir;
        float3 diff_irrad, spec_rad;
        eval_model_nee(model_hit, wo, u, bvhBuf, triBuf, skinBuf, ray_eps, rng, diff_irrad, spec_rad);

        float3 n = model_hit.shading_normal;
        float roughness = u.surface_roughness;
        float metallic = u.surface_metallic;
        float clearcoat = u.surface_clearcoat;
        float3 f0 = model_hit.albedo * metallic + float3(0.04f) * (1.0f - metallic);
        float ndotv = max(dot(n, wo), 1e-4f);
        float3 f_view = fresnel_schlick(ndotv, f0);
        float coat_f = fresnel_schlick_scalar(ndotv, 0.04f) * clearcoat;

        float p_coat = clamp(coat_f * 0.85f, 0.0f, 0.35f);
        float p_spec = clamp(max_elem(f_view) * (0.45f + 0.55f * metallic), 0.08f, 0.85f - p_coat);
        float p_diff = max(1.0f - p_coat - p_spec, 0.05f);
        float r = rng_next_f32(rng);

        if (r < p_coat && clearcoat > 0.001f) {
            const float coat_alpha = 0.08f * 0.08f;
            float3 h = sample_ggx_half_vector(n, coat_alpha, rng_next_f32(rng), rng_next_f32(rng));
            float3 wi = reflect(-wo, h);
            float gn_dot = dot(wi, model_hit.geo_normal);
            if (gn_dot <= 0.002f) {
                wi = normalize_or_zero(wi - model_hit.geo_normal * (gn_dot - 0.02f));
            }
            float3 li = trace_indirect_radiance(
                model_hit.position + model_hit.geo_normal * ray_eps, wi, u, horizon_color,
                bvhBuf, triBuf, skinBuf, envBuf, ray_eps, rng
            );
            float fc = fresnel_schlick_scalar(max(dot(wo, h), 0.0f), 0.04f) * clearcoat;
            spec_rad += clamp_radiance(li * (fc / p_coat), INDIRECT_RADIANCE_CLAMP * 1.5f);
        } else if (r < p_coat + p_spec) {
            float alpha = max(roughness * roughness, 0.0025f);
            float3 h = sample_ggx_half_vector(n, alpha, rng_next_f32(rng), rng_next_f32(rng));
            float3 wi = reflect(-wo, h);
            float gn_dot = dot(wi, model_hit.geo_normal);
            if (gn_dot <= 0.002f) {
                wi = normalize_or_zero(wi - model_hit.geo_normal * (gn_dot - 0.02f));
            }
            float3 li = trace_indirect_radiance(
                model_hit.position + model_hit.geo_normal * ray_eps, wi, u, horizon_color,
                bvhBuf, triBuf, skinBuf, envBuf, ray_eps, rng
            );
            float3 f = fresnel_schlick(max(dot(wo, h), 0.0f), f0);
            float coat_atten = 1.0f - coat_f * 0.5f;
            spec_rad += clamp_radiance(li * f * (coat_atten / p_spec), INDIRECT_RADIANCE_CLAMP * 1.5f);
        } else {
            // Albedo Demodulation：漫射间接光不乘 albedo，确保降噪后皮肤像素 100% 锐利
            float3 wi = sample_cosine_hemisphere(n, rng_next_f32(rng), rng_next_f32(rng));
            if (dot(wi, model_hit.geo_normal) > 0.001f) {
                float3 li = trace_indirect_radiance(
                    model_hit.position + model_hit.geo_normal * ray_eps, wi, u, horizon_color,
                    bvhBuf, triBuf, skinBuf, envBuf, ray_eps, rng
                );
                float coat_atten = 1.0f - coat_f * 0.5f;
                float3 kd = (float3(1.0f) - f_view) * (1.0f - metallic) * coat_atten;
                diff_irrad += clamp_radiance(li * kd / p_diff, INDIRECT_RADIANCE_CLAMP);
            }
        }

        out.diffuse_irrad = diff_irrad;
        out.specular = spec_rad;
        out.albedo = model_hit.albedo;
        out.normal = model_hit.geo_normal;
        out.depth = model_hit.t;
        out.alpha = 1.0f;
        out.shadow_catch = 0.0f;
        out.tag = SURFACE_TAG_MODEL;
        return out;
    }

    // Case C: 命中背景天空
    out.diffuse_irrad = float3(0.0f);
    out.specular = (u.transparent_bg != 0u) ? float3(0.0f) : sample_env_dir(ray_dir, envBuf, u.env_width, u.env_height);
    out.albedo = float3(1.0f);
    out.normal = -ray_dir;
    out.depth = 1e5f;
    out.alpha = (u.transparent_bg != 0u) ? 0.0f : 1.0f;
    out.shadow_catch = 0.0f;
    out.tag = SURFACE_TAG_SKY;
    return out;
}

// ============================================================================
// Compute Kernel 1: pt_clear_accum
// ============================================================================

kernel void pt_clear_accum(
    constant GpuPathTraceUniforms& u [[buffer(0)]],
    device float4* accumDiffuse [[buffer(1)]],
    device float4* accumSpecular [[buffer(2)]],
    device float4* gbufAlbedo [[buffer(3)]],
    device float4* gbufNormalDepth [[buffer(4)]],
    device uint* gbufTag [[buffer(5)]],
    uint2 gid [[thread_position_in_grid]]
) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    uint idx = gid.y * u.width + gid.x;
    accumDiffuse[idx] = float4(0.0f);
    accumSpecular[idx] = float4(0.0f);
    gbufAlbedo[idx] = float4(0.0f);
    gbufNormalDepth[idx] = float4(0.0f);
    gbufTag[idx] = SURFACE_TAG_SKY;
}

// ============================================================================
// Compute Kernel 2: pt_trace_batch
// ============================================================================

kernel void pt_trace_batch(
    constant GpuPathTraceUniforms& u [[buffer(0)]],
    constant MetalExtraParams& extra [[buffer(1)]],
    device const GpuBvhNode* bvhBuf [[buffer(2)]],
    device const GpuTriangle* triBuf [[buffer(3)]],
    device const uchar4* skinBuf [[buffer(4)]],
    device const float4* envBuf [[buffer(5)]],
    device float4* accumDiffuse [[buffer(6)]],
    device float4* accumSpecular [[buffer(7)]],
    device float4* gbufAlbedo [[buffer(8)]],
    device float4* gbufNormalDepth [[buffer(9)]],
    device uint* gbufTag [[buffer(10)]],
    device float4* denoiseDiffA [[buffer(11)]],
    device float4* denoiseSpecA [[buffer(12)]],
    uint2 gid [[thread_position_in_grid]]
) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    uint idx = gid.y * u.width + gid.x;

    float4 acc_diff = accumDiffuse[idx];
    float4 acc_spec = accumSpecular[idx];
    float4 acc_alb  = gbufAlbedo[idx];
    float4 acc_nd   = gbufNormalDepth[idx];
    uint   tag_pack = gbufTag[idx];
    uint   cur_tag  = tag_pack & 0xFFu;
    uint   alb_cnt  = tag_pack >> 8u;
    uint   cnt      = uint(acc_diff.w + 0.5f);

    float3 cam_pos     = float3(u.cam_pos);
    float3 cam_right   = float3(u.cam_right);
    float3 cam_up      = float3(u.cam_up);
    float3 cam_forward = float3(u.cam_forward);
    float3 horizon_col = float3(extra.horizon_color);
    float  aspect      = float(u.width) / float(u.height);
    float  inv_w       = 1.0f / float(u.width);
    float  inv_h       = 1.0f / float(u.height);
    float  ray_eps     = clamp(u.extent * 1e-4f, 1e-4f, 0.02f);
    uint   batch       = max(u.batch_samples, 1u);

    for (uint s = 0u; s < batch; ++s) {
        uint sample_idx = u.sample_offset + s;
        uint rng = rng_from_pixel(gid.x, gid.y, sample_idx, u.seed);

        float jx = (sample_idx == 0u) ? 0.5f : rng_next_f32(rng);
        float jy = (sample_idx == 0u) ? 0.5f : rng_next_f32(rng);

        float sx = (((float(gid.x) + jx) * inv_w) * 2.0f - 1.0f) * aspect * u.fov_tan_half;
        float sy = (1.0f - ((float(gid.y) + jy) * inv_h) * 2.0f) * u.fov_tan_half;

        float3 ro, rd;
        if (u.ortho_scale > 0.0f) {
            ro = cam_pos + cam_right * (sx * u.ortho_scale) + cam_up * (sy * u.ortho_scale);
            rd = normalize_or_zero(cam_forward);
        } else {
            float3 pinhole_dir = normalize_or_zero(cam_right * sx + cam_up * sy + cam_forward);
            if (u.dof_radius > 1e-6f) {
                float2 disk = sample_concentric_disk(rng_next_f32(rng), rng_next_f32(rng)) * u.dof_radius;
                float focus_t = u.focus_dist / max(dot(pinhole_dir, cam_forward), 0.2f);
                float3 focus_point = cam_pos + pinhole_dir * focus_t;
                ro = cam_pos + cam_right * disk.x + cam_up * disk.y;
                rd = normalize_or_zero(focus_point - ro);
            } else {
                ro = cam_pos;
                rd = pinhole_dir;
            }
        }

        SampleOutput out = trace_primary_sample(
            ro, rd, u, horizon_col, bvhBuf, triBuf, skinBuf, envBuf, ray_eps, rng
        );

        if (cnt == 0u) {
            cur_tag = out.tag;
        } else if (out.tag == SURFACE_TAG_MODEL && cur_tag != SURFACE_TAG_MODEL) {
            acc_spec.xyz += acc_diff.xyz;
            acc_diff.xyz = float3(0.0f);
            cur_tag = SURFACE_TAG_MODEL;
        }

        if (cur_tag == SURFACE_TAG_MODEL && out.tag != SURFACE_TAG_MODEL) {
            acc_spec.xyz += out.diffuse_irrad + out.specular;
        } else {
            acc_diff.xyz += out.diffuse_irrad;
            acc_spec.xyz += out.specular;
        }

        if (out.tag == SURFACE_TAG_MODEL) {
            acc_alb.xyz += out.albedo;
            alb_cnt += 1u;
        }

        acc_nd.xyz += out.normal;
        acc_nd.w   += out.depth;
        acc_spec.w += out.alpha;
        acc_alb.w  += out.shadow_catch;
        cnt += 1u;
    }

    acc_diff.w = float(cnt);
    accumDiffuse[idx]    = acc_diff;
    accumSpecular[idx]   = acc_spec;
    gbufAlbedo[idx]      = acc_alb;
    gbufNormalDepth[idx] = acc_nd;
    gbufTag[idx]         = (cur_tag & 0xFFu) | (alb_cnt << 8u);

    float inv = (cnt > 0u) ? (1.0f / float(cnt)) : 0.0f;
    denoiseDiffA[idx] = float4(acc_diff.xyz * inv, clamp(acc_alb.w * inv, 0.0f, 1.0f));
    denoiseSpecA[idx] = float4(acc_spec.xyz * inv, clamp(acc_spec.w * inv, 0.0f, 1.0f));
}

// ============================================================================
// Compute Kernel 3: pt_atrous_step（3 轮 A-Trous 联合双边保边降噪）
// ============================================================================

constant float ATROUS_W[5] = { 1.0f / 16.0f, 1.0f / 4.0f, 3.0f / 8.0f, 1.0f / 4.0f, 1.0f / 16.0f };

kernel void pt_atrous_step(
    constant GpuPathTraceUniforms& u [[buffer(0)]],
    constant MetalExtraParams& extra [[buffer(1)]],
    device const float4* srcDiff [[buffer(2)]],
    device const float4* srcSpec [[buffer(3)]],
    device const float4* accumDiffuse [[buffer(4)]],
    device const float4* gbufNormalDepth [[buffer(5)]],
    device const uint* gbufTag [[buffer(6)]],
    device float4* dstDiff [[buffer(7)]],
    device float4* dstSpec [[buffer(8)]],
    uint2 gid [[thread_position_in_grid]]
) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    uint idx = gid.y * u.width + gid.x;
    uint tag_p = gbufTag[idx] & 0xFFu;
    float4 cp_d = srcDiff[idx];
    float4 cp_s = srcSpec[idx];

    if (tag_p == SURFACE_TAG_SKY) {
        dstDiff[idx] = cp_d;
        dstSpec[idx] = cp_s;
        return;
    }

    int step = int(max(extra.atrous_step, 1u));
    float depth_scale = max(u.extent * 0.08f, 0.25f);
    float inv_depth_scale = 1.0f / max(depth_scale * float(step), 1e-4f);
    float inv_depth_sc = 1.0f / max(depth_scale * 1.5f * float(step), 1e-4f);
    float inv_luma_diff = 1.0f / 0.70f;
    float inv_luma_spec = 1.0f / ((u.ground_material == GPU_GROUND_WATER_MIRROR) ? 0.32f : 0.55f);

    float4 nd_p = gbufNormalDepth[idx];
    float3 np = normalize_or_zero(nd_p.xyz);
    float zp = nd_p.w / max(accumDiffuse[idx].w, 1.0f);
    float lp_d = luminance(cp_d.xyz);
    float lp_s = luminance(cp_s.xyz);

    bool filter_sc = (step <= 2)
        && (tag_p == SURFACE_TAG_GROUND)
        && (u.transparent_bg != 0u)
        && (u.ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER);

    float3 sum_d = float3(0.0f);
    float w_sum_d = 0.0f;
    float3 sum_s = float3(0.0f);
    float w_sum_s = 0.0f;
    float sum_sc = 0.0f;
    float w_sum_sc = 0.0f;

    int w_i = int(u.width);
    int h_i = int(u.height);
    int x_i = int(gid.x);
    int y_i = int(gid.y);

    for (int ky = -2; ky <= 2; ++ky) {
        int ny = y_i + ky * step;
        if (ny < 0 || ny >= h_i) {
            continue;
        }
        float wy = ATROUS_W[ky + 2];
        uint row_off = uint(ny) * u.width;
        for (int kx = -2; kx <= 2; ++kx) {
            int nx = x_i + kx * step;
            if (nx < 0 || nx >= w_i) {
                continue;
            }
            uint q = row_off + uint(nx);
            if ((gbufTag[q] & 0xFFu) != tag_p) {
                continue;
            }
            float wk = wy * ATROUS_W[kx + 2];
            float4 nd_q = gbufNormalDepth[q];
            float zq = nd_q.w / max(accumDiffuse[q].w, 1.0f);

            if (filter_sc) {
                float w_sc = wk * exp(-abs(zp - zq) * inv_depth_sc);
                sum_sc += srcDiff[q].w * w_sc;
                w_sum_sc += w_sc;
            }

            float3 nq = normalize_or_zero(nd_q.xyz);
            float ndot = max(dot(np, nq), 0.0f);
            if (ndot < 0.72f) {
                continue;
            }
            float n2 = ndot * ndot;
            float n4 = n2 * n2;
            float n8 = n4 * n4;
            float w_n = n8 * n8 * n8; // ndot^24
            float w_z = exp(-abs(zp - zq) * inv_depth_scale);
            float w_base = wk * w_n * w_z;

            float3 cq_d = srcDiff[q].xyz;
            float w_d = w_base * exp(-abs(lp_d - luminance(cq_d)) * inv_luma_diff);
            sum_d += cq_d * w_d;
            w_sum_d += w_d;

            float3 cq_s = srcSpec[q].xyz;
            float w_s = w_base * exp(-abs(lp_s - luminance(cq_s)) * inv_luma_spec);
            sum_s += cq_s * w_s;
            w_sum_s += w_s;
        }
    }

    float3 out_d = (w_sum_d > 1e-6f) ? (sum_d / w_sum_d) : cp_d.xyz;
    float3 out_s = (w_sum_s > 1e-6f) ? (sum_s / w_sum_s) : cp_s.xyz;
    float out_sc = (filter_sc && w_sum_sc > 1e-6f) ? (sum_sc / w_sum_sc) : cp_d.w;

    dstDiff[idx] = float4(out_d, out_sc);
    dstSpec[idx] = float4(out_s, cp_s.w);
}

// ============================================================================
// Compute Kernel 4: pt_bloom_extract_h（HDR 合成 + 亮部提取 + 可分离高斯模糊）
// ============================================================================

constant float BLOOM_GAUSS[5] = { 0.227027f, 0.1945946f, 0.1216216f, 0.054054f, 0.016216f };

kernel void pt_bloom_extract_h(
    constant GpuPathTraceUniforms& u [[buffer(0)]],
    constant MetalExtraParams& extra [[buffer(1)]],
    device const float4* finalDiff [[buffer(2)]],
    device const float4* finalSpec [[buffer(3)]],
    device const float4* gbufAlbedo [[buffer(4)]],
    device const uint* gbufTag [[buffer(5)]],
    device float4* hdrLinear [[buffer(6)]],
    device float4* bloomA [[buffer(7)]],
    device float4* bloomB [[buffer(8)]],
    uint2 gid [[thread_position_in_grid]]
) {
    if (extra.bloom_mode == 0u) {
        // 模式 0：全分辨率还原线性 HDR（Albedo Re-modulation）
        if (gid.x >= u.width || gid.y >= u.height) {
            return;
        }
        uint idx = gid.y * u.width + gid.x;
        uint tag_pack = gbufTag[idx];
        uint tag = tag_pack & 0xFFu;
        uint alb_cnt = tag_pack >> 8u;
        float3 diff = finalDiff[idx].xyz;
        float4 spec = finalSpec[idx];
        float3 hdr;
        if (tag == SURFACE_TAG_MODEL) {
            float3 alb = (alb_cnt > 0u) ? (gbufAlbedo[idx].xyz / float(alb_cnt)) : float3(1.0f);
            hdr = diff * alb + spec.xyz;
        } else {
            hdr = diff + spec.xyz;
        }
        if (!isfinite(hdr.x) || !isfinite(hdr.y) || !isfinite(hdr.z)) {
            hdr = float3(0.0f);
        }
        hdrLinear[idx] = float4(max(hdr, float3(0.0f)), spec.w);
        return;
    }

    uint bw = extra.bloom_w;
    uint bh = extra.bloom_h;
    if (gid.x >= bw || gid.y >= bh) {
        return;
    }

    if (extra.bloom_mode == 1u) {
        // 模式 1：2x2 降采样 + 软膝亮部提取 (luma > 1.05) -> bloomA
        uint sy0 = min(gid.y * 2u, u.height - 1u);
        uint sy1 = min(sy0 + 1u, u.height - 1u);
        uint sx0 = min(gid.x * 2u, u.width - 1u);
        uint sx1 = min(sx0 + 1u, u.width - 1u);
        float3 avg = (hdrLinear[sy0 * u.width + sx0].xyz
                    + hdrLinear[sy0 * u.width + sx1].xyz
                    + hdrLinear[sy1 * u.width + sx0].xyz
                    + hdrLinear[sy1 * u.width + sx1].xyz) * 0.25f;
        const float threshold = 1.05f;
        const float knee = 0.45f;
        float l = luminance(avg);
        float soft = clamp(l - threshold + knee, 0.0f, 2.0f * knee);
        float soft_term = (soft * soft) / (4.0f * knee + 1e-5f);
        float contrib = max(l - threshold, soft_term);
        float3 bright = (l > 1e-5f && contrib > 0.0f) ? (avg * min(contrib / l, 4.0f)) : float3(0.0f);
        bloomA[gid.y * bw + gid.x] = float4(bright, 0.0f);
    } else if (extra.bloom_mode == 2u) {
        // 模式 2：半分辨率水平 9-tap 高斯模糊 bloomA -> bloomB
        uint row = gid.y * bw;
        float3 acc = bloomA[row + gid.x].xyz * BLOOM_GAUSS[0];
        for (uint o = 1u; o < 5u; ++o) {
            uint xl = (gid.x >= o) ? (gid.x - o) : 0u;
            uint xr = min(gid.x + o, bw - 1u);
            acc += (bloomA[row + xl].xyz + bloomA[row + xr].xyz) * BLOOM_GAUSS[o];
        }
        bloomB[row + gid.x] = float4(acc, 0.0f);
    } else {
        // 模式 3：半分辨率垂直 9-tap 高斯模糊 bloomB -> bloomA
        float3 acc = bloomB[gid.y * bw + gid.x].xyz * BLOOM_GAUSS[0];
        for (uint o = 1u; o < 5u; ++o) {
            uint yt = (gid.y >= o) ? (gid.y - o) : 0u;
            uint yb = min(gid.y + o, bh - 1u);
            acc += (bloomB[yt * bw + gid.x].xyz + bloomB[yb * bw + gid.x].xyz) * BLOOM_GAUSS[o];
        }
        bloomA[gid.y * bw + gid.x] = float4(acc, 0.0f);
    }
}

// ============================================================================
// Compute Kernel 5: pt_bloom_v_tonemap（Bloom 融合 + ACES Filmic + sRGB -> RGBA8）
// ============================================================================

kernel void pt_bloom_v_tonemap(
    constant GpuPathTraceUniforms& u [[buffer(0)]],
    constant MetalExtraParams& extra [[buffer(1)]],
    device const float4* hdrLinear [[buffer(2)]],
    device const float4* bloomA [[buffer(3)]],
    device const float4* finalDiff [[buffer(4)]],
    device const uint* gbufTag [[buffer(5)]],
    device uchar4* outRgba8 [[buffer(6)]],
    uint2 gid [[thread_position_in_grid]]
) {
    if (gid.x >= u.width || gid.y >= u.height) {
        return;
    }
    uint idx = gid.y * u.width + gid.x;
    uint tag = gbufTag[idx] & 0xFFu;

    if (u.transparent_bg != 0u
        && tag == SURFACE_TAG_GROUND
        && u.ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER) {
        float sc = clamp(finalDiff[idx].w, 0.0f, 1.0f);
        uchar sa = uchar(clamp(round(sc * 255.0f), 0.0f, 255.0f));
        outRgba8[idx] = uchar4(0, 0, 0, sa);
        return;
    }

    float4 hdr_px = hdrLinear[idx];
    float a_f = (u.transparent_bg != 0u) ? hdr_px.w : 1.0f;
    uchar a_u8 = uchar(clamp(round(clamp(a_f, 0.0f, 1.0f) * 255.0f), 0.0f, 255.0f));
    if (a_u8 == 0u) {
        outRgba8[idx] = uchar4(0, 0, 0, 0);
        return;
    }

    float3 hdr = hdr_px.xyz;
    if (extra.use_bloom != 0u && extra.bloom_w > 0u && extra.bloom_h > 0u) {
        uint bw = extra.bloom_w;
        uint bh = extra.bloom_h;
        float fx = clamp((float(gid.x) + 0.5f) * 0.5f - 0.5f, 0.0f, float(bw - 1u));
        float fy = clamp((float(gid.y) + 0.5f) * 0.5f - 0.5f, 0.0f, float(bh - 1u));
        uint x0 = uint(floor(fx));
        uint x1 = min(x0 + 1u, bw - 1u);
        uint y0 = uint(floor(fy));
        uint y1 = min(y0 + 1u, bh - 1u);
        float tx = fx - float(x0);
        float ty = fy - float(y0);
        float3 c00 = bloomA[y0 * bw + x0].xyz;
        float3 c10 = bloomA[y0 * bw + x1].xyz;
        float3 c01 = bloomA[y1 * bw + x0].xyz;
        float3 c11 = bloomA[y1 * bw + x1].xyz;
        float3 bl = mix(mix(c00, c10, tx), mix(c01, c11, tx), ty);
        hdr += bl * (u.bloom_strength * 0.42f);
    }

    if (!isfinite(hdr.x) || !isfinite(hdr.y) || !isfinite(hdr.z)) {
        hdr = float3(0.0f);
    }
    float3 exposed = max(hdr * u.brightness, float3(0.0f));
    float3 mapped = aces_filmic(exposed);
    float sr = linear_to_srgb_ch(mapped.x);
    float sg = linear_to_srgb_ch(mapped.y);
    float sb = linear_to_srgb_ch(mapped.z);

    if (abs(u.contrast - 1.0f) > 1e-4f) {
        sr = clamp((sr - 0.5f) * u.contrast + 0.5f, 0.0f, 1.0f);
        sg = clamp((sg - 0.5f) * u.contrast + 0.5f, 0.0f, 1.0f);
        sb = clamp((sb - 0.5f) * u.contrast + 0.5f, 0.0f, 1.0f);
    }

    outRgba8[idx] = uchar4(
        uchar(clamp(round(sr * 255.0f), 0.0f, 255.0f)),
        uchar(clamp(round(sg * 255.0f), 0.0f, 255.0f)),
        uchar(clamp(round(sb * 255.0f), 0.0f, 255.0f)),
        a_u8
    );
}
)MSL";

} // namespace

@interface MisaRinMetalPtContext : NSObject {
@public
    id<MTLDevice>               device;
    id<MTLCommandQueue>         queue;
    id<MTLComputePipelineState> psoClearAccum;
    id<MTLComputePipelineState> psoTraceBatch;
    id<MTLComputePipelineState> psoAtrousStep;
    id<MTLComputePipelineState> psoBloomExtractH;
    id<MTLComputePipelineState> psoBloomVTonemap;

    // 场景持久化共享缓冲（Apple Silicon 统一内存零冗余拷贝）
    id<MTLBuffer> bvhBuf;
    size_t        bvhCapBytes;
    id<MTLBuffer> triBuf;
    size_t        triCapBytes;
    id<MTLBuffer> skinBuf;
    size_t        skinCapBytes;
    id<MTLBuffer> envBuf;
    size_t        envCapBytes;

    bool     hasScene;
    uint64_t cachedSceneHash;
    bool     hasEnv;
    uint64_t cachedEnvHash;
    float    horizonColor[3];

    // 帧缓冲按 (width, height) 惰性扩容复用
    uint32_t fbWidth;
    uint32_t fbHeight;
    size_t   fbPixelCap;
    size_t   bloomPixelCap;

    id<MTLBuffer> accumDiffuse;
    id<MTLBuffer> accumSpecular;
    id<MTLBuffer> gbufAlbedo;
    id<MTLBuffer> gbufNormalDepth;
    id<MTLBuffer> gbufTag;
    id<MTLBuffer> denoiseDiffA;
    id<MTLBuffer> denoiseDiffB;
    id<MTLBuffer> denoiseSpecA;
    id<MTLBuffer> denoiseSpecB;
    id<MTLBuffer> hdrLinear;
    id<MTLBuffer> bloomA;
    id<MTLBuffer> bloomB;
    id<MTLBuffer> outRgba8; // MTLResourceStorageModeShared
}
@end

@implementation MisaRinMetalPtContext
- (instancetype)init {
    self = [super init];
    if (self != nil) {
        horizonColor[0] = 0.1f;
        horizonColor[1] = 0.1f;
        horizonColor[2] = 0.12f;
    }
    return self;
}
@end

namespace {

static bool ensure_shared_buffer_and_upload(
    id<MTLDevice> device,
    id<MTLBuffer> __strong* buf,
    size_t* cap_bytes,
    const void* data,
    size_t byte_len
) {
    const size_t min_bytes = max_size(byte_len, 64u);
    if (*buf == nil || *cap_bytes < min_bytes) {
        const size_t alloc_bytes = max_size(min_bytes, (*cap_bytes) * 3u / 2u);
        id<MTLBuffer> fresh = [device newBufferWithLength:alloc_bytes options:MTLResourceStorageModeShared];
        if (fresh == nil) {
            return false;
        }
        *buf = fresh;
        *cap_bytes = alloc_bytes;
    }
    void* dst = [*buf contents];
    if (dst == nullptr) {
        return false;
    }
    if (data != nullptr && byte_len > 0u) {
        memcpy(dst, data, byte_len);
    } else {
        memset(dst, 0, min_bytes);
    }
    return true;
}

static bool ensure_framebuffer(
    MisaRinMetalPtContext* c,
    uint32_t width,
    uint32_t height,
    bool* out_resized
) {
    *out_resized = false;
    if (width == 0u || height == 0u) {
        return false;
    }
    const size_t pixels = static_cast<size_t>(width) * static_cast<size_t>(height);
    const size_t bw = max_size(width / 2u, 1u);
    const size_t bh = max_size(height / 2u, 1u);
    const size_t bloom_pixels = bw * bh;

    if (c->fbWidth != width || c->fbHeight != height) {
        *out_resized = true;
    }

    if (pixels > c->fbPixelCap || c->accumDiffuse == nil || c->outRgba8 == nil) {
        const size_t float4_bytes = pixels * sizeof(float) * 4u;
        const size_t u32_bytes = pixels * sizeof(uint32_t);
        const size_t rgba8_bytes = pixels * 4u;

        // 中间累加/降噪缓冲使用 Private（Apple Silicon 统一内存零拷贝且启用硬件压缩），输出使用 Shared 零拷回读
        const MTLResourceOptions gpuOpts = MTLResourceStorageModePrivate;
        const MTLResourceOptions sharedOpts = MTLResourceStorageModeShared;

        id<MTLBuffer> accumDiff = [c->device newBufferWithLength:float4_bytes options:gpuOpts];
        id<MTLBuffer> accumSpec = [c->device newBufferWithLength:float4_bytes options:gpuOpts];
        id<MTLBuffer> gAlb      = [c->device newBufferWithLength:float4_bytes options:gpuOpts];
        id<MTLBuffer> gND       = [c->device newBufferWithLength:float4_bytes options:gpuOpts];
        id<MTLBuffer> gTag      = [c->device newBufferWithLength:u32_bytes options:gpuOpts];
        id<MTLBuffer> dDiffA    = [c->device newBufferWithLength:float4_bytes options:gpuOpts];
        id<MTLBuffer> dDiffB    = [c->device newBufferWithLength:float4_bytes options:gpuOpts];
        id<MTLBuffer> dSpecA    = [c->device newBufferWithLength:float4_bytes options:gpuOpts];
        id<MTLBuffer> dSpecB    = [c->device newBufferWithLength:float4_bytes options:gpuOpts];
        id<MTLBuffer> hdrLin    = [c->device newBufferWithLength:float4_bytes options:gpuOpts];
        id<MTLBuffer> outBuf    = [c->device newBufferWithLength:rgba8_bytes options:sharedOpts];

        if (!accumDiff || !accumSpec || !gAlb || !gND || !gTag ||
            !dDiffA || !dDiffB || !dSpecA || !dSpecB || !hdrLin || !outBuf) {
            return false;
        }

        c->accumDiffuse = accumDiff;
        c->accumSpecular = accumSpec;
        c->gbufAlbedo = gAlb;
        c->gbufNormalDepth = gND;
        c->gbufTag = gTag;
        c->denoiseDiffA = dDiffA;
        c->denoiseDiffB = dDiffB;
        c->denoiseSpecA = dSpecA;
        c->denoiseSpecB = dSpecB;
        c->hdrLinear = hdrLin;
        c->outRgba8 = outBuf;
        c->fbPixelCap = pixels;
        *out_resized = true;
    }

    if (bloom_pixels > c->bloomPixelCap || c->bloomA == nil || c->bloomB == nil) {
        const size_t bloom_bytes = bloom_pixels * sizeof(float) * 4u;
        const MTLResourceOptions gpuOpts = MTLResourceStorageModePrivate;
        id<MTLBuffer> bA = [c->device newBufferWithLength:bloom_bytes options:gpuOpts];
        id<MTLBuffer> bB = [c->device newBufferWithLength:bloom_bytes options:gpuOpts];
        if (!bA || !bB) {
            return false;
        }
        c->bloomA = bA;
        c->bloomB = bB;
        c->bloomPixelCap = bloom_pixels;
    }

    c->fbWidth = width;
    c->fbHeight = height;
    return true;
}

static id<MTLComputePipelineState> build_pipeline(
    id<MTLDevice> device,
    id<MTLLibrary> library,
    NSString* fn_name
) {
    id<MTLFunction> fn = [library newFunctionWithName:fn_name];
    if (fn == nil) {
        return nil;
    }
    NSError* err = nil;
    id<MTLComputePipelineState> pso = [device newComputePipelineStateWithFunction:fn error:&err];
    if (pso == nil || err != nil) {
        return nil;
    }
    return pso;
}

static inline void dispatch_2d(
    id<MTLComputeCommandEncoder> enc,
    uint32_t width,
    uint32_t height,
    NSUInteger tg_w,
    NSUInteger tg_h
) {
    const MTLSize tg = MTLSizeMake(tg_w, tg_h, 1);
    const MTLSize grid = MTLSizeMake(
        (static_cast<NSUInteger>(width) + tg_w - 1u) / tg_w,
        (static_cast<NSUInteger>(height) + tg_h - 1u) / tg_h,
        1
    );
    [enc dispatchThreadgroups:grid threadsPerThreadgroup:tg];
}

} // namespace

extern "C" {

int32_t misarin_gpu_pt_is_available(void) {
    @autoreleasepool {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        return (dev != nil) ? 1 : 0;
    }
}

const char* misarin_gpu_pt_backend_name(void) {
    return "Metal";
}

void* misarin_gpu_pt_create_context(void) {
    @autoreleasepool {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        if (dev == nil) {
            return nullptr;
        }
        id<MTLCommandQueue> queue = [dev newCommandQueue];
        if (queue == nil) {
            return nullptr;
        }

        NSString* src = [NSString stringWithUTF8String:kMetalPathTracerShaderSource];
        if (src == nil) {
            return nullptr;
        }
        NSError* err = nil;
        id<MTLLibrary> lib = [dev newLibraryWithSource:src options:nil error:&err];
        if (lib == nil) {
            return nullptr;
        }

        id<MTLComputePipelineState> psoClear = build_pipeline(dev, lib, @"pt_clear_accum");
        id<MTLComputePipelineState> psoTrace = build_pipeline(dev, lib, @"pt_trace_batch");
        id<MTLComputePipelineState> psoAtrous = build_pipeline(dev, lib, @"pt_atrous_step");
        id<MTLComputePipelineState> psoBloomH = build_pipeline(dev, lib, @"pt_bloom_extract_h");
        id<MTLComputePipelineState> psoBloomV = build_pipeline(dev, lib, @"pt_bloom_v_tonemap");

        if (!psoClear || !psoTrace || !psoAtrous || !psoBloomH || !psoBloomV) {
            return nullptr;
        }

        MisaRinMetalPtContext* ctx = [[MisaRinMetalPtContext alloc] init];
        if (ctx == nil) {
            return nullptr;
        }
        ctx->device = dev;
        ctx->queue = queue;
        ctx->psoClearAccum = psoClear;
        ctx->psoTraceBatch = psoTrace;
        ctx->psoAtrousStep = psoAtrous;
        ctx->psoBloomExtractH = psoBloomH;
        ctx->psoBloomVTonemap = psoBloomV;

        // 预分配最小占位共享缓冲，防止空场景绑定 nil buffer
        if (!ensure_shared_buffer_and_upload(dev, &ctx->bvhBuf, &ctx->bvhCapBytes, nullptr, 64u) ||
            !ensure_shared_buffer_and_upload(dev, &ctx->triBuf, &ctx->triCapBytes, nullptr, 112u) ||
            !ensure_shared_buffer_and_upload(dev, &ctx->skinBuf, &ctx->skinCapBytes, nullptr, 64u) ||
            !ensure_shared_buffer_and_upload(dev, &ctx->envBuf, &ctx->envCapBytes, nullptr, 64u)) {
            return nullptr;
        }

        return (__bridge_retained void*)ctx;
    }
}

void misarin_gpu_pt_destroy_context(void* ctx) {
    if (ctx == nullptr) {
        return;
    }
    @autoreleasepool {
        MisaRinMetalPtContext* owned = (__bridge_transfer MisaRinMetalPtContext*)ctx;
        (void)owned;
    }
}

int32_t misarin_gpu_pt_upload_scene(
    void*               ctx,
    const GpuBvhNode*   nodes,
    uint32_t            node_count,
    const GpuTriangle*  tris,
    uint32_t            tri_count,
    const uint8_t*      skin_rgba,
    uint32_t            skin_w,
    uint32_t            skin_h,
    const float*        env_rgba32f,
    uint32_t            env_w,
    uint32_t            env_h,
    uint64_t            scene_hash,
    uint64_t            env_hash
) {
    if (ctx == nullptr) {
        return 0;
    }
    @autoreleasepool {
        MisaRinMetalPtContext* c = (__bridge MisaRinMetalPtContext*)ctx;

        if (!c->hasScene || c->cachedSceneHash != scene_hash) {
            const size_t bvh_bytes = static_cast<size_t>(node_count) * sizeof(GpuBvhNode);
            const size_t tri_bytes = static_cast<size_t>(tri_count) * sizeof(GpuTriangle);
            const size_t skin_bytes = static_cast<size_t>(skin_w) * static_cast<size_t>(skin_h) * 4u;

            if (!ensure_shared_buffer_and_upload(c->device, &c->bvhBuf, &c->bvhCapBytes, nodes, bvh_bytes)) {
                return 0;
            }
            if (!ensure_shared_buffer_and_upload(c->device, &c->triBuf, &c->triCapBytes, tris, tri_bytes)) {
                return 0;
            }
            if (!ensure_shared_buffer_and_upload(c->device, &c->skinBuf, &c->skinCapBytes, skin_rgba, skin_bytes)) {
                return 0;
            }
            c->hasScene = true;
            c->cachedSceneHash = scene_hash;
        }

        if (!c->hasEnv || c->cachedEnvHash != env_hash) {
            const size_t env_bytes =
                static_cast<size_t>(env_w) * static_cast<size_t>(env_h) * 4u * sizeof(float);
            if (!ensure_shared_buffer_and_upload(c->device, &c->envBuf, &c->envCapBytes, env_rgba32f, env_bytes)) {
                return 0;
            }
            compute_horizon_color_from_env(env_rgba32f, env_w, env_h, c->horizonColor);
            c->hasEnv = true;
            c->cachedEnvHash = env_hash;
        }

        return 1;
    }
}

int32_t misarin_gpu_pt_render_batch(
    void*                       ctx,
    const GpuPathTraceUniforms* uniforms,
    uint8_t*                    out_rgba8,
    uint32_t                    out_bytes
) {
    if (ctx == nullptr || uniforms == nullptr || out_rgba8 == nullptr) {
        return 0;
    }
    const uint32_t width = uniforms->width;
    const uint32_t height = uniforms->height;
    if (width == 0u || height == 0u) {
        return 0;
    }
    const size_t required_bytes = static_cast<size_t>(width) * static_cast<size_t>(height) * 4u;
    if (static_cast<size_t>(out_bytes) < required_bytes) {
        return 0;
    }

    @autoreleasepool {
        MisaRinMetalPtContext* c = (__bridge MisaRinMetalPtContext*)ctx;
        bool resized = false;
        if (!ensure_framebuffer(c, width, height, &resized)) {
            return 0;
        }

        id<MTLCommandBuffer> cmd = [c->queue commandBuffer];
        if (cmd == nil) {
            return 0;
        }

        const uint32_t bw = max_u32(width / 2u, 1u);
        const uint32_t bh = max_u32(height / 2u, 1u);
        const bool enable_bloom = (uniforms->transparent_bg == 0u)
            && (uniforms->bloom_strength > 0.001f)
            && (width >= 4u)
            && (height >= 4u);

        MetalExtraParams extra{};
        extra.horizon_color[0] = c->horizonColor[0];
        extra.horizon_color[1] = c->horizonColor[1];
        extra.horizon_color[2] = c->horizonColor[2];
        extra.atrous_step = 1u;
        extra.bloom_mode = 0u;
        extra.bloom_w = bw;
        extra.bloom_h = bh;
        extra.use_bloom = enable_bloom ? 1u : 0u;

        // 1. 清零累积缓冲（reset_accum != 0 或帧尺寸变更时）
        if (uniforms->reset_accum != 0u || resized) {
            id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
            [enc setComputePipelineState:c->psoClearAccum];
            [enc setBytes:uniforms length:sizeof(GpuPathTraceUniforms) atIndex:0];
            [enc setBuffer:c->accumDiffuse offset:0 atIndex:1];
            [enc setBuffer:c->accumSpecular offset:0 atIndex:2];
            [enc setBuffer:c->gbufAlbedo offset:0 atIndex:3];
            [enc setBuffer:c->gbufNormalDepth offset:0 atIndex:4];
            [enc setBuffer:c->gbufTag offset:0 atIndex:5];
            dispatch_2d(enc, width, height, 16u, 16u);
            [enc endEncoding];
        }

        // 2. 主路径追踪批次核（batch_samples 样本循环累积）
        {
            id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
            [enc setComputePipelineState:c->psoTraceBatch];
            [enc setBytes:uniforms length:sizeof(GpuPathTraceUniforms) atIndex:0];
            [enc setBytes:&extra length:sizeof(MetalExtraParams) atIndex:1];
            [enc setBuffer:c->bvhBuf offset:0 atIndex:2];
            [enc setBuffer:c->triBuf offset:0 atIndex:3];
            [enc setBuffer:c->skinBuf offset:0 atIndex:4];
            [enc setBuffer:c->envBuf offset:0 atIndex:5];
            [enc setBuffer:c->accumDiffuse offset:0 atIndex:6];
            [enc setBuffer:c->accumSpecular offset:0 atIndex:7];
            [enc setBuffer:c->gbufAlbedo offset:0 atIndex:8];
            [enc setBuffer:c->gbufNormalDepth offset:0 atIndex:9];
            [enc setBuffer:c->gbufTag offset:0 atIndex:10];
            [enc setBuffer:c->denoiseDiffA offset:0 atIndex:11];
            [enc setBuffer:c->denoiseSpecA offset:0 atIndex:12];
            dispatch_2d(enc, width, height, 8u, 8u);
            [enc endEncoding];
        }

        // 3. 3 轮 A-Trous Albedo Demodulation 联合双边保边降噪（step = 1, 2, 4）
        id<MTLBuffer> finalDiff = c->denoiseDiffA;
        id<MTLBuffer> finalSpec = c->denoiseSpecA;
        if (uniforms->denoise_enabled != 0u) {
            const uint32_t steps[3] = {1u, 2u, 4u};
            id<MTLBuffer> srcD = c->denoiseDiffA;
            id<MTLBuffer> dstD = c->denoiseDiffB;
            id<MTLBuffer> srcS = c->denoiseSpecA;
            id<MTLBuffer> dstS = c->denoiseSpecB;
            for (int i = 0; i < 3; ++i) {
                extra.atrous_step = steps[i];
                id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
                [enc setComputePipelineState:c->psoAtrousStep];
                [enc setBytes:uniforms length:sizeof(GpuPathTraceUniforms) atIndex:0];
                [enc setBytes:&extra length:sizeof(MetalExtraParams) atIndex:1];
                [enc setBuffer:srcD offset:0 atIndex:2];
                [enc setBuffer:srcS offset:0 atIndex:3];
                [enc setBuffer:c->accumDiffuse offset:0 atIndex:4];
                [enc setBuffer:c->gbufNormalDepth offset:0 atIndex:5];
                [enc setBuffer:c->gbufTag offset:0 atIndex:6];
                [enc setBuffer:dstD offset:0 atIndex:7];
                [enc setBuffer:dstS offset:0 atIndex:8];
                dispatch_2d(enc, width, height, 16u, 16u);
                [enc endEncoding];

                id<MTLBuffer> tmpD = srcD;
                srcD = dstD;
                dstD = tmpD;
                id<MTLBuffer> tmpS = srcS;
                srcS = dstS;
                dstS = tmpS;
            }
            finalDiff = srcD;
            finalSpec = srcS;
        }

        // 4. HDR 线性合成 + 可分离高斯 Bloom（2 轮半分辨率 9-tap H/V）
        {
            extra.bloom_mode = 0u;
            id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
            [enc setComputePipelineState:c->psoBloomExtractH];
            [enc setBytes:uniforms length:sizeof(GpuPathTraceUniforms) atIndex:0];
            [enc setBytes:&extra length:sizeof(MetalExtraParams) atIndex:1];
            [enc setBuffer:finalDiff offset:0 atIndex:2];
            [enc setBuffer:finalSpec offset:0 atIndex:3];
            [enc setBuffer:c->gbufAlbedo offset:0 atIndex:4];
            [enc setBuffer:c->gbufTag offset:0 atIndex:5];
            [enc setBuffer:c->hdrLinear offset:0 atIndex:6];
            [enc setBuffer:c->bloomA offset:0 atIndex:7];
            [enc setBuffer:c->bloomB offset:0 atIndex:8];
            dispatch_2d(enc, width, height, 16u, 16u);
            [enc endEncoding];
        }

        if (enable_bloom) {
            // 4a. 降采样与亮部提取 (luma > 1.05) -> bloomA
            {
                extra.bloom_mode = 1u;
                id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
                [enc setComputePipelineState:c->psoBloomExtractH];
                [enc setBytes:uniforms length:sizeof(GpuPathTraceUniforms) atIndex:0];
                [enc setBytes:&extra length:sizeof(MetalExtraParams) atIndex:1];
                [enc setBuffer:finalDiff offset:0 atIndex:2];
                [enc setBuffer:finalSpec offset:0 atIndex:3];
                [enc setBuffer:c->gbufAlbedo offset:0 atIndex:4];
                [enc setBuffer:c->gbufTag offset:0 atIndex:5];
                [enc setBuffer:c->hdrLinear offset:0 atIndex:6];
                [enc setBuffer:c->bloomA offset:0 atIndex:7];
                [enc setBuffer:c->bloomB offset:0 atIndex:8];
                dispatch_2d(enc, bw, bh, 16u, 16u);
                [enc endEncoding];
            }

            // 4b. 两轮可分离 9-tap 高斯模糊（H -> bloomB, V -> bloomA）
            for (int iter = 0; iter < 2; ++iter) {
                extra.bloom_mode = 2u;
                id<MTLComputeCommandEncoder> encH = [cmd computeCommandEncoder];
                [encH setComputePipelineState:c->psoBloomExtractH];
                [encH setBytes:uniforms length:sizeof(GpuPathTraceUniforms) atIndex:0];
                [encH setBytes:&extra length:sizeof(MetalExtraParams) atIndex:1];
                [encH setBuffer:finalDiff offset:0 atIndex:2];
                [encH setBuffer:finalSpec offset:0 atIndex:3];
                [encH setBuffer:c->gbufAlbedo offset:0 atIndex:4];
                [encH setBuffer:c->gbufTag offset:0 atIndex:5];
                [encH setBuffer:c->hdrLinear offset:0 atIndex:6];
                [encH setBuffer:c->bloomA offset:0 atIndex:7];
                [encH setBuffer:c->bloomB offset:0 atIndex:8];
                dispatch_2d(encH, bw, bh, 16u, 16u);
                [encH endEncoding];

                extra.bloom_mode = 3u;
                id<MTLComputeCommandEncoder> encV = [cmd computeCommandEncoder];
                [encV setComputePipelineState:c->psoBloomExtractH];
                [encV setBytes:uniforms length:sizeof(GpuPathTraceUniforms) atIndex:0];
                [encV setBytes:&extra length:sizeof(MetalExtraParams) atIndex:1];
                [encV setBuffer:finalDiff offset:0 atIndex:2];
                [encV setBuffer:finalSpec offset:0 atIndex:3];
                [encV setBuffer:c->gbufAlbedo offset:0 atIndex:4];
                [encV setBuffer:c->gbufTag offset:0 atIndex:5];
                [encV setBuffer:c->hdrLinear offset:0 atIndex:6];
                [encV setBuffer:c->bloomA offset:0 atIndex:7];
                [encV setBuffer:c->bloomB offset:0 atIndex:8];
                dispatch_2d(encV, bw, bh, 16u, 16u);
                [encV endEncoding];
            }
        }

        // 5. Bloom 回加 + ACES Filmic + 亮度/对比度 + 精准 sRGB 输出 RGBA8
        {
            id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
            [enc setComputePipelineState:c->psoBloomVTonemap];
            [enc setBytes:uniforms length:sizeof(GpuPathTraceUniforms) atIndex:0];
            [enc setBytes:&extra length:sizeof(MetalExtraParams) atIndex:1];
            [enc setBuffer:c->hdrLinear offset:0 atIndex:2];
            [enc setBuffer:c->bloomA offset:0 atIndex:3];
            [enc setBuffer:finalDiff offset:0 atIndex:4];
            [enc setBuffer:c->gbufTag offset:0 atIndex:5];
            [enc setBuffer:c->outRgba8 offset:0 atIndex:6];
            dispatch_2d(enc, width, height, 16u, 16u);
            [enc endEncoding];
        }

        [cmd commit];
        [cmd waitUntilCompleted];

        if ([cmd status] != MTLCommandBufferStatusCompleted) {
            return 0;
        }

        const void* src = [c->outRgba8 contents];
        if (src == nullptr) {
            return 0;
        }
        memcpy(out_rgba8, src, required_bytes);
        return 1;
    }
}

} // extern "C"
