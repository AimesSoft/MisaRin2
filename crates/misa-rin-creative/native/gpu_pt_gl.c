/*
 * MisaRin2 Linux 原生 EGL + OpenGL 4.3 Compute 路径追踪后端
 *
 * 特性：
 * - 纯 C11 + 运行时 dlopen("libEGL.so.1" / "libGL.so.1" / "libOpenGL.so.0")，零编译期 EGL/GL 开发包依赖；
 * - 无头 EGL 上下文（优先 EGL_PLATFORM_SURFACELESS_MESA，回退 EGL_DEFAULT_DISPLAY + 1x1 Pbuffer）；
 * - 每次 API 调用前后自动 eglMakeCurrent 绑定/解绑，支持 Rust Worker 线程间安全迁移 (Send)；
 * - 5 个 GLSL #version 430 core Compute Program：
 *   1. Clear Accum
 *   2. PathTrace Batch（BVH + 最近邻 Alpha 穿透 + 0.02 格微倒角 + 5 种物理地面反射 + HDR 天空双线性查表
 *      + NEE 软阴影 + GGX/Clearcoat/Diffuse 多反弹 + Albedo Demodulation）
 *   3. A-Trous 保边降噪（step = 1, 2, 4 三轮 ping-pong）
 *   4. Bloom Extract + H Blur（半分辨率 9-tap 高斯）
 *   5. Bloom V Blur + ACES Filmic + 亮度/对比度 + sRGB 输出 uint out_rgba8[]
 * - 任意初始化/驱动探测失败均干净释放并返回 0/NULL，无缝回退纯 Rust CPU 路径追踪。
 */

#include "gpu_pt_abi.h"

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#ifdef __linux__

#include <dlfcn.h>
#include <stdatomic.h>

/* ============================================================================
 * 1. 极简 EGL / OpenGL 4.3 ABI 常量与类型（零系统头文件依赖）
 * ========================================================================== */

typedef int32_t   EGLint;
typedef uint32_t  EGLBoolean;
typedef uint32_t  EGLenum;
typedef void*     EGLDisplay;
typedef void*     EGLConfig;
typedef void*     EGLContext;
typedef void*     EGLSurface;
typedef void*     EGLNativeDisplayType;
typedef void (*EglProcFn)(void);

#define EGL_FALSE                             0u
#define EGL_TRUE                              1u
#define EGL_DEFAULT_DISPLAY                   ((EGLNativeDisplayType)0)
#define EGL_NO_CONTEXT                        ((EGLContext)0)
#define EGL_NO_DISPLAY                        ((EGLDisplay)0)
#define EGL_NO_SURFACE                        ((EGLSurface)0)
#define EGL_NONE                              0x3038
#define EGL_RED_SIZE                          0x3024
#define EGL_GREEN_SIZE                        0x3023
#define EGL_BLUE_SIZE                         0x3022
#define EGL_ALPHA_SIZE                        0x3021
#define EGL_SURFACE_TYPE                      0x3033
#define EGL_PBUFFER_BIT                       0x0001
#define EGL_RENDERABLE_TYPE                   0x3040
#define EGL_OPENGL_BIT                        0x0008
#define EGL_OPENGL_API                        0x30A2
#define EGL_WIDTH                             0x3057
#define EGL_HEIGHT                            0x3056
#define EGL_EXTENSIONS                        0x3055
#define EGL_CONTEXT_MAJOR_VERSION             0x3098
#define EGL_CONTEXT_MINOR_VERSION             0x30FB
#define EGL_CONTEXT_OPENGL_PROFILE_MASK       0x30FD
#define EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT   0x00000001
#define EGL_PLATFORM_SURFACELESS_MESA         0x31DDu

typedef uint32_t  GLenum;
typedef uint8_t   GLboolean;
typedef uint32_t  GLbitfield;
typedef int32_t   GLint;
typedef uint32_t  GLuint;
typedef int32_t   GLsizei;
typedef char      GLchar;
typedef ptrdiff_t GLintptr;
typedef ptrdiff_t GLsizeiptr;

#define GL_NO_ERROR                           0x0000u
#define GL_FALSE                              0u
#define GL_TRUE                               1u
#define GL_MAJOR_VERSION                      0x821Bu
#define GL_MINOR_VERSION                      0x821Cu
#define GL_COMPUTE_SHADER                     0x91B9u
#define GL_COMPILE_STATUS                     0x8B81u
#define GL_LINK_STATUS                        0x8B82u
#define GL_SHADER_STORAGE_BUFFER              0x90D2u
#define GL_STATIC_DRAW                        0x88E4u
#define GL_DYNAMIC_DRAW                       0x88E8u
#define GL_DYNAMIC_READ                       0x88E9u
#define GL_SHADER_STORAGE_BARRIER_BIT         0x00002000u
#define GL_BUFFER_UPDATE_BARRIER_BIT          0x00000200u
#define GL_MAX_COMPUTE_WORK_GROUP_INVOCATIONS 0x90EBu
#define GL_MAX_SHADER_STORAGE_BUFFER_BINDINGS 0x90DDu

/* EGL 函数指针类型 */
typedef EGLDisplay  (*PfnEglGetDisplay)(EGLNativeDisplayType);
typedef EGLDisplay  (*PfnEglGetPlatformDisplay)(EGLenum, void*, const intptr_t*);
typedef EGLDisplay  (*PfnEglGetPlatformDisplayEXT)(EGLenum, void*, const EGLint*);
typedef EGLBoolean  (*PfnEglInitialize)(EGLDisplay, EGLint*, EGLint*);
typedef EGLBoolean  (*PfnEglTerminate)(EGLDisplay);
typedef EGLBoolean  (*PfnEglBindAPI)(EGLenum);
typedef EGLBoolean  (*PfnEglChooseConfig)(EGLDisplay, const EGLint*, EGLConfig*, EGLint, EGLint*);
typedef EGLSurface  (*PfnEglCreatePbufferSurface)(EGLDisplay, EGLConfig, const EGLint*);
typedef EGLContext  (*PfnEglCreateContext)(EGLDisplay, EGLConfig, EGLContext, const EGLint*);
typedef EGLBoolean  (*PfnEglMakeCurrent)(EGLDisplay, EGLSurface, EGLSurface, EGLContext);
typedef EGLBoolean  (*PfnEglDestroySurface)(EGLDisplay, EGLSurface);
typedef EGLBoolean  (*PfnEglDestroyContext)(EGLDisplay, EGLContext);
typedef EglProcFn   (*PfnEglGetProcAddress)(const char*);
typedef const char* (*PfnEglQueryString)(EGLDisplay, EGLint);

/* GL 4.3 Compute 函数指针类型 */
typedef GLenum (*PfnGlGetError)(void);
typedef void   (*PfnGlGetIntegerv)(GLenum, GLint*);
typedef GLuint (*PfnGlCreateShader)(GLenum);
typedef void   (*PfnGlShaderSource)(GLuint, GLsizei, const GLchar* const*, const GLint*);
typedef void   (*PfnGlCompileShader)(GLuint);
typedef void   (*PfnGlGetShaderiv)(GLuint, GLenum, GLint*);
typedef void   (*PfnGlDeleteShader)(GLuint);
typedef GLuint (*PfnGlCreateProgram)(void);
typedef void   (*PfnGlAttachShader)(GLuint, GLuint);
typedef void   (*PfnGlLinkProgram)(GLuint);
typedef void   (*PfnGlGetProgramiv)(GLuint, GLenum, GLint*);
typedef void   (*PfnGlUseProgram)(GLuint);
typedef void   (*PfnGlDeleteProgram)(GLuint);
typedef void   (*PfnGlDispatchCompute)(GLuint, GLuint, GLuint);
typedef void   (*PfnGlMemoryBarrier)(GLbitfield);
typedef void   (*PfnGlFinish)(void);
typedef void   (*PfnGlGenBuffers)(GLsizei, GLuint*);
typedef void   (*PfnGlBindBuffer)(GLenum, GLuint);
typedef void   (*PfnGlBufferData)(GLenum, GLsizeiptr, const void*, GLenum);
typedef void   (*PfnGlBufferSubData)(GLenum, GLintptr, GLsizeiptr, const void*);
typedef void   (*PfnGlBindBufferBase)(GLenum, GLuint, GLuint);
typedef void   (*PfnGlGetBufferSubData)(GLenum, GLintptr, GLsizeiptr, void*);
typedef void   (*PfnGlDeleteBuffers)(GLsizei, const GLuint*);
typedef GLint  (*PfnGlGetUniformLocation)(GLuint, const GLchar*);
typedef void   (*PfnGlUniform1i)(GLint, GLint);
typedef void   (*PfnGlUniform2ui)(GLint, GLuint, GLuint);

typedef struct GlApiTable {
    void* lib_egl;
    void* lib_gl;

    PfnEglGetDisplay            eglGetDisplay;
    PfnEglGetPlatformDisplay    eglGetPlatformDisplay;
    PfnEglGetPlatformDisplayEXT eglGetPlatformDisplayEXT;
    PfnEglInitialize            eglInitialize;
    PfnEglTerminate             eglTerminate;
    PfnEglBindAPI               eglBindAPI;
    PfnEglChooseConfig          eglChooseConfig;
    PfnEglCreatePbufferSurface  eglCreatePbufferSurface;
    PfnEglCreateContext         eglCreateContext;
    PfnEglMakeCurrent           eglMakeCurrent;
    PfnEglDestroySurface        eglDestroySurface;
    PfnEglDestroyContext        eglDestroyContext;
    PfnEglGetProcAddress        eglGetProcAddress;
    PfnEglQueryString           eglQueryString;

    PfnGlGetError               glGetError;
    PfnGlGetIntegerv            glGetIntegerv;
    PfnGlCreateShader           glCreateShader;
    PfnGlShaderSource           glShaderSource;
    PfnGlCompileShader          glCompileShader;
    PfnGlGetShaderiv            glGetShaderiv;
    PfnGlDeleteShader           glDeleteShader;
    PfnGlCreateProgram          glCreateProgram;
    PfnGlAttachShader           glAttachShader;
    PfnGlLinkProgram            glLinkProgram;
    PfnGlGetProgramiv           glGetProgramiv;
    PfnGlUseProgram             glUseProgram;
    PfnGlDeleteProgram          glDeleteProgram;
    PfnGlDispatchCompute        glDispatchCompute;
    PfnGlMemoryBarrier          glMemoryBarrier;
    PfnGlFinish                 glFinish;
    PfnGlGenBuffers             glGenBuffers;
    PfnGlBindBuffer             glBindBuffer;
    PfnGlBufferData             glBufferData;
    PfnGlBufferSubData          glBufferSubData;
    PfnGlBindBufferBase         glBindBufferBase;
    PfnGlGetBufferSubData       glGetBufferSubData;
    PfnGlDeleteBuffers          glDeleteBuffers;
    PfnGlGetUniformLocation     glGetUniformLocation;
    PfnGlUniform1i              glUniform1i;
    PfnGlUniform2ui             glUniform2ui;
} GlApiTable;

typedef struct GlPathTracerCtx {
    GlApiTable api;
    EGLDisplay display;
    EGLSurface surface;
    EGLContext context;

    /* 5 个 Compute Program */
    GLuint prog_clear;
    GLuint prog_pathtrace;
    GLuint prog_atrous;
    GLuint prog_bloom_h;
    GLuint prog_tonemap;

    GLint loc_atrous_step;
    GLint loc_bloom_h_dims;
    GLint loc_tonemap_bloom_dims;

    /* 场景与帧缓冲 SSBO */
    GLuint ssbo_uniforms;
    GLuint ssbo_bvh;
    GLuint ssbo_tris;
    GLuint ssbo_skin;
    GLuint ssbo_env;
    GLuint ssbo_accum_rad;
    GLuint ssbo_accum_gbuf;
    GLuint ssbo_denoise_a;
    GLuint ssbo_denoise_b;
    GLuint ssbo_bloom_h;
    GLuint ssbo_out_rgba8;

    uint64_t scene_hash;
    uint64_t env_hash;
    int      has_scene;
    int      has_env;

    uint32_t fb_width;
    uint32_t fb_height;
    uint32_t bloom_w;
    uint32_t bloom_h;
} GlPathTracerCtx;

static atomic_int g_gl_avail_cache = -1;

/* ============================================================================
 * 2. GLSL #version 430 core 公共片段与 5 套 Compute Shader 源码
 * ========================================================================== */

static const char* const kGlslCommonHeader =
    "#version 430 core\n"
    "const float PI = 3.14159265358979323846;\n"
    "const float TAU = 6.28318530717958647692;\n"
    "const float INDIRECT_RADIANCE_CLAMP = 6.0;\n"
    "const uint GPU_BVH_LEAF_FLAG = 0x80000000u;\n"
    "const uint GPU_BVH_INDEX_MASK = 0x7FFFFFFFu;\n"
    "const uint SURFACE_TAG_SKY = 0u;\n"
    "const uint SURFACE_TAG_MODEL = 1u;\n"
    "const uint SURFACE_TAG_GROUND = 2u;\n"
    "const uint GPU_GROUND_WATER_MIRROR = 0u;\n"
    "const uint GPU_GROUND_WET_REFLECTIVE = 1u;\n"
    "const uint GPU_GROUND_STUDIO_FLOOR = 2u;\n"
    "const uint GPU_GROUND_MATTE_GROUND = 3u;\n"
    "const uint GPU_GROUND_TRANSPARENT_SHADOW_CATCHER = 4u;\n"
    "const uint GPU_SKY_STUDIO_SOFTBOX = 1u;\n"
    "struct GpuBvhNode {\n"
    "    float bmin_x; float bmin_y; float bmin_z; uint left_or_first;\n"
    "    float bmax_x; float bmax_y; float bmax_z; uint right_or_count;\n"
    "};\n"
    "struct GpuTriangle {\n"
    "    vec4 p0_u0;\n"
    "    vec4 p1_v0;\n"
    "    vec4 p2_u1;\n"
    "    vec4 n_v1;\n"
    "    vec4 e0_u2;\n"
    "    vec4 e1_v2;\n"
    "    uvec4 flags_pad;\n"
    "};\n"
    "struct GpuAreaLight {\n"
    "    vec4 dir_radius;\n"
    "    vec4 rad_weight;\n"
    "};\n"
    "struct AccumRad {\n"
    "    vec4 diff_alpha;\n"
    "    vec4 spec_shadow;\n"
    "};\n"
    "struct AccumGbuf {\n"
    "    vec4 albedo_acnt;\n"
    "    vec4 norm_depth;\n"
    "    uvec4 meta;\n"
    "};\n"
    "struct DenoisePixel {\n"
    "    vec4 diff_shadow;\n"
    "    vec4 spec_alpha;\n"
    "};\n"
    "layout(std430, binding = 0) readonly buffer UniformBuf {\n"
    "    uvec4 u0;\n"
    "    uvec4 u1;\n"
    "    vec4  cam_pos_fov;\n"
    "    vec4  cam_right_dof;\n"
    "    vec4  cam_up_focus;\n"
    "    vec4  cam_fwd_ortho;\n"
    "    uvec4 counts;\n"
    "    float u_scale;\n"
    "    float v_scale;\n"
    "    uint  env_width;\n"
    "    uint  env_height;\n"
    "    float ground_y;\n"
    "    uint  ground_material;\n"
    "    uint  show_ground;\n"
    "    uint  transparent_bg;\n"
    "    uint  sky_mode;\n"
    "    float atmosphere_density;\n"
    "    float extent;\n"
    "    float bevel_width;\n"
    "    vec4  mat_params;\n"
    "    float bloom_strength;\n"
    "    float brightness;\n"
    "    float contrast;\n"
    "    uint  denoise_enabled;\n"
    "    uvec4 misc;\n"
    "    GpuAreaLight lights[3];\n"
    "} U;\n"
    "float luma3(vec3 c) { return c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722; }\n"
    "vec3 normalize_safe(vec3 v) {\n"
    "    float l2 = dot(v, v);\n"
    "    return (l2 > 1e-12) ? (v * inversesqrt(l2)) : vec3(0.0, 1.0, 0.0);\n"
    "}\n";

