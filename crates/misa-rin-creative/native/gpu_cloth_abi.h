#ifndef MISARIN_GPU_CLOTH_ABI_H
#define MISARIN_GPU_CLOTH_ABI_H

/*
 * MisaRin2 HandRef M3 跨平台原生 GPU Compute 布料物理引擎统一 C ABI 契约头文件
 *
 * 1:1 对齐 HandRef 原版网页端布料物理管线：
 *   - 机织正交各向异性三角形单元 (solveWeave, 3x3 耦合拉格朗日乘子)
 *   - 图着色拉伸/经向受压交替扫描 (solveStretch / limitStretch / holdFabric / pullFabric)
 *   - 离散薄壳弯曲与屈服折痕 (solveBends)
 *   - 纽扣竖槽扣脚接触与解扣正弦拨开力 (solveButtons / releaseButtons)
 *   - 连续点-面/边-边空间哈希自碰撞、多层协同跟随 followTogether、安全行程上限 boundMoves、
 *     Volino 交线最短化解纠缠 untangle、8-pass 定点累加 pushApart 与非弹性接触阻尼 dampContacts
 *
 * 覆盖全 5 个原生 GPU Compute 后端 + 第 6 端 WebGPU（WGSL 同构布局）：
 *   - macOS / iOS : Metal Compute (native/gpu_cloth_metal.mm)
 *   - Windows     : Direct3D 11 Compute cs_5_0 (native/gpu_cloth_d3d11.cpp)
 *   - Linux       : EGL + OpenGL 4.3 Compute (native/gpu_cloth_gl.c)
 *   - Android     : EGL + OpenGL ES 3.1 Compute (native/gpu_cloth_gles.c)
 *   - Web         : WebGPU WGSL (src/handref/garment/cloth_wgsl.rs & viewport_3d.web.js)
 *
 * 兼容性：纯 C99 / C11 / C++17 / Objective-C++17
 * 对齐保证：所有结构体按 16 字节（float4）严格对齐打包，确保
 * Rust #[repr(C)] / MSL / HLSL cbuffer & StructuredBuffer / GLSL std430 & std140 / WGSL
 * 100% 逐字节共享同一内存布局，零隐式填充。
 */

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ============================================================================
 * 常量定义
 * ========================================================================== */

#define GPU_CLOTH_GRID_TABLE_SIZE 16384u
#define GPU_CLOTH_GRID_MASK       (GPU_CLOTH_GRID_TABLE_SIZE - 1u)
#define GPU_CLOTH_GRID_HEADERS    (2u * GPU_CLOTH_GRID_TABLE_SIZE)
#define GPU_CLOTH_SEARCH_LANES    4u
#define GPU_CLOTH_INVALID_INDEX   0xFFFFFFFFu
#define GPU_CLOTH_MAX_GROUPS      128u

/* GpuClothParams.sim_flags 位掩码 */
#define GPU_CLOTH_FLAG_DIRECTIONAL (1u << 0)
#define GPU_CLOTH_FLAG_FOLLOW      (1u << 1)
#define GPU_CLOTH_FLAG_DRIVE_GRAB  (1u << 2)
#define GPU_CLOTH_FLAG_DRIVE_LIFT  (1u << 3)
#define GPU_CLOTH_FLAG_WOVEN       (1u << 4)

/* ============================================================================
 * 16 字节对齐共享数据结构
 * ========================================================================== */

