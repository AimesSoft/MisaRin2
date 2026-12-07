#ifndef MISARIN_GPU_PT_ABI_H
#define MISARIN_GPU_PT_ABI_H

/*
 * MisaRin2 原生 GPU 路径追踪引擎统一 C ABI 契约头文件
 *
 * 兼容性：纯 C99 / C11 / C++17 / Objective-C++17
 * 对齐保证：所有结构体按 16 字节（float4）严格对齐打包，确保
 * Rust #[repr(C)] / MSL / HLSL cbuffer & StructuredBuffer / GLSL std430 & std140 / WGSL
 * 100% 逐字节共享同一内存布局，零隐式填充。
 *
 * 透视光线生成约定（与 Rust CPU ViewCamera::generate_ray 100% 像素一致）：
 *   float aspect = (float)u.width / (float)u.height;
 *   float sx = (((px + jx) / (float)u.width) * 2.0f - 1.0f) * aspect * u.fov_tan_half;
 *   float sy = (1.0f - ((py + jy) / (float)u.height) * 2.0f) * u.fov_tan_half;
 *   if (u.ortho_scale > 0.0f):
 *       origin = cam_pos + cam_right * (sx * u.ortho_scale) + cam_up * (sy * u.ortho_scale);
 *       dir    = normalize(cam_forward);
 *   else:
 *       pinhole_dir = normalize(cam_right * sx + cam_up * sy + cam_forward);
 *       若 dof_radius > 1e-6，则按 focus_dist / max(dot(pinhole_dir, cam_forward), 0.2) 做薄透镜采样。
 */

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ============================================================================
 * 常量与枚举编码
 * ========================================================================== */

#define GPU_BVH_LEAF_FLAG       0x80000000u
#define GPU_BVH_INDEX_MASK      0x7FFFFFFFu

/* GpuTriangle.edge_flags 外棱边微倒角位掩码（与 CPU PtTriangle::bevel_mask 一致） */
#define GPU_TRI_EDGE0_BEVEL_BIT (1u << 0) /* 边 (p1, p2)，对角顶点 p0，对应重心权重 w0 = 1 - b1 - b2 */
#define GPU_TRI_EDGE1_BEVEL_BIT (1u << 1) /* 边 (p2, p0)，对角顶点 p1，对应重心权重 w1 = b1 */
#define GPU_TRI_EDGE2_BEVEL_BIT (1u << 2) /* 边 (p0, p1)，对角顶点 p2，对应重心权重 w2 = b2 */

/* GpuPathTraceUniforms.ground_material 编码 */
#define GPU_GROUND_WATER_MIRROR               0u
#define GPU_GROUND_WET_REFLECTIVE             1u
#define GPU_GROUND_STUDIO_FLOOR               2u
#define GPU_GROUND_MATTE_GROUND               3u
#define GPU_GROUND_TRANSPARENT_SHADOW_CATCHER 4u

/* GpuPathTraceUniforms.sky_mode 编码 */
#define GPU_SKY_PHYSICAL       0u
#define GPU_SKY_STUDIO_SOFTBOX 1u
#define GPU_SKY_NONE           2u

#define GPU_MAX_AREA_LIGHTS    3u

/* ============================================================================
 * 16 字节对齐共享数据结构
 * ========================================================================== */

/* 32 bytes = 2 x float4 */
typedef struct GpuBvhNode {
    float    bmin[3];
    uint32_t left_or_first;  /* 内部节点：左子节点下标；叶节点：首个三角形下标 */
    float    bmax[3];
    uint32_t right_or_count; /* 最高位 0x80000000u 为叶标记；低 31 位为叶三角形数或右子节点下标 */
} GpuBvhNode;

/* 112 bytes = 7 x float4 */
typedef struct GpuTriangle {
    float    p0[3];
    float    u0;
    float    p1[3];
    float    v0;
    float    p2[3];
    float    u1;
    float    normal[3];      /* 单位几何法线 */
    float    v1;
    float    e0[3];          /* p1 - p0 */
    float    u2;
    float    e1[3];          /* p2 - p0 */
    float    v2;
    uint32_t edge_flags;     /* bit0..2 对应 3 条边是否为方块外棱边，用于 0.02 格微倒角 */
    uint32_t pad0;
    uint32_t pad1;
    uint32_t pad2;
} GpuTriangle;

/* 32 bytes = 2 x float4 */
typedef struct GpuAreaLight {
    float dir[3];            /* 指向光源中心的单位方向向量 */
    float angular_radius;    /* 光源半张角（弧度） */
    float radiance[3];       /* 线性 HDR 辐照度贡献 */
    float weight;            /* NEE 重要性采样权重 */
} GpuAreaLight;