/* Program 1: Clear Accum */
static const char* const kGlslClearBody =
    "layout(local_size_x = 8, local_size_y = 8, local_size_z = 1) in;\n"
    "layout(std430, binding = 5) writeonly buffer AccumRadBuf { AccumRad accum_rad[]; };\n"
    "layout(std430, binding = 6) writeonly buffer AccumGbufBuf { AccumGbuf accum_gbuf[]; };\n"
    "void main() {\n"
    "    uint px = gl_GlobalInvocationID.x;\n"
    "    uint py = gl_GlobalInvocationID.y;\n"
    "    if (px >= U.u0.x || py >= U.u0.y) return;\n"
    "    uint idx = py * U.u0.x + px;\n"
    "    accum_rad[idx].diff_alpha = vec4(0.0);\n"
    "    accum_rad[idx].spec_shadow = vec4(0.0);\n"
    "    accum_gbuf[idx].albedo_acnt = vec4(0.0);\n"
    "    accum_gbuf[idx].norm_depth = vec4(0.0);\n"
    "    accum_gbuf[idx].meta = uvec4(0u);\n"
    "}\n";

/* Program 2: PathTrace Batch (拆分为 3 段以保持单字面量简洁) */
static const char* const kGlslPathTracePart1 =
    "layout(local_size_x = 8, local_size_y = 8, local_size_z = 1) in;\n"
    "layout(std430, binding = 1) readonly buffer BvhBuf { GpuBvhNode bvh_nodes[]; };\n"
    "layout(std430, binding = 2) readonly buffer TriBuf { GpuTriangle triangles[]; };\n"
    "layout(std430, binding = 3) readonly buffer SkinBuf { uint skin_pixels[]; };\n"
    "layout(std430, binding = 4) readonly buffer EnvBuf { vec4 env_pixels[]; };\n"
    "layout(std430, binding = 5) buffer AccumRadBuf { AccumRad accum_rad[]; };\n"
    "layout(std430, binding = 6) buffer AccumGbufBuf { AccumGbuf accum_gbuf[]; };\n"
    "layout(std430, binding = 7) writeonly buffer DenoiseOutBuf { DenoisePixel denoise_out[]; };\n"
    "uint pcg_hash(uint v) {\n"
    "    uint state = v * 747796405u + 2891336453u;\n"
    "    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;\n"
    "    return (word >> 22u) ^ word;\n"
    "}\n"
    "uint rng_init(uint x, uint y, uint sample_idx, uint seed) {\n"
    "    return pcg_hash(x * 1973593129u + y * 927700009u + sample_idx * 266991397u + seed * 747796405u);\n"
    "}\n"
    "float rng_f32(inout uint state) {\n"
    "    state = state * 747796405u + 2891336453u;\n"
    "    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;\n"
    "    uint r = (word >> 22u) ^ word;\n"
    "    return float(r >> 8u) * (1.0 / 16777216.0);\n"
    "}\n"
    "void build_onb(vec3 n, out vec3 t, out vec3 b) {\n"
    "    float s = (n.z >= 0.0) ? 1.0 : -1.0;\n"
    "    float a = -1.0 / (s + n.z);\n"
    "    float k = n.x * n.y * a;\n"
    "    t = vec3(1.0 + s * n.x * n.x * a, s * k, -s * n.x);\n"
    "    b = vec3(k, s + n.y * n.y * a, -n.y);\n"
    "}\n"
    "vec3 sample_cosine_hemi(vec3 n, float u1, float u2) {\n"
    "    float r = sqrt(clamp(u1, 0.0, 0.999999));\n"
    "    float phi = TAU * u2;\n"
    "    float z = sqrt(max(0.0, 1.0 - r * r));\n"
    "    vec3 t, b; build_onb(n, t, b);\n"
    "    return normalize_safe(t * (r * cos(phi)) + b * (r * sin(phi)) + n * z);\n"
    "}\n"
    "vec2 sample_concentric_disk(float u1, float u2) {\n"
    "    float sx = 2.0 * u1 - 1.0;\n"
    "    float sy = 2.0 * u2 - 1.0;\n"
    "    if (sx == 0.0 && sy == 0.0) return vec2(0.0);\n"
    "    float r, theta;\n"
    "    if (abs(sx) > abs(sy)) { r = sx; theta = (PI * 0.25) * (sy / sx); }\n"
    "    else { r = sy; theta = (PI * 0.5) - (PI * 0.25) * (sx / sy); }\n"
    "    return vec2(r * cos(theta), r * sin(theta));\n"
    "}\n"
    "vec3 sample_cone(vec3 axis, float angular_radius, float u1, float u2) {\n"
    "    if (angular_radius <= 1e-5) return axis;\n"
    "    float cos_max = cos(angular_radius);\n"
    "    float cos_theta = 1.0 - u1 * (1.0 - cos_max);\n"
    "    float sin_theta = sqrt(max(0.0, 1.0 - cos_theta * cos_theta));\n"
    "    float phi = TAU * u2;\n"
    "    vec3 t, b; build_onb(axis, t, b);\n"
    "    return normalize_safe(t * (cos(phi) * sin_theta) + b * (sin(phi) * sin_theta) + axis * cos_theta);\n"
    "}\n"
    "vec3 fresnel_schlick(float cos_theta, vec3 f0) {\n"
    "    float m = clamp(1.0 - clamp(cos_theta, 0.0, 1.0), 0.0, 1.0);\n"
    "    float m2 = m * m;\n"
    "    return f0 + (vec3(1.0) - f0) * (m2 * m2 * m);\n"
    "}\n"
    "float fresnel_schlick_s(float cos_theta, float f0) {\n"
    "    float m = clamp(1.0 - clamp(cos_theta, 0.0, 1.0), 0.0, 1.0);\n"
    "    float m2 = m * m;\n"
    "    return f0 + (1.0 - f0) * (m2 * m2 * m);\n"
    "}\n"
    "float ggx_d(float ndoth, float alpha) {\n"
    "    float a2 = max(alpha * alpha, 1e-6);\n"
    "    float d = ndoth * ndoth * (a2 - 1.0) + 1.0;\n"
    "    return a2 / max(PI * d * d, 1e-7);\n"
    "}\n"
    "float smith_g1(float ndotx, float alpha) {\n"
    "    float a2 = alpha * alpha;\n"
    "    return (2.0 * ndotx) / max(ndotx + sqrt(max(a2 + (1.0 - a2) * ndotx * ndotx, 1e-7)), 1e-7);\n"
    "}\n"
    "float smith_g(float ndotv, float ndotl, float alpha) {\n"
    "    return smith_g1(ndotv, alpha) * smith_g1(ndotl, alpha);\n"
    "}\n"
    "vec3 sample_ggx_h(vec3 n, float alpha, float u1, float u2) {\n"
    "    float a2 = max(alpha * alpha, 1e-6);\n"
    "    float u = clamp(u1, 1e-6, 0.999999);\n"
    "    float ct = sqrt(max(0.0, (1.0 - u) / (1.0 + (a2 - 1.0) * u)));\n"
    "    float st = sqrt(max(0.0, 1.0 - ct * ct));\n"
    "    float phi = TAU * u2;\n"
    "    vec3 t, b; build_onb(n, t, b);\n"
    "    return normalize_safe(t * (cos(phi) * st) + b * (sin(phi) * st) + n * ct);\n"
    "}\n"
    "vec3 clamp_rad(vec3 v, float max_luma) {\n"
    "    if (any(isnan(v)) || any(isinf(v))) return vec3(0.0);\n"
    "    vec3 c = max(v, vec3(0.0));\n"
    "    float peak = max(c.x, max(c.y, c.z));\n"
    "    return (peak > max_luma && peak > 0.0) ? (c * (max_luma / peak)) : c;\n"
    "}\n"
    "float srgb_ch_to_lin(float c) {\n"
    "    return (c <= 0.04045) ? (c / 12.92) : pow((c + 0.055) / 1.055, 2.4);\n"
    "}\n"
    "bool sample_skin_nearest(float u, float v, out vec3 albedo) {\n"
    "    int sw = max(int(U.counts.z), 1);\n"
    "    int sh = max(int(U.counts.w), 1);\n"
    "    int tu = clamp(int(floor(u * U.u_scale)), 0, sw - 1);\n"
    "    int tv = clamp(int(floor(v * U.v_scale)), 0, sh - 1);\n"
    "    uint packed = skin_pixels[tv * sw + tu];\n"
    "    uint a8 = (packed >> 24u) & 0xFFu;\n"
    "    if (a8 < 128u) { albedo = vec3(0.0); return false; }\n"
    "    albedo = vec3(\n"
    "        srgb_ch_to_lin(float(packed & 0xFFu) * (1.0 / 255.0)),\n"
    "        srgb_ch_to_lin(float((packed >> 8u) & 0xFFu) * (1.0 / 255.0)),\n"
    "        srgb_ch_to_lin(float((packed >> 16u) & 0xFFu) * (1.0 / 255.0))\n"
    "    );\n"
    "    return true;\n"
    "}\n"
    "vec3 sample_env(vec3 dir) {\n"
    "    vec3 d = normalize_safe(dir);\n"
    "    float phi = (abs(d.x) + abs(d.z) > 1e-8) ? atan(d.z, d.x) : 0.0;\n"
    "    float u = fract(phi / TAU + 1.0);\n"
    "    float v = clamp(acos(clamp(d.y, -1.0, 1.0)) / PI, 0.0, 1.0);\n"
    "    int ew = max(int(U.env_width), 1);\n"
    "    int eh = max(int(U.env_height), 1);\n"
    "    float fx = u * float(ew);\n"
    "    float fy = v * float(max(eh - 1, 0));\n"
    "    int x0 = int(floor(fx)) % ew; if (x0 < 0) x0 += ew;\n"
    "    int x1 = (x0 + 1) % ew;\n"
    "    int y0 = clamp(int(floor(fy)), 0, eh - 1);\n"
    "    int y1 = min(y0 + 1, eh - 1);\n"
    "    float tx = fract(fx);\n"
    "    float ty = fract(fy);\n"
    "    vec3 c00 = env_pixels[y0 * ew + x0].xyz;\n"
    "    vec3 c10 = env_pixels[y0 * ew + x1].xyz;\n"
    "    vec3 c01 = env_pixels[y1 * ew + x0].xyz;\n"
    "    vec3 c11 = env_pixels[y1 * ew + x1].xyz;\n"
    "    return mix(mix(c00, c10, tx), mix(c01, c11, tx), ty);\n"
    "}\n"
    "vec3 sample_horizon_color() {\n"
    "    return 0.25 * (sample_env(vec3(1.0, 0.03, 0.0)) + sample_env(vec3(-1.0, 0.03, 0.0))\n"
    "        + sample_env(vec3(0.0, 0.03, 1.0)) + sample_env(vec3(0.0, 0.03, -1.0)));\n"
    "}\n";