/* 256 bytes = 16 x float4 */
typedef struct GpuClothParams {
    /* float4[0] (offset 0) */
    float    gravity[3];
    float    h;                 /* 子步时长 dt（秒，标准 1/600） */

    /* float4[1] (offset 16) */
    float    drag;              /* 每子步速度保留比例 max(0, 1 - damping * h) */
    float    tension;           /* 拉伸柔度 / h^2 */
    float    compression;       /* 受压柔度 / h^2 */
    float    bend_scale;        /* 弯曲柔度比例 / h^2 */

    /* float4[2] (offset 32) */
    float    crease;            /* 折痕屈服角（弧度） */
    float    thickness;         /* 布料厚度（米） */
    float    friction;          /* 库仑摩擦系数 */
    float    floor_y;           /* 地面高度（无地面时 -1000.0） */

    /* float4[3] (offset 48) */
    float    internal_damping;  /* 沿边内阻尼系数 (0.30) */
    float    self_distance;     /* 自碰撞保持间距（米） */
    float    recovery;          /* 单子步自碰撞回弹增量上限（1e-4 米） */
    float    grip_travel_limit; /* 拽布单子步最大行程（米） */

    /* float4[4] (offset 64) */
    float    stool_z;           /* 圆凳/坐板中心 Z */
    float    stool_radius;      /* 圆凳半径 */
    float    stool_round;       /* 圆凳上沿圆角半径 */
    float    stool_from;        /* 本帧起始凳高 */

    /* float4[5] (offset 80) */
    float    stool_to;          /* 本帧结束凳高 */
    float    board_x;           /* 坐板半宽 */
    float    board_y;           /* 坐板半厚 */
    float    board_z;           /* 坐板半深 */

    /* float4[6] (offset 96) */
    float    board_round;       /* 坐板圆角半径（<=0 表示仅圆凳） */
    float    shank_length;      /* 纽扣扣脚允许分离长度 (0.0014) */
    float    density;           /* 面料面密度（kg/m^2） */
    float    release_force;     /* 解扣拨开力（0.045 牛） */

    /* float4[7] (offset 112) */
    uint32_t vertex_count;
    uint32_t edge_count;
    uint32_t hinge_count;
    uint32_t closure_count;

    /* float4[8] (offset 128) */
    uint32_t edge_group_count;
    uint32_t hinge_group_count;
    uint32_t collar_start;
    uint32_t substeps;

    /* float4[9] (offset 144) */
    float    cell_size;         /* 兼容空间哈希基础格宽（米） */
    uint32_t grid_table_size;   /* 哈希表槽数（默认 16384） */
    uint32_t self_collision_enabled;
    uint32_t has_floor;         /* 1 = 下装有地面，0 = 上装无地面 */

    /* float4[10] (offset 160) */
    float    release_step;      /* 本帧起始已执行的解扣子步计数 */
    float    release_steps;     /* 解扣总子步数 (240) */
    uint32_t stretch_iters;
    uint32_t substep_index;     /* 内部运行时填入：1..substeps */

    /* float4[11] (offset 176) */
    float    grip_goal[3];      /* 拽布目标人体空间坐标 */
    uint32_t grip_count;        /* 拽布影响顶点数（0 表示未拖拽） */

    /* float4[12] (offset 192) */
    float    slack;             /* 接触查找余量 (0.003 米) */
    float    untangle;          /* Volino 已穿插边面每子步退出距离 (3e-4 米) */
    float    longest_edge;      /* 当前布面最长边（米） */
    float    travel;            /* 两次接触查找间最大预测行程（米） */

    /* float4[13] (offset 208) */
    float    search_interval;   /* 两次接触查找间隔子步数 */
    float    vertex_cell;       /* 顶点空间哈希格宽（米） */
    float    face_cell;         /* 三角形空间哈希格宽（米） */
    float    edge_cell;         /* 边空间哈希格宽（米） */

    /* float4[14] (offset 224) */
    float    placket_gap;       /* 门襟自由间距 (0.0034 米) */
    float    compressed_gap;    /* 门襟受压下限间距 (0.001 米) */
    uint32_t face_count;        /* 三角形总数 */
    uint32_t pull_count;        /* 解扣拨开对数 */

    /* float4[15] (offset 240) */
    uint32_t weave_count;       /* 机织三角形单元数（0 表示沿边拉伸面料） */
    uint32_t contact_capacity;  /* 接触对缓冲容量 */
    uint32_t crossing_capacity; /* 边面穿插缓冲容量 */
    uint32_t sim_flags;         /* GPU_CLOTH_FLAG_* 位掩码 */
} GpuClothParams;