/* 304 bytes = 19 x float4 */
typedef struct GpuPathTraceUniforms {
    /* float4[0] (offset 0) */
    uint32_t width;
    uint32_t height;
    uint32_t sample_offset;
    uint32_t batch_samples;

    /* float4[1] (offset 16) */
    uint32_t total_samples;
    uint32_t max_bounces;
    uint32_t seed;
    uint32_t reset_accum;

    /* float4[2] (offset 32) */
    float    cam_pos[3];
    float    fov_tan_half;

    /* float4[3] (offset 48) */
    float    cam_right[3];
    float    dof_radius;

    /* float4[4] (offset 64) */
    float    cam_up[3];
    float    focus_dist;

    /* float4[5] (offset 80) */
    float    cam_forward[3];
    float    ortho_scale; /* > 0.0 为正交视图，0.0 为透视 */

    /* float4[6] (offset 96) */
    uint32_t tri_count;
    uint32_t bvh_count;
    uint32_t skin_width;
    uint32_t skin_height;

    /* float4[7] (offset 112) */
    float    u_scale;
    float    v_scale;
    uint32_t env_width;
    uint32_t env_height;

    /* float4[8] (offset 128) */
    float    ground_y;
    uint32_t ground_material;
    uint32_t show_ground;
    uint32_t transparent_bg;

    /* float4[9] (offset 144) */
    uint32_t sky_mode;
    float    atmosphere_density;
    float    extent;
    float    bevel_width;

    /* float4[10] (offset 160) */
    float    surface_roughness;
    float    surface_clearcoat;
    float    surface_metallic;
    float    edge_bevel;

    /* float4[11] (offset 176) */
    float    bloom_strength;
    float    brightness;
    float    contrast;
    uint32_t denoise_enabled;

    /* float4[12] (offset 192) */
    uint32_t light_count;
    uint32_t is_multi_view;
    uint32_t view_index;
    uint32_t pad_l0;

    /* float4[13..18] (offset 208..304) */
    GpuAreaLight lights[GPU_MAX_AREA_LIGHTS];
} GpuPathTraceUniforms;

/* ============================================================================
 * 编译期大小与偏移静态断言（C++17 / C11 / C99 兼容）
 * ========================================================================== */

#if defined(__cplusplus)
#define MISARIN_GPU_PT_STATIC_ASSERT(cond, msg) static_assert((cond), msg)
#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
#define MISARIN_GPU_PT_STATIC_ASSERT(cond, msg) _Static_assert((cond), msg)
#else
#define MISARIN_GPU_PT_STATIC_ASSERT_CONCAT2(a, b) a##b
#define MISARIN_GPU_PT_STATIC_ASSERT_CONCAT(a, b) MISARIN_GPU_PT_STATIC_ASSERT_CONCAT2(a, b)
#define MISARIN_GPU_PT_STATIC_ASSERT(cond, msg) \
    typedef char MISARIN_GPU_PT_STATIC_ASSERT_CONCAT(misarin_gpu_pt_assert_, __LINE__)[(cond) ? 1 : -1]
#endif

MISARIN_GPU_PT_STATIC_ASSERT(sizeof(GpuBvhNode) == 32, "GpuBvhNode must be 32 bytes");
MISARIN_GPU_PT_STATIC_ASSERT(sizeof(GpuTriangle) == 112, "GpuTriangle must be 112 bytes");
MISARIN_GPU_PT_STATIC_ASSERT(sizeof(GpuAreaLight) == 32, "GpuAreaLight must be 32 bytes");
MISARIN_GPU_PT_STATIC_ASSERT(sizeof(GpuPathTraceUniforms) == 304, "GpuPathTraceUniforms must be 304 bytes");

MISARIN_GPU_PT_STATIC_ASSERT(offsetof(GpuBvhNode, bmax) == 16, "GpuBvhNode.bmax must be at offset 16");
MISARIN_GPU_PT_STATIC_ASSERT(offsetof(GpuTriangle, edge_flags) == 96, "GpuTriangle.edge_flags must be at offset 96");
MISARIN_GPU_PT_STATIC_ASSERT(offsetof(GpuPathTraceUniforms, cam_pos) == 32, "Uniforms.cam_pos must be at offset 32");
MISARIN_GPU_PT_STATIC_ASSERT(offsetof(GpuPathTraceUniforms, tri_count) == 96, "Uniforms.tri_count must be at offset 96");
MISARIN_GPU_PT_STATIC_ASSERT(offsetof(GpuPathTraceUniforms, ground_y) == 128, "Uniforms.ground_y must be at offset 128");
MISARIN_GPU_PT_STATIC_ASSERT(offsetof(GpuPathTraceUniforms, surface_roughness) == 160, "Uniforms.surface_roughness must be at offset 160");
MISARIN_GPU_PT_STATIC_ASSERT(offsetof(GpuPathTraceUniforms, light_count) == 192, "Uniforms.light_count must be at offset 192");
MISARIN_GPU_PT_STATIC_ASSERT(offsetof(GpuPathTraceUniforms, lights) == 208, "Uniforms.lights must be at offset 208");

/* ============================================================================
 * 统一 C ABI 函数声明（6 个导出符号）
 * ========================================================================== */

int32_t     misarin_gpu_pt_is_available(void);
const char* misarin_gpu_pt_backend_name(void);
void*       misarin_gpu_pt_create_context(void);
void        misarin_gpu_pt_destroy_context(void* ctx);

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
);

int32_t misarin_gpu_pt_render_batch(
    void*                       ctx,
    const GpuPathTraceUniforms* uniforms,
    uint8_t*                    out_rgba8,
    uint32_t                    out_bytes
);

#ifdef __cplusplus
}
#endif

#endif /* MISARIN_GPU_PT_ABI_H */