static const char* const kGlslPathTracePart2 =
    "struct SurfaceHit {\n"
    "    float t;\n"
    "    vec3 pos;\n"
    "    vec3 geo_n;\n"
    "    vec3 shade_n;\n"
    "    vec3 albedo;\n"
    "};\n"
    "bool aabb_hit(vec3 bmin, vec3 bmax, vec3 ro, vec3 inv_d, float t_min, float t_max) {\n"
    "    vec3 t0 = (bmin - ro) * inv_d;\n"
    "    vec3 t1 = (bmax - ro) * inv_d;\n"
    "    vec3 ts = min(t0, t1);\n"
    "    vec3 tb = max(t0, t1);\n"
    "    float te = max(t_min, max(ts.x, max(ts.y, ts.z)));\n"
    "    float tx = min(t_max, min(tb.x, min(tb.y, tb.z)));\n"
    "    return te <= tx;\n"
    "}\n"
    "vec3 safe_inv_dir(vec3 d) {\n"
    "    return vec3(\n"
    "        (abs(d.x) > 1e-12) ? (1.0 / d.x) : ((d.x < 0.0) ? -1e12 : 1e12),\n"
    "        (abs(d.y) > 1e-12) ? (1.0 / d.y) : ((d.y < 0.0) ? -1e12 : 1e12),\n"
    "        (abs(d.z) > 1e-12) ? (1.0 / d.z) : ((d.z < 0.0) ? -1e12 : 1e12)\n"
    "    );\n"
    "}\n"
    "vec3 compute_bevel_normal(GpuTriangle tri, float b1, float b2) {\n"
    "    uint mask = tri.flags_pad.x;\n"
    "    float edge_bevel = U.mat_params.w;\n"
    "    float bevel_w = U.bevel_width;\n"
    "    vec3 geo_n = tri.n_v1.xyz;\n"
    "    if (mask == 0u || edge_bevel <= 1e-4 || bevel_w <= 1e-5) return geo_n;\n"
    "    vec3 p0 = tri.p0_u0.xyz;\n"
    "    vec3 p1 = tri.p1_v0.xyz;\n"
    "    vec3 p2 = tri.p2_u1.xyz;\n"
    "    vec3 tri_center = (p0 + p1 + p2) * (1.0 / 3.0);\n"
    "    float w[3]; w[0] = 1.0 - b1 - b2; w[1] = b1; w[2] = b2;\n"
    "    vec3 ea[3]; ea[0] = p1; ea[1] = p2; ea[2] = p0;\n"
    "    vec3 eb[3]; eb[0] = p2; eb[1] = p0; eb[2] = p1;\n"
    "    vec3 opp[3]; opp[0] = p0; opp[1] = p1; opp[2] = p2;\n"
    "    vec3 tilt = vec3(0.0);\n"
    "    for (int k = 0; k < 3; ++k) {\n"
    "        if ((mask & (1u << uint(k))) != 0u) {\n"
    "            vec3 ev = eb[k] - ea[k];\n"
    "            float elen = length(ev);\n"
    "            if (elen > 1e-6) {\n"
    "                float h = length(cross(ev, opp[k] - ea[k])) / elen;\n"
    "                if (h > 1e-5) {\n"
    "                    float eff_w = min(bevel_w, h * 0.28);\n"
    "                    float dist = w[k] * h;\n"
    "                    if (dist < eff_w) {\n"
    "                        vec3 out_dir = normalize_safe(cross(ev, geo_n));\n"
    "                        if (dot(out_dir, 0.5 * (ea[k] + eb[k]) - tri_center) < 0.0) out_dir = -out_dir;\n"
    "                        float t = 1.0 - dist / eff_w;\n"
    "                        tilt += out_dir * (t * t * (3.0 - 2.0 * t));\n"
    "                    }\n"
    "                }\n"
    "            }\n"
    "        }\n"
    "    }\n"
    "    float t2 = dot(tilt, tilt);\n"
    "    if (t2 <= 1e-8) return geo_n;\n"
    "    float tl = sqrt(t2);\n"
    "    if (tl > 1.0) tilt /= tl;\n"
    "    return normalize_safe(geo_n + tilt * (0.325 * edge_bevel));\n"
    "}\n"
    "bool bvh_intersect(vec3 ro, vec3 rd, float t_min, float t_max, out SurfaceHit hit) {\n"
    "    if (U.counts.y == 0u || U.counts.x == 0u) return false;\n"
    "    vec3 inv_d = safe_inv_dir(rd);\n"
    "    uint stack[64];\n"
    "    int sp = 0;\n"
    "    stack[sp++] = 0u;\n"
    "    float best_t = t_max;\n"
    "    int best_tri = -1;\n"
    "    float best_b1 = 0.0, best_b2 = 0.0;\n"
    "    vec3 best_albedo = vec3(0.58, 0.60, 0.64);\n"
    "    while (sp > 0) {\n"
    "        uint ni = stack[--sp];\n"
    "        GpuBvhNode node = bvh_nodes[ni];\n"
    "        if (!aabb_hit(vec3(node.bmin_x, node.bmin_y, node.bmin_z),\n"
    "                      vec3(node.bmax_x, node.bmax_y, node.bmax_z), ro, inv_d, t_min, best_t)) continue;\n"
    "        if ((node.right_or_count & GPU_BVH_LEAF_FLAG) != 0u) {\n"
    "            uint start = node.left_or_first;\n"
    "            uint cnt = node.right_or_count & GPU_BVH_INDEX_MASK;\n"
    "            for (uint i = 0u; i < cnt; ++i) {\n"
    "                uint ti = start + i;\n"
    "                GpuTriangle tri = triangles[ti];\n"
    "                vec3 pvec = cross(rd, tri.e1_v2.xyz);\n"
    "                float det = dot(tri.e0_u2.xyz, pvec);\n"
    "                if (abs(det) < 1e-8) continue;\n"
    "                float inv_det = 1.0 / det;\n"
    "                vec3 tvec = ro - tri.p0_u0.xyz;\n"
    "                float b1 = dot(tvec, pvec) * inv_det;\n"
    "                if (b1 < 0.0 || b1 > 1.0) continue;\n"
    "                vec3 qvec = cross(tvec, tri.e0_u2.xyz);\n"
    "                float b2 = dot(rd, qvec) * inv_det;\n"
    "                if (b2 < 0.0 || (b1 + b2) > 1.0) continue;\n"
    "                float t = dot(tri.e1_v2.xyz, qvec) * inv_det;\n"
    "                if (t <= t_min || t >= best_t) continue;\n"
    "                float w0 = 1.0 - b1 - b2;\n"
    "                float u = w0 * tri.p0_u0.w + b1 * tri.p2_u1.w + b2 * tri.e0_u2.w;\n"
    "                float v = w0 * tri.p1_v0.w + b1 * tri.n_v1.w + b2 * tri.e1_v2.w;\n"
    "                vec3 alb;\n"
    "                if (!sample_skin_nearest(u, v, alb)) continue;\n"
    "                best_t = t; best_tri = int(ti); best_b1 = b1; best_b2 = b2; best_albedo = alb;\n"
    "            }\n"
    "        } else if (sp + 2 <= 64) {\n"
    "            stack[sp++] = node.right_or_count & GPU_BVH_INDEX_MASK;\n"
    "            stack[sp++] = node.left_or_first;\n"
    "        }\n"
    "    }\n"
    "    if (best_tri < 0) return false;\n"
    "    GpuTriangle win = triangles[best_tri];\n"
    "    vec3 geo_n = win.n_v1.xyz;\n"
    "    vec3 shade_n = compute_bevel_normal(win, best_b1, best_b2);\n"
    "    if (dot(geo_n, rd) > 0.0) { geo_n = -geo_n; shade_n = -shade_n; }\n"
    "    if (dot(shade_n, geo_n) < 0.05) shade_n = geo_n;\n"
    "    hit.t = best_t;\n"
    "    hit.pos = ro + rd * best_t;\n"
    "    hit.geo_n = geo_n;\n"
    "    hit.shade_n = shade_n;\n"
    "    hit.albedo = best_albedo;\n"
    "    return true;\n"
    "}\n"
    "bool bvh_occluded(vec3 ro, vec3 rd, float t_min, float t_max) {\n"
    "    if (U.counts.y == 0u || U.counts.x == 0u) return false;\n"
    "    vec3 inv_d = safe_inv_dir(rd);\n"
    "    uint stack[64];\n"
    "    int sp = 0;\n"
    "    stack[sp++] = 0u;\n"
    "    while (sp > 0) {\n"
    "        uint ni = stack[--sp];\n"
    "        GpuBvhNode node = bvh_nodes[ni];\n"
    "        if (!aabb_hit(vec3(node.bmin_x, node.bmin_y, node.bmin_z),\n"
    "                      vec3(node.bmax_x, node.bmax_y, node.bmax_z), ro, inv_d, t_min, t_max)) continue;\n"
    "        if ((node.right_or_count & GPU_BVH_LEAF_FLAG) != 0u) {\n"
    "            uint start = node.left_or_first;\n"
    "            uint cnt = node.right_or_count & GPU_BVH_INDEX_MASK;\n"
    "            for (uint i = 0u; i < cnt; ++i) {\n"
    "                GpuTriangle tri = triangles[start + i];\n"
    "                vec3 pvec = cross(rd, tri.e1_v2.xyz);\n"
    "                float det = dot(tri.e0_u2.xyz, pvec);\n"
    "                if (abs(det) < 1e-8) continue;\n"
    "                float inv_det = 1.0 / det;\n"
    "                vec3 tvec = ro - tri.p0_u0.xyz;\n"
    "                float b1 = dot(tvec, pvec) * inv_det;\n"
    "                if (b1 < 0.0 || b1 > 1.0) continue;\n"
    "                vec3 qvec = cross(tvec, tri.e0_u2.xyz);\n"
    "                float b2 = dot(rd, qvec) * inv_det;\n"
    "                if (b2 < 0.0 || (b1 + b2) > 1.0) continue;\n"
    "                float t = dot(tri.e1_v2.xyz, qvec) * inv_det;\n"
    "                if (t <= t_min || t >= t_max) continue;\n"
    "                float w0 = 1.0 - b1 - b2;\n"
    "                float u = w0 * tri.p0_u0.w + b1 * tri.p2_u1.w + b2 * tri.e0_u2.w;\n"
    "                float v = w0 * tri.p1_v0.w + b1 * tri.n_v1.w + b2 * tri.e1_v2.w;\n"
    "                vec3 alb;\n"
    "                if (!sample_skin_nearest(u, v, alb)) continue;\n"
    "                return true;\n"
    "            }\n"
    "        } else if (sp + 2 <= 64) {\n"
    "            stack[sp++] = node.right_or_count & GPU_BVH_INDEX_MASK;\n"
    "            stack[sp++] = node.left_or_first;\n"
    "        }\n"
    "    }\n"
    "    return false;\n"
    "}\n"
    "float hash21(int x, int y, uint seed) {\n"
    "    uint h = (uint(x) * 374761393u) ^ (uint(y) * 668265263u) ^ (seed * 1597334677u);\n"
    "    h = pcg_hash(h);\n"
    "    return float(h >> 8u) * (1.0 / 16777216.0);\n"
    "}\n"
    "float vnoise2(float x, float z, uint seed) {\n"
    "    int ix = int(floor(x)); int iz = int(floor(z));\n"
    "    float fx = x - float(ix); float fz = z - float(iz);\n"
    "    float ux = fx * fx * (3.0 - 2.0 * fx); float uz = fz * fz * (3.0 - 2.0 * fz);\n"
    "    float n00 = hash21(ix, iz, seed); float n10 = hash21(ix + 1, iz, seed);\n"
    "    float n01 = hash21(ix, iz + 1, seed); float n11 = hash21(ix + 1, iz + 1, seed);\n"
    "    return mix(mix(n00, n10, ux), mix(n01, n11, ux), uz);\n"
    "}\n"
    "float fbm2(float x, float z, uint seed) {\n"
    "    float sum = 0.0, amp = 0.55;\n"
    "    for (uint oct = 0u; oct < 4u; ++oct) {\n"
    "        sum += amp * vnoise2(x, z, seed + oct * 1319u);\n"
    "        float nx = x * 1.92 - z * 0.74 + 11.7;\n"
    "        float nz = x * 0.74 + z * 1.92 - 7.3;\n"
    "        x = nx; z = nz; amp *= 0.48;\n"
    "    }\n"
    "    return sum;\n"
    "}\n"
    "struct GroundEval { vec3 albedo; vec3 normal; float roughness; vec3 f0; float fog_blend; vec3 fog_color; };\n"
    "GroundEval eval_ground(vec3 hit_pos, vec3 horizon_col) {\n"
    "    float inv_ext = 1.0 / max(U.extent, 1.0);\n"
    "    float px = hit_pos.x * inv_ext; float pz = hit_pos.z * inv_ext;\n"
    "    float radial = sqrt(px * px + pz * pz);\n"
    "    float atmo = U.atmosphere_density;\n"
    "    uint seed = U.u1.z;\n"
    "    GroundEval g;\n"
    "    if (U.ground_material == GPU_GROUND_WATER_MIRROR) {\n"
    "        float wave_atten = 1.0 / (1.0 + radial * 0.14);\n"
    "        float near_calm = smoothstep(0.15, 2.2, radial) * 0.55 + 0.45;\n"
    "        float amp = 0.014 * wave_atten * near_calm;\n"
    "        float dx = cos(px * 7.5 + pz * 2.1) * 0.45 + cos(px * 15.2 - pz * 9.8) * 0.30\n"
    "            + sin(px * 27.0 + pz * 19.0) * 0.15\n"
    "            + (vnoise2(px * 6.0 + 0.05, pz * 6.0, seed) - vnoise2(px * 6.0 - 0.05, pz * 6.0, seed)) * 1.4;\n"
    "        float dz = cos(pz * 8.3 - px * 2.9) * 0.45 + sin(pz * 14.1 + px * 11.2) * 0.30\n"
    "            + cos(pz * 25.0 - px * 17.5) * 0.15\n"
    "            + (vnoise2(px * 6.0, pz * 6.0 + 0.05, seed) - vnoise2(px * 6.0, pz * 6.0 - 0.05, seed)) * 1.4;\n"
    "        g.albedo = vec3(0.016, 0.032, 0.048);\n"
    "        g.normal = normalize_safe(vec3(-dx * amp, 1.0, -dz * amp));\n"
    "        g.roughness = 0.025; g.f0 = vec3(0.02);\n"
    "        g.fog_blend = clamp(1.0 - exp(-radial * (0.015 + atmo * 0.055)), 0.0, 0.96);\n"
    "        g.fog_color = horizon_col;\n"
    "    } else if (U.ground_material == GPU_GROUND_WET_REFLECTIVE) {\n"
    "        float puddle = smoothstep(0.45, 0.62, fbm2(px * 1.15, pz * 1.15, seed + 313u));\n"
    "        float micro = fbm2(px * 8.5, pz * 8.5, seed + 773u);\n"
    "        float gx = fbm2((px + 0.04) * 8.5, pz * 8.5, seed + 773u) - micro;\n"
    "        float gz = fbm2(px * 8.5, (pz + 0.04) * 8.5, seed + 773u) - micro;\n"
    "        float bump = (1.0 - puddle) * 0.28 + puddle * 0.015;\n"
    "        vec3 slate = vec3(0.068, 0.072, 0.082) * (0.82 + 0.35 * micro);\n"
    "        g.albedo = slate * (1.0 - puddle * 0.52);\n"
    "        g.normal = normalize_safe(vec3(-gx * bump, 1.0, -gz * bump));\n"
    "        g.roughness = 0.28 * (1.0 - puddle) + 0.03 * puddle;\n"
    "        g.f0 = vec3(0.035 + 0.01 * puddle);\n"
    "        g.fog_blend = clamp(1.0 - exp(-radial * (0.022 + atmo * 0.068)), 0.0, 0.98);\n"
    "        g.fog_color = horizon_col;\n"
    "    } else if (U.ground_material == GPU_GROUND_STUDIO_FLOOR) {\n"
    "        g.albedo = (U.sky_mode == GPU_SKY_STUDIO_SOFTBOX) ? vec3(0.055, 0.060, 0.070) : vec3(0.13, 0.135, 0.145);\n"
    "        g.normal = vec3(0.0, 1.0, 0.0); g.roughness = 0.14; g.f0 = vec3(0.04);\n"
    "        g.fog_blend = smoothstep(2.2, 16.0, radial); g.fog_color = horizon_col;\n"
    "    } else if (U.ground_material == GPU_GROUND_MATTE_GROUND) {\n"
    "        float grain = fbm2(px * 3.2, pz * 3.2, seed + 557u);\n"
    "        g.albedo = vec3(0.21, 0.23, 0.20) * (0.86 + 0.26 * grain);\n"
    "        g.normal = vec3(0.0, 1.0, 0.0); g.roughness = 0.85; g.f0 = vec3(0.025);\n"
    "        g.fog_blend = clamp(1.0 - exp(-radial * (0.035 + atmo * 0.085)), 0.0, 0.99);\n"
    "        g.fog_color = horizon_col;\n"
    "    } else {\n"
    "        g.albedo = vec3(0.92); g.normal = vec3(0.0, 1.0, 0.0); g.roughness = 0.9;\n"
    "        g.f0 = vec3(0.02); g.fog_blend = 0.0; g.fog_color = vec3(0.0);\n"
    "    }\n"
    "    return g;\n"
    "}\n";