/* 32 bytes = 2 x float4 */
typedef struct GpuClothEdge {
    uint32_t v0;
    uint32_t v1;
    uint32_t opp0;              /* 左侧对角顶点（无则为 0xFFFFFFFF） */
    uint32_t opp1;              /* 右侧对角顶点（边界边为 0xFFFFFFFF） */
    float    rest_len;
    float    inv_mass0;
    float    inv_mass1;
    float    stiffness;
} GpuClothEdge;

/* 32 bytes = 2 x float4 */
typedef struct GpuClothHinge {
    uint32_t e0;
    uint32_t e1;
    uint32_t w0;
    uint32_t w1;
    float    compliance_ratio;
    float    yield_mult;
    float    rest_angle;
    float    pad0;
} GpuClothHinge;

/* 64 bytes = 4 x float4（机织正交各向异性三角形单元，对齐 weave.wgsl Element） */
typedef struct GpuClothWeaveElement {
    uint32_t v0;
    uint32_t v1;
    uint32_t v2;
    float    lambda_u;
    float    du[3];
    float    lambda_v;
    float    dv[3];
    float    lambda_s;
    float    alpha[4];          /* [alpha_weft, alpha_warp, alpha_shear, alpha_compression] */
} GpuClothWeaveElement;

/* 32 bytes = 2 x float4 */
typedef struct GpuClothClosure {
    uint32_t button_v;
    uint32_t eye_v;
    uint32_t left_v;
    uint32_t right_v;
    uint32_t down_v;
    uint32_t up_v;
    float    slot_half;
    float    slot_radius;
} GpuClothClosure;

/* 16 bytes = 1 x uint4（已解开纽扣拨开力对，对齐 button.wgsl pulls） */
typedef struct GpuClothButtonPull {
    uint32_t eye_v;
    uint32_t button_v;
    uint32_t eye_edge_v;
    uint32_t button_edge_v;
} GpuClothButtonPull;

/* 32 bytes = 2 x float4 */
typedef struct GpuClothPlane {
    float    normal[3];         /* 人台外法线 */
    float    offset;            /* d - dot(normal, start) */
    float    sweep[3];          /* 人台表面本帧位移 */
    float    active;            /* > 0.5 表示有效碰撞切平面 */
} GpuClothPlane;

/* 16 bytes = 1 x float4 */
typedef struct GpuClothGroup {
    uint32_t start;
    uint32_t count;
    uint32_t pad0;
    uint32_t pad1;
} GpuClothGroup;

/* 80 bytes = 5 x float4 */
typedef struct GpuClothVertexDyn {
    float    anchor[3];
    float    backstop;
    float    anchor_normal[3];
    float    leash;
    float    carried[3];
    float    pad0;
    float    slide[3];
    float    pad1;
    float    push[3];
    float    pad2;
} GpuClothVertexDyn;

/* 16 bytes = 1 x float4 */
typedef struct GpuClothGripItem {
    uint32_t vertex_idx;
    float    weight;
    uint32_t pad0;
    uint32_t pad1;
} GpuClothGripItem;

/* ============================================================================
 * 编译期大小与偏移静态断言（C++17 / C11 / C99 兼容）
 * ========================================================================== */

#if defined(__cplusplus)
#define MISARIN_GPU_CLOTH_STATIC_ASSERT(cond, msg) static_assert((cond), msg)
#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
#define MISARIN_GPU_CLOTH_STATIC_ASSERT(cond, msg) _Static_assert((cond), msg)
#else
#define MISARIN_GPU_CLOTH_SA_CAT2(a, b) a##b
#define MISARIN_GPU_CLOTH_SA_CAT(a, b) MISARIN_GPU_CLOTH_SA_CAT2(a, b)
#define MISARIN_GPU_CLOTH_STATIC_ASSERT(cond, msg) \
    typedef char MISARIN_GPU_CLOTH_SA_CAT(misarin_gpu_cloth_assert_, __LINE__)[(cond) ? 1 : -1]
#endif

MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothParams) == 256, "GpuClothParams must be 256 bytes");
MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothEdge) == 32, "GpuClothEdge must be 32 bytes");
MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothHinge) == 32, "GpuClothHinge must be 32 bytes");
MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothWeaveElement) == 64, "GpuClothWeaveElement must be 64 bytes");
MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothClosure) == 32, "GpuClothClosure must be 32 bytes");
MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothButtonPull) == 16, "GpuClothButtonPull must be 16 bytes");
MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothPlane) == 32, "GpuClothPlane must be 32 bytes");
MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothGroup) == 16, "GpuClothGroup must be 16 bytes");
MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothVertexDyn) == 80, "GpuClothVertexDyn must be 80 bytes");
MISARIN_GPU_CLOTH_STATIC_ASSERT(sizeof(GpuClothGripItem) == 16, "GpuClothGripItem must be 16 bytes");

MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothParams, drag) == 16, "Params.drag offset must be 16");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothParams, crease) == 32, "Params.crease offset must be 32");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothParams, stool_z) == 64, "Params.stool_z offset must be 64");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothParams, vertex_count) == 112, "Params.vertex_count offset must be 112");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothParams, grip_goal) == 176, "Params.grip_goal offset must be 176");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothParams, slack) == 192, "Params.slack offset must be 192");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothParams, search_interval) == 208, "Params.search_interval offset must be 208");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothParams, placket_gap) == 224, "Params.placket_gap offset must be 224");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothParams, weave_count) == 240, "Params.weave_count offset must be 240");

MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothWeaveElement, lambda_u) == 12, "Weave.lambda_u offset must be 12");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothWeaveElement, du) == 16, "Weave.du offset must be 16");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothWeaveElement, dv) == 32, "Weave.dv offset must be 32");
MISARIN_GPU_CLOTH_STATIC_ASSERT(offsetof(GpuClothWeaveElement, alpha) == 48, "Weave.alpha offset must be 48");

/* ============================================================================
 * 统一 C ABI 函数声明（7 个核心导出符号）
 * ========================================================================== */

int32_t     misarin_gpu_cloth_is_available(void);
const char* misarin_gpu_cloth_backend_name(void);
void*       misarin_gpu_cloth_create_context(void);
void        misarin_gpu_cloth_destroy_context(void* ctx);

int32_t misarin_gpu_cloth_upload_mesh(
    void*                        ctx,
    const float*                 pos_inv_mass_xyzw,
    const float*                 vel_xyz0,
    const float*                 rest_pos_xyzw,
    uint32_t                     vertex_count,
    const uint32_t*              faces_xyzw,
    uint32_t                     face_count,
    const GpuClothEdge*          edges,
    uint32_t                     edge_count,
    const GpuClothGroup*         edge_groups,
    uint32_t                     edge_group_count,
    const GpuClothHinge*         hinges,
    uint32_t                     hinge_count,
    const GpuClothGroup*         hinge_groups,
    uint32_t                     hinge_group_count,
    const GpuClothWeaveElement*  weave_elements,
    uint32_t                     weave_count,
    const GpuClothGroup*         weave_groups,
    uint32_t                     weave_group_count,
    const GpuClothClosure*       closures,
    uint32_t                     closure_count,
    const GpuClothButtonPull*    button_pulls,
    uint32_t                     pull_count,
    uint32_t                     grounded
);

int32_t misarin_gpu_cloth_upload_state(
    void*        ctx,
    const float* pos_inv_mass_xyzw,
    const float* vel_xyz0,
    uint32_t     vertex_count
);

int32_t misarin_gpu_cloth_step(
    void*                    ctx,
    const GpuClothParams*    params,
    const GpuClothVertexDyn* vertex_dyn,
    const GpuClothPlane*     planes,
    const GpuClothGripItem*  grip_items,
    uint32_t                 grip_count,
    uint32_t                 substeps,
    float*                   out_positions_xyz,
    float*                   out_velocities_xyz,
    uint8_t*                 out_touched
);

#ifdef __cplusplus
}
#endif

#endif /* MISARIN_GPU_CLOTH_ABI_H */
