// MisaRin2 Windows Direct3D 11 Compute Shader (cs_5_0) GPU Path Tracing Backend
// Links exclusively against Windows system libraries: d3d11.lib + d3dcompiler.lib.
// Zero third-party dependencies, hardware-only D3D11 (never WARP), 100% aligned with
// gpu_pt_abi.h and crates/misa-rin-creative/src/bedrock_pathtracer.rs.

#include "gpu_pt_abi.h"

#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include <string>

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <d3d11.h>
#include <d3dcompiler.h>
#endif

namespace {

// ============================================================================
// 1. Shared Host/Shader Parameter Structures & Static Layout Assertions
// ============================================================================

struct alignas(16) PassParamsCB {
    uint32_t pass_mode;        // Sub-pass selector for BloomExtractH / BloomVTonemap
    int32_t  atrous_step;      // A-Trous stride: 1, 2, or 4
    uint32_t bloom_w;          // Half-resolution bloom width
    uint32_t bloom_h;          // Half-resolution bloom height

    float    inv_sample_count; // 1.0f / max(1, accumulated_samples)
    float    horizon_r;        // Precomputed HDR env horizon color R
    float    horizon_g;        // Precomputed HDR env horizon color G
    float    horizon_b;        // Precomputed HDR env horizon color B
};

static_assert(sizeof(PassParamsCB) == 32, "PassParamsCB must be 32 bytes (2 x float4)");
static_assert(sizeof(GpuPathTraceUniforms) == 304, "GpuPathTraceUniforms must be 304 bytes (19 x float4)");
static_assert(sizeof(GpuPathTraceUniforms) % 16 == 0, "UniformsCB must be 16-byte aligned");
static_assert(sizeof(GpuBvhNode) == 32, "GpuBvhNode must be 32 bytes");
static_assert(sizeof(GpuTriangle) == 112, "GpuTriangle must be 112 bytes");

// Precompute env horizon color from equirectangular HDRI matching CPU build_physical_sky_env.
[[maybe_unused]]
static void ComputeEnvHorizonColor(
    const float* env_rgba32f,
    uint32_t env_w,
    uint32_t env_h,
    float out_rgb[3]
) {
    out_rgb[0] = 0.0f;
    out_rgb[1] = 0.0f;
    out_rgb[2] = 0.0f;
    if (!env_rgba32f || env_w == 0 || env_h == 0) {
        return;
    }

    const float dirs[4][3] = {
        {  1.0f, 0.03f,  0.0f },
        { -1.0f, 0.03f,  0.0f },
        {  0.0f, 0.03f,  1.0f },
        {  0.0f, 0.03f, -1.0f },
    };
    constexpr float kPi  = 3.14159265358979323846f;
    constexpr float kTau = 6.28318530717958647692f;

    for (int i = 0; i < 4; ++i) {
        float dx = dirs[i][0];
        float dy = dirs[i][1];
        float dz = dirs[i][2];
        float len = std::sqrt(dx * dx + dy * dy + dz * dz);
        dx /= len;
        dy /= len;
        dz /= len;

        float phi = std::atan2(dz, dx);
        float u = phi / kTau;
        u -= std::floor(u);
        float cy = dy < -1.0f ? -1.0f : (dy > 1.0f ? 1.0f : dy);
        float v = std::acos(cy) / kPi;
        v = v < 0.0f ? 0.0f : (v > 1.0f ? 1.0f : v);

        float fx = u * static_cast<float>(env_w);
        float fy = v * static_cast<float>(env_h > 1 ? env_h - 1 : 0);
        uint32_t x0 = static_cast<uint32_t>(std::floor(fx)) % env_w;
        uint32_t x1 = (x0 + 1u) % env_w;
        uint32_t y0 = static_cast<uint32_t>(std::floor(fy));
        if (y0 >= env_h) {
            y0 = env_h - 1u;
        }
        uint32_t y1 = (y0 + 1u < env_h) ? (y0 + 1u) : (env_h - 1u);
        float tx = fx - std::floor(fx);
        float ty = fy - std::floor(fy);

        const float* c00 = env_rgba32f + (static_cast<size_t>(y0) * env_w + x0) * 4u;
        const float* c10 = env_rgba32f + (static_cast<size_t>(y0) * env_w + x1) * 4u;
        const float* c01 = env_rgba32f + (static_cast<size_t>(y1) * env_w + x0) * 4u;
        const float* c11 = env_rgba32f + (static_cast<size_t>(y1) * env_w + x1) * 4u;

        for (int c = 0; c < 3; ++c) {
            float top = c00[c] + (c10[c] - c00[c]) * tx;
            float bot = c01[c] + (c11[c] - c01[c]) * tx;
            out_rgb[c] += (top + (bot - top) * ty) * 0.25f;
        }
    }
}

// ============================================================================
// 2. Embedded HLSL Compute Shader Sources (cs_5_0)
//    Strictly split into compact ASCII chunks (< 7.5 KB each) to prevent
//    MSVC error C2026 (16,380-byte single string literal limit).
// ============================================================================

[[maybe_unused]]
static const char* const kHlslCommon = R"HLSL(
static const float PI_F = 3.14159265359;
static const float TAU_F = 6.28318530718;
static const float INDIRECT_RADIANCE_CLAMP = 6.0;

static const uint GPU_BVH_LEAF_FLAG  = 0x80000000u;
static const uint GPU_BVH_INDEX_MASK = 0x7FFFFFFFu;

static const uint GPU_GROUND_WATER_MIRROR               = 0u;
static const uint GPU_GROUND_WET_REFLECTIVE             = 1u;
static const uint GPU_GROUND_STUDIO_FLOOR               = 2u;
static const uint GPU_GROUND_MATTE_GROUND               = 3u;
static const uint GPU_GROUND_TRANSPARENT_SHADOW_CATCHER = 4u;

static const uint GPU_SKY_PHYSICAL       = 0u;
static const uint GPU_SKY_STUDIO_SOFTBOX = 1u;
static const uint GPU_SKY_NONE           = 2u;

static const uint SURFACE_TAG_SKY    = 0u;
static const uint SURFACE_TAG_MODEL  = 1u;
static const uint SURFACE_TAG_GROUND = 2u;

// 304 bytes = 19 x float4, strictly aligned to GpuPathTraceUniforms in gpu_pt_abi.h
cbuffer UniformsCB : register(b0) {
    uint   u_width;
    uint   u_height;
    uint   u_sample_offset;
    uint   u_batch_samples;

    uint   u_total_samples;
    uint   u_max_bounces;
    uint   u_seed;
    uint   u_reset_accum;

    float3 u_cam_pos;
    float  u_fov_tan_half;

    float3 u_cam_right;
    float  u_dof_radius;

    float3 u_cam_up;
    float  u_focus_dist;

    float3 u_cam_forward;
    float  u_ortho_scale;

    uint   u_tri_count;
    uint   u_bvh_count;
    uint   u_skin_width;
    uint   u_skin_height;

    float  u_u_scale;
    float  u_v_scale;
    uint   u_env_width;
    uint   u_env_height;

    float  u_ground_y;
    uint   u_ground_material;
    uint   u_show_ground;
    uint   u_transparent_bg;

    uint   u_sky_mode;
    float  u_atmosphere_density;
    float  u_extent;
    float  u_bevel_width;

    float  u_surface_roughness;
    float  u_surface_clearcoat;
    float  u_surface_metallic;
    float  u_edge_bevel;

    float  u_bloom_strength;
    float  u_brightness;
    float  u_contrast;
    uint   u_denoise_enabled;

    uint   u_light_count;
    uint   u_is_multi_view;
    uint   u_view_index;
    uint   u_pad_l0;

    // 3 x GpuAreaLight (each 2 x float4: [2*i] = dir.xyz, angular_radius; [2*i+1] = radiance.xyz, weight)
    float4 u_lights_raw[6];
};

cbuffer PassParamsCB : register(b1) {
    uint  p_pass_mode;
    int   p_atrous_step;
    uint  p_bloom_w;
    uint  p_bloom_h;

    float p_inv_sample_count;
    float p_horizon_r;
    float p_horizon_g;
    float p_horizon_b;
};

float luminance3(float3 c) {
    return c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722;
}

float max3(float3 v) {
    return max(v.x, max(v.y, v.z));
}

float3 safe_normalize(float3 v, float3 fallback) {
    float l2 = dot(v, v);
    if (l2 > 1e-12) {
        return v * rsqrt(l2);
    }
    return fallback;
}

float smoothstep_safe(float edge0, float edge1, float x) {
    float t = saturate((x - edge0) / max(edge1 - edge0, 1e-6));
    return t * t * (3.0 - 2.0 * t);
}

float3 clamp_radiance(float3 v, float max_luma) {
    if (!all(isfinite(v))) {
        return float3(0.0, 0.0, 0.0);
    }
    v = max(v, float3(0.0, 0.0, 0.0));
    float peak = max3(v);
    if (peak > max_luma && peak > 0.0) {
        return v * (max_luma / peak);
    }
    return v;
}

uint pcg_hash(uint input_val) {
    uint state = input_val * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

uint rng_init(uint x, uint y, uint sample_idx, uint seed) {
    uint s = x * 1973593129u
           + y * 927700009u
           + sample_idx * 266991397u
           + seed * 747796405u;
    return pcg_hash(s);
}

uint rng_next_u32(inout uint state) {
    state = state * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

float rng_next_f32(inout uint state) {
    return (float)(rng_next_u32(state) >> 8u) * (1.0 / 16777216.0);
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslClear = R"HLSL(
RWStructuredBuffer<float4> gAccumDiffuse    : register(u0);
RWStructuredBuffer<float4> gAccumSpecular   : register(u1);
RWStructuredBuffer<float4> gGbufAlbedo      : register(u2);
RWStructuredBuffer<float4> gGbufNormalDepth : register(u3);
RWStructuredBuffer<uint>   gGbufTag         : register(u4);
RWStructuredBuffer<float>  gAccumShadow     : register(u5);

[numthreads(8, 8, 1)]
void CSClearAccum(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= u_width || tid.y >= u_height) {
        return;
    }
    uint idx = tid.y * u_width + tid.x;
    gAccumDiffuse[idx]    = float4(0.0, 0.0, 0.0, 0.0);
    gAccumSpecular[idx]   = float4(0.0, 0.0, 0.0, 0.0);
    gGbufAlbedo[idx]      = float4(0.0, 0.0, 0.0, 0.0);
    gGbufNormalDepth[idx] = float4(0.0, 0.0, 0.0, 0.0);
    gGbufTag[idx]         = SURFACE_TAG_SKY;
    gAccumShadow[idx]     = 0.0;
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslPtSampling = R"HLSL(
struct GpuBvhNode {
    float3 bmin;
    uint   left_or_first;
    float3 bmax;
    uint   right_or_count;
};

struct GpuTriangle {
    float4 p0_u0;
    float4 p1_v0;
    float4 p2_u1;
    float4 normal_v1;
    float4 e0_u2;
    float4 e1_v2;
    uint4  flags_pad;
};

struct SurfaceHit {
    float  t;
    float3 position;
    float3 geo_normal;
    float3 shading_normal;
    float3 albedo;
};

StructuredBuffer<GpuBvhNode>  gBvhNodes  : register(t0);
StructuredBuffer<GpuTriangle> gTriangles : register(t1);
StructuredBuffer<uint>        gSkinRgba  : register(t2);
StructuredBuffer<float4>      gEnvMap    : register(t3);

RWStructuredBuffer<float4> gAccumDiffuse    : register(u0);
RWStructuredBuffer<float4> gAccumSpecular   : register(u1);
RWStructuredBuffer<float4> gGbufAlbedo      : register(u2);
RWStructuredBuffer<float4> gGbufNormalDepth : register(u3);
RWStructuredBuffer<uint>   gGbufTag         : register(u4);
RWStructuredBuffer<float>  gAccumShadow     : register(u5);
RWStructuredBuffer<float4> gDenoiseDiffOut  : register(u6);
RWStructuredBuffer<float4> gDenoiseSpecOut  : register(u7);

void build_orthonormal_basis(float3 n, out float3 t, out float3 b) {
    float s = (n.z >= 0.0) ? 1.0 : -1.0;
    float a = -1.0 / (s + n.z);
    float bv = n.x * n.y * a;
    t = float3(1.0 + s * n.x * n.x * a, s * bv, -s * n.x);
    b = float3(bv, s + n.y * n.y * a, -n.y);
}

float3 sample_cosine_hemisphere(float3 n, float u1, float u2) {
    float r = sqrt(clamp(u1, 0.0, 0.999999));
    float phi = TAU_F * u2;
    float x = r * cos(phi);
    float y = r * sin(phi);
    float z = sqrt(max(1.0 - r * r, 0.0));
    float3 t, b;
    build_orthonormal_basis(n, t, b);
    return safe_normalize(t * x + b * y + n * z, n);
}

float2 sample_concentric_disk(float u1, float u2) {
    float sx = 2.0 * u1 - 1.0;
    float sy = 2.0 * u2 - 1.0;
    if (sx == 0.0 && sy == 0.0) {
        return float2(0.0, 0.0);
    }
    float r, theta;
    if (abs(sx) > abs(sy)) {
        r = sx;
        theta = (PI_F * 0.25) * (sy / sx);
    } else {
        r = sy;
        theta = (PI_F * 0.5) - (PI_F * 0.25) * (sx / sy);
    }
    return float2(r * cos(theta), r * sin(theta));
}

float3 sample_cone_direction(float3 axis, float angular_radius, float u1, float u2) {
    if (angular_radius <= 1e-5) {
        return axis;
    }
    float cos_max = cos(angular_radius);
    float cos_theta = 1.0 - u1 * (1.0 - cos_max);
    float sin_theta = sqrt(max(1.0 - cos_theta * cos_theta, 0.0));
    float phi = TAU_F * u2;
    float3 t, b;
    build_orthonormal_basis(axis, t, b);
    return safe_normalize(t * (cos(phi) * sin_theta) + b * (sin(phi) * sin_theta) + axis * cos_theta, axis);
}

float3 fresnel_schlick(float cos_theta, float3 f0) {
    float m = saturate(1.0 - saturate(cos_theta));
    float m2 = m * m;
    float m5 = m2 * m2 * m;
    return f0 + (1.0 - f0) * m5;
}

float fresnel_schlick_scalar(float cos_theta, float f0) {
    float m = saturate(1.0 - saturate(cos_theta));
    float m2 = m * m;
    return f0 + (1.0 - f0) * (m2 * m2 * m);
}

float ggx_d(float ndoth, float alpha) {
    float a2 = max(alpha * alpha, 1e-6);
    float d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    return a2 / max(PI_F * d * d, 1e-7);
}

float smith_g1_ggx(float ndotx, float alpha) {
    float a2 = alpha * alpha;
    float ndotx2 = ndotx * ndotx;
    return 2.0 * ndotx / max(ndotx + sqrt(max(a2 + (1.0 - a2) * ndotx2, 1e-7)), 1e-7);
}

float smith_g_ggx(float ndotv, float ndotl, float alpha) {
    return smith_g1_ggx(ndotv, alpha) * smith_g1_ggx(ndotl, alpha);
}

float3 sample_ggx_half_vector(float3 n, float alpha, float u1, float u2) {
    float a2 = max(alpha * alpha, 1e-6);
    float u = clamp(u1, 1e-6, 0.999999);
    float cos_theta = sqrt(max((1.0 - u) / (1.0 + (a2 - 1.0) * u), 0.0));
    float sin_theta = sqrt(max(1.0 - cos_theta * cos_theta, 0.0));
    float phi = TAU_F * u2;
    float3 t, b;
    build_orthonormal_basis(n, t, b);
    return safe_normalize(t * (cos(phi) * sin_theta) + b * (sin(phi) * sin_theta) + n * cos_theta, n);
}

float srgb_to_linear_ch(float c) {
    return (c <= 0.04045) ? (c / 12.92) : pow(max((c + 0.055) / 1.055, 0.0), 2.4);
}

float3 sample_skin_nearest(float u, float v, out uint out_alpha) {
    if (u_skin_width == 0u || u_skin_height == 0u) {
        out_alpha = 255u;
        return float3(0.58, 0.60, 0.64);
    }
    int tu = clamp((int)floor(u * u_u_scale), 0, (int)u_skin_width - 1);
    int tv = clamp((int)floor(v * u_v_scale), 0, (int)u_skin_height - 1);
    uint packed = gSkinRgba[(uint)tv * u_skin_width + (uint)tu];
    out_alpha = (packed >> 24u) & 0xFFu;
    if (out_alpha < 128u) {
        return float3(0.0, 0.0, 0.0);
    }
    float r = (float)(packed & 0xFFu) * (1.0 / 255.0);
    float g = (float)((packed >> 8u) & 0xFFu) * (1.0 / 255.0);
    float b = (float)((packed >> 16u) & 0xFFu) * (1.0 / 255.0);
    return float3(srgb_to_linear_ch(r), srgb_to_linear_ch(g), srgb_to_linear_ch(b));
}

float3 sample_env(float3 dir) {
    if (u_env_width == 0u || u_env_height == 0u) {
        return float3(0.0, 0.0, 0.0);
    }
    float3 d = safe_normalize(dir, float3(0.0, 1.0, 0.0));
    float phi = (abs(d.x) + abs(d.z) > 1e-8) ? atan2(d.z, d.x) : 0.0;
    float u = phi / TAU_F;
    u = u - floor(u);
    float v = saturate(acos(clamp(d.y, -1.0, 1.0)) / PI_F);

    float fx = u * (float)u_env_width;
    float fy = v * (float)(u_env_height > 1u ? (u_env_height - 1u) : 0u);
    uint x0 = (uint)floor(fx) % u_env_width;
    uint x1 = (x0 + 1u) % u_env_width;
    uint y0 = min((uint)floor(fy), u_env_height - 1u);
    uint y1 = min(y0 + 1u, u_env_height - 1u);
    float tx = frac(fx);
    float ty = frac(fy);

    float3 c00 = gEnvMap[y0 * u_env_width + x0].rgb;
    float3 c10 = gEnvMap[y0 * u_env_width + x1].rgb;
    float3 c01 = gEnvMap[y1 * u_env_width + x0].rgb;
    float3 c11 = gEnvMap[y1 * u_env_width + x1].rgb;

    float3 top = lerp(c00, c10, tx);
    float3 bot = lerp(c01, c11, tx);
    return lerp(top, bot, ty);
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslPtBevelAndPrimitives = R"HLSL(
float3 safe_inv_dir(float3 d) {
    return float3(
        abs(d.x) > 1e-12 ? (1.0 / d.x) : (d.x >= 0.0 ? 1e12 : -1e12),
        abs(d.y) > 1e-12 ? (1.0 / d.y) : (d.y >= 0.0 ? 1e12 : -1e12),
        abs(d.z) > 1e-12 ? (1.0 / d.z) : (d.z >= 0.0 ? 1e12 : -1e12)
    );
}

bool aabb_hit(float3 bmin, float3 bmax, float3 origin, float3 inv_dir, float t_min, float t_max, out float t_enter_out) {
    float3 t0 = (bmin - origin) * inv_dir;
    float3 t1 = (bmax - origin) * inv_dir;
    float3 tsmaller = min(t0, t1);
    float3 tbigger  = max(t0, t1);
    float t_enter = max(t_min, max(tsmaller.x, max(tsmaller.y, tsmaller.z)));
    float t_exit  = min(t_max, min(tbigger.x, min(tbigger.y, tbigger.z)));
    t_enter_out = t_enter;
    return t_enter <= t_exit;
}

bool moller_trumbore(
    float3 origin, float3 dir,
    float3 p0, float3 e0, float3 e1,
    float t_min, float t_max,
    out float out_t, out float out_b1, out float out_b2
) {
    out_t = 0.0;
    out_b1 = 0.0;
    out_b2 = 0.0;
    float3 pvec = cross(dir, e1);
    float det = dot(e0, pvec);
    if (abs(det) < 1e-8) {
        return false;
    }
    float inv_det = 1.0 / det;
    float3 tvec = origin - p0;
    float u = dot(tvec, pvec) * inv_det;
    if (u < 0.0 || u > 1.0) {
        return false;
    }
    float3 qvec = cross(tvec, e0);
    float v = dot(dir, qvec) * inv_det;
    if (v < 0.0 || (u + v) > 1.0) {
        return false;
    }
    float t = dot(e1, qvec) * inv_det;
    if (t > t_min && t < t_max) {
        out_t = t;
        out_b1 = u;
        out_b2 = v;
        return true;
    }
    return false;
}

float3 eval_bevel_edge_tilt(
    float3 ea, float3 eb, float3 opp, float wk,
    float3 centroid_p, float3 geo_n, float bevel_width
) {
    float3 ev = eb - ea;
    float elen = length(ev);
    if (elen <= 1e-6) {
        return float3(0.0, 0.0, 0.0);
    }
    float area2 = length(cross(ev, opp - ea));
    float h = area2 / elen;
    if (h <= 1e-5) {
        return float3(0.0, 0.0, 0.0);
    }
    float effective_w = min(bevel_width, h * 0.28);
    float dist = wk * h;
    if (dist >= effective_w) {
        return float3(0.0, 0.0, 0.0);
    }
    float3 out_dir = safe_normalize(cross(ev, geo_n), float3(0.0, 0.0, 0.0));
    float3 mid = (ea + eb) * 0.5;
    if (dot(out_dir, mid - centroid_p) < 0.0) {
        out_dir = -out_dir;
    }
    float t = 1.0 - dist / effective_w;
    float sm = t * t * (3.0 - 2.0 * t);
    return out_dir * sm;
}

float3 compute_bevel_normal(GpuTriangle tri, float b1, float b2) {
    float3 geo_n = tri.normal_v1.xyz;
    uint flags = tri.flags_pad.x;
    if (flags == 0u || u_edge_bevel <= 1e-4 || u_bevel_width <= 1e-5) {
        return geo_n;
    }
    float3 p0 = tri.p0_u0.xyz;
    float3 p1 = tri.p1_v0.xyz;
    float3 p2 = tri.p2_u1.xyz;
    float3 centroid_p = (p0 + p1 + p2) * (1.0 / 3.0);
    float3 tilt = float3(0.0, 0.0, 0.0);

    if ((flags & 1u) != 0u) {
        tilt += eval_bevel_edge_tilt(p1, p2, p0, 1.0 - b1 - b2, centroid_p, geo_n, u_bevel_width);
    }
    if ((flags & 2u) != 0u) {
        tilt += eval_bevel_edge_tilt(p2, p0, p1, b1, centroid_p, geo_n, u_bevel_width);
    }
    if ((flags & 4u) != 0u) {
        tilt += eval_bevel_edge_tilt(p0, p1, p2, b2, centroid_p, geo_n, u_bevel_width);
    }

    float tilt_l2 = dot(tilt, tilt);
    if (tilt_l2 <= 1e-8) {
        return geo_n;
    }
    float tilt_len = sqrt(tilt_l2);
    if (tilt_len > 1.0) {
        tilt /= tilt_len;
    }
    float max_tilt = 0.325 * u_edge_bevel;
    return safe_normalize(geo_n + tilt * max_tilt, geo_n);
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslPtBvhTraversal = R"HLSL(
bool bvh_intersect(float3 origin, float3 dir, float t_min, float t_max, out SurfaceHit hit) {
    hit.t = t_max;
    hit.position = float3(0.0, 0.0, 0.0);
    hit.geo_normal = float3(0.0, 1.0, 0.0);
    hit.shading_normal = float3(0.0, 1.0, 0.0);
    hit.albedo = float3(0.0, 0.0, 0.0);

    if (u_bvh_count == 0u || u_tri_count == 0u) {
        return false;
    }

    float3 inv_dir = safe_inv_dir(dir);
    uint stack[64];
    uint sp = 0u;
    stack[sp++] = 0u;

    float best_t = t_max;
    uint best_tri = 0u;
    float best_b1 = 0.0;
    float best_b2 = 0.0;
    float3 best_albedo = float3(0.0, 0.0, 0.0);
    bool has_hit = false;

    [loop]
    while (sp > 0u) {
        uint node_idx = stack[--sp];
        if (node_idx >= u_bvh_count) {
            continue;
        }
        GpuBvhNode node = gBvhNodes[node_idx];
        float node_t_enter;
        if (!aabb_hit(node.bmin, node.bmax, origin, inv_dir, t_min, best_t, node_t_enter)) {
            continue;
        }
        if ((node.right_or_count & GPU_BVH_LEAF_FLAG) != 0u) {
            uint first = node.left_or_first;
            uint count = node.right_or_count & GPU_BVH_INDEX_MASK;
            [loop]
            for (uint i = 0u; i < count; ++i) {
                uint tri_idx = first + i;
                if (tri_idx >= u_tri_count) {
                    break;
                }
                GpuTriangle tri = gTriangles[tri_idx];
                float t_hit, b1, b2;
                if (moller_trumbore(origin, dir, tri.p0_u0.xyz, tri.e0_u2.xyz, tri.e1_v2.xyz, t_min, best_t, t_hit, b1, b2)) {
                    float w0 = 1.0 - b1 - b2;
                    float tu = w0 * tri.p0_u0.w + b1 * tri.p2_u1.w + b2 * tri.e0_u2.w;
                    float tv = w0 * tri.p1_v0.w + b1 * tri.normal_v1.w + b2 * tri.e1_v2.w;
                    uint alpha8;
                    float3 rgb = sample_skin_nearest(tu, tv, alpha8);
                    if (alpha8 < 128u) {
                        continue;
                    }
                    best_t = t_hit;
                    best_tri = tri_idx;
                    best_b1 = b1;
                    best_b2 = b2;
                    best_albedo = rgb;
                    has_hit = true;
                }
            }
        } else {
            uint left_idx  = node.left_or_first;
            uint right_idx = node.right_or_count & GPU_BVH_INDEX_MASK;
            float t_left = 1e30;
            float t_right = 1e30;
            bool hit_left = (left_idx < u_bvh_count)
                && aabb_hit(gBvhNodes[left_idx].bmin, gBvhNodes[left_idx].bmax, origin, inv_dir, t_min, best_t, t_left);
            bool hit_right = (right_idx < u_bvh_count)
                && aabb_hit(gBvhNodes[right_idx].bmin, gBvhNodes[right_idx].bmax, origin, inv_dir, t_min, best_t, t_right);
            if (hit_left && hit_right) {
                if (t_left <= t_right) {
                    if (sp < 64u) stack[sp++] = right_idx;
                    if (sp < 64u) stack[sp++] = left_idx;
                } else {
                    if (sp < 64u) stack[sp++] = left_idx;
                    if (sp < 64u) stack[sp++] = right_idx;
                }
            } else if (hit_left) {
                if (sp < 64u) stack[sp++] = left_idx;
            } else if (hit_right) {
                if (sp < 64u) stack[sp++] = right_idx;
            }
        }
    }

    if (!has_hit) {
        return false;
    }

    GpuTriangle win_tri = gTriangles[best_tri];
    float3 geo_n = win_tri.normal_v1.xyz;
    float3 shade_n = compute_bevel_normal(win_tri, best_b1, best_b2);
    if (dot(geo_n, dir) > 0.0) {
        geo_n = -geo_n;
        shade_n = -shade_n;
    }
    if (dot(shade_n, geo_n) < 0.05) {
        shade_n = geo_n;
    }

    hit.t = best_t;
    hit.position = origin + dir * best_t;
    hit.geo_normal = geo_n;
    hit.shading_normal = shade_n;
    hit.albedo = best_albedo;
    return true;
}

bool bvh_occluded(float3 origin, float3 dir, float t_min, float t_max) {
    if (u_bvh_count == 0u || u_tri_count == 0u) {
        return false;
    }

    float3 inv_dir = safe_inv_dir(dir);
    uint stack[64];
    uint sp = 0u;
    stack[sp++] = 0u;

    [loop]
    while (sp > 0u) {
        uint node_idx = stack[--sp];
        if (node_idx >= u_bvh_count) {
            continue;
        }
        GpuBvhNode node = gBvhNodes[node_idx];
        float node_t_enter;
        if (!aabb_hit(node.bmin, node.bmax, origin, inv_dir, t_min, t_max, node_t_enter)) {
            continue;
        }
        if ((node.right_or_count & GPU_BVH_LEAF_FLAG) != 0u) {
            uint first = node.left_or_first;
            uint count = node.right_or_count & GPU_BVH_INDEX_MASK;
            [loop]
            for (uint i = 0u; i < count; ++i) {
                uint tri_idx = first + i;
                if (tri_idx >= u_tri_count) {
                    break;
                }
                GpuTriangle tri = gTriangles[tri_idx];
                float t_hit, b1, b2;
                if (moller_trumbore(origin, dir, tri.p0_u0.xyz, tri.e0_u2.xyz, tri.e1_v2.xyz, t_min, t_max, t_hit, b1, b2)) {
                    float w0 = 1.0 - b1 - b2;
                    float tu = w0 * tri.p0_u0.w + b1 * tri.p2_u1.w + b2 * tri.e0_u2.w;
                    float tv = w0 * tri.p1_v0.w + b1 * tri.normal_v1.w + b2 * tri.e1_v2.w;
                    uint alpha8;
                    sample_skin_nearest(tu, tv, alpha8);
                    if (alpha8 < 128u) {
                        continue;
                    }
                    return true;
                }
            }
        } else {
            uint left_idx  = node.left_or_first;
            uint right_idx = node.right_or_count & GPU_BVH_INDEX_MASK;
            if (sp < 64u) stack[sp++] = right_idx;
            if (sp < 64u) stack[sp++] = left_idx;
        }
    }
    return false;
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslPtGround = R"HLSL(
struct GroundEval {
    float3 albedo;
    float3 normal;
    float  roughness;
    float3 f0;
    float  fog_blend;
    float3 fog_color;
};

float hash21(int x, int y, uint seed) {
    uint h = (asuint(x) * 374761393u)
           ^ (asuint(y) * 668265263u)
           ^ (seed * 1597334677u);
    h = pcg_hash(h);
    return (float)(h >> 8u) * (1.0 / 16777216.0);
}

float value_noise_2d(float x, float z, uint seed) {
    int ix = (int)floor(x);
    int iz = (int)floor(z);
    float fx = x - (float)ix;
    float fz = z - (float)iz;
    float ux = fx * fx * (3.0 - 2.0 * fx);
    float uz = fz * fz * (3.0 - 2.0 * fz);
    float n00 = hash21(ix, iz, seed);
    float n10 = hash21(ix + 1, iz, seed);
    float n01 = hash21(ix, iz + 1, seed);
    float n11 = hash21(ix + 1, iz + 1, seed);
    float nx0 = lerp(n00, n10, ux);
    float nx1 = lerp(n01, n11, ux);
    return lerp(nx0, nx1, uz);
}

float fbm_2d(float x, float z, uint seed) {
    float sum = 0.0;
    float amp = 0.55;
    [unroll]
    for (uint oct = 0u; oct < 4u; ++oct) {
        sum += amp * value_noise_2d(x, z, seed + oct * 1319u);
        float nx = x * 1.92 - z * 0.74 + 11.7;
        float nz = x * 0.74 + z * 1.92 - 7.3;
        x = nx;
        z = nz;
        amp *= 0.48;
    }
    return sum;
}

float3 get_horizon_color() {
    if (u_sky_mode == GPU_SKY_STUDIO_SOFTBOX) {
        return float3(0.09, 0.10, 0.12);
    }
    if (u_sky_mode == GPU_SKY_NONE) {
        return float3(0.035, 0.038, 0.045);
    }
    return float3(p_horizon_r, p_horizon_g, p_horizon_b);
}

GroundEval evaluate_ground_material(float3 hit_pos) {
    GroundEval g;
    float inv_ext = 1.0 / max(u_extent, 1.0);
    float px = hit_pos.x * inv_ext;
    float pz = hit_pos.z * inv_ext;
    float radial = sqrt(px * px + pz * pz);
    float atmo = u_atmosphere_density;
    float3 hcol = get_horizon_color();

    if (u_ground_material == GPU_GROUND_WATER_MIRROR) {
        float wave_atten = 1.0 / (1.0 + radial * 0.14);
        float near_calm = smoothstep_safe(0.15, 2.2, radial) * 0.55 + 0.45;
        float amp = 0.014 * wave_atten * near_calm;
        float dx = cos(px * 7.5 + pz * 2.1) * 0.45
                 + cos(px * 15.2 - pz * 9.8) * 0.30
                 + sin(px * 27.0 + pz * 19.0) * 0.15
                 + (value_noise_2d(px * 6.0 + 0.05, pz * 6.0, u_seed)
                  - value_noise_2d(px * 6.0 - 0.05, pz * 6.0, u_seed)) * 1.4;
        float dz = cos(pz * 8.3 - px * 2.9) * 0.45
                 + sin(pz * 14.1 + px * 11.2) * 0.30
                 + cos(pz * 25.0 - px * 17.5) * 0.15
                 + (value_noise_2d(px * 6.0, pz * 6.0 + 0.05, u_seed)
                  - value_noise_2d(px * 6.0, pz * 6.0 - 0.05, u_seed)) * 1.4;
        g.albedo = float3(0.016, 0.032, 0.048);
        g.normal = safe_normalize(float3(-dx * amp, 1.0, -dz * amp), float3(0.0, 1.0, 0.0));
        g.roughness = 0.025;
        g.f0 = float3(0.02, 0.02, 0.02);
        g.fog_blend = clamp(1.0 - exp(-radial * (0.015 + atmo * 0.055)), 0.0, 0.96);
        g.fog_color = hcol;
    } else if (u_ground_material == GPU_GROUND_WET_REFLECTIVE) {
        float puddle_n = fbm_2d(px * 1.15, pz * 1.15, u_seed + 313u);
        float puddle = smoothstep_safe(0.45, 0.62, puddle_n);
        float micro = fbm_2d(px * 8.5, pz * 8.5, u_seed + 773u);
        float eps = 0.04;
        float gx = fbm_2d((px + eps) * 8.5, pz * 8.5, u_seed + 773u) - micro;
        float gz = fbm_2d(px * 8.5, (pz + eps) * 8.5, u_seed + 773u) - micro;
        float bump_amp = (1.0 - puddle) * 0.28 + puddle * 0.015;
        float3 slate_base = float3(0.068, 0.072, 0.082) * (0.82 + 0.35 * micro);
        g.albedo = slate_base * (1.0 - puddle * 0.52);
        g.normal = safe_normalize(float3(-gx * bump_amp, 1.0, -gz * bump_amp), float3(0.0, 1.0, 0.0));
        g.roughness = 0.28 * (1.0 - puddle) + 0.03 * puddle;
        float f0s = 0.035 + 0.01 * puddle;
        g.f0 = float3(f0s, f0s, f0s);
        g.fog_blend = clamp(1.0 - exp(-radial * (0.022 + atmo * 0.068)), 0.0, 0.98);
        g.fog_color = hcol;
    } else if (u_ground_material == GPU_GROUND_STUDIO_FLOOR) {
        g.albedo = (u_sky_mode == GPU_SKY_STUDIO_SOFTBOX)
            ? float3(0.055, 0.060, 0.070)
            : float3(0.13, 0.135, 0.145);
        g.normal = float3(0.0, 1.0, 0.0);
        g.roughness = 0.14;
        g.f0 = float3(0.04, 0.04, 0.04);
        g.fog_blend = smoothstep_safe(2.2, 16.0, radial);
        g.fog_color = hcol;
    } else if (u_ground_material == GPU_GROUND_MATTE_GROUND) {
        float grain = fbm_2d(px * 3.2, pz * 3.2, u_seed + 557u);
        g.albedo = float3(0.21, 0.23, 0.20) * (0.86 + 0.26 * grain);
        g.normal = float3(0.0, 1.0, 0.0);
        g.roughness = 0.85;
        g.f0 = float3(0.025, 0.025, 0.025);
        g.fog_blend = clamp(1.0 - exp(-radial * (0.035 + atmo * 0.085)), 0.0, 0.99);
        g.fog_color = hcol;
    } else {
        g.albedo = float3(0.92, 0.92, 0.92);
        g.normal = float3(0.0, 1.0, 0.0);
        g.roughness = 0.9;
        g.f0 = float3(0.02, 0.02, 0.02);
        g.fog_blend = 0.0;
        g.fog_color = float3(0.0, 0.0, 0.0);
    }
    return g;
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslPtNee = R"HLSL(
void eval_model_nee(
    SurfaceHit hit, float3 wo, float ray_eps, inout uint rng,
    out float3 diff_irrad, out float3 spec_rad
) {
    float3 n = hit.shading_normal;
    float ndotv = max(dot(n, wo), 1e-4);
    float roughness = u_surface_roughness;
    float metallic  = u_surface_metallic;
    float clearcoat = u_surface_clearcoat;
    float alpha = max(roughness * roughness, 0.0025);
    float coat_alpha = 0.08 * 0.08;
    float3 f0 = hit.albedo * metallic + float3(0.04, 0.04, 0.04) * (1.0 - metallic);

    diff_irrad = float3(0.0, 0.0, 0.0);
    spec_rad   = float3(0.0, 0.0, 0.0);
    float3 shadow_origin = hit.position + hit.geo_normal * ray_eps;

    uint lcount = min(u_light_count, 3u);
    [loop]
    for (uint li = 0u; li < lcount; ++li) {
        float4 l_dir_ang = u_lights_raw[li * 2u];
        float4 l_rad_wt  = u_lights_raw[li * 2u + 1u];
        float3 wi = sample_cone_direction(l_dir_ang.xyz, l_dir_ang.w, rng_next_f32(rng), rng_next_f32(rng));
        float ndotl = dot(n, wi);
        if (ndotl <= 1e-4 || dot(hit.geo_normal, wi) <= 0.0) {
            continue;
        }
        if (bvh_occluded(shadow_origin, wi, ray_eps, 1e6)) {
            continue;
        }

        float3 h = safe_normalize(wo + wi, n);
        float ndoth = max(dot(n, h), 0.0);
        float vdoth = max(dot(wo, h), 0.0);

        float3 f = fresnel_schlick(vdoth, f0);
        float d = ggx_d(ndoth, alpha);
        float g = smith_g_ggx(ndotv, ndotl, alpha);
        float3 spec_brdf = f * (d * g / max(4.0 * ndotv * ndotl, 1e-5));

        float3 coat_spec = float3(0.0, 0.0, 0.0);
        float coat_attenuation = 1.0;
        if (clearcoat > 0.001) {
            float fc = fresnel_schlick_scalar(vdoth, 0.04) * clearcoat;
            float dc = ggx_d(ndoth, coat_alpha);
            float gc = smith_g_ggx(ndotv, ndotl, coat_alpha);
            float cs = fc * dc * gc / max(4.0 * ndotv * ndotl, 1e-5);
            coat_spec = float3(cs, cs, cs);
            coat_attenuation = 1.0 - fc * 0.5;
        }

        float3 kd = (1.0 - f) * (1.0 - metallic) * coat_attenuation;
        float3 l_i = l_rad_wt.xyz * ndotl;
        diff_irrad += kd * (l_i * (1.0 / PI_F));
        spec_rad   += (spec_brdf * coat_attenuation + coat_spec) * l_i;
    }
}

void eval_ground_nee(
    float3 hit_pos, GroundEval g, float3 wo, float ray_eps, inout uint rng,
    out float3 diff_rad, out float3 spec_rad
) {
    float3 n = g.normal;
    float ndotv = max(dot(n, wo), 1e-4);
    float alpha = max(g.roughness * g.roughness, 0.0006);
    float3 shadow_origin = hit_pos + float3(0.0, ray_eps, 0.0);

    diff_rad = float3(0.0, 0.0, 0.0);
    spec_rad = float3(0.0, 0.0, 0.0);

    uint lcount = min(u_light_count, 3u);
    [loop]
    for (uint li = 0u; li < lcount; ++li) {
        float4 l_dir_ang = u_lights_raw[li * 2u];
        float4 l_rad_wt  = u_lights_raw[li * 2u + 1u];
        float3 wi = sample_cone_direction(l_dir_ang.xyz, l_dir_ang.w, rng_next_f32(rng), rng_next_f32(rng));
        float ndotl = dot(n, wi);
        if (ndotl <= 1e-4 || wi.y <= 0.0) {
            continue;
        }
        if (bvh_occluded(shadow_origin, wi, ray_eps, 1e6)) {
            continue;
        }

        float3 h = safe_normalize(wo + wi, n);
        float ndoth = max(dot(n, h), 0.0);
        float vdoth = max(dot(wo, h), 0.0);
        float3 f = fresnel_schlick(vdoth, g.f0);
        float d = ggx_d(ndoth, alpha);
        float g_term = smith_g_ggx(ndotv, ndotl, alpha);
        float3 spec_brdf = f * (d * g_term / max(4.0 * ndotv * ndotl, 1e-5));
        float3 kd = 1.0 - f;
        float3 l_i = l_rad_wt.xyz * ndotl;
        diff_rad += g.albedo * kd * (l_i * (1.0 / PI_F));
        spec_rad += clamp_radiance(spec_brdf * l_i, 18.0);
    }
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslPtIndirect = R"HLSL(
struct SampleOutput {
    float3 diffuse_irrad;
    float3 specular;
    float3 albedo;
    float3 normal;
    float  depth;
    float  alpha;
    float  shadow_catch;
    uint   tag;
};

float3 trace_indirect_radiance(float3 ray_origin, float3 ray_dir, float ray_eps, inout uint rng) {
    float roughness = u_surface_roughness;
    float metallic  = u_surface_metallic;
    float clearcoat = u_surface_clearcoat;

    float3 throughput = float3(1.0, 1.0, 1.0);
    float3 radiance   = float3(0.0, 0.0, 0.0);
    uint remaining_bounces = max((u_max_bounces > 0u) ? (u_max_bounces - 1u) : 1u, 1u);

    [loop]
    for (uint bounce = 0u; bounce < remaining_bounces; ++bounce) {
        SurfaceHit hit;
        bool has_model = bvh_intersect(ray_origin, ray_dir, ray_eps, 1e6, hit);
        float max_t = has_model ? hit.t : 1e6;

        bool has_ground = false;
        float gt = 1e6;
        if (u_show_ground != 0u
            && u_ground_material != GPU_GROUND_TRANSPARENT_SHADOW_CATCHER
            && ray_dir.y < -1e-5) {
            float t_plane = (u_ground_y - ray_origin.y) / ray_dir.y;
            if (t_plane > ray_eps && t_plane < max_t) {
                has_ground = true;
                gt = t_plane;
            }
        }

        if (has_ground) {
            float3 hit_pos = ray_origin + ray_dir * gt;
            GroundEval g = evaluate_ground_material(hit_pos);
            float3 wo = -ray_dir;
            float3 gd, gs;
            eval_ground_nee(hit_pos, g, wo, ray_eps, rng, gd, gs);
            float3 direct = (gd + gs) * (1.0 - g.fog_blend) + g.fog_color * g.fog_blend;
            radiance += throughput * clamp_radiance(direct, INDIRECT_RADIANCE_CLAMP);

            if (bounce + 1u >= remaining_bounces) {
                break;
            }
            float3 f_avg = fresnel_schlick(max(dot(g.normal, wo), 0.0), g.f0);
            float p_spec = clamp(max3(f_avg), 0.1, 0.92);
            if (rng_next_f32(rng) < p_spec) {
                float alpha = max(g.roughness * g.roughness, 0.0006);
                float3 h = sample_ggx_half_vector(g.normal, alpha, rng_next_f32(rng), rng_next_f32(rng));
                float3 wi = reflect(-wo, h);
                if (wi.y <= 0.001) {
                    break;
                }
                float vdoth = max(dot(wo, h), 1e-4);
                float3 f = fresnel_schlick(vdoth, g.f0);
                throughput *= (f / p_spec) * (1.0 - g.fog_blend);
                ray_origin = hit_pos + float3(0.0, ray_eps, 0.0);
                ray_dir = wi;
            } else {
                float3 wi = sample_cosine_hemisphere(g.normal, rng_next_f32(rng), rng_next_f32(rng));
                throughput *= (g.albedo * (1.0 - f_avg) / (1.0 - p_spec)) * (1.0 - g.fog_blend);
                ray_origin = hit_pos + float3(0.0, ray_eps, 0.0);
                ray_dir = wi;
            }
        } else if (has_model) {
            float3 wo = -ray_dir;
            float3 diff_irrad, spec_rad;
            eval_model_nee(hit, wo, ray_eps, rng, diff_irrad, spec_rad);
            float3 direct = diff_irrad * hit.albedo + spec_rad;
            radiance += throughput * clamp_radiance(direct, INDIRECT_RADIANCE_CLAMP);

            if (bounce + 1u >= remaining_bounces) {
                break;
            }
            float max_tp = max3(throughput);
            if (max_tp < 0.02) {
                break;
            }
            float rr = clamp(max_tp, 0.15, 0.95);
            if (bounce >= 1u) {
                if (rng_next_f32(rng) > rr) {
                    break;
                }
                throughput /= rr;
            }

            float3 n = hit.shading_normal;
            float3 f0 = hit.albedo * metallic + float3(0.04, 0.04, 0.04) * (1.0 - metallic);
            float3 f_est = fresnel_schlick(max(dot(n, wo), 0.0), f0);
            float p_spec = clamp(max3(f_est) + clearcoat * 0.25, 0.1, 0.9);
            if (rng_next_f32(rng) < p_spec) {
                float alpha = max(roughness * roughness, 0.0025);
                float3 h = sample_ggx_half_vector(n, alpha, rng_next_f32(rng), rng_next_f32(rng));
                float3 wi = reflect(-wo, h);
                float wn = dot(wi, hit.geo_normal);
                if (wn <= 0.002) {
                    wi = safe_normalize(wi - hit.geo_normal * (wn - 0.02), hit.geo_normal);
                }
                float vdoth = max(dot(wo, h), 1e-4);
                float3 f = fresnel_schlick(vdoth, f0);
                throughput *= f / p_spec;
                ray_origin = hit.position + hit.geo_normal * ray_eps;
                ray_dir = wi;
            } else {
                float3 wi = sample_cosine_hemisphere(n, rng_next_f32(rng), rng_next_f32(rng));
                if (dot(wi, hit.geo_normal) <= 0.001) {
                    break;
                }
                throughput *= hit.albedo * (1.0 - metallic) * (1.0 - f_est) / (1.0 - p_spec);
                ray_origin = hit.position + hit.geo_normal * ray_eps;
                ray_dir = wi;
            }
        } else {
            float3 env_rad = sample_env(ray_dir);
            radiance += throughput * clamp_radiance(env_rad, INDIRECT_RADIANCE_CLAMP * 2.5);
            break;
        }
    }

    return radiance;
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslPtPrimaryA = R"HLSL(
// Unified single indirect call site avoids 5x FXC inlining and maximizes warp coherence
SampleOutput trace_primary_sample(float3 ray_origin, float3 ray_dir, float ray_eps, inout uint rng) {
    SampleOutput out_s;
    out_s.diffuse_irrad = float3(0.0, 0.0, 0.0);
    out_s.specular      = float3(0.0, 0.0, 0.0);
    out_s.albedo        = float3(1.0, 1.0, 1.0);
    out_s.normal        = -ray_dir;
    out_s.depth         = 1e5;
    out_s.alpha         = 0.0;
    out_s.shadow_catch  = 0.0;
    out_s.tag           = SURFACE_TAG_SKY;

    SurfaceHit hit;
    bool has_model = bvh_intersect(ray_origin, ray_dir, ray_eps, 1e6, hit);
    float max_t = has_model ? hit.t : 1e6;

    bool has_ground = false;
    float gt = 1e6;
    if (u_show_ground != 0u && ray_dir.y < -1e-5) {
        float t_plane = (u_ground_y - ray_origin.y) / ray_dir.y;
        if (t_plane > ray_eps && t_plane < max_t) {
            has_ground = true;
            gt = t_plane;
        }
    }

    bool   do_bounce      = false;
    float3 bounce_ro      = float3(0.0, 0.0, 0.0);
    float3 bounce_rd      = float3(0.0, 1.0, 0.0);
    float3 bounce_weight  = float3(0.0, 0.0, 0.0);
    float  bounce_clamp   = 1e30;
    bool   bounce_to_diff = false;

    if (has_ground) {
        float3 hit_pos = ray_origin + ray_dir * gt;

        if (u_ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER && u_transparent_bg != 0u) {
            float3 shadow_origin = hit_pos + float3(0.0, ray_eps, 0.0);
            float direct_occ = 0.0;
            float weight_sum = 0.0;
            uint lcount = min(u_light_count, 3u);
            [loop]
            for (uint li = 0u; li < lcount; ++li) {
                float4 l_dir_ang = u_lights_raw[li * 2u];
                float4 l_rad_wt  = u_lights_raw[li * 2u + 1u];
                float w = max(luminance3(l_rad_wt.xyz), 0.1);
                float3 wi = sample_cone_direction(l_dir_ang.xyz, max(l_dir_ang.w, 0.05), rng_next_f32(rng), rng_next_f32(rng));
                if (wi.y > 0.0 && bvh_occluded(shadow_origin, wi, ray_eps, u_extent * 16.0)) {
                    direct_occ += w;
                }
                weight_sum += w;
            }
            float direct_ratio = (weight_sum > 0.0) ? (direct_occ / weight_sum) : 0.0;

            float3 ao_dir = sample_cosine_hemisphere(float3(0.0, 1.0, 0.0), rng_next_f32(rng), rng_next_f32(rng));
            float ao_occ = bvh_occluded(shadow_origin, ao_dir, ray_eps, u_extent * 1.15) ? 1.0 : 0.0;

            float radial = sqrt(hit_pos.x * hit_pos.x + hit_pos.z * hit_pos.z) / max(u_extent, 1.0);
            float dist_fade = 1.0 - smoothstep_safe(2.4, 5.5, radial);
            float shadow_alpha = clamp((direct_ratio * 0.56 + ao_occ * 0.30) * dist_fade, 0.0, 0.85);

            out_s.normal       = float3(0.0, 1.0, 0.0);
            out_s.depth        = gt;
            out_s.alpha        = 0.0;
            out_s.shadow_catch = shadow_alpha;
            out_s.tag          = SURFACE_TAG_GROUND;
            return out_s;
        }

        GroundEval g = evaluate_ground_material(hit_pos);
        float3 wo = -ray_dir;
        float3 diff_rad, spec_rad;
        eval_ground_nee(hit_pos, g, wo, ray_eps, rng, diff_rad, spec_rad);

        float keep = 1.0 - g.fog_blend;
        out_s.diffuse_irrad = diff_rad * keep + g.fog_color * g.fog_blend;
        out_s.specular      = spec_rad * keep;
        out_s.albedo        = float3(1.0, 1.0, 1.0);
        out_s.normal        = g.normal;
        out_s.depth         = gt;
        out_s.alpha         = 1.0;
        out_s.tag           = SURFACE_TAG_GROUND;

        float3 f_view = fresnel_schlick(max(dot(g.normal, wo), 0.0), g.f0);
        float spec_prob = (u_ground_material == GPU_GROUND_WATER_MIRROR)
            ? clamp(max3(f_view), 0.45, 0.96)
            : clamp(max3(f_view), 0.15, 0.90);

        do_bounce = true;
        bounce_ro = hit_pos + float3(0.0, ray_eps, 0.0);
        if (rng_next_f32(rng) < spec_prob) {
            float alpha = max(g.roughness * g.roughness, 0.0005);
            float3 h = sample_ggx_half_vector(g.normal, alpha, rng_next_f32(rng), rng_next_f32(rng));
            float3 wi = reflect(-wo, h);
            if (wi.y <= 0.002) {
                wi = safe_normalize(float3(wi.x, 0.02, wi.z), float3(0.0, 1.0, 0.0));
            }
            float3 f = fresnel_schlick(max(dot(wo, h), 1e-4), g.f0);
            float3 f_boost = (u_ground_material == GPU_GROUND_WATER_MIRROR)
                ? max(f, float3(0.12, 0.12, 0.12))
                : f;
            bounce_rd = wi;
            bounce_weight = (f_boost / spec_prob) * keep;
            bounce_to_diff = false;
        } else {
            bounce_rd = sample_cosine_hemisphere(g.normal, rng_next_f32(rng), rng_next_f32(rng));
            bounce_weight = (g.albedo * (1.0 - f_view) / (1.0 - spec_prob)) * keep;
            bounce_to_diff = true;
        }
)HLSL";

[[maybe_unused]]
static const char* const kHlslPtPrimaryB = R"HLSL(
    } else if (has_model) {
        float3 wo = -ray_dir;
        float3 diff_irrad, spec_rad;
        eval_model_nee(hit, wo, ray_eps, rng, diff_irrad, spec_rad);

        out_s.diffuse_irrad = diff_irrad;
        out_s.specular      = spec_rad;
        out_s.albedo        = hit.albedo;
        out_s.normal        = hit.geo_normal;
        out_s.depth         = hit.t;
        out_s.alpha         = 1.0;
        out_s.tag           = SURFACE_TAG_MODEL;

        float roughness = u_surface_roughness;
        float metallic  = u_surface_metallic;
        float clearcoat = u_surface_clearcoat;

        float3 n = hit.shading_normal;
        float3 f0 = hit.albedo * metallic + float3(0.04, 0.04, 0.04) * (1.0 - metallic);
        float ndotv = max(dot(n, wo), 1e-4);
        float3 f_view = fresnel_schlick(ndotv, f0);
        float coat_f = fresnel_schlick_scalar(ndotv, 0.04) * clearcoat;

        float p_coat = clamp(coat_f * 0.85, 0.0, 0.35);
        float p_spec = clamp(max3(f_view) * (0.45 + 0.55 * metallic), 0.08, 0.85 - p_coat);
        float p_diff = max(1.0 - p_coat - p_spec, 0.05);
        float r = rng_next_f32(rng);

        bounce_ro = hit.position + hit.geo_normal * ray_eps;
        if (r < p_coat && clearcoat > 0.001) {
            float coat_alpha = 0.08 * 0.08;
            float3 h = sample_ggx_half_vector(n, coat_alpha, rng_next_f32(rng), rng_next_f32(rng));
            float3 wi = reflect(-wo, h);
            float wn = dot(wi, hit.geo_normal);
            if (wn <= 0.002) {
                wi = safe_normalize(wi - hit.geo_normal * (wn - 0.02), hit.geo_normal);
            }
            float fc = fresnel_schlick_scalar(max(dot(wo, h), 0.0), 0.04) * clearcoat;
            float w_c = fc / p_coat;
            do_bounce = true;
            bounce_rd = wi;
            bounce_weight = float3(w_c, w_c, w_c);
            bounce_clamp = INDIRECT_RADIANCE_CLAMP * 1.5;
            bounce_to_diff = false;
        } else if (r < p_coat + p_spec) {
            float alpha = max(roughness * roughness, 0.0025);
            float3 h = sample_ggx_half_vector(n, alpha, rng_next_f32(rng), rng_next_f32(rng));
            float3 wi = reflect(-wo, h);
            float wn = dot(wi, hit.geo_normal);
            if (wn <= 0.002) {
                wi = safe_normalize(wi - hit.geo_normal * (wn - 0.02), hit.geo_normal);
            }
            float3 f = fresnel_schlick(max(dot(wo, h), 0.0), f0);
            float coat_atten = 1.0 - coat_f * 0.5;
            do_bounce = true;
            bounce_rd = wi;
            bounce_weight = f * (coat_atten / p_spec);
            bounce_clamp = INDIRECT_RADIANCE_CLAMP * 1.5;
            bounce_to_diff = false;
        } else {
            float3 wi = sample_cosine_hemisphere(n, rng_next_f32(rng), rng_next_f32(rng));
            if (dot(wi, hit.geo_normal) > 0.001) {
                float coat_atten = 1.0 - coat_f * 0.5;
                float3 kd = (1.0 - f_view) * (1.0 - metallic) * coat_atten;
                do_bounce = true;
                bounce_rd = wi;
                bounce_weight = kd / p_diff;
                bounce_clamp = INDIRECT_RADIANCE_CLAMP;
                bounce_to_diff = true;
            }
        }
    } else if (u_transparent_bg == 0u) {
        out_s.specular = sample_env(ray_dir);
        out_s.alpha    = 1.0;
    }

    if (do_bounce) {
        float3 l_i = trace_indirect_radiance(bounce_ro, bounce_rd, ray_eps, rng);
        float3 contrib = l_i * bounce_weight;
        if (bounce_clamp < 1e20) {
            contrib = clamp_radiance(contrib, bounce_clamp);
        }
        if (bounce_to_diff) {
            out_s.diffuse_irrad += contrib;
        } else {
            out_s.specular += contrib;
        }
    }

    return out_s;
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslPtMain = R"HLSL(
[numthreads(8, 8, 1)]
void CSPathTrace(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= u_width || tid.y >= u_height) {
        return;
    }

    uint idx = tid.y * u_width + tid.x;
    float4 acc_diff = gAccumDiffuse[idx];
    float4 acc_spec = gAccumSpecular[idx];
    float4 acc_alb  = gGbufAlbedo[idx];
    float4 acc_nd   = gGbufNormalDepth[idx];
    uint   cur_tag  = gGbufTag[idx];
    float  acc_sc   = gAccumShadow[idx];

    float ray_eps = clamp(u_extent * 1e-4, 1e-4, 0.02);
    float aspect  = (float)u_width / max((float)u_height, 1.0);
    float inv_w   = 1.0 / max((float)u_width, 1.0);
    float inv_h   = 1.0 / max((float)u_height, 1.0);

    [loop]
    for (uint s = 0u; s < u_batch_samples; ++s) {
        uint sample_idx = u_sample_offset + s;
        uint rng = rng_init(tid.x, tid.y, sample_idx, u_seed);

        float jx = (sample_idx == 0u) ? 0.5 : rng_next_f32(rng);
        float jy = (sample_idx == 0u) ? 0.5 : rng_next_f32(rng);

        float sx = ((((float)tid.x + jx) * inv_w) * 2.0 - 1.0) * aspect * u_fov_tan_half;
        float sy = (1.0 - (((float)tid.y + jy) * inv_h) * 2.0) * u_fov_tan_half;

        float3 ro, rd;
        if (u_ortho_scale > 0.0) {
            ro = u_cam_pos + u_cam_right * (sx * u_ortho_scale) + u_cam_up * (sy * u_ortho_scale);
            rd = safe_normalize(u_cam_forward, float3(0.0, 0.0, 1.0));
        } else {
            float3 pinhole_dir = safe_normalize(u_cam_right * sx + u_cam_up * sy + u_cam_forward, float3(0.0, 0.0, 1.0));
            if (u_dof_radius <= 1e-6) {
                ro = u_cam_pos;
                rd = pinhole_dir;
            } else {
                float2 disk = sample_concentric_disk(rng_next_f32(rng), rng_next_f32(rng)) * u_dof_radius;
                float focus_t = u_focus_dist / max(dot(pinhole_dir, u_cam_forward), 0.2);
                float3 focus_point = u_cam_pos + pinhole_dir * focus_t;
                ro = u_cam_pos + u_cam_right * disk.x + u_cam_up * disk.y;
                rd = safe_normalize(focus_point - ro, pinhole_dir);
            }
        }

        SampleOutput samp = trace_primary_sample(ro, rd, ray_eps, rng);

        if (acc_diff.w < 0.5) {
            cur_tag = samp.tag;
        } else if (samp.tag == SURFACE_TAG_MODEL && cur_tag != SURFACE_TAG_MODEL) {
            acc_spec.xyz += acc_diff.xyz;
            acc_diff.xyz = float3(0.0, 0.0, 0.0);
            cur_tag = SURFACE_TAG_MODEL;
        }

        if (cur_tag == SURFACE_TAG_MODEL && samp.tag != SURFACE_TAG_MODEL) {
            acc_spec.xyz += samp.diffuse_irrad + samp.specular;
        } else {
            acc_diff.xyz += samp.diffuse_irrad;
            acc_spec.xyz += samp.specular;
        }

        if (samp.tag == SURFACE_TAG_MODEL) {
            acc_alb.xyz += samp.albedo;
            acc_alb.w   += 1.0;
        }

        acc_nd.xyz += samp.normal;
        acc_nd.w   += samp.depth;
        acc_spec.w += samp.alpha;
        acc_sc     += samp.shadow_catch;
        acc_diff.w += 1.0;
    }

    gAccumDiffuse[idx]    = acc_diff;
    gAccumSpecular[idx]   = acc_spec;
    gGbufAlbedo[idx]      = acc_alb;
    gGbufNormalDepth[idx] = acc_nd;
    gGbufTag[idx]         = cur_tag;
    gAccumShadow[idx]     = acc_sc;

    float inv_cnt = 1.0 / max(acc_diff.w, 1.0);
    gDenoiseDiffOut[idx] = float4(acc_diff.xyz * inv_cnt, saturate(acc_sc * inv_cnt));
    gDenoiseSpecOut[idx] = float4(acc_spec.xyz * inv_cnt, saturate(acc_spec.w * inv_cnt));
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslDenoise = R"HLSL(
StructuredBuffer<float4> gDiffIn        : register(t0);
StructuredBuffer<float4> gSpecIn        : register(t1);
StructuredBuffer<float4> gNormalDepthIn : register(t2);
StructuredBuffer<uint>   gTagIn         : register(t3);

RWStructuredBuffer<float4> gDiffOut : register(u0);
RWStructuredBuffer<float4> gSpecOut : register(u1);

static const float ATROUS_W[5] = { 0.0625, 0.25, 0.375, 0.25, 0.0625 };

[numthreads(8, 8, 1)]
void CSAtrousDenoise(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= u_width || tid.y >= u_height) {
        return;
    }

    uint idx = tid.y * u_width + tid.x;
    uint tag_p = gTagIn[idx];
    float4 diff_p = gDiffIn[idx];
    float4 spec_p = gSpecIn[idx];

    if (tag_p == SURFACE_TAG_SKY) {
        gDiffOut[idx] = diff_p;
        gSpecOut[idx] = spec_p;
        return;
    }

    float4 nd_p = gNormalDepthIn[idx];
    float3 np = safe_normalize(nd_p.xyz, float3(0.0, 1.0, 0.0));
    float  zp = nd_p.w * p_inv_sample_count;

    float lp_diff = luminance3(diff_p.xyz);
    float lp_spec = luminance3(spec_p.xyz);

    float depth_scale = max(u_extent * 0.08, 0.25);
    float step_f = (float)max(p_atrous_step, 1);
    float inv_depth_scale = 1.0 / max(depth_scale * step_f, 1e-4);
    float inv_luma_diff = 1.0 / 0.70;
    float spec_sigma = (u_ground_material == GPU_GROUND_WATER_MIRROR) ? 0.32 : 0.55;
    float inv_luma_spec = 1.0 / spec_sigma;

    bool filter_shadow = (p_atrous_step <= 2)
        && (u_transparent_bg != 0u)
        && (u_ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER)
        && (tag_p == SURFACE_TAG_GROUND);
    float inv_sc_depth_scale = 1.0 / max(depth_scale * 1.5 * step_f, 1e-4);

    float3 sum_diff = float3(0.0, 0.0, 0.0);
    float  wsum_diff = 0.0;
    float3 sum_spec = float3(0.0, 0.0, 0.0);
    float  wsum_spec = 0.0;
    float  sum_sc = 0.0;
    float  wsum_sc = 0.0;

    int iw = (int)u_width;
    int ih = (int)u_height;
    int px = (int)tid.x;
    int py = (int)tid.y;

    [loop]
    for (int ky = -2; ky <= 2; ++ky) {
        int ny = py + ky * p_atrous_step;
        if (ny < 0 || ny >= ih) {
            continue;
        }
        float wy = ATROUS_W[ky + 2];
        uint row_off = (uint)ny * u_width;

        [loop]
        for (int kx = -2; kx <= 2; ++kx) {
            int nx = px + kx * p_atrous_step;
            if (nx < 0 || nx >= iw) {
                continue;
            }
            uint q = row_off + (uint)nx;
            if (gTagIn[q] != tag_p) {
                continue;
            }

            float4 nd_q = gNormalDepthIn[q];
            float  zq = nd_q.w * p_inv_sample_count;
            float  w_spatial = wy * ATROUS_W[kx + 2];
            float4 diff_q = gDiffIn[q];

            if (filter_shadow) {
                float w_z_sc = exp(-abs(zp - zq) * inv_sc_depth_scale);
                float w_sc = w_spatial * w_z_sc;
                sum_sc  += diff_q.w * w_sc;
                wsum_sc += w_sc;
            }

            float3 nq = safe_normalize(nd_q.xyz, float3(0.0, 1.0, 0.0));
            float ndot = max(dot(np, nq), 0.0);
            if (ndot < 0.72) {
                continue;
            }
            float n2 = ndot * ndot;
            float n4 = n2 * n2;
            float n8 = n4 * n4;
            float w_n = n8 * n8 * n8; // ndot^24

            float w_z = exp(-abs(zp - zq) * inv_depth_scale);
            float w_base = w_spatial * w_n * w_z;

            float dl_d = abs(lp_diff - luminance3(diff_q.xyz)) * inv_luma_diff;
            float w_d = w_base * exp(-dl_d);
            sum_diff  += diff_q.xyz * w_d;
            wsum_diff += w_d;

            float3 spec_q = gSpecIn[q].xyz;
            float dl_s = abs(lp_spec - luminance3(spec_q)) * inv_luma_spec;
            float w_s = w_base * exp(-dl_s);
            sum_spec  += spec_q * w_s;
            wsum_spec += w_s;
        }
    }

    float3 out_diff = (wsum_diff > 1e-6) ? (sum_diff / wsum_diff) : diff_p.xyz;
    float3 out_spec = (wsum_spec > 1e-6) ? (sum_spec / wsum_spec) : spec_p.xyz;
    float  out_sc   = (filter_shadow && wsum_sc > 1e-6) ? (sum_sc / wsum_sc) : diff_p.w;

    gDiffOut[idx] = float4(out_diff, out_sc);
    gSpecOut[idx] = float4(out_spec, spec_p.w);
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslBloomExtractH = R"HLSL(
StructuredBuffer<float4> gFinalDiff  : register(t0);
StructuredBuffer<float4> gFinalSpec  : register(t1);
StructuredBuffer<float4> gGbufAlbedo : register(t2);
StructuredBuffer<uint>   gGbufTag    : register(t3);
StructuredBuffer<float4> gSrcFloat4  : register(t4);

RWStructuredBuffer<float4> gDstFloat4 : register(u0);

static const float GAUSS_W[5] = { 0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216 };

[numthreads(8, 8, 1)]
void CSBloomExtractH(uint3 tid : SV_DispatchThreadID) {
    if (p_pass_mode == 0u) {
        // Mode 0: Reconstruct linear HDR buffer (Albedo Demodulation recomposition)
        if (tid.x >= u_width || tid.y >= u_height) {
            return;
        }
        uint idx = tid.y * u_width + tid.x;
        float3 diff_c = gFinalDiff[idx].xyz;
        float3 spec_c = gFinalSpec[idx].xyz;
        uint tag = gGbufTag[idx];
        float3 hdr;
        if (tag == SURFACE_TAG_MODEL) {
            float4 alb = gGbufAlbedo[idx];
            float3 avg_albedo = (alb.w > 0.5) ? (alb.xyz / alb.w) : float3(1.0, 1.0, 1.0);
            hdr = diff_c * avg_albedo + spec_c;
        } else {
            hdr = diff_c + spec_c;
        }
        gDstFloat4[idx] = float4(hdr, 1.0);
        return;
    }

    if (tid.x >= p_bloom_w || tid.y >= p_bloom_h) {
        return;
    }

    if (p_pass_mode == 1u) {
        // Mode 1: 2x box downsample + soft-knee bright extraction (threshold 1.05, knee 0.45)
        uint sx0 = min(tid.x * 2u, u_width - 1u);
        uint sx1 = min(sx0 + 1u, u_width - 1u);
        uint sy0 = min(tid.y * 2u, u_height - 1u);
        uint sy1 = min(sy0 + 1u, u_height - 1u);

        float3 avg = (gSrcFloat4[sy0 * u_width + sx0].xyz
                    + gSrcFloat4[sy0 * u_width + sx1].xyz
                    + gSrcFloat4[sy1 * u_width + sx0].xyz
                    + gSrcFloat4[sy1 * u_width + sx1].xyz) * 0.25;

        float l = luminance3(avg);
        const float threshold = 1.05;
        const float knee = 0.45;
        float soft = clamp(l - threshold + knee, 0.0, 2.0 * knee);
        float soft_term = (soft * soft) / (4.0 * knee + 1e-5);
        float contrib = max(l - threshold, soft_term);
        float3 extracted = (l > 1e-5 && contrib > 0.0)
            ? (avg * min(contrib / l, 4.0))
            : float3(0.0, 0.0, 0.0);

        gDstFloat4[tid.y * p_bloom_w + tid.x] = float4(extracted, 1.0);
        return;
    }

    // Mode 2: 9-tap horizontal Gaussian blur on half-resolution bloom buffer
    uint row = tid.y * p_bloom_w;
    float3 acc = gSrcFloat4[row + tid.x].xyz * GAUSS_W[0];
    int bw_max = (int)p_bloom_w - 1;
    int ix = (int)tid.x;
    [unroll]
    for (int offset = 1; offset <= 4; ++offset) {
        uint xl = (uint)max(ix - offset, 0);
        uint xr = (uint)min(ix + offset, bw_max);
        acc += (gSrcFloat4[row + xl].xyz + gSrcFloat4[row + xr].xyz) * GAUSS_W[offset];
    }
    gDstFloat4[row + tid.x] = float4(acc, 1.0);
}
)HLSL";

[[maybe_unused]]
static const char* const kHlslBloomVTonemap = R"HLSL(
StructuredBuffer<float4> gHdrIn       : register(t0);
StructuredBuffer<float4> gBloomIn     : register(t1);
StructuredBuffer<float4> gFinalDiffIn : register(t2);
StructuredBuffer<float4> gFinalSpecIn : register(t3);
StructuredBuffer<uint>   gTagIn       : register(t4);

RWStructuredBuffer<float4> gBloomVOut : register(u0);
RWStructuredBuffer<uint>   gOutRgba8  : register(u1);

static const float GAUSS_W[5] = { 0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216 };

float3 aces_filmic(float3 x) {
    return saturate((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14));
}

float linear_to_srgb_ch(float v) {
    float x = saturate(v);
    return (x <= 0.0031308) ? (12.92 * x) : (1.055 * pow(max(x, 0.0), 1.0 / 2.4) - 0.055);
}

[numthreads(8, 8, 1)]
void CSBloomVTonemap(uint3 tid : SV_DispatchThreadID) {
    if (p_pass_mode == 0u) {
        // Mode 0: 9-tap vertical Gaussian blur on half-resolution bloom buffer
        if (tid.x >= p_bloom_w || tid.y >= p_bloom_h) {
            return;
        }
        float3 acc = gHdrIn[tid.y * p_bloom_w + tid.x].xyz * GAUSS_W[0];
        int bh_max = (int)p_bloom_h - 1;
        int iy = (int)tid.y;
        [unroll]
        for (int offset = 1; offset <= 4; ++offset) {
            uint yt = (uint)max(iy - offset, 0);
            uint yb = (uint)min(iy + offset, bh_max);
            acc += (gHdrIn[yt * p_bloom_w + tid.x].xyz + gHdrIn[yb * p_bloom_w + tid.x].xyz) * GAUSS_W[offset];
        }
        gBloomVOut[tid.y * p_bloom_w + tid.x] = float4(acc, 1.0);
        return;
    }

    // Mode 1: Bilinear bloom upsample + ACES Filmic + Brightness/Contrast + exact sRGB -> RGBA8
    if (tid.x >= u_width || tid.y >= u_height) {
        return;
    }
    uint idx = tid.y * u_width + tid.x;
    uint tag = gTagIn[idx];

    if (u_transparent_bg != 0u
        && tag == SURFACE_TAG_GROUND
        && u_ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER) {
        float sc = saturate(gFinalDiffIn[idx].w);
        uint sa = (uint)clamp(floor(sc * 255.0 + 0.5), 0.0, 255.0);
        gOutRgba8[idx] = (sa << 24u);
        return;
    }

    float a_f = (u_transparent_bg != 0u) ? saturate(gFinalSpecIn[idx].w) : 1.0;
    uint a8 = (uint)clamp(floor(a_f * 255.0 + 0.5), 0.0, 255.0);
    if (a8 == 0u) {
        gOutRgba8[idx] = 0u;
        return;
    }

    float3 hdr = gHdrIn[idx].xyz;

    if (u_transparent_bg == 0u && u_bloom_strength > 0.001 && u_width >= 4u && u_height >= 4u && p_bloom_w > 0u && p_bloom_h > 0u) {
        float fx = clamp(((float)tid.x + 0.5) * 0.5 - 0.5, 0.0, (float)(p_bloom_w - 1u));
        float fy = clamp(((float)tid.y + 0.5) * 0.5 - 0.5, 0.0, (float)(p_bloom_h - 1u));
        uint x0 = (uint)floor(fx);
        uint x1 = min(x0 + 1u, p_bloom_w - 1u);
        uint y0 = (uint)floor(fy);
        uint y1 = min(y0 + 1u, p_bloom_h - 1u);
        float tx = fx - (float)x0;
        float ty = fy - (float)y0;

        float3 c00 = gBloomIn[y0 * p_bloom_w + x0].xyz;
        float3 c10 = gBloomIn[y0 * p_bloom_w + x1].xyz;
        float3 c01 = gBloomIn[y1 * p_bloom_w + x0].xyz;
        float3 c11 = gBloomIn[y1 * p_bloom_w + x1].xyz;
        float3 top = lerp(c00, c10, tx);
        float3 bot = lerp(c01, c11, tx);
        hdr += lerp(top, bot, ty) * (u_bloom_strength * 0.42);
    }

    float3 exposed = max(hdr * u_brightness, float3(0.0, 0.0, 0.0));
    float3 mapped  = aces_filmic(exposed);
    float3 srgb    = float3(
        linear_to_srgb_ch(mapped.x),
        linear_to_srgb_ch(mapped.y),
        linear_to_srgb_ch(mapped.z)
    );

    if (abs(u_contrast - 1.0) > 1e-4) {
        srgb = saturate((srgb - 0.5) * u_contrast + 0.5);
    }

    uint r8 = (uint)clamp(floor(srgb.x * 255.0 + 0.5), 0.0, 255.0);
    uint g8 = (uint)clamp(floor(srgb.y * 255.0 + 0.5), 0.0, 255.0);
    uint b8 = (uint)clamp(floor(srgb.z * 255.0 + 0.5), 0.0, 255.0);
    gOutRgba8[idx] = r8 | (g8 << 8u) | (b8 << 16u) | (a8 << 24u);
}
)HLSL";

#ifdef _WIN32

// ============================================================================
// 3. Lightweight COM RAII Wrapper (Zero WRL Dependency, Safe Release on Error)
// ============================================================================

template <typename T>
class ComRef {
public:
    ComRef() = default;
    ~ComRef() { Reset(); }

    ComRef(const ComRef&) = delete;
    ComRef& operator=(const ComRef&) = delete;

    ComRef(ComRef&& other) noexcept : ptr_(other.ptr_) {
        other.ptr_ = nullptr;
    }

    ComRef& operator=(ComRef&& other) noexcept {
        if (this != &other) {
            Reset();
            ptr_ = other.ptr_;
            other.ptr_ = nullptr;
        }
        return *this;
    }

    T* Get() const noexcept { return ptr_; }
    T* operator->() const noexcept { return ptr_; }
    explicit operator bool() const noexcept { return ptr_ != nullptr; }

    T** ReleaseAndGetAddressOf() noexcept {
        Reset();
        return &ptr_;
    }

    void Reset(T* new_ptr = nullptr) noexcept {
        if (ptr_) {
            ptr_->Release();
        }
        ptr_ = new_ptr;
    }

private:
    T* ptr_ = nullptr;
};

struct StructuredGpuBuffer {
    ComRef<ID3D11Buffer>              buf;
    ComRef<ID3D11ShaderResourceView>  srv;
    ComRef<ID3D11UnorderedAccessView> uav;

    void Reset() noexcept {
        uav.Reset();
        srv.Reset();
        buf.Reset();
    }
};

static void LogD3D11Error(const char* stage, const char* detail, HRESULT hr) {
    char msg[1024];
    std::snprintf(
        msg,
        sizeof(msg),
        "[MisaRin2 D3D11] %s failed (hr=0x%08lX): %s\n",
        stage ? stage : "unknown",
        static_cast<unsigned long>(hr),
        detail ? detail : ""
    );
    OutputDebugStringA(msg);
    std::fprintf(stderr, "%s", msg);
}

static HRESULT CreateHardwareD3D11Device(
    ID3D11Device** out_device,
    ID3D11DeviceContext** out_context,
    D3D_FEATURE_LEVEL* out_level
) {
    const D3D_FEATURE_LEVEL levels_11_1[] = {
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
    };
    D3D_FEATURE_LEVEL achieved = D3D_FEATURE_LEVEL_11_0;
    HRESULT hr = D3D11CreateDevice(
        nullptr,
        D3D_DRIVER_TYPE_HARDWARE,
        nullptr,
        0,
        levels_11_1,
        static_cast<UINT>(sizeof(levels_11_1) / sizeof(levels_11_1[0])),
        D3D11_SDK_VERSION,
        out_device,
        &achieved,
        out_context
    );
    if (hr == E_INVALIDARG) {
        // Fallback for older Windows runtimes that reject D3D_FEATURE_LEVEL_11_1 in the request array
        const D3D_FEATURE_LEVEL levels_11_0[] = { D3D_FEATURE_LEVEL_11_0 };
        hr = D3D11CreateDevice(
            nullptr,
            D3D_DRIVER_TYPE_HARDWARE,
            nullptr,
            0,
            levels_11_0,
            1,
            D3D11_SDK_VERSION,
            out_device,
            &achieved,
            out_context
        );
    }
    if (out_level) {
        *out_level = achieved;
    }
    return hr;
}

static bool CompileComputeShader(
    ID3D11Device* device,
    const std::string& source,
    const char* entry_point,
    ComRef<ID3D11ComputeShader>& out_cs
) {
    ComRef<ID3DBlob> code_blob;
    ComRef<ID3DBlob> err_blob;
    HRESULT hr = D3DCompile(
        source.data(),
        source.size(),
        entry_point,
        nullptr,
        nullptr,
        entry_point,
        "cs_5_0",
        D3DCOMPILE_OPTIMIZATION_LEVEL1,
        0,
        code_blob.ReleaseAndGetAddressOf(),
        err_blob.ReleaseAndGetAddressOf()
    );
    if (FAILED(hr) || !code_blob) {
        const char* err_text = (err_blob && err_blob->GetBufferPointer())
            ? static_cast<const char*>(err_blob->GetBufferPointer())
            : "D3DCompile returned no diagnostic blob";
        LogD3D11Error(entry_point, err_text, hr);
        return false;
    }

    hr = device->CreateComputeShader(
        code_blob->GetBufferPointer(),
        code_blob->GetBufferSize(),
        nullptr,
        out_cs.ReleaseAndGetAddressOf()
    );
    if (FAILED(hr) || !out_cs) {
        LogD3D11Error(entry_point, "CreateComputeShader failed", hr);
        return false;
    }
    return true;
}

static bool CreateStructuredBuffer(
    ID3D11Device* device,
    uint32_t elem_stride,
    uint32_t elem_count,
    const void* initial_data,
    bool create_srv,
    bool create_uav,
    StructuredGpuBuffer& out_buf
) {
    out_buf.Reset();
    const uint32_t safe_count = (elem_count > 0u) ? elem_count : 1u;
    const uint64_t byte_width64 = static_cast<uint64_t>(elem_stride) * static_cast<uint64_t>(safe_count);
    if (byte_width64 == 0u || byte_width64 > 0x7FFFFFFFu) {
        return false;
    }

    D3D11_BUFFER_DESC desc = {};
    desc.ByteWidth = static_cast<UINT>(byte_width64);
    desc.Usage = initial_data && !create_uav ? D3D11_USAGE_IMMUTABLE : D3D11_USAGE_DEFAULT;
    desc.BindFlags = (create_srv ? D3D11_BIND_SHADER_RESOURCE : 0u)
                   | (create_uav ? D3D11_BIND_UNORDERED_ACCESS : 0u);
    desc.CPUAccessFlags = 0;
    desc.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED;
    desc.StructureByteStride = elem_stride;

    D3D11_SUBRESOURCE_DATA init = {};
    init.pSysMem = initial_data;

    HRESULT hr = device->CreateBuffer(
        &desc,
        initial_data ? &init : nullptr,
        out_buf.buf.ReleaseAndGetAddressOf()
    );
    if (FAILED(hr) || !out_buf.buf) {
        LogD3D11Error("CreateStructuredBuffer", "CreateBuffer failed", hr);
        return false;
    }

    if (create_srv) {
        D3D11_SHADER_RESOURCE_VIEW_DESC srv_desc = {};
        srv_desc.Format = DXGI_FORMAT_UNKNOWN;
        srv_desc.ViewDimension = D3D11_SRV_DIMENSION_BUFFER;
        srv_desc.Buffer.FirstElement = 0;
        srv_desc.Buffer.NumElements = safe_count;
        hr = device->CreateShaderResourceView(
            out_buf.buf.Get(),
            &srv_desc,
            out_buf.srv.ReleaseAndGetAddressOf()
        );
        if (FAILED(hr) || !out_buf.srv) {
            out_buf.Reset();
            LogD3D11Error("CreateStructuredBuffer", "CreateShaderResourceView failed", hr);
            return false;
        }
    }

    if (create_uav) {
        D3D11_UNORDERED_ACCESS_VIEW_DESC uav_desc = {};
        uav_desc.Format = DXGI_FORMAT_UNKNOWN;
        uav_desc.ViewDimension = D3D11_UAV_DIMENSION_BUFFER;
        uav_desc.Buffer.FirstElement = 0;
        uav_desc.Buffer.NumElements = safe_count;
        uav_desc.Buffer.Flags = 0;
        hr = device->CreateUnorderedAccessView(
            out_buf.buf.Get(),
            &uav_desc,
            out_buf.uav.ReleaseAndGetAddressOf()
        );
        if (FAILED(hr) || !out_buf.uav) {
            out_buf.Reset();
            LogD3D11Error("CreateStructuredBuffer", "CreateUnorderedAccessView failed", hr);
            return false;
        }
    }

    return true;
}

static bool CreateDynamicConstantBuffer(
    ID3D11Device* device,
    uint32_t byte_width,
    ComRef<ID3D11Buffer>& out_cb
) {
    out_cb.Reset();
    D3D11_BUFFER_DESC desc = {};
    desc.ByteWidth = (byte_width + 15u) & ~15u;
    desc.Usage = D3D11_USAGE_DYNAMIC;
    desc.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_WRITE;
    HRESULT hr = device->CreateBuffer(&desc, nullptr, out_cb.ReleaseAndGetAddressOf());
    if (FAILED(hr) || !out_cb) {
        LogD3D11Error("CreateDynamicConstantBuffer", "CreateBuffer failed", hr);
        return false;
    }
    return true;
}

static bool UpdateConstantBuffer(
    ID3D11DeviceContext* dc,
    ID3D11Buffer* cb,
    const void* data,
    size_t bytes
) {
    D3D11_MAPPED_SUBRESOURCE mapped = {};
    HRESULT hr = dc->Map(cb, 0, D3D11_MAP_WRITE_DISCARD, 0, &mapped);
    if (FAILED(hr) || !mapped.pData) {
        return false;
    }
    std::memcpy(mapped.pData, data, bytes);
    dc->Unmap(cb, 0);
    return true;
}

static void UnbindComputeResources(ID3D11DeviceContext* dc) {
    ID3D11UnorderedAccessView* null_uavs[8] = { nullptr };
    ID3D11ShaderResourceView*  null_srvs[8] = { nullptr };
    dc->CSSetUnorderedAccessViews(0, 8, null_uavs, nullptr);
    dc->CSSetShaderResources(0, 8, null_srvs);
}

// ============================================================================
// 4. D3D11 Path Tracer Context
// ============================================================================

struct D3D11PathTraceContext {
    ComRef<ID3D11Device>        device;
    ComRef<ID3D11DeviceContext> dc;

    // 5 compiled cs_5_0 compute kernels
    ComRef<ID3D11ComputeShader> cs_clear;
    ComRef<ID3D11ComputeShader> cs_path_trace;
    ComRef<ID3D11ComputeShader> cs_atrous;
    ComRef<ID3D11ComputeShader> cs_bloom_extract_h;
    ComRef<ID3D11ComputeShader> cs_bloom_v_tonemap;

    // Dynamic constant buffers (b0 = UniformsCB, b1 = PassParamsCB)
    ComRef<ID3D11Buffer> uniforms_cb;
    ComRef<ID3D11Buffer> pass_params_cb;

    // Scene SRV buffers (cached by scene_hash / env_hash)
    StructuredGpuBuffer bvh_buf;
    StructuredGpuBuffer tri_buf;
    StructuredGpuBuffer skin_buf;
    StructuredGpuBuffer env_buf;

    bool     has_scene         = false;
    uint64_t cached_scene_hash = 0;
    uint32_t cached_bvh_count  = 0;
    uint32_t cached_tri_count  = 0;
    uint32_t cached_skin_w     = 0;
    uint32_t cached_skin_h     = 0;

    bool     has_env         = false;
    uint64_t cached_env_hash = 0;
    uint32_t cached_env_w    = 0;
    uint32_t cached_env_h    = 0;
    float    horizon_rgb[3]  = { 0.0f, 0.0f, 0.0f };

    // Lazily grown reusable framebuffer storage
    StructuredGpuBuffer accum_diffuse;
    StructuredGpuBuffer accum_specular;
    StructuredGpuBuffer gbuf_albedo;
    StructuredGpuBuffer gbuf_normal_depth;
    StructuredGpuBuffer gbuf_tag;
    StructuredGpuBuffer accum_shadow;

    StructuredGpuBuffer denoise_diff_a;
    StructuredGpuBuffer denoise_diff_b;
    StructuredGpuBuffer denoise_spec_a;
    StructuredGpuBuffer denoise_spec_b;

    StructuredGpuBuffer hdr_linear;
    StructuredGpuBuffer bloom_a;
    StructuredGpuBuffer bloom_b;
    StructuredGpuBuffer out_rgba8;
    ComRef<ID3D11Buffer> staging_out;

    uint32_t fb_width      = 0;
    uint32_t fb_height     = 0;
    uint32_t fb_pixel_cap  = 0;
    uint32_t fb_bloom_cap  = 0;
    uint32_t accum_samples = 0;

    void ReleaseFrameBuffers() noexcept {
        accum_diffuse.Reset();
        accum_specular.Reset();
        gbuf_albedo.Reset();
        gbuf_normal_depth.Reset();
        gbuf_tag.Reset();
        accum_shadow.Reset();
        denoise_diff_a.Reset();
        denoise_diff_b.Reset();
        denoise_spec_a.Reset();
        denoise_spec_b.Reset();
        hdr_linear.Reset();
        bloom_a.Reset();
        bloom_b.Reset();
        out_rgba8.Reset();
        staging_out.Reset();
        fb_width = 0;
        fb_height = 0;
        fb_pixel_cap = 0;
        fb_bloom_cap = 0;
        accum_samples = 0;
    }

    void ReleaseSceneBuffers() noexcept {
        bvh_buf.Reset();
        tri_buf.Reset();
        skin_buf.Reset();
        env_buf.Reset();
        has_scene = false;
        has_env = false;
    }

    bool EnsureFrameBuffers(uint32_t width, uint32_t height) {
        if (width == 0 || height == 0) {
            return false;
        }
        const uint64_t pixels64 = static_cast<uint64_t>(width) * static_cast<uint64_t>(height);
        if (pixels64 == 0 || pixels64 > (0x7FFFFFFFu / 16u)) {
            return false;
        }
        const uint32_t pixels = static_cast<uint32_t>(pixels64);
        const uint32_t bw = (width / 2u > 0u) ? (width / 2u) : 1u;
        const uint32_t bh = (height / 2u > 0u) ? (height / 2u) : 1u;
        const uint32_t bloom_pixels = bw * bh;

        if (pixels > fb_pixel_cap) {
            accum_diffuse.Reset();
            accum_specular.Reset();
            gbuf_albedo.Reset();
            gbuf_normal_depth.Reset();
            gbuf_tag.Reset();
            accum_shadow.Reset();
            denoise_diff_a.Reset();
            denoise_diff_b.Reset();
            denoise_spec_a.Reset();
            denoise_spec_b.Reset();
            hdr_linear.Reset();
            out_rgba8.Reset();
            staging_out.Reset();
            fb_pixel_cap = 0;

            ID3D11Device* dev = device.Get();
            if (!CreateStructuredBuffer(dev, 16u, pixels, nullptr, true, true, accum_diffuse)
                || !CreateStructuredBuffer(dev, 16u, pixels, nullptr, true, true, accum_specular)
                || !CreateStructuredBuffer(dev, 16u, pixels, nullptr, true, true, gbuf_albedo)
                || !CreateStructuredBuffer(dev, 16u, pixels, nullptr, true, true, gbuf_normal_depth)
                || !CreateStructuredBuffer(dev, 4u, pixels, nullptr, true, true, gbuf_tag)
                || !CreateStructuredBuffer(dev, 4u, pixels, nullptr, true, true, accum_shadow)
                || !CreateStructuredBuffer(dev, 16u, pixels, nullptr, true, true, denoise_diff_a)
                || !CreateStructuredBuffer(dev, 16u, pixels, nullptr, true, true, denoise_diff_b)
                || !CreateStructuredBuffer(dev, 16u, pixels, nullptr, true, true, denoise_spec_a)
                || !CreateStructuredBuffer(dev, 16u, pixels, nullptr, true, true, denoise_spec_b)
                || !CreateStructuredBuffer(dev, 16u, pixels, nullptr, true, true, hdr_linear)
                || !CreateStructuredBuffer(dev, 4u, pixels, nullptr, false, true, out_rgba8)) {
                ReleaseFrameBuffers();
                return false;
            }

            D3D11_BUFFER_DESC staging_desc = {};
            staging_desc.ByteWidth = pixels * 4u;
            staging_desc.Usage = D3D11_USAGE_STAGING;
            staging_desc.BindFlags = 0;
            staging_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
            staging_desc.MiscFlags = 0;
            HRESULT hr = dev->CreateBuffer(&staging_desc, nullptr, staging_out.ReleaseAndGetAddressOf());
            if (FAILED(hr) || !staging_out) {
                LogD3D11Error("EnsureFrameBuffers", "CreateBuffer(stagingOut) failed", hr);
                ReleaseFrameBuffers();
                return false;
            }
            fb_pixel_cap = pixels;
        }

        if (bloom_pixels > fb_bloom_cap) {
            bloom_a.Reset();
            bloom_b.Reset();
            fb_bloom_cap = 0;

            ID3D11Device* dev = device.Get();
            if (!CreateStructuredBuffer(dev, 16u, bloom_pixels, nullptr, true, true, bloom_a)
                || !CreateStructuredBuffer(dev, 16u, bloom_pixels, nullptr, true, true, bloom_b)) {
                ReleaseFrameBuffers();
                return false;
            }
            fb_bloom_cap = bloom_pixels;
        }

        return true;
    }

    bool Init() {
        D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
        HRESULT hr = CreateHardwareD3D11Device(
            device.ReleaseAndGetAddressOf(),
            dc.ReleaseAndGetAddressOf(),
            &level
        );
        if (FAILED(hr) || !device || !dc || level < D3D_FEATURE_LEVEL_11_0) {
            LogD3D11Error("CreateHardwareD3D11Device", "Hardware D3D11 FL 11.0+ unavailable", hr);
            return false;
        }

        if (!CreateDynamicConstantBuffer(device.Get(), sizeof(GpuPathTraceUniforms), uniforms_cb)
            || !CreateDynamicConstantBuffer(device.Get(), sizeof(PassParamsCB), pass_params_cb)) {
            return false;
        }

        std::string src_clear;
        src_clear.reserve(8192);
        src_clear.append(kHlslCommon);
        src_clear.append(kHlslClear);

        std::string src_pt;
        src_pt.reserve(40960);
        src_pt.append(kHlslCommon);
        src_pt.append(kHlslPtSampling);
        src_pt.append(kHlslPtBevelAndPrimitives);
        src_pt.append(kHlslPtBvhTraversal);
        src_pt.append(kHlslPtGround);
        src_pt.append(kHlslPtNee);
        src_pt.append(kHlslPtIndirect);
        src_pt.append(kHlslPtPrimaryA);
        src_pt.append(kHlslPtPrimaryB);
        src_pt.append(kHlslPtMain);

        std::string src_denoise;
        src_denoise.reserve(12288);
        src_denoise.append(kHlslCommon);
        src_denoise.append(kHlslDenoise);

        std::string src_bloom_eh;
        src_bloom_eh.reserve(12288);
        src_bloom_eh.append(kHlslCommon);
        src_bloom_eh.append(kHlslBloomExtractH);

        std::string src_bloom_vt;
        src_bloom_vt.reserve(12288);
        src_bloom_vt.append(kHlslCommon);
        src_bloom_vt.append(kHlslBloomVTonemap);

        if (!CompileComputeShader(device.Get(), src_clear, "CSClearAccum", cs_clear)
            || !CompileComputeShader(device.Get(), src_pt, "CSPathTrace", cs_path_trace)
            || !CompileComputeShader(device.Get(), src_denoise, "CSAtrousDenoise", cs_atrous)
            || !CompileComputeShader(device.Get(), src_bloom_eh, "CSBloomExtractH", cs_bloom_extract_h)
            || !CompileComputeShader(device.Get(), src_bloom_vt, "CSBloomVTonemap", cs_bloom_v_tonemap)) {
            return false;
        }

        // Initialize minimal placeholder scene/env buffers so SRVs are always valid even before upload
        const GpuBvhNode dummy_bvh = {};
        const GpuTriangle dummy_tri = {};
        const uint32_t dummy_skin = 0xFFD1CBC8u;
        const float dummy_env[4] = { 0.0f, 0.0f, 0.0f, 1.0f };
        if (!CreateStructuredBuffer(device.Get(), sizeof(GpuBvhNode), 1u, &dummy_bvh, true, false, bvh_buf)
            || !CreateStructuredBuffer(device.Get(), sizeof(GpuTriangle), 1u, &dummy_tri, true, false, tri_buf)
            || !CreateStructuredBuffer(device.Get(), sizeof(uint32_t), 1u, &dummy_skin, true, false, skin_buf)
            || !CreateStructuredBuffer(device.Get(), sizeof(float) * 4u, 1u, dummy_env, true, false, env_buf)) {
            return false;
        }

        return true;
    }
};

static std::atomic<int32_t> g_d3d11_available_cache{-1};

#endif // _WIN32

} // namespace

// ============================================================================
// 5. Unified C ABI Exports (gpu_pt_abi.h)
// ============================================================================

extern "C" {

int32_t misarin_gpu_pt_is_available(void) {
#ifdef _WIN32
    int32_t cached = g_d3d11_available_cache.load(std::memory_order_acquire);
    if (cached >= 0) {
        return cached;
    }

    ComRef<ID3D11Device> probe_dev;
    ComRef<ID3D11DeviceContext> probe_dc;
    D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
    HRESULT hr = CreateHardwareD3D11Device(
        probe_dev.ReleaseAndGetAddressOf(),
        probe_dc.ReleaseAndGetAddressOf(),
        &level
    );

    int32_t ok = (SUCCEEDED(hr) && probe_dev && probe_dc && level >= D3D_FEATURE_LEVEL_11_0) ? 1 : 0;
    probe_dc.Reset();
    probe_dev.Reset();

    g_d3d11_available_cache.store(ok, std::memory_order_release);
    return ok;
#else
    return 0;
#endif
}

const char* misarin_gpu_pt_backend_name(void) {
    return "Direct3D11";
}

void* misarin_gpu_pt_create_context(void) {
#ifdef _WIN32
    D3D11PathTraceContext* ctx = new (std::nothrow) D3D11PathTraceContext();
    if (!ctx) {
        return nullptr;
    }
    if (!ctx->Init()) {
        delete ctx;
        return nullptr;
    }
    return ctx;
#else
    return nullptr;
#endif
}

void misarin_gpu_pt_destroy_context(void* raw_ctx) {
#ifdef _WIN32
    if (!raw_ctx) {
        return;
    }
    auto* ctx = static_cast<D3D11PathTraceContext*>(raw_ctx);
    if (ctx->dc) {
        UnbindComputeResources(ctx->dc.Get());
        ctx->dc->ClearState();
        ctx->dc->Flush();
    }
    ctx->ReleaseFrameBuffers();
    ctx->ReleaseSceneBuffers();
    delete ctx;
#else
    (void)raw_ctx;
#endif
}

int32_t misarin_gpu_pt_upload_scene(
    void*               raw_ctx,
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
#ifdef _WIN32
    if (!raw_ctx) {
        return 0;
    }
    auto* ctx = static_cast<D3D11PathTraceContext*>(raw_ctx);
    ID3D11Device* dev = ctx->device.Get();
    if (!dev) {
        return 0;
    }

    const bool need_scene = !ctx->has_scene
        || ctx->cached_scene_hash != scene_hash
        || ctx->cached_bvh_count != node_count
        || ctx->cached_tri_count != tri_count
        || ctx->cached_skin_w != skin_w
        || ctx->cached_skin_h != skin_h;

    if (need_scene) {
        const GpuBvhNode dummy_bvh = {};
        const GpuTriangle dummy_tri = {};
        const uint32_t dummy_skin = 0xFFD1CBC8u;

        const void* bvh_src = (nodes && node_count > 0u) ? static_cast<const void*>(nodes) : static_cast<const void*>(&dummy_bvh);
        const uint32_t bvh_n = (nodes && node_count > 0u) ? node_count : 1u;

        const void* tri_src = (tris && tri_count > 0u) ? static_cast<const void*>(tris) : static_cast<const void*>(&dummy_tri);
        const uint32_t tri_n = (tris && tri_count > 0u) ? tri_count : 1u;

        const uint64_t skin_px64 = static_cast<uint64_t>(skin_w) * static_cast<uint64_t>(skin_h);
        if (skin_px64 > (0x7FFFFFFFu / 4u)) {
            return 0;
        }
        const bool valid_skin = (skin_rgba != nullptr && skin_w > 0u && skin_h > 0u);
        const void* skin_src = valid_skin ? static_cast<const void*>(skin_rgba) : static_cast<const void*>(&dummy_skin);
        const uint32_t skin_n = valid_skin ? static_cast<uint32_t>(skin_px64) : 1u;

        if (!CreateStructuredBuffer(dev, sizeof(GpuBvhNode), bvh_n, bvh_src, true, false, ctx->bvh_buf)
            || !CreateStructuredBuffer(dev, sizeof(GpuTriangle), tri_n, tri_src, true, false, ctx->tri_buf)
            || !CreateStructuredBuffer(dev, sizeof(uint32_t), skin_n, skin_src, true, false, ctx->skin_buf)) {
            ctx->has_scene = false;
            return 0;
        }

        ctx->has_scene = true;
        ctx->cached_scene_hash = scene_hash;
        ctx->cached_bvh_count = node_count;
        ctx->cached_tri_count = tri_count;
        ctx->cached_skin_w = skin_w;
        ctx->cached_skin_h = skin_h;
    }

    const bool need_env = !ctx->has_env
        || ctx->cached_env_hash != env_hash
        || ctx->cached_env_w != env_w
        || ctx->cached_env_h != env_h;

    if (need_env) {
        const float dummy_env[4] = { 0.0f, 0.0f, 0.0f, 1.0f };
        const uint64_t env_px64 = static_cast<uint64_t>(env_w) * static_cast<uint64_t>(env_h);
        if (env_px64 > (0x7FFFFFFFu / 16u)) {
            return 0;
        }
        const bool valid_env = (env_rgba32f != nullptr && env_w > 0u && env_h > 0u);
        const void* env_src = valid_env ? static_cast<const void*>(env_rgba32f) : static_cast<const void*>(dummy_env);
        const uint32_t env_n = valid_env ? static_cast<uint32_t>(env_px64) : 1u;

        if (!CreateStructuredBuffer(dev, sizeof(float) * 4u, env_n, env_src, true, false, ctx->env_buf)) {
            ctx->has_env = false;
            return 0;
        }

        if (valid_env) {
            ComputeEnvHorizonColor(env_rgba32f, env_w, env_h, ctx->horizon_rgb);
        } else {
            ctx->horizon_rgb[0] = 0.0f;
            ctx->horizon_rgb[1] = 0.0f;
            ctx->horizon_rgb[2] = 0.0f;
        }

        ctx->has_env = true;
        ctx->cached_env_hash = env_hash;
        ctx->cached_env_w = env_w;
        ctx->cached_env_h = env_h;
    }

    return 1;
#else
    (void)raw_ctx;
    (void)nodes;
    (void)node_count;
    (void)tris;
    (void)tri_count;
    (void)skin_rgba;
    (void)skin_w;
    (void)skin_h;
    (void)env_rgba32f;
    (void)env_w;
    (void)env_h;
    (void)scene_hash;
    (void)env_hash;
    return 0;
#endif
}

int32_t misarin_gpu_pt_render_batch(
    void*                       raw_ctx,
    const GpuPathTraceUniforms* uniforms,
    uint8_t*                    out_rgba8,
    uint32_t                    out_bytes
) {
#ifdef _WIN32
    if (!raw_ctx || !uniforms || !out_rgba8 || uniforms->width == 0u || uniforms->height == 0u) {
        return 0;
    }
    const uint64_t required_bytes64 = static_cast<uint64_t>(uniforms->width)
                                    * static_cast<uint64_t>(uniforms->height) * 4u;
    if (required_bytes64 == 0u || required_bytes64 > static_cast<uint64_t>(out_bytes)) {
        return 0;
    }
    const uint32_t required_bytes = static_cast<uint32_t>(required_bytes64);

    auto* ctx = static_cast<D3D11PathTraceContext*>(raw_ctx);
    ID3D11DeviceContext* dc = ctx->dc.Get();
    if (!dc) {
        return 0;
    }

    const bool dims_changed = (uniforms->width != ctx->fb_width) || (uniforms->height != ctx->fb_height);
    if (!ctx->EnsureFrameBuffers(uniforms->width, uniforms->height)) {
        return 0;
    }
    ctx->fb_width = uniforms->width;
    ctx->fb_height = uniforms->height;

    const uint32_t w = uniforms->width;
    const uint32_t h = uniforms->height;
    const uint32_t bw = (w / 2u > 0u) ? (w / 2u) : 1u;
    const uint32_t bh = (h / 2u > 0u) ? (h / 2u) : 1u;
    const uint32_t gx = (w + 7u) / 8u;
    const uint32_t gy = (h + 7u) / 8u;
    const uint32_t bgx = (bw + 7u) / 8u;
    const uint32_t bgy = (bh + 7u) / 8u;

    if (!UpdateConstantBuffer(dc, ctx->uniforms_cb.Get(), uniforms, sizeof(GpuPathTraceUniforms))) {
        return 0;
    }

    ID3D11Buffer* cbs[2] = { ctx->uniforms_cb.Get(), ctx->pass_params_cb.Get() };
    dc->CSSetConstantBuffers(0, 2, cbs);

    PassParamsCB pass = {};
    pass.bloom_w = bw;
    pass.bloom_h = bh;
    pass.horizon_r = ctx->horizon_rgb[0];
    pass.horizon_g = ctx->horizon_rgb[1];
    pass.horizon_b = ctx->horizon_rgb[2];

    // 1. Optional clear pass on reset_accum or resolution change
    const bool need_clear = (uniforms->reset_accum != 0u) || dims_changed || (ctx->accum_samples == 0u);
    if (need_clear) {
        ID3D11UnorderedAccessView* clear_uavs[6] = {
            ctx->accum_diffuse.uav.Get(),
            ctx->accum_specular.uav.Get(),
            ctx->gbuf_albedo.uav.Get(),
            ctx->gbuf_normal_depth.uav.Get(),
            ctx->gbuf_tag.uav.Get(),
            ctx->accum_shadow.uav.Get(),
        };
        dc->CSSetShader(ctx->cs_clear.Get(), nullptr, 0);
        dc->CSSetUnorderedAccessViews(0, 6, clear_uavs, nullptr);
        dc->Dispatch(gx, gy, 1);
        UnbindComputeResources(dc);
        ctx->accum_samples = 0u;
    }

    // 2. Monte Carlo Path Tracing pass (writes accum buffers + normalized denoise_diff_a / denoise_spec_a)
    ctx->accum_samples += uniforms->batch_samples;
    pass.inv_sample_count = 1.0f / static_cast<float>(ctx->accum_samples > 0u ? ctx->accum_samples : 1u);
    if (!UpdateConstantBuffer(dc, ctx->pass_params_cb.Get(), &pass, sizeof(PassParamsCB))) {
        return 0;
    }
    {
        ID3D11ShaderResourceView* pt_srvs[4] = {
            ctx->bvh_buf.srv.Get(),
            ctx->tri_buf.srv.Get(),
            ctx->skin_buf.srv.Get(),
            ctx->env_buf.srv.Get(),
        };
        ID3D11UnorderedAccessView* pt_uavs[8] = {
            ctx->accum_diffuse.uav.Get(),
            ctx->accum_specular.uav.Get(),
            ctx->gbuf_albedo.uav.Get(),
            ctx->gbuf_normal_depth.uav.Get(),
            ctx->gbuf_tag.uav.Get(),
            ctx->accum_shadow.uav.Get(),
            ctx->denoise_diff_a.uav.Get(),
            ctx->denoise_spec_a.uav.Get(),
        };
        dc->CSSetShader(ctx->cs_path_trace.Get(), nullptr, 0);
        dc->CSSetShaderResources(0, 4, pt_srvs);
        dc->CSSetUnorderedAccessViews(0, 8, pt_uavs, nullptr);
        dc->Dispatch(gx, gy, 1);
        UnbindComputeResources(dc);
    }

    // 3. 3-round A-Trous edge-preserving joint bilateral denoise (step = 1, 2, 4 ping-pong)
    StructuredGpuBuffer* cur_diff = &ctx->denoise_diff_a;
    StructuredGpuBuffer* cur_spec = &ctx->denoise_spec_a;
    StructuredGpuBuffer* alt_diff = &ctx->denoise_diff_b;
    StructuredGpuBuffer* alt_spec = &ctx->denoise_spec_b;

    if (uniforms->denoise_enabled != 0u) {
        const int32_t steps[3] = { 1, 2, 4 };
        dc->CSSetShader(ctx->cs_atrous.Get(), nullptr, 0);
        for (int i = 0; i < 3; ++i) {
            pass.atrous_step = steps[i];
            if (!UpdateConstantBuffer(dc, ctx->pass_params_cb.Get(), &pass, sizeof(PassParamsCB))) {
                return 0;
            }
            ID3D11ShaderResourceView* dn_srvs[4] = {
                cur_diff->srv.Get(),
                cur_spec->srv.Get(),
                ctx->gbuf_normal_depth.srv.Get(),
                ctx->gbuf_tag.srv.Get(),
            };
            ID3D11UnorderedAccessView* dn_uavs[2] = {
                alt_diff->uav.Get(),
                alt_spec->uav.Get(),
            };
            dc->CSSetShaderResources(0, 4, dn_srvs);
            dc->CSSetUnorderedAccessViews(0, 2, dn_uavs, nullptr);
            dc->Dispatch(gx, gy, 1);
            UnbindComputeResources(dc);

            StructuredGpuBuffer* tmp_d = cur_diff;
            cur_diff = alt_diff;
            alt_diff = tmp_d;

            StructuredGpuBuffer* tmp_s = cur_spec;
            cur_spec = alt_spec;
            alt_spec = tmp_s;
        }
    }

    // 4a. HDR linear recomposition: final_diff * exact_albedo + final_spec -> hdr_linear
    pass.pass_mode = 0u;
    if (!UpdateConstantBuffer(dc, ctx->pass_params_cb.Get(), &pass, sizeof(PassParamsCB))) {
        return 0;
    }
    {
        ID3D11ShaderResourceView* hdr_srvs[5] = {
            cur_diff->srv.Get(),
            cur_spec->srv.Get(),
            ctx->gbuf_albedo.srv.Get(),
            ctx->gbuf_tag.srv.Get(),
            nullptr,
        };
        ID3D11UnorderedAccessView* hdr_uavs[1] = { ctx->hdr_linear.uav.Get() };
        dc->CSSetShader(ctx->cs_bloom_extract_h.Get(), nullptr, 0);
        dc->CSSetShaderResources(0, 5, hdr_srvs);
        dc->CSSetUnorderedAccessViews(0, 1, hdr_uavs, nullptr);
        dc->Dispatch(gx, gy, 1);
        UnbindComputeResources(dc);
    }

    // 4b & 4c & 5a. Separable HDR Bloom (skipped when transparent_bg or bloom_strength <= 0.001)
    const bool do_bloom = (uniforms->transparent_bg == 0u)
                       && (uniforms->bloom_strength > 0.001f)
                       && (w >= 4u) && (h >= 4u);
    if (do_bloom) {
        // 2x downsample + bright extract: hdr_linear -> bloom_a
        pass.pass_mode = 1u;
        if (!UpdateConstantBuffer(dc, ctx->pass_params_cb.Get(), &pass, sizeof(PassParamsCB))) {
            return 0;
        }
        {
            ID3D11ShaderResourceView* ex_srvs[5] = {
                nullptr, nullptr, nullptr, nullptr, ctx->hdr_linear.srv.Get()
            };
            ID3D11UnorderedAccessView* ex_uavs[1] = { ctx->bloom_a.uav.Get() };
            dc->CSSetShader(ctx->cs_bloom_extract_h.Get(), nullptr, 0);
            dc->CSSetShaderResources(0, 5, ex_srvs);
            dc->CSSetUnorderedAccessViews(0, 1, ex_uavs, nullptr);
            dc->Dispatch(bgx, bgy, 1);
            UnbindComputeResources(dc);
        }

        // 2 rounds of separable 9-tap Gaussian blur (H: bloom_a -> bloom_b, V: bloom_b -> bloom_a)
        for (int round = 0; round < 2; ++round) {
            pass.pass_mode = 2u;
            if (!UpdateConstantBuffer(dc, ctx->pass_params_cb.Get(), &pass, sizeof(PassParamsCB))) {
                return 0;
            }
            {
                ID3D11ShaderResourceView* bh_srvs[5] = {
                    nullptr, nullptr, nullptr, nullptr, ctx->bloom_a.srv.Get()
                };
                ID3D11UnorderedAccessView* bh_uavs[1] = { ctx->bloom_b.uav.Get() };
                dc->CSSetShader(ctx->cs_bloom_extract_h.Get(), nullptr, 0);
                dc->CSSetShaderResources(0, 5, bh_srvs);
                dc->CSSetUnorderedAccessViews(0, 1, bh_uavs, nullptr);
                dc->Dispatch(bgx, bgy, 1);
                UnbindComputeResources(dc);
            }

            pass.pass_mode = 0u;
            if (!UpdateConstantBuffer(dc, ctx->pass_params_cb.Get(), &pass, sizeof(PassParamsCB))) {
                return 0;
            }
            {
                ID3D11ShaderResourceView* bv_srvs[5] = {
                    ctx->bloom_b.srv.Get(), nullptr, nullptr, nullptr, nullptr
                };
                ID3D11UnorderedAccessView* bv_uavs[2] = { ctx->bloom_a.uav.Get(), nullptr };
                dc->CSSetShader(ctx->cs_bloom_v_tonemap.Get(), nullptr, 0);
                dc->CSSetShaderResources(0, 5, bv_srvs);
                dc->CSSetUnorderedAccessViews(0, 2, bv_uavs, nullptr);
                dc->Dispatch(bgx, bgy, 1);
                UnbindComputeResources(dc);
            }
        }
    }

    // 5b. Bilinear Bloom composite + ACES Filmic + Brightness/Contrast + exact sRGB -> out_rgba8
    pass.pass_mode = 1u;
    if (!UpdateConstantBuffer(dc, ctx->pass_params_cb.Get(), &pass, sizeof(PassParamsCB))) {
        return 0;
    }
    {
        ID3D11ShaderResourceView* tm_srvs[5] = {
            ctx->hdr_linear.srv.Get(),
            ctx->bloom_a.srv.Get(),
            cur_diff->srv.Get(),
            cur_spec->srv.Get(),
            ctx->gbuf_tag.srv.Get(),
        };
        ID3D11UnorderedAccessView* tm_uavs[2] = { nullptr, ctx->out_rgba8.uav.Get() };
        dc->CSSetShader(ctx->cs_bloom_v_tonemap.Get(), nullptr, 0);
        dc->CSSetShaderResources(0, 5, tm_srvs);
        dc->CSSetUnorderedAccessViews(0, 2, tm_uavs, nullptr);
        dc->Dispatch(gx, gy, 1);
        UnbindComputeResources(dc);
    }

    // 6. Readback to host out_rgba8 via staging buffer
    D3D11_BOX copy_box = {};
    copy_box.left   = 0;
    copy_box.top    = 0;
    copy_box.front  = 0;
    copy_box.right  = required_bytes;
    copy_box.bottom = 1;
    copy_box.back   = 1;
    dc->CopySubresourceRegion(ctx->staging_out.Get(), 0, 0, 0, 0, ctx->out_rgba8.buf.Get(), 0, &copy_box);

    D3D11_MAPPED_SUBRESOURCE mapped = {};
    HRESULT hr = dc->Map(ctx->staging_out.Get(), 0, D3D11_MAP_READ, 0, &mapped);
    if (FAILED(hr) || !mapped.pData) {
        LogD3D11Error("render_batch", "Map(staging_out) failed", hr);
        return 0;
    }
    std::memcpy(out_rgba8, mapped.pData, required_bytes);
    dc->Unmap(ctx->staging_out.Get(), 0);

    return 1;
#else
    (void)raw_ctx;
    (void)uniforms;
    (void)out_rgba8;
    (void)out_bytes;
    return 0;
#endif
}

} // extern "C"