static const char* const kGlslPathTracePart3 =
    "void eval_model_nee(SurfaceHit hit, vec3 wo, float ray_eps, inout uint rng,\n"
    "                    out vec3 diff_irrad, out vec3 spec_rad) {\n"
    "    float roughness = U.mat_params.x;\n"
    "    float clearcoat = U.mat_params.y;\n"
    "    float metallic = U.mat_params.z;\n"
    "    vec3 n = hit.shade_n;\n"
    "    float ndotv = max(dot(n, wo), 1e-4);\n"
    "    float alpha = max(roughness * roughness, 0.0025);\n"
    "    float coat_alpha = 0.0064;\n"
    "    vec3 f0 = hit.albedo * metallic + vec3(0.04) * (1.0 - metallic);\n"
    "    diff_irrad = vec3(0.0); spec_rad = vec3(0.0);\n"
    "    vec3 so = hit.pos + hit.geo_n * ray_eps;\n"
    "    uint lc = min(U.misc.x, 3u);\n"
    "    for (uint i = 0u; i < lc; ++i) {\n"
    "        vec3 wi = sample_cone(U.lights[i].dir_radius.xyz, U.lights[i].dir_radius.w, rng_f32(rng), rng_f32(rng));\n"
    "        float ndotl = dot(n, wi);\n"
    "        if (ndotl <= 1e-4 || dot(hit.geo_n, wi) <= 0.0) continue;\n"
    "        if (bvh_occluded(so, wi, ray_eps, 1e6)) continue;\n"
    "        vec3 h = normalize_safe(wo + wi);\n"
    "        float ndoth = max(dot(n, h), 0.0);\n"
    "        float vdoth = max(dot(wo, h), 0.0);\n"
    "        vec3 f = fresnel_schlick(vdoth, f0);\n"
    "        vec3 spec_brdf = f * (ggx_d(ndoth, alpha) * smith_g(ndotv, ndotl, alpha) / max(4.0 * ndotv * ndotl, 1e-5));\n"
    "        vec3 coat_spec = vec3(0.0); float coat_atten = 1.0;\n"
    "        if (clearcoat > 0.001) {\n"
    "            float fc = fresnel_schlick_s(vdoth, 0.04) * clearcoat;\n"
    "            coat_spec = vec3(fc * ggx_d(ndoth, coat_alpha) * smith_g(ndotv, ndotl, coat_alpha) / max(4.0 * ndotv * ndotl, 1e-5));\n"
    "            coat_atten = 1.0 - fc * 0.5;\n"
    "        }\n"
    "        vec3 kd = (vec3(1.0) - f) * (1.0 - metallic) * coat_atten;\n"
    "        vec3 li = U.lights[i].rad_weight.xyz * ndotl;\n"
    "        diff_irrad += kd * (li * (1.0 / PI));\n"
    "        spec_rad += (spec_brdf * coat_atten + coat_spec) * li;\n"
    "    }\n"
    "}\n"
    "void eval_ground_nee(vec3 hit_pos, GroundEval g, vec3 wo, float ray_eps, inout uint rng,\n"
    "                     out vec3 diff_rad, out vec3 spec_rad) {\n"
    "    vec3 n = g.normal;\n"
    "    float ndotv = max(dot(n, wo), 1e-4);\n"
    "    float alpha = max(g.roughness * g.roughness, 0.0006);\n"
    "    vec3 so = hit_pos + vec3(0.0, ray_eps, 0.0);\n"
    "    diff_rad = vec3(0.0); spec_rad = vec3(0.0);\n"
    "    uint lc = min(U.misc.x, 3u);\n"
    "    for (uint i = 0u; i < lc; ++i) {\n"
    "        vec3 wi = sample_cone(U.lights[i].dir_radius.xyz, U.lights[i].dir_radius.w, rng_f32(rng), rng_f32(rng));\n"
    "        float ndotl = dot(n, wi);\n"
    "        if (ndotl <= 1e-4 || wi.y <= 0.0) continue;\n"
    "        if (bvh_occluded(so, wi, ray_eps, 1e6)) continue;\n"
    "        vec3 h = normalize_safe(wo + wi);\n"
    "        float ndoth = max(dot(n, h), 0.0);\n"
    "        float vdoth = max(dot(wo, h), 0.0);\n"
    "        vec3 f = fresnel_schlick(vdoth, g.f0);\n"
    "        vec3 spec_brdf = f * (ggx_d(ndoth, alpha) * smith_g(ndotv, ndotl, alpha) / max(4.0 * ndotv * ndotl, 1e-5));\n"
    "        vec3 li = U.lights[i].rad_weight.xyz * ndotl;\n"
    "        diff_rad += g.albedo * (vec3(1.0) - f) * (li * (1.0 / PI));\n"
    "        spec_rad += clamp_rad(spec_brdf * li, 18.0);\n"
    "    }\n"
    "}\n"
    "vec3 trace_indirect(vec3 ro, vec3 rd, float ray_eps, vec3 horizon_col, inout uint rng) {\n"
    "    float roughness = U.mat_params.x;\n"
    "    float clearcoat = U.mat_params.y;\n"
    "    float metallic = U.mat_params.z;\n"
    "    vec3 tp = vec3(1.0); vec3 rad = vec3(0.0);\n"
    "    uint rem = max((U.u1.y > 1u) ? (U.u1.y - 1u) : 1u, 1u);\n"
    "    for (uint b = 0u; b < rem; ++b) {\n"
    "        SurfaceHit hit;\n"
    "        bool has_m = bvh_intersect(ro, rd, ray_eps, 1e6, hit);\n"
    "        float max_t = has_m ? hit.t : 1e6;\n"
    "        float gt = -1.0;\n"
    "        if (U.show_ground != 0u && U.ground_material != GPU_GROUND_TRANSPARENT_SHADOW_CATCHER && rd.y < -1e-5) {\n"
    "            float t = (U.ground_y - ro.y) / rd.y;\n"
    "            if (t > ray_eps && t < max_t) gt = t;\n"
    "        }\n"
    "        if (gt > 0.0) {\n"
    "            vec3 hp = ro + rd * gt;\n"
    "            GroundEval g = eval_ground(hp, horizon_col);\n"
    "            vec3 wo = -rd; vec3 gd, gs;\n"
    "            eval_ground_nee(hp, g, wo, ray_eps, rng, gd, gs);\n"
    "            vec3 direct = (gd + gs) * (1.0 - g.fog_blend) + g.fog_color * g.fog_blend;\n"
    "            rad += tp * clamp_rad(direct, INDIRECT_RADIANCE_CLAMP);\n"
    "            if (b + 1u >= rem) break;\n"
    "            vec3 favg = fresnel_schlick(max(dot(g.normal, wo), 0.0), g.f0);\n"
    "            float p_spec = clamp(max(favg.x, max(favg.y, favg.z)), 0.1, 0.92);\n"
    "            if (rng_f32(rng) < p_spec) {\n"
    "                float alpha = max(g.roughness * g.roughness, 0.0006);\n"
    "                vec3 h = sample_ggx_h(g.normal, alpha, rng_f32(rng), rng_f32(rng));\n"
    "                vec3 wi = reflect(-wo, h);\n"
    "                if (wi.y <= 0.001) break;\n"
    "                vec3 f = fresnel_schlick(max(dot(wo, h), 1e-4), g.f0);\n"
    "                tp *= (f / p_spec) * (1.0 - g.fog_blend);\n"
    "                ro = hp + vec3(0.0, ray_eps, 0.0); rd = wi;\n"
    "            } else {\n"
    "                vec3 wi = sample_cosine_hemi(g.normal, rng_f32(rng), rng_f32(rng));\n"
    "                tp *= (g.albedo * (vec3(1.0) - favg) / (1.0 - p_spec)) * (1.0 - g.fog_blend);\n"
    "                ro = hp + vec3(0.0, ray_eps, 0.0); rd = wi;\n"
    "            }\n"
    "        } else if (has_m) {\n"
    "            vec3 wo = -rd; vec3 di, sr;\n"
    "            eval_model_nee(hit, wo, ray_eps, rng, di, sr);\n"
    "            rad += tp * clamp_rad(di * hit.albedo + sr, INDIRECT_RADIANCE_CLAMP);\n"
    "            if (b + 1u >= rem) break;\n"
    "            float max_tp = max(tp.x, max(tp.y, tp.z));\n"
    "            if (max_tp < 0.02) break;\n"
    "            float rr = clamp(max_tp, 0.15, 0.95);\n"
    "            if (b >= 1u) { if (rng_f32(rng) > rr) break; tp /= rr; }\n"
    "            vec3 n = hit.shade_n;\n"
    "            vec3 f0 = hit.albedo * metallic + vec3(0.04) * (1.0 - metallic);\n"
    "            vec3 fest = fresnel_schlick(max(dot(n, wo), 0.0), f0);\n"
    "            float p_spec = clamp(max(fest.x, max(fest.y, fest.z)) + clearcoat * 0.25, 0.1, 0.9);\n"
    "            if (rng_f32(rng) < p_spec) {\n"
    "                float alpha = max(roughness * roughness, 0.0025);\n"
    "                vec3 h = sample_ggx_h(n, alpha, rng_f32(rng), rng_f32(rng));\n"
    "                vec3 wi = reflect(-wo, h);\n"
    "                float gdot = dot(wi, hit.geo_n);\n"
    "                if (gdot <= 0.002) wi = normalize_safe(wi - hit.geo_n * (gdot - 0.02));\n"
    "                vec3 f = fresnel_schlick(max(dot(wo, h), 1e-4), f0);\n"
    "                tp *= f / p_spec;\n"
    "                ro = hit.pos + hit.geo_n * ray_eps; rd = wi;\n"
    "            } else {\n"
    "                vec3 wi = sample_cosine_hemi(n, rng_f32(rng), rng_f32(rng));\n"
    "                if (dot(wi, hit.geo_n) <= 0.001) break;\n"
    "                tp *= hit.albedo * (1.0 - metallic) * (vec3(1.0) - fest) / (1.0 - p_spec);\n"
    "                ro = hit.pos + hit.geo_n * ray_eps; rd = wi;\n"
    "            }\n"
    "        } else {\n"
    "            rad += tp * clamp_rad(sample_env(rd), INDIRECT_RADIANCE_CLAMP * 2.5);\n"
    "            break;\n"
    "        }\n"
    "    }\n"
    "    return rad;\n"
    "}\n"
    "void main() {\n"
    "    uint px = gl_GlobalInvocationID.x;\n"
    "    uint py = gl_GlobalInvocationID.y;\n"
    "    if (px >= U.u0.x || py >= U.u0.y) return;\n"
    "    uint idx = py * U.u0.x + px;\n"
    "    vec3 diff_sum = accum_rad[idx].diff_alpha.xyz;\n"
    "    float alpha_sum = accum_rad[idx].diff_alpha.w;\n"
    "    vec3 spec_sum = accum_rad[idx].spec_shadow.xyz;\n"
    "    float sc_sum = accum_rad[idx].spec_shadow.w;\n"
    "    vec3 alb_sum = accum_gbuf[idx].albedo_acnt.xyz;\n"
    "    float alb_cnt = accum_gbuf[idx].albedo_acnt.w;\n"
    "    vec3 norm_sum = accum_gbuf[idx].norm_depth.xyz;\n"
    "    float depth_sum = accum_gbuf[idx].norm_depth.w;\n"
    "    uint cnt = accum_gbuf[idx].meta.x;\n"
    "    uint cur_tag = accum_gbuf[idx].meta.y;\n"
    "    float ray_eps = clamp(U.extent * 1e-4, 1e-4, 0.02);\n"
    "    float aspect = float(U.u0.x) / float(U.u0.y);\n"
    "    vec3 horizon_col = sample_horizon_color();\n"
    "    uint batch = max(U.u0.w, 1u);\n"
    "    for (uint s = 0u; s < batch; ++s) {\n"
    "        uint sidx = U.u0.z + s;\n"
    "        uint rng = rng_init(px, py, sidx, U.u1.z);\n"
    "        float jx = (sidx == 0u) ? 0.5 : rng_f32(rng);\n"
    "        float jy = (sidx == 0u) ? 0.5 : rng_f32(rng);\n"
    "        float sx = (((float(px) + jx) / float(U.u0.x)) * 2.0 - 1.0) * aspect * U.cam_pos_fov.w;\n"
    "        float sy = (1.0 - ((float(py) + jy) / float(U.u0.y)) * 2.0) * U.cam_pos_fov.w;\n"
    "        vec3 ro, rd;\n"
    "        if (U.cam_fwd_ortho.w > 0.0) {\n"
    "            ro = U.cam_pos_fov.xyz + U.cam_right_dof.xyz * (sx * U.cam_fwd_ortho.w)\n"
    "                 + U.cam_up_focus.xyz * (sy * U.cam_fwd_ortho.w);\n"
    "            rd = normalize_safe(U.cam_fwd_ortho.xyz);\n"
    "        } else {\n"
    "            vec3 pdir = normalize_safe(U.cam_right_dof.xyz * sx + U.cam_up_focus.xyz * sy + U.cam_fwd_ortho.xyz);\n"
    "            if (U.cam_right_dof.w > 1e-6) {\n"
    "                vec2 disk = sample_concentric_disk(rng_f32(rng), rng_f32(rng)) * U.cam_right_dof.w;\n"
    "                float ft = U.cam_up_focus.w / max(dot(pdir, U.cam_fwd_ortho.xyz), 0.2);\n"
    "                vec3 fp = U.cam_pos_fov.xyz + pdir * ft;\n"
    "                ro = U.cam_pos_fov.xyz + U.cam_right_dof.xyz * disk.x + U.cam_up_focus.xyz * disk.y;\n"
    "                rd = normalize_safe(fp - ro);\n"
    "            } else {\n"
    "                ro = U.cam_pos_fov.xyz; rd = pdir;\n"
    "            }\n"
    "        }\n"
    "        SurfaceHit hit;\n"
    "        bool has_m = bvh_intersect(ro, rd, ray_eps, 1e6, hit);\n"
    "        float max_t = has_m ? hit.t : 1e6;\n"
    "        float gt = -1.0;\n"
    "        if (U.show_ground != 0u && rd.y < -1e-5) {\n"
    "            float t = (U.ground_y - ro.y) / rd.y;\n"
    "            if (t > ray_eps && t < max_t) gt = t;\n"
    "        }\n"
    "        vec3 s_diff = vec3(0.0), s_spec = vec3(0.0), s_alb = vec3(1.0), s_norm = -rd;\n"
    "        float s_depth = 1e5, s_alpha = 0.0, s_sc = 0.0;\n"
    "        uint s_tag = SURFACE_TAG_SKY;\n"
    "        if (gt > 0.0) {\n"
    "            vec3 hp = ro + rd * gt;\n"
    "            s_depth = gt; s_tag = SURFACE_TAG_GROUND;\n"
    "            if (U.ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER && U.transparent_bg != 0u) {\n"
    "                vec3 so = hp + vec3(0.0, ray_eps, 0.0);\n"
    "                float docc = 0.0, wsum = 0.0;\n"
    "                uint lc = min(U.misc.x, 3u);\n"
    "                for (uint i = 0u; i < lc; ++i) {\n"
    "                    float w = max(luma3(U.lights[i].rad_weight.xyz), 0.1);\n"
    "                    vec3 wi = sample_cone(U.lights[i].dir_radius.xyz, max(U.lights[i].dir_radius.w, 0.05), rng_f32(rng), rng_f32(rng));\n"
    "                    if (wi.y > 0.0 && bvh_occluded(so, wi, ray_eps, U.extent * 16.0)) docc += w;\n"
    "                    wsum += w;\n"
    "                }\n"
    "                float dr = (wsum > 0.0) ? (docc / wsum) : 0.0;\n"
    "                vec3 aod = sample_cosine_hemi(vec3(0.0, 1.0, 0.0), rng_f32(rng), rng_f32(rng));\n"
    "                float aoo = bvh_occluded(so, aod, ray_eps, U.extent * 1.15) ? 1.0 : 0.0;\n"
    "                float radial = sqrt(hp.x * hp.x + hp.z * hp.z) / max(U.extent, 1.0);\n"
    "                float dfade = 1.0 - smoothstep(2.4, 5.5, radial);\n"
    "                s_sc = clamp((dr * 0.56 + aoo * 0.30) * dfade, 0.0, 0.85);\n"
    "                s_norm = vec3(0.0, 1.0, 0.0); s_alpha = 0.0;\n"
    "            } else {\n"
    "                GroundEval g = eval_ground(hp, horizon_col);\n"
    "                vec3 wo = -rd; vec3 gd, gs;\n"
    "                eval_ground_nee(hp, g, wo, ray_eps, rng, gd, gs);\n"
    "                vec3 fv = fresnel_schlick(max(dot(g.normal, wo), 0.0), g.f0);\n"
    "                float fv_max = max(fv.x, max(fv.y, fv.z));\n"
    "                float sp_p = (U.ground_material == GPU_GROUND_WATER_MIRROR)\n"
    "                    ? clamp(fv_max, 0.45, 0.96) : clamp(fv_max, 0.15, 0.90);\n"
    "                if (rng_f32(rng) < sp_p) {\n"
    "                    float alpha = max(g.roughness * g.roughness, 0.0005);\n"
    "                    vec3 h = sample_ggx_h(g.normal, alpha, rng_f32(rng), rng_f32(rng));\n"
    "                    vec3 wi = reflect(-wo, h);\n"
    "                    if (wi.y <= 0.002) wi = normalize_safe(vec3(wi.x, 0.02, wi.z));\n"
    "                    vec3 f = fresnel_schlick(max(dot(wo, h), 1e-4), g.f0);\n"
    "                    vec3 rr = trace_indirect(hp + vec3(0.0, ray_eps, 0.0), wi, ray_eps, horizon_col, rng);\n"
    "                    vec3 fb = (U.ground_material == GPU_GROUND_WATER_MIRROR) ? max(f, vec3(0.12)) : f;\n"
    "                    gs += (rr * fb) / sp_p;\n"
    "                } else {\n"
    "                    vec3 wi = sample_cosine_hemi(g.normal, rng_f32(rng), rng_f32(rng));\n"
    "                    vec3 br = trace_indirect(hp + vec3(0.0, ray_eps, 0.0), wi, ray_eps, horizon_col, rng);\n"
    "                    gd += (g.albedo * (vec3(1.0) - fv) * br) / (1.0 - sp_p);\n"
    "                }\n"
    "                float keep = 1.0 - g.fog_blend;\n"
    "                s_diff = gd * keep + g.fog_color * g.fog_blend;\n"
    "                s_spec = gs * keep;\n"
    "                s_norm = g.normal; s_alpha = 1.0;\n"
    "            }\n"
    "        } else if (has_m) {\n"
    "            vec3 wo = -rd; vec3 di, sr;\n"
    "            eval_model_nee(hit, wo, ray_eps, rng, di, sr);\n"
    "            float roughness = U.mat_params.x; float clearcoat = U.mat_params.y; float metallic = U.mat_params.z;\n"
    "            vec3 n = hit.shade_n;\n"
    "            vec3 f0 = hit.albedo * metallic + vec3(0.04) * (1.0 - metallic);\n"
    "            float ndotv = max(dot(n, wo), 1e-4);\n"
    "            vec3 fv = fresnel_schlick(ndotv, f0);\n"
    "            float cf = fresnel_schlick_s(ndotv, 0.04) * clearcoat;\n"
    "            float p_coat = clamp(cf * 0.85, 0.0, 0.35);\n"
    "            float p_spec = clamp(max(fv.x, max(fv.y, fv.z)) * (0.45 + 0.55 * metallic), 0.08, 0.85 - p_coat);\n"
    "            float p_diff = max(1.0 - p_coat - p_spec, 0.05);\n"
    "            float r = rng_f32(rng);\n"
    "            if (r < p_coat && clearcoat > 0.001) {\n"
    "                vec3 h = sample_ggx_h(n, 0.0064, rng_f32(rng), rng_f32(rng));\n"
    "                vec3 wi = reflect(-wo, h);\n"
    "                float gdot = dot(wi, hit.geo_n);\n"
    "                if (gdot <= 0.002) wi = normalize_safe(wi - hit.geo_n * (gdot - 0.02));\n"
    "                vec3 li = trace_indirect(hit.pos + hit.geo_n * ray_eps, wi, ray_eps, horizon_col, rng);\n"
    "                float fc = fresnel_schlick_s(max(dot(wo, h), 0.0), 0.04) * clearcoat;\n"
    "                sr += clamp_rad(li * (fc / p_coat), INDIRECT_RADIANCE_CLAMP * 1.5);\n"
    "            } else if (r < p_coat + p_spec) {\n"
    "                float alpha = max(roughness * roughness, 0.0025);\n"
    "                vec3 h = sample_ggx_h(n, alpha, rng_f32(rng), rng_f32(rng));\n"
    "                vec3 wi = reflect(-wo, h);\n"
    "                float gdot = dot(wi, hit.geo_n);\n"
    "                if (gdot <= 0.002) wi = normalize_safe(wi - hit.geo_n * (gdot - 0.02));\n"
    "                vec3 li = trace_indirect(hit.pos + hit.geo_n * ray_eps, wi, ray_eps, horizon_col, rng);\n"
    "                vec3 f = fresnel_schlick(max(dot(wo, h), 0.0), f0);\n"
    "                sr += clamp_rad(li * f * ((1.0 - cf * 0.5) / p_spec), INDIRECT_RADIANCE_CLAMP * 1.5);\n"
    "            } else {\n"
    "                vec3 wi = sample_cosine_hemi(n, rng_f32(rng), rng_f32(rng));\n"
    "                if (dot(wi, hit.geo_n) > 0.001) {\n"
    "                    vec3 li = trace_indirect(hit.pos + hit.geo_n * ray_eps, wi, ray_eps, horizon_col, rng);\n"
    "                    vec3 kd = (vec3(1.0) - fv) * (1.0 - metallic) * (1.0 - cf * 0.5);\n"
    "                    di += clamp_rad(li * kd / p_diff, INDIRECT_RADIANCE_CLAMP);\n"
    "                }\n"
    "            }\n"
    "            s_diff = di; s_spec = sr; s_alb = hit.albedo;\n"
    "            s_norm = hit.geo_n; s_depth = hit.t; s_alpha = 1.0; s_tag = SURFACE_TAG_MODEL;\n"
    "        } else if (U.transparent_bg == 0u) {\n"
    "            s_spec = sample_env(rd); s_alpha = 1.0;\n"
    "        }\n"
    "        if (cnt == 0u) {\n"
    "            cur_tag = s_tag;\n"
    "        } else if (s_tag == SURFACE_TAG_MODEL && cur_tag != SURFACE_TAG_MODEL) {\n"
    "            spec_sum += diff_sum;\n"
    "            diff_sum = vec3(0.0);\n"
    "            cur_tag = SURFACE_TAG_MODEL;\n"
    "        }\n"
    "        if (cur_tag == SURFACE_TAG_MODEL && s_tag != SURFACE_TAG_MODEL) {\n"
    "            spec_sum += s_diff + s_spec;\n"
    "        } else {\n"
    "            diff_sum += s_diff;\n"
    "            spec_sum += s_spec;\n"
    "        }\n"
    "        if (s_tag == SURFACE_TAG_MODEL) { alb_sum += s_alb; alb_cnt += 1.0; }\n"
    "        norm_sum += s_norm; depth_sum += s_depth; alpha_sum += s_alpha; sc_sum += s_sc;\n"
    "        cnt += 1u;\n"
    "    }\n"
    "    accum_rad[idx].diff_alpha = vec4(diff_sum, alpha_sum);\n"
    "    accum_rad[idx].spec_shadow = vec4(spec_sum, sc_sum);\n"
    "    accum_gbuf[idx].albedo_acnt = vec4(alb_sum, alb_cnt);\n"
    "    accum_gbuf[idx].norm_depth = vec4(norm_sum, depth_sum);\n"
    "    accum_gbuf[idx].meta = uvec4(cnt, cur_tag, 0u, 0u);\n"
    "    float inv = (cnt > 0u) ? (1.0 / float(cnt)) : 0.0;\n"
    "    denoise_out[idx].diff_shadow = vec4(diff_sum * inv, clamp(sc_sum * inv, 0.0, 1.0));\n"
    "    denoise_out[idx].spec_alpha = vec4(spec_sum * inv, clamp(alpha_sum * inv, 0.0, 1.0));\n"
    "}\n";

/* Program 3: A-Trous 保边降噪（step = 1, 2, 4 ping-pong） */
static const char* const kGlslAtrousBody =
    "layout(local_size_x = 8, local_size_y = 8, local_size_z = 1) in;\n"
    "layout(std430, binding = 1) readonly buffer AccumGbufBuf { AccumGbuf accum_gbuf[]; };\n"
    "layout(std430, binding = 2) readonly buffer DenoiseInBuf { DenoisePixel denoise_in[]; };\n"
    "layout(std430, binding = 3) writeonly buffer DenoiseOutBuf { DenoisePixel denoise_out[]; };\n"
    "uniform int u_atrous_step;\n"
    "const float K5[5] = float[5](1.0/16.0, 1.0/4.0, 3.0/8.0, 1.0/4.0, 1.0/16.0);\n"
    "void main() {\n"
    "    int px = int(gl_GlobalInvocationID.x);\n"
    "    int py = int(gl_GlobalInvocationID.y);\n"
    "    int w = int(U.u0.x); int h = int(U.u0.y);\n"
    "    if (px >= w || py >= h) return;\n"
    "    int idx = py * w + px;\n"
    "    uint cnt_p = accum_gbuf[idx].meta.x;\n"
    "    uint tag_p = accum_gbuf[idx].meta.y;\n"
    "    DenoisePixel cur = denoise_in[idx];\n"
    "    if (cnt_p == 0u || tag_p == SURFACE_TAG_SKY) {\n"
    "        denoise_out[idx] = cur;\n"
    "        return;\n"
    "    }\n"
    "    float inv_p = 1.0 / float(cnt_p);\n"
    "    vec3 np = normalize_safe(accum_gbuf[idx].norm_depth.xyz * inv_p);\n"
    "    float zp = accum_gbuf[idx].norm_depth.w * inv_p;\n"
    "    float lp_d = luma3(cur.diff_shadow.xyz);\n"
    "    float lp_s = luma3(cur.spec_alpha.xyz);\n"
    "    float depth_scale = max(U.extent * 0.08, 0.25);\n"
    "    float inv_dz = 1.0 / max(depth_scale * float(u_atrous_step), 1e-4);\n"
    "    float inv_dz_sc = 1.0 / max(depth_scale * 1.5 * float(u_atrous_step), 1e-4);\n"
    "    float inv_ld = 1.0 / 0.70;\n"
    "    float inv_ls = 1.0 / ((U.ground_material == GPU_GROUND_WATER_MIRROR) ? 0.32 : 0.55);\n"
    "    bool do_sc = (u_atrous_step <= 2) && (U.transparent_bg != 0u)\n"
    "        && (U.ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER)\n"
    "        && (tag_p == SURFACE_TAG_GROUND);\n"
    "    vec3 sum_d = vec3(0.0); float wsum_d = 0.0;\n"
    "    vec3 sum_s = vec3(0.0); float wsum_s = 0.0;\n"
    "    float sum_sc = 0.0; float wsum_sc = 0.0;\n"
    "    for (int ky = -2; ky <= 2; ++ky) {\n"
    "        int ny = py + ky * u_atrous_step;\n"
    "        if (ny < 0 || ny >= h) continue;\n"
    "        float wy = K5[ky + 2];\n"
    "        int nrow = ny * w;\n"
    "        for (int kx = -2; kx <= 2; ++kx) {\n"
    "            int nx = px + kx * u_atrous_step;\n"
    "            if (nx < 0 || nx >= w) continue;\n"
    "            int q = nrow + nx;\n"
    "            uint cnt_q = accum_gbuf[q].meta.x;\n"
    "            if (cnt_q == 0u || accum_gbuf[q].meta.y != tag_p) continue;\n"
    "            float inv_q = 1.0 / float(cnt_q);\n"
    "            float zq = accum_gbuf[q].norm_depth.w * inv_q;\n"
    "            float wk = wy * K5[kx + 2];\n"
    "            DenoisePixel dq = denoise_in[q];\n"
    "            if (do_sc) {\n"
    "                float w_sc = wk * exp(-abs(zp - zq) * inv_dz_sc);\n"
    "                sum_sc += dq.diff_shadow.w * w_sc;\n"
    "                wsum_sc += w_sc;\n"
    "            }\n"
    "            vec3 nq = normalize_safe(accum_gbuf[q].norm_depth.xyz * inv_q);\n"
    "            float ndot = max(dot(np, nq), 0.0);\n"
    "            if (ndot < 0.72) continue;\n"
    "            float n2 = ndot * ndot; float n4 = n2 * n2; float n8 = n4 * n4; float wn = n8 * n8 * n8;\n"
    "            float wz = exp(-abs(zp - zq) * inv_dz);\n"
    "            float wbase = wk * wn * wz;\n"
    "            float wd = wbase * exp(-abs(lp_d - luma3(dq.diff_shadow.xyz)) * inv_ld);\n"
    "            float ws = wbase * exp(-abs(lp_s - luma3(dq.spec_alpha.xyz)) * inv_ls);\n"
    "            sum_d += dq.diff_shadow.xyz * wd; wsum_d += wd;\n"
    "            sum_s += dq.spec_alpha.xyz * ws; wsum_s += ws;\n"
    "        }\n"
    "    }\n"
    "    vec3 out_d = (wsum_d > 1e-6) ? (sum_d / wsum_d) : cur.diff_shadow.xyz;\n"
    "    vec3 out_s = (wsum_s > 1e-6) ? (sum_s / wsum_s) : cur.spec_alpha.xyz;\n"
    "    float out_sc = (do_sc && wsum_sc > 1e-6) ? (sum_sc / wsum_sc) : cur.diff_shadow.w;\n"
    "    denoise_out[idx].diff_shadow = vec4(out_d, out_sc);\n"
    "    denoise_out[idx].spec_alpha = vec4(out_s, cur.spec_alpha.w);\n"
    "}\n";

/* Program 4: Bloom Extract + H Blur（半分辨率 9-tap） */
static const char* const kGlslBloomHBody =
    "layout(local_size_x = 8, local_size_y = 8, local_size_z = 1) in;\n"
    "layout(std430, binding = 1) readonly buffer AccumGbufBuf { AccumGbuf accum_gbuf[]; };\n"
    "layout(std430, binding = 2) readonly buffer DenoiseFinalBuf { DenoisePixel denoise_final[]; };\n"
    "layout(std430, binding = 3) writeonly buffer BloomHBuf { vec4 bloom_h[]; };\n"
    "uniform uvec2 u_bloom_dims;\n"
    "const float G5[5] = float[5](0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216);\n"
    "vec3 load_hdr_pixel(int x, int y, int w, int h) {\n"
    "    int cx = clamp(x, 0, w - 1); int cy = clamp(y, 0, h - 1);\n"
    "    int idx = cy * w + cx;\n"
    "    uint cnt = accum_gbuf[idx].meta.x;\n"
    "    if (cnt == 0u) return vec3(0.0);\n"
    "    uint tag = accum_gbuf[idx].meta.y;\n"
    "    vec3 d = denoise_final[idx].diff_shadow.xyz;\n"
    "    vec3 s = denoise_final[idx].spec_alpha.xyz;\n"
    "    if (tag == SURFACE_TAG_MODEL) {\n"
    "        float ac = accum_gbuf[idx].albedo_acnt.w;\n"
    "        vec3 alb = (ac > 0.5) ? (accum_gbuf[idx].albedo_acnt.xyz / ac) : vec3(1.0);\n"
    "        return d * alb + s;\n"
    "    }\n"
    "    return d + s;\n"
    "}\n"
    "vec3 extract_half(int bx, int by, int w, int h) {\n"
    "    int sx0 = min(bx * 2, w - 1); int sx1 = min(sx0 + 1, w - 1);\n"
    "    int sy0 = min(by * 2, h - 1); int sy1 = min(sy0 + 1, h - 1);\n"
    "    vec3 avg = 0.25 * (load_hdr_pixel(sx0, sy0, w, h) + load_hdr_pixel(sx1, sy0, w, h)\n"
    "                     + load_hdr_pixel(sx0, sy1, w, h) + load_hdr_pixel(sx1, sy1, w, h));\n"
    "    float l = luma3(avg);\n"
    "    float soft = clamp(l - 1.05 + 0.45, 0.0, 0.90);\n"
    "    float soft_term = (soft * soft) / (1.80 + 1e-5);\n"
    "    float contrib = max(l - 1.05, soft_term);\n"
    "    return (l > 1e-5 && contrib > 0.0) ? (avg * min(contrib / l, 4.0)) : vec3(0.0);\n"
    "}\n"
    "void main() {\n"
    "    int bx = int(gl_GlobalInvocationID.x);\n"
    "    int by = int(gl_GlobalInvocationID.y);\n"
    "    int bw = int(u_bloom_dims.x); int bh = int(u_bloom_dims.y);\n"
    "    if (bx >= bw || by >= bh) return;\n"
    "    int w = int(U.u0.x); int h = int(U.u0.y);\n"
    "    vec3 acc = extract_half(bx, by, w, h) * G5[0];\n"
    "    for (int o = 1; o < 5; ++o) {\n"
    "        int xl = max(bx - o, 0); int xr = min(bx + o, bw - 1);\n"
    "        acc += (extract_half(xl, by, w, h) + extract_half(xr, by, w, h)) * G5[o];\n"
    "    }\n"
    "    bloom_h[by * bw + bx] = vec4(acc, 0.0);\n"
    "}\n";

/* Program 5: Bloom V Blur + ACES Filmic + 亮度/对比度 + sRGB -> uint out_rgba8[] */
static const char* const kGlslToneMapBody =
    "layout(local_size_x = 8, local_size_y = 8, local_size_z = 1) in;\n"
    "layout(std430, binding = 1) readonly buffer AccumGbufBuf { AccumGbuf accum_gbuf[]; };\n"
    "layout(std430, binding = 2) readonly buffer DenoiseFinalBuf { DenoisePixel denoise_final[]; };\n"
    "layout(std430, binding = 3) readonly buffer BloomHBuf { vec4 bloom_h[]; };\n"
    "layout(std430, binding = 4) writeonly buffer OutRgbaBuf { uint out_rgba8[]; };\n"
    "uniform uvec2 u_bloom_dims;\n"
    "const float G5[5] = float[5](0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216);\n"
    "vec3 aces_filmic(vec3 x) {\n"
    "    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0));\n"
    "}\n"
    "float lin_to_srgb_ch(float v) {\n"
    "    float x = clamp(v, 0.0, 1.0);\n"
    "    return (x <= 0.0031308) ? (12.92 * x) : (1.055 * pow(x, 1.0 / 2.4) - 0.055);\n"
    "}\n"
    "vec3 sample_bloom_h_row(int x0, int x1, float tx, int y, int bw, int bh) {\n"
    "    int cy = clamp(y, 0, bh - 1);\n"
    "    int row = cy * bw;\n"
    "    return mix(bloom_h[row + x0].xyz, bloom_h[row + x1].xyz, tx);\n"
    "}\n"
    "void main() {\n"
    "    int px = int(gl_GlobalInvocationID.x);\n"
    "    int py = int(gl_GlobalInvocationID.y);\n"
    "    int w = int(U.u0.x); int h = int(U.u0.y);\n"
    "    if (px >= w || py >= h) return;\n"
    "    int idx = py * w + px;\n"
    "    uint cnt = accum_gbuf[idx].meta.x;\n"
    "    if (cnt == 0u) { out_rgba8[idx] = 0u; return; }\n"
    "    uint tag = accum_gbuf[idx].meta.y;\n"
    "    DenoisePixel dp = denoise_final[idx];\n"
    "    if (U.transparent_bg != 0u && tag == SURFACE_TAG_GROUND\n"
    "        && U.ground_material == GPU_GROUND_TRANSPARENT_SHADOW_CATCHER) {\n"
    "        uint sa = uint(clamp(round(clamp(dp.diff_shadow.w, 0.0, 1.0) * 255.0), 0.0, 255.0));\n"
    "        out_rgba8[idx] = sa << 24u;\n"
    "        return;\n"
    "    }\n"
    "    float a_f = (U.transparent_bg != 0u) ? clamp(dp.spec_alpha.w, 0.0, 1.0) : 1.0;\n"
    "    uint a8 = uint(clamp(round(a_f * 255.0), 0.0, 255.0));\n"
    "    if (a8 == 0u) { out_rgba8[idx] = 0u; return; }\n"
    "    vec3 hdr;\n"
    "    if (tag == SURFACE_TAG_MODEL) {\n"
    "        float ac = accum_gbuf[idx].albedo_acnt.w;\n"
    "        vec3 alb = (ac > 0.5) ? (accum_gbuf[idx].albedo_acnt.xyz / ac) : vec3(1.0);\n"
    "        hdr = dp.diff_shadow.xyz * alb + dp.spec_alpha.xyz;\n"
    "    } else {\n"
    "        hdr = dp.diff_shadow.xyz + dp.spec_alpha.xyz;\n"
    "    }\n"
    "    if (U.transparent_bg == 0u && U.bloom_strength > 0.001 && w >= 4 && h >= 4) {\n"
    "        int bw = int(u_bloom_dims.x); int bh = int(u_bloom_dims.y);\n"
    "        float fx = clamp((float(px) + 0.5) * 0.5 - 0.5, 0.0, float(max(bw - 1, 0)));\n"
    "        float fy = clamp((float(py) + 0.5) * 0.5 - 0.5, 0.0, float(max(bh - 1, 0)));\n"
    "        int x0 = int(floor(fx)); int x1 = min(x0 + 1, bw - 1); float tx = fx - float(x0);\n"
    "        int y0 = int(floor(fy)); int y1 = min(y0 + 1, bh - 1); float ty = fy - float(y0);\n"
    "        vec3 b0 = sample_bloom_h_row(x0, x1, tx, y0, bw, bh) * G5[0];\n"
    "        vec3 b1 = sample_bloom_h_row(x0, x1, tx, y1, bw, bh) * G5[0];\n"
    "        for (int o = 1; o < 5; ++o) {\n"
    "            b0 += (sample_bloom_h_row(x0, x1, tx, y0 - o, bw, bh)\n"
    "                 + sample_bloom_h_row(x0, x1, tx, y0 + o, bw, bh)) * G5[o];\n"
    "            b1 += (sample_bloom_h_row(x0, x1, tx, y1 - o, bw, bh)\n"
    "                 + sample_bloom_h_row(x0, x1, tx, y1 + o, bw, bh)) * G5[o];\n"
    "        }\n"
    "        hdr += mix(b0, b1, ty) * (U.bloom_strength * 0.42);\n"
    "    }\n"
    "    vec3 exposed = max(hdr * U.brightness, vec3(0.0));\n"
    "    vec3 mapped = aces_filmic(exposed);\n"
    "    vec3 srgb = vec3(lin_to_srgb_ch(mapped.x), lin_to_srgb_ch(mapped.y), lin_to_srgb_ch(mapped.z));\n"
    "    if (abs(U.contrast - 1.0) > 1e-4) {\n"
    "        srgb = clamp((srgb - vec3(0.5)) * U.contrast + vec3(0.5), vec3(0.0), vec3(1.0));\n"
    "    }\n"
    "    uint r8 = uint(clamp(round(srgb.x * 255.0), 0.0, 255.0));\n"
    "    uint g8 = uint(clamp(round(srgb.y * 255.0), 0.0, 255.0));\n"
    "    uint b8 = uint(clamp(round(srgb.z * 255.0), 0.0, 255.0));\n"
    "    out_rgba8[idx] = r8 | (g8 << 8u) | (b8 << 16u) | (a8 << 24u);\n"
    "}\n";

/* ============================================================================
 * 3. 动态符号加载与辅助函数
 * ========================================================================== */

#define LOAD_SYM_PTR(dst, handle, name)                    \
    do {                                                   \
        void* sym_ = dlsym((handle), (name));              \
        memcpy(&(dst), &sym_, sizeof(dst));                \
    } while (0)

#define LOAD_GL_PROC(dst, api_ptr, name)                                     \
    do {                                                                     \
        EglProcFn fn_ = (api_ptr)->eglGetProcAddress((name));                \
        if (!fn_ && (api_ptr)->lib_gl) {                                     \
            void* sym_ = dlsym((api_ptr)->lib_gl, (name));                   \
            memcpy(&fn_, &sym_, sizeof(fn_));                                \
        }                                                                    \
        memcpy(&(dst), &fn_, sizeof(dst));                                   \
    } while (0)

static int gl_has_extension(const char* ext_list, const char* needle) {
    if (!ext_list || !needle || !needle[0]) return 0;
    size_t nlen = strlen(needle);
    const char* p = ext_list;
    while ((p = strstr(p, needle)) != NULL) {
        int start_ok = (p == ext_list) || (p[-1] == ' ');
        int end_ok = (p[nlen] == '\0') || (p[nlen] == ' ');
        if (start_ok && end_ok) return 1;
        p += nlen;
    }
    return 0;
}

static int gl_load_egl_core(GlApiTable* api) {
    api->lib_egl = dlopen("libEGL.so.1", RTLD_LAZY | RTLD_LOCAL);
    if (!api->lib_egl) api->lib_egl = dlopen("libEGL.so", RTLD_LAZY | RTLD_LOCAL);
    if (!api->lib_egl) return 0;

    api->lib_gl = dlopen("libGL.so.1", RTLD_LAZY | RTLD_LOCAL);
    if (!api->lib_gl) api->lib_gl = dlopen("libOpenGL.so.0", RTLD_LAZY | RTLD_LOCAL);
    if (!api->lib_gl) api->lib_gl = dlopen("libGL.so", RTLD_LAZY | RTLD_LOCAL);

    LOAD_SYM_PTR(api->eglGetDisplay, api->lib_egl, "eglGetDisplay");
    LOAD_SYM_PTR(api->eglGetPlatformDisplay, api->lib_egl, "eglGetPlatformDisplay");
    LOAD_SYM_PTR(api->eglInitialize, api->lib_egl, "eglInitialize");
    LOAD_SYM_PTR(api->eglTerminate, api->lib_egl, "eglTerminate");
    LOAD_SYM_PTR(api->eglBindAPI, api->lib_egl, "eglBindAPI");
    LOAD_SYM_PTR(api->eglChooseConfig, api->lib_egl, "eglChooseConfig");
    LOAD_SYM_PTR(api->eglCreatePbufferSurface, api->lib_egl, "eglCreatePbufferSurface");
    LOAD_SYM_PTR(api->eglCreateContext, api->lib_egl, "eglCreateContext");
    LOAD_SYM_PTR(api->eglMakeCurrent, api->lib_egl, "eglMakeCurrent");
    LOAD_SYM_PTR(api->eglDestroySurface, api->lib_egl, "eglDestroySurface");
    LOAD_SYM_PTR(api->eglDestroyContext, api->lib_egl, "eglDestroyContext");
    LOAD_SYM_PTR(api->eglGetProcAddress, api->lib_egl, "eglGetProcAddress");
    LOAD_SYM_PTR(api->eglQueryString, api->lib_egl, "eglQueryString");

    if (!api->eglGetDisplay || !api->eglInitialize || !api->eglTerminate ||
        !api->eglBindAPI || !api->eglChooseConfig || !api->eglCreatePbufferSurface ||
        !api->eglCreateContext || !api->eglMakeCurrent || !api->eglDestroySurface ||
        !api->eglDestroyContext || !api->eglGetProcAddress) {
        return 0;
    }

    {
        EglProcFn ext_fn = api->eglGetProcAddress("eglGetPlatformDisplayEXT");
        memcpy(&api->eglGetPlatformDisplayEXT, &ext_fn, sizeof(api->eglGetPlatformDisplayEXT));
    }
    return 1;
}

static int gl_load_compute_procs(GlApiTable* api) {
    LOAD_GL_PROC(api->glGetError, api, "glGetError");
    LOAD_GL_PROC(api->glGetIntegerv, api, "glGetIntegerv");
    LOAD_GL_PROC(api->glCreateShader, api, "glCreateShader");
    LOAD_GL_PROC(api->glShaderSource, api, "glShaderSource");
    LOAD_GL_PROC(api->glCompileShader, api, "glCompileShader");
    LOAD_GL_PROC(api->glGetShaderiv, api, "glGetShaderiv");
    LOAD_GL_PROC(api->glDeleteShader, api, "glDeleteShader");
    LOAD_GL_PROC(api->glCreateProgram, api, "glCreateProgram");
    LOAD_GL_PROC(api->glAttachShader, api, "glAttachShader");
    LOAD_GL_PROC(api->glLinkProgram, api, "glLinkProgram");
    LOAD_GL_PROC(api->glGetProgramiv, api, "glGetProgramiv");
    LOAD_GL_PROC(api->glUseProgram, api, "glUseProgram");
    LOAD_GL_PROC(api->glDeleteProgram, api, "glDeleteProgram");
    LOAD_GL_PROC(api->glDispatchCompute, api, "glDispatchCompute");
    LOAD_GL_PROC(api->glMemoryBarrier, api, "glMemoryBarrier");
    LOAD_GL_PROC(api->glFinish, api, "glFinish");
    LOAD_GL_PROC(api->glGenBuffers, api, "glGenBuffers");
    LOAD_GL_PROC(api->glBindBuffer, api, "glBindBuffer");
    LOAD_GL_PROC(api->glBufferData, api, "glBufferData");
    LOAD_GL_PROC(api->glBufferSubData, api, "glBufferSubData");
    LOAD_GL_PROC(api->glBindBufferBase, api, "glBindBufferBase");
    LOAD_GL_PROC(api->glGetBufferSubData, api, "glGetBufferSubData");
    LOAD_GL_PROC(api->glDeleteBuffers, api, "glDeleteBuffers");
    LOAD_GL_PROC(api->glGetUniformLocation, api, "glGetUniformLocation");
    LOAD_GL_PROC(api->glUniform1i, api, "glUniform1i");
    LOAD_GL_PROC(api->glUniform2ui, api, "glUniform2ui");

    return api->glGetError && api->glGetIntegerv && api->glCreateShader &&
           api->glShaderSource && api->glCompileShader && api->glGetShaderiv &&
           api->glDeleteShader && api->glCreateProgram && api->glAttachShader &&
           api->glLinkProgram && api->glGetProgramiv && api->glUseProgram &&
           api->glDeleteProgram && api->glDispatchCompute && api->glMemoryBarrier &&
           api->glFinish && api->glGenBuffers && api->glBindBuffer &&
           api->glBufferData && api->glBufferSubData && api->glBindBufferBase &&
           api->glGetBufferSubData && api->glDeleteBuffers &&
           api->glGetUniformLocation && api->glUniform1i && api->glUniform2ui;
}

static GLuint gl_compile_compute_program(
    const GlApiTable* api,
    const char* const* sources,
    GLsizei count
) {
    GLuint sh = api->glCreateShader(GL_COMPUTE_SHADER);
    if (!sh) return 0;
    api->glShaderSource(sh, count, sources, NULL);
    api->glCompileShader(sh);
    GLint ok = 0;
    api->glGetShaderiv(sh, GL_COMPILE_STATUS, &ok);
    if (!ok) {
        api->glDeleteShader(sh);
        return 0;
    }

    GLuint prog = api->glCreateProgram();
    if (!prog) {
        api->glDeleteShader(sh);
        return 0;
    }
    api->glAttachShader(prog, sh);
    api->glLinkProgram(prog);
    api->glDeleteShader(sh);
    ok = 0;
    api->glGetProgramiv(prog, GL_LINK_STATUS, &ok);
    if (!ok) {
        api->glDeleteProgram(prog);
        return 0;
    }
    return prog;
}

static int gl_make_current(GlPathTracerCtx* ctx) {
    return ctx->api.eglMakeCurrent(ctx->display, ctx->surface, ctx->surface, ctx->context) == EGL_TRUE;
}

static void gl_release_current(GlPathTracerCtx* ctx) {
    if (ctx && ctx->display && ctx->api.eglMakeCurrent) {
        ctx->api.eglMakeCurrent(ctx->display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    }
}

static int gl_ensure_frame_buffers(GlPathTracerCtx* ctx, uint32_t w, uint32_t h) {
    if (ctx->fb_width == w && ctx->fb_height == h && ctx->ssbo_out_rgba8 != 0) {
        return 1;
    }
    uint64_t pixels = (uint64_t)w * (uint64_t)h;
    if (pixels == 0 || pixels > (uint64_t)(16u * 1024u * 1024u)) {
        return 0;
    }
    uint32_t bw = (w / 2u > 0u) ? (w / 2u) : 1u;
    uint32_t bh = (h / 2u > 0u) ? (h / 2u) : 1u;
    uint64_t bloom_pixels = (uint64_t)bw * (uint64_t)bh;

    const GlApiTable* api = &ctx->api;
    if (!ctx->ssbo_accum_rad) {
        GLuint bufs[6] = {0};
        api->glGenBuffers(6, bufs);
        ctx->ssbo_accum_rad  = bufs[0];
        ctx->ssbo_accum_gbuf = bufs[1];
        ctx->ssbo_denoise_a  = bufs[2];
        ctx->ssbo_denoise_b  = bufs[3];
        ctx->ssbo_bloom_h    = bufs[4];
        ctx->ssbo_out_rgba8  = bufs[5];
    }

    /* 清空历史错误以检测 OOM */
    while (api->glGetError() != GL_NO_ERROR) {}

    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_accum_rad);
    api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)(pixels * 32u), NULL, GL_DYNAMIC_DRAW);

    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_accum_gbuf);
    api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)(pixels * 48u), NULL, GL_DYNAMIC_DRAW);

    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_denoise_a);
    api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)(pixels * 32u), NULL, GL_DYNAMIC_DRAW);

    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_denoise_b);
    api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)(pixels * 32u), NULL, GL_DYNAMIC_DRAW);

    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_bloom_h);
    api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)(bloom_pixels * 16u), NULL, GL_DYNAMIC_DRAW);

    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_out_rgba8);
    api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)(pixels * 4u), NULL, GL_DYNAMIC_READ);

    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, 0);

    if (api->glGetError() != GL_NO_ERROR) {
        ctx->fb_width = 0;
        ctx->fb_height = 0;
        return 0;
    }
    ctx->fb_width = w;
    ctx->fb_height = h;
    ctx->bloom_w = bw;
    ctx->bloom_h = bh;
    return 1;
}

static void gl_destroy_internal(GlPathTracerCtx* ctx) {
    if (!ctx) return;
    if (ctx->display && ctx->context && ctx->api.eglMakeCurrent) {
        if (gl_make_current(ctx)) {
            GLuint progs[5] = {
                ctx->prog_clear, ctx->prog_pathtrace, ctx->prog_atrous,
                ctx->prog_bloom_h, ctx->prog_tonemap
            };
            for (int i = 0; i < 5; ++i) {
                if (progs[i] && ctx->api.glDeleteProgram) {
                    ctx->api.glDeleteProgram(progs[i]);
                }
            }
            GLuint bufs[11] = {
                ctx->ssbo_uniforms, ctx->ssbo_bvh, ctx->ssbo_tris,
                ctx->ssbo_skin, ctx->ssbo_env, ctx->ssbo_accum_rad,
                ctx->ssbo_accum_gbuf, ctx->ssbo_denoise_a, ctx->ssbo_denoise_b,
                ctx->ssbo_bloom_h, ctx->ssbo_out_rgba8
            };
            if (ctx->api.glDeleteBuffers) {
                ctx->api.glDeleteBuffers(11, bufs);
            }
            gl_release_current(ctx);
        }
    }
    if (ctx->display) {
        if (ctx->context && ctx->api.eglDestroyContext) {
            ctx->api.eglDestroyContext(ctx->display, ctx->context);
        }
        if (ctx->surface && ctx->api.eglDestroySurface) {
            ctx->api.eglDestroySurface(ctx->display, ctx->surface);
        }
        if (ctx->api.eglTerminate) {
            ctx->api.eglTerminate(ctx->display);
        }
    }
    if (ctx->api.lib_gl) dlclose(ctx->api.lib_gl);
    if (ctx->api.lib_egl) dlclose(ctx->api.lib_egl);
    free(ctx);
}

/* ============================================================================
 * 4. C ABI 导出实现（Linux）
 * ========================================================================== */

void* misarin_gpu_pt_create_context(void) {
    GlPathTracerCtx* ctx = (GlPathTracerCtx*)calloc(1, sizeof(GlPathTracerCtx));
    if (!ctx) return NULL;

    if (!gl_load_egl_core(&ctx->api)) {
        gl_destroy_internal(ctx);
        return NULL;
    }

    const char* client_exts = ctx->api.eglQueryString
        ? ctx->api.eglQueryString(EGL_NO_DISPLAY, EGL_EXTENSIONS)
        : NULL;

    /* 1. 优先尝试无头 EGL_PLATFORM_SURFACELESS_MESA，再回退默认显示 */
    if (gl_has_extension(client_exts, "EGL_MESA_platform_surfaceless")) {
        if (ctx->api.eglGetPlatformDisplay) {
            ctx->display = ctx->api.eglGetPlatformDisplay(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
        } else if (ctx->api.eglGetPlatformDisplayEXT) {
            ctx->display = ctx->api.eglGetPlatformDisplayEXT(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
        }
    }
    if (!ctx->display) {
        ctx->display = ctx->api.eglGetDisplay(EGL_DEFAULT_DISPLAY);
    }
    if (!ctx->display) {
        gl_destroy_internal(ctx);
        return NULL;
    }

    EGLint egl_maj = 0, egl_min = 0;
    if (ctx->api.eglInitialize(ctx->display, &egl_maj, &egl_min) != EGL_TRUE) {
        ctx->display = EGL_NO_DISPLAY;
        gl_destroy_internal(ctx);
        return NULL;
    }
    if (ctx->api.eglBindAPI(EGL_OPENGL_API) != EGL_TRUE) {
        gl_destroy_internal(ctx);
        return NULL;
    }

    const char* dpy_exts = ctx->api.eglQueryString
        ? ctx->api.eglQueryString(ctx->display, EGL_EXTENSIONS)
        : NULL;
    int has_surfaceless_ctx = gl_has_extension(dpy_exts, "EGL_KHR_surfaceless_context");

    EGLConfig config = NULL;
    EGLint num_cfg = 0;
    const EGLint pbuf_cfg_attribs[] = {
        EGL_SURFACE_TYPE,    EGL_PBUFFER_BIT,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT,
        EGL_RED_SIZE,        8,
        EGL_GREEN_SIZE,      8,
        EGL_BLUE_SIZE,       8,
        EGL_ALPHA_SIZE,      8,
        EGL_NONE
    };
    const EGLint fallback_cfg_attribs[] = {
        EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT,
        EGL_NONE
    };

    if (ctx->api.eglChooseConfig(ctx->display, pbuf_cfg_attribs, &config, 1, &num_cfg) == EGL_TRUE && num_cfg > 0) {
        const EGLint pbuf_attribs[] = { EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE };
        ctx->surface = ctx->api.eglCreatePbufferSurface(ctx->display, config, pbuf_attribs);
    }
    if (!ctx->surface) {
        if (!has_surfaceless_ctx) {
            gl_destroy_internal(ctx);
            return NULL;
        }
        if (num_cfg == 0) {
            ctx->api.eglChooseConfig(ctx->display, fallback_cfg_attribs, &config, 1, &num_cfg);
        }
        ctx->surface = EGL_NO_SURFACE;
    }

    const EGLint ctx_attribs[] = {
        EGL_CONTEXT_MAJOR_VERSION,           4,
        EGL_CONTEXT_MINOR_VERSION,           3,
        EGL_CONTEXT_OPENGL_PROFILE_MASK,     EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT,
        EGL_NONE
    };
    ctx->context = ctx->api.eglCreateContext(ctx->display, config, EGL_NO_CONTEXT, ctx_attribs);
    if (!ctx->context) {
        gl_destroy_internal(ctx);
        return NULL;
    }

    if (!gl_make_current(ctx)) {
        gl_destroy_internal(ctx);
        return NULL;
    }

    if (!gl_load_compute_procs(&ctx->api)) {
        gl_release_current(ctx);
        gl_destroy_internal(ctx);
        return NULL;
    }

    /* 2. 严格核验 OpenGL >= 4.3 及 Compute Shader 能力 */
    GLint gl_maj = 0, gl_min = 0, max_ssbo = 0, max_inv = 0;
    ctx->api.glGetIntegerv(GL_MAJOR_VERSION, &gl_maj);
    ctx->api.glGetIntegerv(GL_MINOR_VERSION, &gl_min);
    ctx->api.glGetIntegerv(GL_MAX_SHADER_STORAGE_BUFFER_BINDINGS, &max_ssbo);
    ctx->api.glGetIntegerv(GL_MAX_COMPUTE_WORK_GROUP_INVOCATIONS, &max_inv);
    if ((gl_maj < 4) || (gl_maj == 4 && gl_min < 3) || max_ssbo < 8 || max_inv < 64) {
        gl_release_current(ctx);
        gl_destroy_internal(ctx);
        return NULL;
    }

    /* 3. 编译 5 个 GLSL 430 Compute Program */
    const char* src_clear[2] = { kGlslCommonHeader, kGlslClearBody };
    const char* src_pt[4]    = { kGlslCommonHeader, kGlslPathTracePart1, kGlslPathTracePart2, kGlslPathTracePart3 };
    const char* src_at[2]    = { kGlslCommonHeader, kGlslAtrousBody };
    const char* src_bh[2]    = { kGlslCommonHeader, kGlslBloomHBody };
    const char* src_tm[2]    = { kGlslCommonHeader, kGlslToneMapBody };

    ctx->prog_clear     = gl_compile_compute_program(&ctx->api, src_clear, 2);
    ctx->prog_pathtrace = gl_compile_compute_program(&ctx->api, src_pt, 4);
    ctx->prog_atrous    = gl_compile_compute_program(&ctx->api, src_at, 2);
    ctx->prog_bloom_h   = gl_compile_compute_program(&ctx->api, src_bh, 2);
    ctx->prog_tonemap   = gl_compile_compute_program(&ctx->api, src_tm, 2);

    if (!ctx->prog_clear || !ctx->prog_pathtrace || !ctx->prog_atrous ||
        !ctx->prog_bloom_h || !ctx->prog_tonemap) {
        gl_release_current(ctx);
        gl_destroy_internal(ctx);
        return NULL;
    }

    ctx->loc_atrous_step        = ctx->api.glGetUniformLocation(ctx->prog_atrous, "u_atrous_step");
    ctx->loc_bloom_h_dims       = ctx->api.glGetUniformLocation(ctx->prog_bloom_h, "u_bloom_dims");
    ctx->loc_tonemap_bloom_dims = ctx->api.glGetUniformLocation(ctx->prog_tonemap, "u_bloom_dims");

    /* 4. 预分配常驻 SSBO 句柄 */
    GLuint init_bufs[5] = {0};
    ctx->api.glGenBuffers(5, init_bufs);
    ctx->ssbo_uniforms = init_bufs[0];
    ctx->ssbo_bvh      = init_bufs[1];
    ctx->ssbo_tris     = init_bufs[2];
    ctx->ssbo_skin     = init_bufs[3];
    ctx->ssbo_env      = init_bufs[4];

    ctx->api.glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_uniforms);
    ctx->api.glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)sizeof(GpuPathTraceUniforms), NULL, GL_DYNAMIC_DRAW);
    ctx->api.glBindBuffer(GL_SHADER_STORAGE_BUFFER, 0);

    gl_release_current(ctx);
    return ctx;
}

void misarin_gpu_pt_destroy_context(void* raw_ctx) {
    gl_destroy_internal((GlPathTracerCtx*)raw_ctx);
}

int32_t misarin_gpu_pt_is_available(void) {
    int cached = atomic_load(&g_gl_avail_cache);
    if (cached >= 0) return (int32_t)cached;

    void* probe = misarin_gpu_pt_create_context();
    int avail = (probe != NULL) ? 1 : 0;
    if (probe) misarin_gpu_pt_destroy_context(probe);
    atomic_store(&g_gl_avail_cache, avail);
    return (int32_t)avail;
}

const char* misarin_gpu_pt_backend_name(void) {
    return "OpenGL43";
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
    GlPathTracerCtx* ctx = (GlPathTracerCtx*)raw_ctx;
    if (!ctx) return 0;

    int need_scene = (!ctx->has_scene) || (ctx->scene_hash != scene_hash);
    int need_env   = (!ctx->has_env)   || (ctx->env_hash != env_hash);
    if (!need_scene && !need_env) return 1;

    if (!gl_make_current(ctx)) return 0;

    const GlApiTable* api = &ctx->api;
    while (api->glGetError() != GL_NO_ERROR) {}

    if (need_scene) {
        static const GpuBvhNode  kDummyNode = { {0.0f, 0.0f, 0.0f}, 0u, {0.0f, 0.0f, 0.0f}, 0u };
        static const GpuTriangle kDummyTri  = {
            {0.0f, 0.0f, 0.0f}, 0.0f, {0.0f, 0.0f, 0.0f}, 0.0f,
            {0.0f, 0.0f, 0.0f}, 0.0f, {0.0f, 1.0f, 0.0f}, 0.0f,
            {0.0f, 0.0f, 0.0f}, 0.0f, {0.0f, 0.0f, 0.0f}, 0.0f,
            0u, 0u, 0u, 0u
        };
        static const uint8_t kDummySkin[4] = { 200u, 203u, 209u, 255u };

        api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_bvh);
        if (nodes && node_count > 0) {
            api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)((size_t)node_count * sizeof(GpuBvhNode)), nodes, GL_STATIC_DRAW);
        } else {
            api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)sizeof(GpuBvhNode), &kDummyNode, GL_STATIC_DRAW);
        }

        api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_tris);
        if (tris && tri_count > 0) {
            api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)((size_t)tri_count * sizeof(GpuTriangle)), tris, GL_STATIC_DRAW);
        } else {
            api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)sizeof(GpuTriangle), &kDummyTri, GL_STATIC_DRAW);
        }

        api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_skin);
        if (skin_rgba && skin_w > 0 && skin_h > 0) {
            size_t skin_bytes = (size_t)skin_w * (size_t)skin_h * 4u;
            api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)skin_bytes, skin_rgba, GL_STATIC_DRAW);
        } else {
            api->glBufferData(GL_SHADER_STORAGE_BUFFER, 4, kDummySkin, GL_STATIC_DRAW);
        }
    }

    if (need_env) {
        static const float kDummyEnv[4] = { 0.0f, 0.0f, 0.0f, 1.0f };
        api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_env);
        if (env_rgba32f && env_w > 0 && env_h > 0) {
            size_t env_bytes = (size_t)env_w * (size_t)env_h * 4u * sizeof(float);
            api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)env_bytes, env_rgba32f, GL_STATIC_DRAW);
        } else {
            api->glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)(4u * sizeof(float)), kDummyEnv, GL_STATIC_DRAW);
        }
    }

    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, 0);
    int ok = (api->glGetError() == GL_NO_ERROR);
    if (ok) {
        if (need_scene) { ctx->scene_hash = scene_hash; ctx->has_scene = 1; }
        if (need_env)   { ctx->env_hash = env_hash;     ctx->has_env = 1; }
    }
    gl_release_current(ctx);
    return ok ? 1 : 0;
}

int32_t misarin_gpu_pt_render_batch(
    void*                       raw_ctx,
    const GpuPathTraceUniforms* uniforms,
    uint8_t*                    out_rgba8,
    uint32_t                    out_bytes
) {
    GlPathTracerCtx* ctx = (GlPathTracerCtx*)raw_ctx;
    if (!ctx || !uniforms || !out_rgba8) return 0;
    uint32_t w = uniforms->width;
    uint32_t h = uniforms->height;
    if (w == 0 || h == 0) return 0;
    uint64_t required = (uint64_t)w * (uint64_t)h * 4u;
    if (required == 0 || (uint64_t)out_bytes < required) return 0;
    if (!ctx->has_scene || !ctx->has_env) return 0;

    if (!gl_make_current(ctx)) return 0;

    int resized = (ctx->fb_width != w || ctx->fb_height != h);
    if (!gl_ensure_frame_buffers(ctx, w, h)) {
        gl_release_current(ctx);
        return 0;
    }

    const GlApiTable* api = &ctx->api;
    while (api->glGetError() != GL_NO_ERROR) {}

    /* 上传当前批次 Uniforms */
    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_uniforms);
    api->glBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)sizeof(GpuPathTraceUniforms), uniforms);
    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, 0);

    GLuint gx = (w + 7u) / 8u;
    GLuint gy = (h + 7u) / 8u;

    /* Pass 1: Clear Accum（重置或分辨率变化时） */
    if (uniforms->reset_accum != 0u || resized) {
        api->glUseProgram(ctx->prog_clear);
        api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 0, ctx->ssbo_uniforms);
        api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 5, ctx->ssbo_accum_rad);
        api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 6, ctx->ssbo_accum_gbuf);
        api->glDispatchCompute(gx, gy, 1);
        api->glMemoryBarrier(GL_SHADER_STORAGE_BARRIER_BIT);
    }

    /* Pass 2: PathTrace Batch */
    api->glUseProgram(ctx->prog_pathtrace);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 0, ctx->ssbo_uniforms);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 1, ctx->ssbo_bvh);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 2, ctx->ssbo_tris);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 3, ctx->ssbo_skin);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 4, ctx->ssbo_env);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 5, ctx->ssbo_accum_rad);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 6, ctx->ssbo_accum_gbuf);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 7, ctx->ssbo_denoise_a);
    api->glDispatchCompute(gx, gy, 1);
    api->glMemoryBarrier(GL_SHADER_STORAGE_BARRIER_BIT);

    /* Pass 3: A-Trous 保边降噪（step = 1, 2, 4 三轮 ping-pong） */
    GLuint denoise_final_ssbo = ctx->ssbo_denoise_a;
    if (uniforms->denoise_enabled != 0u) {
        const GLint steps[3] = { 1, 2, 4 };
        GLuint ping = ctx->ssbo_denoise_a;
        GLuint pong = ctx->ssbo_denoise_b;
        api->glUseProgram(ctx->prog_atrous);
        api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 0, ctx->ssbo_uniforms);
        api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 1, ctx->ssbo_accum_gbuf);
        for (int r = 0; r < 3; ++r) {
            api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 2, ping);
            api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 3, pong);
            if (ctx->loc_atrous_step >= 0) {
                api->glUniform1i(ctx->loc_atrous_step, steps[r]);
            }
            api->glDispatchCompute(gx, gy, 1);
            api->glMemoryBarrier(GL_SHADER_STORAGE_BARRIER_BIT);
            GLuint tmp = ping; ping = pong; pong = tmp;
        }
        denoise_final_ssbo = ping;
    }

    /* Pass 4: Bloom Extract + H Blur（非透明且开启 Bloom） */
    if (uniforms->transparent_bg == 0u && uniforms->bloom_strength > 0.001f && w >= 4u && h >= 4u) {
        GLuint bgx = (ctx->bloom_w + 7u) / 8u;
        GLuint bgy = (ctx->bloom_h + 7u) / 8u;
        api->glUseProgram(ctx->prog_bloom_h);
        api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 0, ctx->ssbo_uniforms);
        api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 1, ctx->ssbo_accum_gbuf);
        api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 2, denoise_final_ssbo);
        api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 3, ctx->ssbo_bloom_h);
        if (ctx->loc_bloom_h_dims >= 0) {
            api->glUniform2ui(ctx->loc_bloom_h_dims, ctx->bloom_w, ctx->bloom_h);
        }
        api->glDispatchCompute(bgx, bgy, 1);
        api->glMemoryBarrier(GL_SHADER_STORAGE_BARRIER_BIT);
    }

    /* Pass 5: Bloom V Blur + ACES Filmic + 亮度/对比度 + sRGB -> out_rgba8 */
    api->glUseProgram(ctx->prog_tonemap);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 0, ctx->ssbo_uniforms);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 1, ctx->ssbo_accum_gbuf);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 2, denoise_final_ssbo);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 3, ctx->ssbo_bloom_h);
    api->glBindBufferBase(GL_SHADER_STORAGE_BUFFER, 4, ctx->ssbo_out_rgba8);
    if (ctx->loc_tonemap_bloom_dims >= 0) {
        api->glUniform2ui(ctx->loc_tonemap_bloom_dims, ctx->bloom_w, ctx->bloom_h);
    }
    api->glDispatchCompute(gx, gy, 1);
    api->glMemoryBarrier(GL_SHADER_STORAGE_BARRIER_BIT | GL_BUFFER_UPDATE_BARRIER_BIT);
    api->glFinish();

    /* 读回直通 RGBA8 */
    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, ctx->ssbo_out_rgba8);
    api->glGetBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)required, out_rgba8);
    api->glBindBuffer(GL_SHADER_STORAGE_BUFFER, 0);

    int ok = (api->glGetError() == GL_NO_ERROR);
    gl_release_current(ctx);
    return ok ? 1 : 0;
}

#else /* !__linux__ */

int32_t misarin_gpu_pt_is_available(void) {
    return 0;
}

const char* misarin_gpu_pt_backend_name(void) {
    return "OpenGL43";
}

void* misarin_gpu_pt_create_context(void) {
    return NULL;
}

void misarin_gpu_pt_destroy_context(void* ctx) {
    (void)ctx;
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
    (void)ctx;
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
}

int32_t misarin_gpu_pt_render_batch(
    void*                       ctx,
    const GpuPathTraceUniforms* uniforms,
    uint8_t*                    out_rgba8,
    uint32_t                    out_bytes
) {
    (void)ctx;
    (void)uniforms;
    (void)out_rgba8;
    (void)out_bytes;
    return 0;
}

#endif /* __linux__ */
