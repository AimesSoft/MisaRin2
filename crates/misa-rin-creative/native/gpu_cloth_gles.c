/*
 * MisaRin2 HandRef M3 Android 原生 EGL + OpenGL ES 3.1 Compute 布料物理后端
 *
 * 1:1 对齐 HandRef 原版 WGSL 布料物理管线（37 个 Compute 内核）：
 * - 机织正交各向异性 3x3 耦合三角形单元 (solveWeave)
 * - 方向交替沿边拉伸/受压、拽布摩擦握持与高张力限幅 (solveStretch / holdFabric / pullFabric)
 * - 离散薄壳弯曲与屈服折痕 (solveBends)
 * - 纽扣竖槽闭合与解扣正弦相位拨开力 (solveButtons / releaseButtons)
 * - 自适应连续空间哈希点-面/边-边自碰撞、多层协同跟随 followTogether、安全行程上限 boundMoves、
 *   Volino 交线最短化解纠缠 untangle、8-pass 定点累加 pushApart 与非弹性接触阻尼 dampContacts
 * - 每个内核局部绑定 <= 8 个 SSBO（binding = 0..7，满足 GLES 3.1 规范最低上限），
 *   采用 glMapBufferRange / glUnmapBuffer 读回，零额外 NDK 链接依赖。
 */

#include "gpu_cloth_abi.h"

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#ifdef __ANDROID__

#include <dlfcn.h>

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
#define EGL_OPENGL_ES3_BIT                    0x0040
#define EGL_OPENGL_ES_API                     0x30A0
#define EGL_WIDTH                             0x3057
#define EGL_HEIGHT                            0x3056
#define EGL_CONTEXT_CLIENT_VERSION            0x3098
#define EGL_CONTEXT_MINOR_VERSION             0x30FB

typedef uint32_t  GLenum;
typedef uint8_t   GLboolean;
typedef uint32_t  GLbitfield;
typedef int32_t   GLint;
typedef uint32_t  GLuint;
typedef int32_t   GLsizei;
typedef char      GLchar;
typedef ptrdiff_t GLintptr;
typedef ptrdiff_t GLsizeiptr;

#define GL_MAJOR_VERSION                      0x821Bu
#define GL_MINOR_VERSION                      0x821Cu
#define GL_COMPUTE_SHADER                     0x91B9u
#define GL_COMPILE_STATUS                     0x8B81u
#define GL_LINK_STATUS                        0x8B82u
#define GL_SHADER_STORAGE_BUFFER              0x90D2u
#define GL_MAX_COMPUTE_SHADER_STORAGE_BLOCKS  0x90DBu
#define GL_UNIFORM_BUFFER                     0x8A11u
#define GL_DYNAMIC_DRAW                       0x88E8u
#define GL_MAP_READ_BIT                       0x0001u
#define GL_SHADER_STORAGE_BARRIER_BIT         0x00002000u

#define GLES_TOGETHER_FIRST  16u
#define GLES_TOGETHER_REPEAT 4u
#define GLES_SLEEVE_PASSES   6u
#define GLES_PUSH_PASSES     8u

typedef EGLDisplay (*PfnEglGetDisplay)(EGLNativeDisplayType);
typedef EGLBoolean (*PfnEglInitialize)(EGLDisplay, EGLint*, EGLint*);
typedef EGLBoolean (*PfnEglTerminate)(EGLDisplay);
typedef EGLBoolean (*PfnEglBindAPI)(EGLenum);
typedef EGLBoolean (*PfnEglChooseConfig)(EGLDisplay, const EGLint*, EGLConfig*, EGLint, EGLint*);
typedef EGLSurface (*PfnEglCreatePbufferSurface)(EGLDisplay, EGLConfig, const EGLint*);
typedef EGLContext (*PfnEglCreateContext)(EGLDisplay, EGLConfig, EGLContext, const EGLint*);
typedef EGLBoolean (*PfnEglMakeCurrent)(EGLDisplay, EGLSurface, EGLSurface, EGLContext);
typedef EGLBoolean (*PfnEglDestroySurface)(EGLDisplay, EGLSurface);
typedef EGLBoolean (*PfnEglDestroyContext)(EGLDisplay, EGLContext);
typedef EglProcFn  (*PfnEglGetProcAddress)(const char*);

typedef void*     (*PfnGlMapBufferRange)(GLenum, GLintptr, GLsizeiptr, GLbitfield);
typedef GLboolean (*PfnGlUnmapBuffer)(GLenum);
typedef void      (*PfnGlGetIntegerv)(GLenum, GLint*);
typedef GLuint    (*PfnGlCreateShader)(GLenum);
typedef void      (*PfnGlShaderSource)(GLuint, GLsizei, const GLchar* const*, const GLint*);
typedef void      (*PfnGlCompileShader)(GLuint);
typedef void      (*PfnGlGetShaderiv)(GLuint, GLenum, GLint*);
typedef void      (*PfnGlDeleteShader)(GLuint);
typedef GLuint    (*PfnGlCreateProgram)(void);
typedef void      (*PfnGlAttachShader)(GLuint, GLuint);
typedef void      (*PfnGlLinkProgram)(GLuint);
typedef void      (*PfnGlGetProgramiv)(GLuint, GLenum, GLint*);
typedef void      (*PfnGlDeleteProgram)(GLuint);
typedef void      (*PfnGlUseProgram)(GLuint);
typedef void      (*PfnGlGenBuffers)(GLsizei, GLuint*);
typedef void      (*PfnGlDeleteBuffers)(GLsizei, const GLuint*);
typedef void      (*PfnGlBindBuffer)(GLenum, GLuint);
typedef void      (*PfnGlBindBufferBase)(GLenum, GLuint, GLuint);
typedef void      (*PfnGlBufferData)(GLenum, GLsizeiptr, const void*, GLenum);
typedef void      (*PfnGlBufferSubData)(GLenum, GLintptr, GLsizeiptr, const void*);
typedef void      (*PfnGlDispatchCompute)(GLuint, GLuint, GLuint);
typedef void      (*PfnGlMemoryBarrier)(GLbitfield);
typedef void      (*PfnGlFinish)(void);
typedef GLint     (*PfnGlGetUniformLocation)(GLuint, const GLchar*);
typedef void      (*PfnGlUniform4ui)(GLint, GLuint, GLuint, GLuint, GLuint);

typedef struct GlesClothFuncs {
    void* lib_egl;
    void* lib_gles;
    PfnEglGetDisplay           eglGetDisplay;
    PfnEglInitialize           eglInitialize;
    PfnEglTerminate            eglTerminate;
    PfnEglBindAPI              eglBindAPI;
    PfnEglChooseConfig         eglChooseConfig;
    PfnEglCreatePbufferSurface eglCreatePbufferSurface;
    PfnEglCreateContext        eglCreateContext;
    PfnEglMakeCurrent          eglMakeCurrent;
    PfnEglDestroySurface       eglDestroySurface;
    PfnEglDestroyContext       eglDestroyContext;
    PfnEglGetProcAddress       eglGetProcAddress;

    PfnGlGetIntegerv           glGetIntegerv;
    PfnGlCreateShader          glCreateShader;
    PfnGlShaderSource          glShaderSource;
    PfnGlCompileShader         glCompileShader;
    PfnGlGetShaderiv           glGetShaderiv;
    PfnGlDeleteShader          glDeleteShader;
    PfnGlCreateProgram         glCreateProgram;
    PfnGlAttachShader          glAttachShader;
    PfnGlLinkProgram           glLinkProgram;
    PfnGlGetProgramiv          glGetProgramiv;
    PfnGlDeleteProgram         glDeleteProgram;
    PfnGlUseProgram            glUseProgram;
    PfnGlGenBuffers            glGenBuffers;
    PfnGlDeleteBuffers         glDeleteBuffers;
    PfnGlBindBuffer            glBindBuffer;
    PfnGlBindBufferBase        glBindBufferBase;
    PfnGlBufferData            glBufferData;
    PfnGlBufferSubData         glBufferSubData;
    PfnGlMapBufferRange        glMapBufferRange;
    PfnGlUnmapBuffer           glUnmapBuffer;
    PfnGlDispatchCompute       glDispatchCompute;
    PfnGlMemoryBarrier         glMemoryBarrier;
    PfnGlFinish                glFinish;
    PfnGlGetUniformLocation    glGetUniformLocation;
    PfnGlUniform4ui            glUniform4ui;
} GlesClothFuncs;

static void* gles_load_sym(GlesClothFuncs* f, const char* name) {
    void* p = NULL;
    if (f->lib_gles) p = dlsym(f->lib_gles, name);
    if (!p && f->eglGetProcAddress) p = (void*)f->eglGetProcAddress(name);
    return p;
}

static int gles_load_funcs(GlesClothFuncs* f) {
    memset(f, 0, sizeof(*f));
    f->lib_egl = dlopen("libEGL.so", RTLD_LAZY | RTLD_LOCAL);
    f->lib_gles = dlopen("libGLESv3.so", RTLD_LAZY | RTLD_LOCAL);
    if (!f->lib_egl || !f->lib_gles) return 0;

    f->eglGetDisplay = (PfnEglGetDisplay)dlsym(f->lib_egl, "eglGetDisplay");
    f->eglInitialize = (PfnEglInitialize)dlsym(f->lib_egl, "eglInitialize");
    f->eglTerminate = (PfnEglTerminate)dlsym(f->lib_egl, "eglTerminate");
    f->eglBindAPI = (PfnEglBindAPI)dlsym(f->lib_egl, "eglBindAPI");
    f->eglChooseConfig = (PfnEglChooseConfig)dlsym(f->lib_egl, "eglChooseConfig");
    f->eglCreatePbufferSurface = (PfnEglCreatePbufferSurface)dlsym(f->lib_egl, "eglCreatePbufferSurface");
    f->eglCreateContext = (PfnEglCreateContext)dlsym(f->lib_egl, "eglCreateContext");
    f->eglMakeCurrent = (PfnEglMakeCurrent)dlsym(f->lib_egl, "eglMakeCurrent");
    f->eglDestroySurface = (PfnEglDestroySurface)dlsym(f->lib_egl, "eglDestroySurface");
    f->eglDestroyContext = (PfnEglDestroyContext)dlsym(f->lib_egl, "eglDestroyContext");
    f->eglGetProcAddress = (PfnEglGetProcAddress)dlsym(f->lib_egl, "eglGetProcAddress");

    if (!f->eglGetDisplay || !f->eglInitialize || !f->eglTerminate || !f->eglBindAPI ||
        !f->eglChooseConfig || !f->eglCreatePbufferSurface || !f->eglCreateContext ||
        !f->eglMakeCurrent || !f->eglDestroyContext) {
        return 0;
    }

    f->glGetIntegerv = (PfnGlGetIntegerv)gles_load_sym(f, "glGetIntegerv");
    f->glCreateShader = (PfnGlCreateShader)gles_load_sym(f, "glCreateShader");
    f->glShaderSource = (PfnGlShaderSource)gles_load_sym(f, "glShaderSource");
    f->glCompileShader = (PfnGlCompileShader)gles_load_sym(f, "glCompileShader");
    f->glGetShaderiv = (PfnGlGetShaderiv)gles_load_sym(f, "glGetShaderiv");
    f->glDeleteShader = (PfnGlDeleteShader)gles_load_sym(f, "glDeleteShader");
    f->glCreateProgram = (PfnGlCreateProgram)gles_load_sym(f, "glCreateProgram");
    f->glAttachShader = (PfnGlAttachShader)gles_load_sym(f, "glAttachShader");
    f->glLinkProgram = (PfnGlLinkProgram)gles_load_sym(f, "glLinkProgram");
    f->glGetProgramiv = (PfnGlGetProgramiv)gles_load_sym(f, "glGetProgramiv");
    f->glDeleteProgram = (PfnGlDeleteProgram)gles_load_sym(f, "glDeleteProgram");
    f->glUseProgram = (PfnGlUseProgram)gles_load_sym(f, "glUseProgram");
    f->glGenBuffers = (PfnGlGenBuffers)gles_load_sym(f, "glGenBuffers");
    f->glDeleteBuffers = (PfnGlDeleteBuffers)gles_load_sym(f, "glDeleteBuffers");
    f->glBindBuffer = (PfnGlBindBuffer)gles_load_sym(f, "glBindBuffer");
    f->glBindBufferBase = (PfnGlBindBufferBase)gles_load_sym(f, "glBindBufferBase");
    f->glBufferData = (PfnGlBufferData)gles_load_sym(f, "glBufferData");
    f->glBufferSubData = (PfnGlBufferSubData)gles_load_sym(f, "glBufferSubData");
    f->glMapBufferRange = (PfnGlMapBufferRange)gles_load_sym(f, "glMapBufferRange");
    f->glUnmapBuffer = (PfnGlUnmapBuffer)gles_load_sym(f, "glUnmapBuffer");
    f->glDispatchCompute = (PfnGlDispatchCompute)gles_load_sym(f, "glDispatchCompute");
    f->glMemoryBarrier = (PfnGlMemoryBarrier)gles_load_sym(f, "glMemoryBarrier");
    f->glFinish = (PfnGlFinish)gles_load_sym(f, "glFinish");
    f->glGetUniformLocation = (PfnGlGetUniformLocation)gles_load_sym(f, "glGetUniformLocation");
    f->glUniform4ui = (PfnGlUniform4ui)gles_load_sym(f, "glUniform4ui");

    return f->glGetIntegerv && f->glCreateShader && f->glShaderSource && f->glCompileShader &&
           f->glGetShaderiv && f->glDeleteShader && f->glCreateProgram && f->glAttachShader &&
           f->glLinkProgram && f->glGetProgramiv && f->glDeleteProgram && f->glUseProgram &&
           f->glGenBuffers && f->glDeleteBuffers && f->glBindBuffer && f->glBindBufferBase &&
           f->glBufferData && f->glBufferSubData && f->glMapBufferRange && f->glUnmapBuffer &&
           f->glDispatchCompute && f->glMemoryBarrier && f->glFinish &&
           f->glGetUniformLocation && f->glUniform4ui;
}

static const char* kGlesVersion =
"#version 310 es\n"
"precision highp float;\n"
"precision highp int;\n";

static const char* kGlesCommonA =
"const uint NO_VERTEX = 0xFFFFFFFFu;\n"
"const uint FREE_BOUND = 0xFFFFFFFFu;\n"
"const uint EDGE_EDGE = 0x80000000u;\n"
"const uint GRID_TABLE = 16384u;\n"
"const uint GRID_HEADERS = 32768u;\n"
"const uint SEARCH_LANES = 4u;\n"
"const uint CROWDED = 1u;\n"
"const uint TANGLED = 2u;\n"
"const uint TOUCHED = 4u;\n"
"const float TAU = 6.283185307179586;\n"
"const float PI_VAL = 3.141592653589793;\n"
"const float GRIP_PRESSURE = 3000.0;\n"
"const float PARALLEL_SIN = 0.05;\n"
"const float FOLDED_RATIO = 0.85;\n"
"const float FIXED_POS = 1e8;\n"
"const float FIXED_SPEED = 1e5;\n"
"const float SHARE_GAP = 0.9;\n"
"const float DRIFT_RATIO = 0.2;\n"
"const float GRAZING_SIN = 0.2;\n"
"const float SUBSTEP_REF = 0.0016666667;\n"
"layout(std140, binding = 0) uniform ClothParams {\n"
"    vec4 p0; vec4 p1; vec4 p2; vec4 p3;\n"
"    vec4 p4; vec4 p5; vec4 p6;\n"
"    uvec4 u7; uvec4 u8; uvec4 u9; uvec4 u10; uvec4 u11;\n"
"    vec4 p12; vec4 p13;\n"
"    uvec4 u14; uvec4 u15;\n"
"};\n"
"uniform uvec4 u_range;\n"
"#define P_GRAVITY p0.xyz\n"
"#define P_H p0.w\n"
"#define P_DRAG p1.x\n"
"#define P_TENSION p1.y\n"
"#define P_COMPRESSION p1.z\n"
"#define P_BEND_SCALE p1.w\n"
"#define P_CREASE p2.x\n"
"#define P_THICKNESS p2.y\n"
"#define P_FRICTION p2.z\n"
"#define P_FLOOR_Y p2.w\n"
"#define P_INTERNAL_DAMPING p3.x\n"
"#define P_SELF_DIST p3.y\n"
"#define P_RECOVERY p3.z\n"
"#define P_GRIP_LIMIT p3.w\n"
"#define P_STOOL_Z p4.x\n"
"#define P_STOOL_R p4.y\n"
"#define P_STOOL_ROUND p4.z\n"
"#define P_STOOL_FROM p4.w\n"
"#define P_STOOL_TO p5.x\n"
"#define P_BOARD_X p5.y\n"
"#define P_BOARD_Y p5.z\n"
"#define P_BOARD_Z p5.w\n"
"#define P_BOARD_ROUND p6.x\n"
"#define P_SHANK_LEN p6.y\n"
"#define P_DENSITY p6.z\n"
"#define P_REL_FORCE p6.w\n"
"#define P_VERTEX_COUNT u7.x\n"
"#define P_EDGE_COUNT u7.y\n"
"#define P_HINGE_COUNT u7.z\n"
"#define P_CLOSURE_COUNT u7.w\n"
"#define P_COLLAR_START u8.z\n"
"#define P_SUBSTEPS u8.w\n"
"#define P_HAS_FLOOR u9.w\n"
"#define P_REL_STEP uintBitsToFloat(u10.x)\n"
"#define P_REL_STEPS uintBitsToFloat(u10.y)\n"
"#define P_GRIP_GOAL vec3(uintBitsToFloat(u11.x), uintBitsToFloat(u11.y), uintBitsToFloat(u11.z))\n"
"#define P_GRIP_COUNT u11.w\n"
"#define P_SLACK p12.x\n"
"#define P_UNTANGLE p12.y\n"
"#define P_LONGEST_EDGE p12.z\n"
"#define P_TRAVEL p12.w\n"
"#define P_SEARCH_INTERVAL p13.x\n"
"#define P_VERTEX_CELL p13.y\n"
"#define P_FACE_CELL p13.z\n"
"#define P_EDGE_CELL p13.w\n"
"#define P_PLACKET_GAP uintBitsToFloat(u14.x)\n"
"#define P_COMPRESSED_GAP uintBitsToFloat(u14.y)\n"
"#define P_FACE_COUNT u14.z\n"
"#define P_PULL_COUNT u14.w\n"
"#define P_WEAVE_COUNT u15.x\n"
"#define P_CONTACT_CAP u15.y\n"
"#define P_CROSSING_CAP u15.z\n"
"struct Edge { uvec4 idx; vec4 rest; };\n"
"struct Hinge { uvec4 idx; vec4 w; };\n"
"struct WeaveElem { uvec4 ids_lu; vec4 du_lv; vec4 dv_ls; vec4 alpha; };\n"
"struct Closure { uvec4 ends; uvec4 axis_slot; };\n"
"struct Plane { vec4 n_off; vec4 sw_act; };\n"
"struct Dyn { vec4 anchor_bs; vec4 normal_leash; vec4 carried; vec4 slide; vec4 push_v; };\n"
"struct ClothMove { vec4 led; vec4 own; };\n"
"struct Gap { vec3 nrm; float dist; vec4 weight; bool valid; };\n"
"struct Hit { vec3 nrm; float s; vec3 weight; bool valid; };\n";

static const char* kGlesCommonB =
"vec3 limited_vec(vec3 dv, float lim) {\n"
"    return dv * min(1.0, lim / max(1e-9, length(dv)));\n"
"}\n"
"vec3 within_sphere(vec3 p, vec3 center, float radius) {\n"
"    vec3 away = p - center;\n"
"    return center + away * min(1.0, radius / max(length(away), 1e-12));\n"
"}\n"
"float grip_travel() {\n"
"    return min(0.5 * P_SELF_DIST, P_TRAVEL / max(P_SEARCH_INTERVAL, 1.0));\n"
"}\n"
"vec3 grip_step(vec3 center) {\n"
"    vec3 off = (P_GRIP_GOAL - center) * (1.0 - exp(-100.0 * P_H));\n"
"    return limited_vec(off, min(grip_travel(), P_GRIP_LIMIT));\n"
"}\n"
"vec3 apply_rest(vec3 p, vec3 from_p, vec3 nrm, float depth, vec3 drift) {\n"
"    vec3 out_p = p + nrm * depth;\n"
"    vec3 moved = out_p - from_p - drift;\n"
"    vec3 sl = moved - nrm * dot(moved, nrm);\n"
"    float d = length(sl);\n"
"    if (d <= 1e-12) return out_p;\n"
"    return out_p - sl * min(1.0, P_FRICTION * depth / d);\n"
"}\n"
"vec3 on_board(vec3 p, vec3 prev_p, float top, vec3 drift) {\n"
"    float r = P_BOARD_ROUND;\n"
"    vec3 delta = p - vec3(0.0, top - P_BOARD_Y, P_STOOL_Z);\n"
"    vec3 q = abs(delta) - vec3(P_BOARD_X, P_BOARD_Y, P_BOARD_Z) + r;\n"
"    vec3 outside = max(q, vec3(0.0));\n"
"    float d = length(outside);\n"
"    float nearest = max(q.x, max(q.y, q.z));\n"
"    float depth = P_THICKNESS + r - d - min(nearest, 0.0);\n"
"    if (depth <= 0.0) return p;\n"
"    vec3 n = vec3(0.0, 1.0, 0.0);\n"
"    if (d > 0.0) n = outside / d;\n"
"    else if (nearest == q.x) n = vec3(1.0, 0.0, 0.0);\n"
"    else if (nearest == q.z) n = vec3(0.0, 0.0, 1.0);\n"
"    vec3 sgn = vec3(delta.x >= 0.0 ? 1.0 : -1.0, delta.y >= 0.0 ? 1.0 : -1.0, delta.z >= 0.0 ? 1.0 : -1.0);\n"
"    return apply_rest(p, prev_p, n * sgn, depth, drift);\n"
"}\n"
"vec3 board_correction(vec3 p, uint substep) {\n"
"    if (P_BOARD_ROUND > 0.0) {\n"
"        float top = mix(P_STOOL_FROM, P_STOOL_TO, float(substep) / max(1.0, float(P_SUBSTEPS)));\n"
"        if (top > P_FLOOR_Y && abs(p.y - top + P_BOARD_Y) < P_BOARD_Y + P_THICKNESS) {\n"
"            return on_board(p, p, top, vec3(0.0)) - p;\n"
"        }\n"
"    }\n"
"    return vec3(0.0);\n"
"}\n"
"ivec3 cell_of(vec3 p, float size) {\n"
"    return ivec3(floor(p / max(size, 1e-4)));\n"
"}\n"
"uint bucket_of(ivec3 c) {\n"
"    return ((uint(c.x) * 92837111u) ^ (uint(c.y) * 689287499u) ^ (uint(c.z) * 283923481u)) & (GRID_TABLE - 1u);\n"
"}\n"
"ivec3 neighbor_offset(uint k) {\n"
"    return ivec3(int(k % 3u) - 1, int((k / 3u) % 3u) - 1, int(k / 9u) - 1);\n"
"}\n"
"Gap face_gap(vec3 p, vec3 a, vec3 b, vec3 c, bool inside) {\n"
"    Gap res = Gap(vec3(0.0), 0.0, vec4(0.0), false);\n"
"    vec3 u = b - a;\n"
"    vec3 v = c - a;\n"
"    vec3 w = p - a;\n"
"    vec3 n = cross(u, v);\n"
"    float l = length(n);\n"
"    if (l < 1e-9) return res;\n"
"    res.nrm = n / l;\n"
"    float beta = dot(cross(w, v), res.nrm) / l;\n"
"    float gamma = dot(cross(u, w), res.nrm) / l;\n"
"    res.weight = vec4(1.0, beta + gamma - 1.0, -beta, -gamma);\n"
"    res.dist = dot(w, res.nrm);\n"
"    res.valid = !inside || (beta >= 0.0 && gamma >= 0.0 && beta + gamma <= 1.0);\n"
"    return res;\n"
"}\n"
"Gap edge_gap(vec3 a, vec3 b, vec3 p, vec3 q, bool inside) {\n"
"    Gap res = Gap(vec3(0.0), 0.0, vec4(0.0), false);\n"
"    vec3 u = b - a;\n"
"    vec3 v = q - p;\n"
"    vec3 r = a - p;\n"
"    float uu = dot(u, u);\n"
"    float vv = dot(v, v);\n"
"    float uv = dot(u, v);\n"
"    vec3 n = cross(u, v);\n"
"    float n2 = dot(n, n);\n"
"    if (n2 <= PARALLEL_SIN * PARALLEL_SIN * uu * vv) return res;\n"
"    float s = (uv * dot(v, r) - vv * dot(u, r)) / n2;\n"
"    float t = (uu * dot(v, r) - uv * dot(u, r)) / n2;\n"
"    res.nrm = n / sqrt(n2);\n"
"    res.dist = dot(r, res.nrm);\n"
"    res.weight = vec4(1.0 - s, s, t - 1.0, -t);\n"
"    res.valid = !inside || (s >= 0.0 && s <= 1.0 && t >= 0.0 && t <= 1.0);\n"
"    return res;\n"
"}\n"
"Gap measure_gap(bool ee, vec3 a, vec3 b, vec3 c, vec3 d, bool inside) {\n"
"    return ee ? edge_gap(a, b, c, d, inside) : face_gap(a, b, c, d, inside);\n"
"}\n"
"float segment_distance(vec3 a, vec3 b, vec3 p, vec3 q) {\n"
"    vec3 u = b - a;\n"
"    vec3 v = q - p;\n"
"    vec3 r = a - p;\n"
"    float uu = dot(u, u);\n"
"    float vv = dot(v, v);\n"
"    float uv = dot(u, v);\n"
"    float ur = dot(u, r);\n"
"    float vr = dot(v, r);\n"
"    float n2 = uu * vv - uv * uv;\n"
"    float s = 0.0;\n"
"    if (n2 > 1e-6 * uu * vv) s = clamp((uv * vr - ur * vv) / n2, 0.0, 1.0);\n"
"    float t = (vv > 1e-18) ? ((uv * s + vr) / vv) : 0.0;\n"
"    if (t < 0.0 || t > 1.0) {\n"
"        t = clamp(t, 0.0, 1.0);\n"
"        s = (uu > 1e-18) ? clamp((uv * t - ur) / uu, 0.0, 1.0) : 0.0;\n"
"    }\n"
"    return length(r + u * s - v * t);\n"
"}\n"
"float point_segment_distance(vec3 p, vec3 a, vec3 b) {\n"
"    vec3 u = b - a;\n"
"    float uu = dot(u, u);\n"
"    float t = (uu > 1e-18) ? clamp(dot(p - a, u) / uu, 0.0, 1.0) : 0.0;\n"
"    return length(p - a - u * t);\n"
"}\n"
"float triangle_distance(vec3 p, vec3 a, vec3 b, vec3 c) {\n"
"    Gap g = face_gap(p, a, b, c, true);\n"
"    if (g.valid) return abs(g.dist);\n"
"    return min(point_segment_distance(p, a, b), min(point_segment_distance(p, b, c), point_segment_distance(p, c, a)));\n"
"}\n"
"float separation_dist(bool ee, vec3 a, vec3 b, vec3 c, vec3 d) {\n"
"    return ee ? segment_distance(a, b, c, d) : triangle_distance(a, b, c, d);\n"
"}\n"
"float spread_dist(bool ee, vec3 a, vec3 b, vec3 c, vec3 d) {\n"
"    float first_d = max(distance(a, c), distance(a, d));\n"
"    float second_d = ee ? max(distance(b, c), distance(b, d)) : distance(a, b);\n"
"    return max(first_d, second_d);\n"
"}\n"
"Hit pierce_tri(vec3 a, vec3 b, vec3 p, vec3 q, vec3 r) {\n"
"    Hit res = Hit(vec3(0.0), 0.0, vec3(0.0), false);\n"
"    vec3 u = q - p;\n"
"    vec3 v = r - p;\n"
"    vec3 n = cross(u, v);\n"
"    float l = length(n);\n"
"    if (l < 1e-9) return res;\n"
"    res.nrm = n / l;\n"
"    float da = dot(res.nrm, a - p);\n"
"    float db = dot(res.nrm, b - p);\n"
"    if (da * db >= 0.0) return res;\n"
"    res.s = da / (da - db);\n"
"    vec3 w = mix(a, b, res.s) - p;\n"
"    float kq = dot(cross(w, v), res.nrm) / l;\n"
"    float kr = dot(cross(u, w), res.nrm) / l;\n"
"    res.weight = vec3(1.0 - kq - kr, kq, kr);\n"
"    res.valid = kq >= 0.0 && kr >= 0.0 && kq + kr <= 1.0;\n"
"    return res;\n"
"}\n";

#define GLES_GRID_FNS \
"void enroll_item(uint item, ivec3 cell, float radius) {\n" \
"    uint bucket = bucket_of(cell);\n" \
"    uint prev = atomicExchange(grid[bucket], item + 1u);\n" \
"    grid[GRID_HEADERS + item] = prev;\n" \
"    if (radius > 0.0) atomicMax(grid[GRID_TABLE + bucket], floatBitsToUint(radius));\n" \
"}\n" \
"uint first_in(ivec3 cell) { return grid[bucket_of(cell)]; }\n" \
"uint next_of(uint n) { return grid[GRID_HEADERS + n - 1u]; }\n" \
"bool in_reach(vec3 center, ivec3 cell, float size, float radius) {\n" \
"    vec3 d = max(abs(center - (vec3(cell) + 0.5) * size) - 0.5 * size, vec3(0.0));\n" \
"    float reach = radius + uintBitsToFloat(grid[GRID_TABLE + bucket_of(cell)]);\n" \
"    return dot(d, d) <= reach * reach;\n" \
"}\n" \
"bool near_ball(vec4 own, vec4 ball, float reach, ivec3 cell, float size) {\n" \
"    vec3 d = own.xyz - ball.xyz;\n" \
"    float far = own.w + ball.w + reach;\n" \
"    return dot(d, d) <= far * far && all(equal(cell_of(ball.xyz, size), cell));\n" \
"}\n"

#define GLES_APART_FN \
"float apart_move(uint a, uint b) {\n" \
"    vec3 p = moves[a].own.xyz;\n" \
"    vec3 q = moves[b].own.xyz;\n" \
"    return distance(moves[a].led.xyz, moves[b].led.xyz) + max(distance(p, q), max(length(p), length(q)));\n" \
"}\n"

#define GLES_SUM_FNS \
"void accumulate_sum(uint v, vec3 by, float unit) {\n" \
"    ivec3 q = ivec3(round(by * unit));\n" \
"    atomicAdd(sum_buf[v * 4u], q.x);\n" \
"    atomicAdd(sum_buf[v * 4u + 1u], q.y);\n" \
"    atomicAdd(sum_buf[v * 4u + 2u], q.z);\n" \
"    atomicAdd(sum_buf[v * 4u + 3u], 1);\n" \
"}\n" \
"vec3 collect_sum(uint v, float unit) {\n" \
"    int n = sum_buf[v * 4u + 3u];\n" \
"    if (n == 0) return vec3(0.0);\n" \
"    ivec3 q = ivec3(sum_buf[v * 4u], sum_buf[v * 4u + 1u], sum_buf[v * 4u + 2u]);\n" \
"    sum_buf[v * 4u] = 0;\n" \
"    sum_buf[v * 4u + 1u] = 0;\n" \
"    sum_buf[v * 4u + 2u] = 0;\n" \
"    sum_buf[v * 4u + 3u] = 0;\n" \
"    return vec3(q) / (unit * float(max(n, 1)));\n" \
"}\n"

static const char* kGlesInitFrame =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PlaneBuf { Plane planes[]; };\n"
"layout(std430, binding = 1) coherent buffer FlagBuf { uint flags[]; };\n"
"layout(std430, binding = 2) coherent buffer BoundBuf { uint bound[]; };\n"
"layout(std430, binding = 3) coherent buffer SumBuf { int sum_buf[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    flags[i] = (planes[i].sw_act.w > 0.5) ? TOUCHED : 0u;\n"
"    bound[i] = FREE_BOUND;\n"
"    sum_buf[i * 4u + 0u] = 0;\n"
"    sum_buf[i * 4u + 1u] = 0;\n"
"    sum_buf[i * 4u + 2u] = 0;\n"
"    sum_buf[i * 4u + 3u] = 0;\n"
"}\n";

static const char* kGlesPull =
"layout(local_size_x = 1) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) buffer VelBuf { vec4 vel[]; };\n"
"layout(std430, binding = 2) readonly buffer GripBuf { uvec4 grip_items[]; };\n"
"layout(std430, binding = 3) buffer GripStateBuf { vec4 grip_state[]; };\n"
"void main() {\n"
"    if (P_GRIP_COUNT == 0u) return;\n"
"    vec3 center = vec3(0.0);\n"
"    vec3 motion = vec3(0.0);\n"
"    for (uint i = 0u; i < P_GRIP_COUNT; ++i) {\n"
"        uint v = grip_items[i].x;\n"
"        float w = uintBitsToFloat(grip_items[i].y);\n"
"        if (v < P_VERTEX_COUNT) {\n"
"            center += pos[v].xyz * w;\n"
"            motion += vel[v].xyz * w;\n"
"        }\n"
"    }\n"
"    vec3 delta = grip_step(center);\n"
"    float lim = GRIP_PRESSURE * P_FRICTION * P_H / max(P_DENSITY, 1e-4);\n"
"    vec3 dv = limited_vec(delta / max(P_H, 1e-6) - motion, lim);\n"
"    grip_state[0] = vec4(dv, lim);\n"
"    for (uint i = 0u; i < P_GRIP_COUNT; ++i) {\n"
"        uint v = grip_items[i].x;\n"
"        float w = uintBitsToFloat(grip_items[i].y);\n"
"        if (v < P_VERTEX_COUNT && pos[v].w > 0.0 && w > 0.0) {\n"
"            vel[v] = vec4(vel[v].xyz + dv, 0.0);\n"
"        }\n"
"    }\n"
"}\n";

static const char* kGlesHold =
"layout(local_size_x = 1) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 2) readonly buffer GripBuf { uvec4 grip_items[]; };\n"
"layout(std430, binding = 3) buffer GripStateBuf { vec4 grip_state[]; };\n"
"void main() {\n"
"    if (P_GRIP_COUNT == 0u) return;\n"
"    vec3 start_p = vec3(0.0);\n"
"    vec3 now_p = vec3(0.0);\n"
"    for (uint i = 0u; i < P_GRIP_COUNT; ++i) {\n"
"        uint v = grip_items[i].x;\n"
"        float w = uintBitsToFloat(grip_items[i].y);\n"
"        if (v < P_VERTEX_COUNT) {\n"
"            start_p += prev_pos[v].xyz * w;\n"
"            now_p += pos[v].xyz * w;\n"
"        }\n"
"    }\n"
"    vec4 applied = grip_state[0];\n"
"    vec3 dv = (start_p + grip_step(start_p) - now_p) / max(P_H, 1e-6);\n"
"    vec3 total = limited_vec(applied.xyz + dv, applied.w);\n"
"    vec3 corr = (total - applied.xyz) * P_H;\n"
"    grip_state[0] = vec4(total, applied.w);\n"
"    for (uint i = 0u; i < P_GRIP_COUNT; ++i) {\n"
"        uint v = grip_items[i].x;\n"
"        float w = uintBitsToFloat(grip_items[i].y);\n"
"        if (v < P_VERTEX_COUNT && pos[v].w > 0.0 && w > 0.0) {\n"
"            pos[v] = vec4(pos[v].xyz + corr, pos[v].w);\n"
"        }\n"
"    }\n"
"}\n";

static const char* kGlesFollowAnchors =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer DynBuf { Dyn dyn[]; };\n"
"layout(std430, binding = 1) buffer LedBuf { vec4 led[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i < P_VERTEX_COUNT) led[i] = vec4(dyn[i].carried.xyz, 0.0);\n"
"}\n";

static const char* kGlesFollowDrag =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer VelBuf { vec4 vel[]; };\n"
"layout(std430, binding = 2) readonly buffer DynBuf { Dyn dyn[]; };\n"
"layout(std430, binding = 3) buffer LedBuf { vec4 led[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    vec3 base = dyn[i].carried.xyz;\n"
"    vec3 disp = within_sphere(vel[i].xyz * P_H, base, grip_travel());\n"
"    led[i] = vec4((pos[i].w > 0.0) ? disp : base, 0.0);\n"
"}\n";

static const char* kGlesTransport =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer EdgeBuf { Edge edges[]; };\n"
"layout(std430, binding = 2) buffer LedBuf { vec4 led[]; };\n"
"void main() {\n"
"    uint gid = gl_GlobalInvocationID.x;\n"
"    if (gid >= u_range.y) return;\n"
"    Edge e = edges[u_range.x + gid];\n"
"    float w0 = e.rest.y, w1 = e.rest.z;\n"
"    float wsum = w0 + w1;\n"
"    if (wsum <= 1e-12) return;\n"
"    vec3 edge_v = pos[e.idx.x].xyz - pos[e.idx.y].xyz;\n"
"    vec3 next_v = edge_v + led[e.idx.x].xyz - led[e.idx.y].xyz;\n"
"    float l = length(next_v);\n"
"    float extra = l - max(length(edge_v), e.rest.x);\n"
"    if (extra <= 0.0 || l <= 1e-12) return;\n"
"    vec3 corr = next_v * (extra / (l * wsum));\n"
"    if (w0 > 0.0) led[e.idx.x] = vec4(led[e.idx.x].xyz - corr * w0, led[e.idx.x].w);\n"
"    if (w1 > 0.0) led[e.idx.y] = vec4(led[e.idx.y].xyz + corr * w1, led[e.idx.y].w);\n"
"}\n";

static const char* kGlesPredictMoves =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer VelBuf { vec4 vel[]; };\n"
"layout(std430, binding = 2) readonly buffer LedBuf { vec4 led[]; };\n"
"layout(std430, binding = 3) buffer MoveBuf { ClothMove moves[]; };\n"
"layout(std430, binding = 4) buffer SearchedBuf { vec4 searched[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    vec3 together = led[i].xyz * P_SEARCH_INTERVAL;\n"
"    vec3 own = vel[i].xyz * P_H * P_SEARCH_INTERVAL - together;\n"
"    float sc = min(1.0, P_TRAVEL / max(length(own), 1e-12));\n"
"    moves[i].led = vec4(together, 0.0);\n"
"    moves[i].own = vec4(own * sc, 0.0);\n"
"    searched[i] = pos[i];\n"
"}\n";

static const char* kGlesClearCounts =
"layout(local_size_x = 1) in;\n"
"layout(std430, binding = 0) coherent buffer CountBuf { uint counts[]; };\n"
"void main() {\n"
"    counts[0] = 0u;\n"
"    counts[1] = 0u;\n"
"}\n";

static const char* kGlesClearHash =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) coherent buffer GridBuf { uint grid[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i < u_range.y) grid[i] = 0u;\n"
"}\n";

static const char* kGlesBuildHash =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) coherent buffer GridBuf { uint grid[]; };\n"
"layout(std430, binding = 2) coherent buffer FlagBuf { uint flags[]; };\n"
GLES_GRID_FNS
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    atomicAnd(flags[i], TOUCHED);\n"
"    enroll_item(i, cell_of(pos[i].xyz, P_VERTEX_CELL), 0.0);\n"
"}\n";

static const char* kGlesFindCrowded =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer RestBuf { vec4 rest_pos[]; };\n"
"layout(std430, binding = 2) readonly buffer MoveBuf { ClothMove moves[]; };\n"
"layout(std430, binding = 3) coherent buffer GridBuf { uint grid[]; };\n"
"layout(std430, binding = 4) coherent buffer FlagBuf { uint flags[]; };\n"
GLES_GRID_FNS
GLES_APART_FN
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    if (rest_pos[i].w <= 0.0 || i >= P_COLLAR_START) {\n"
"        atomicOr(flags[i], CROWDED);\n"
"        return;\n"
"    }\n"
"    vec3 p = pos[i].xyz;\n"
"    ivec3 home = cell_of(p, P_VERTEX_CELL);\n"
"    float half2 = P_LONGEST_EDGE * P_LONGEST_EDGE * 0.5;\n"
"    for (uint k = 0u; k < 27u; ++k) {\n"
"        for (uint n = first_in(home + neighbor_offset(k)); n != 0u; n = next_of(n)) {\n"
"            uint j = n - 1u;\n"
"            vec3 d = p - pos[j].xyz;\n"
"            float d2 = dot(d, d);\n"
"            vec3 r = (rest_pos[i].xyz - rest_pos[j].xyz) * max(rest_pos[i].w, rest_pos[j].w);\n"
"            if (j < P_COLLAR_START && d2 >= FOLDED_RATIO * FOLDED_RATIO * dot(r, r)) continue;\n"
"            float reach = P_SELF_DIST + P_SLACK + apart_move(i, j);\n"
"            if (d2 <= reach * reach + half2) {\n"
"                atomicOr(flags[i], CROWDED);\n"
"                return;\n"
"            }\n"
"        }\n"
"    }\n"
"}\n";

static const char* kGlesGridFaces =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer FaceBuf { uvec4 faces[]; };\n"
"layout(std430, binding = 2) coherent buffer FlagBuf { uint flags[]; };\n"
"layout(std430, binding = 3) buffer BallBuf { vec4 balls[]; };\n"
"layout(std430, binding = 4) coherent buffer GridBuf { uint grid[]; };\n"
GLES_GRID_FNS
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_FACE_COUNT) return;\n"
"    uvec3 f = faces[i].xyz;\n"
"    if (((flags[f.x] | flags[f.y] | flags[f.z]) & CROWDED) != 0u) {\n"
"        vec3 a = pos[f.x].xyz, b = pos[f.y].xyz, c = pos[f.z].xyz;\n"
"        vec3 center = (a + b + c) / 3.0;\n"
"        float rad = max(distance(a, center), max(distance(b, center), distance(c, center)));\n"
"        balls[i] = vec4(center, rad);\n"
"        enroll_item(i, cell_of(center, P_FACE_CELL), rad);\n"
"    }\n"
"}\n";

static const char* kGlesFindCrossings =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer EdgeBuf { Edge edges[]; };\n"
"layout(std430, binding = 2) readonly buffer FaceBuf { uvec4 faces[]; };\n"
"layout(std430, binding = 3) readonly buffer BallBuf { vec4 balls[]; };\n"
"layout(std430, binding = 4) coherent buffer GridBuf { uint grid[]; };\n"
"layout(std430, binding = 5) coherent buffer FlagBuf { uint flags[]; };\n"
"layout(std430, binding = 6) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 7) buffer CrossBuf { uvec2 crossings[]; };\n"
GLES_GRID_FNS
"void main() {\n"
"    uint gid = gl_GlobalInvocationID.x;\n"
"    uint i = gid / SEARCH_LANES;\n"
"    if (i >= P_EDGE_COUNT) return;\n"
"    Edge e = edges[i];\n"
"    if (((flags[e.idx.x] | flags[e.idx.y]) & CROWDED) == 0u) return;\n"
"    vec3 pa = pos[e.idx.x].xyz, pb = pos[e.idx.y].xyz;\n"
"    vec4 own = vec4((pa + pb) * 0.5, distance(pa, pb) * 0.5);\n"
"    ivec3 home = cell_of(own.xyz, P_FACE_CELL);\n"
"    for (uint k = gid % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {\n"
"        ivec3 cell = home + neighbor_offset(k);\n"
"        if (!in_reach(own.xyz, cell, P_FACE_CELL, own.w)) continue;\n"
"        for (uint n = first_in(cell); n != 0u; n = next_of(n)) {\n"
"            uint item = n - 1u;\n"
"            if (!near_ball(own, balls[item], 0.0, cell, P_FACE_CELL)) continue;\n"
"            uvec3 f = faces[item].xyz;\n"
"            if (f.x == e.idx.x || f.y == e.idx.x || f.z == e.idx.x ||\n"
"                f.x == e.idx.y || f.y == e.idx.y || f.z == e.idx.y) continue;\n"
"            if (!pierce_tri(pa, pb, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz).valid) continue;\n"
"            uint at_idx = atomicAdd(counts[1], 1u);\n"
"            if (at_idx < P_CROSSING_CAP) crossings[at_idx] = uvec2(i, item);\n"
"            atomicOr(flags[f.x], TANGLED);\n"
"            atomicOr(flags[f.y], TANGLED);\n"
"            atomicOr(flags[f.z], TANGLED);\n"
"            atomicOr(flags[e.idx.x], TANGLED);\n"
"            atomicOr(flags[e.idx.y], TANGLED);\n"
"        }\n"
"    }\n"
"}\n";

static const char* kGlesFindFaceContacts =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer FaceBuf { uvec4 faces[]; };\n"
"layout(std430, binding = 2) readonly buffer BallBuf { vec4 balls[]; };\n"
"layout(std430, binding = 3) readonly buffer MoveBuf { ClothMove moves[]; };\n"
"layout(std430, binding = 4) coherent buffer GridBuf { uint grid[]; };\n"
"layout(std430, binding = 5) coherent buffer FlagBuf { uint flags[]; };\n"
"layout(std430, binding = 6) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 7) buffer ContactBuf { uvec4 contacts[]; };\n"
GLES_GRID_FNS
GLES_APART_FN
"void main() {\n"
"    uint gid = gl_GlobalInvocationID.x;\n"
"    uint p = gid / SEARCH_LANES;\n"
"    if (p >= P_VERTEX_COUNT || (flags[p] & CROWDED) == 0u) return;\n"
"    vec4 own = vec4(pos[p].xyz, 0.0);\n"
"    float widest = P_SELF_DIST + P_SLACK + 2.0 * P_TRAVEL;\n"
"    ivec3 home = cell_of(own.xyz, P_FACE_CELL);\n"
"    for (uint k = gid % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {\n"
"        ivec3 cell = home + neighbor_offset(k);\n"
"        if (!in_reach(own.xyz, cell, P_FACE_CELL, widest)) continue;\n"
"        for (uint n = first_in(cell); n != 0u; n = next_of(n)) {\n"
"            uint item = n - 1u;\n"
"            if (!near_ball(own, balls[item], widest, cell, P_FACE_CELL)) continue;\n"
"            uvec3 f = faces[item].xyz;\n"
"            if (f.x == p || f.y == p || f.z == p) continue;\n"
"            float reach = P_SELF_DIST + P_SLACK + max(apart_move(p, f.x), max(apart_move(p, f.y), apart_move(p, f.z)));\n"
"            if (triangle_distance(own.xyz, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz) <= reach) {\n"
"                if (((flags[p] & flags[f.x] & flags[f.y] & flags[f.z]) & TANGLED) == 0u) {\n"
"                    uint at_idx = atomicAdd(counts[0], 1u);\n"
"                    if (at_idx < P_CONTACT_CAP) contacts[at_idx] = uvec4(p, f);\n"
"                }\n"
"            }\n"
"        }\n"
"    }\n"
"}\n";

static const char* kGlesGridEdges =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer EdgeBuf { Edge edges[]; };\n"
"layout(std430, binding = 2) coherent buffer FlagBuf { uint flags[]; };\n"
"layout(std430, binding = 3) buffer BallBuf { vec4 balls[]; };\n"
"layout(std430, binding = 4) coherent buffer GridBuf { uint grid[]; };\n"
GLES_GRID_FNS
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_EDGE_COUNT) return;\n"
"    Edge e = edges[i];\n"
"    if (((flags[e.idx.x] | flags[e.idx.y]) & CROWDED) != 0u) {\n"
"        vec3 a = pos[e.idx.x].xyz, b = pos[e.idx.y].xyz;\n"
"        vec4 ball = vec4((a + b) * 0.5, distance(a, b) * 0.5);\n"
"        balls[i] = ball;\n"
"        enroll_item(i, cell_of(ball.xyz, P_EDGE_CELL), ball.w);\n"
"    }\n"
"}\n";

static const char* kGlesFindEdgeContacts =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer EdgeBuf { Edge edges[]; };\n"
"layout(std430, binding = 2) readonly buffer BallBuf { vec4 balls[]; };\n"
"layout(std430, binding = 3) readonly buffer MoveBuf { ClothMove moves[]; };\n"
"layout(std430, binding = 4) coherent buffer GridBuf { uint grid[]; };\n"
"layout(std430, binding = 5) coherent buffer FlagBuf { uint flags[]; };\n"
"layout(std430, binding = 6) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 7) buffer ContactBuf { uvec4 contacts[]; };\n"
GLES_GRID_FNS
GLES_APART_FN
"void main() {\n"
"    uint gid = gl_GlobalInvocationID.x;\n"
"    uint i = gid / SEARCH_LANES;\n"
"    if (i >= P_EDGE_COUNT) return;\n"
"    Edge e = edges[i];\n"
"    if (((flags[e.idx.x] | flags[e.idx.y]) & CROWDED) == 0u) return;\n"
"    vec4 own = balls[i];\n"
"    float widest = P_SELF_DIST + P_SLACK + 2.0 * P_TRAVEL;\n"
"    ivec3 home = cell_of(own.xyz, P_EDGE_CELL);\n"
"    for (uint k = gid % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {\n"
"        ivec3 cell = home + neighbor_offset(k);\n"
"        if (!in_reach(own.xyz, cell, P_EDGE_CELL, own.w + widest)) continue;\n"
"        for (uint n = first_in(cell); n != 0u; n = next_of(n)) {\n"
"            uint item = n - 1u;\n"
"            if (item <= i || !near_ball(own, balls[item], widest, cell, P_EDGE_CELL)) continue;\n"
"            Edge f = edges[item];\n"
"            if (f.idx.x == e.idx.x || f.idx.y == e.idx.x || f.idx.x == e.idx.y || f.idx.y == e.idx.y) continue;\n"
"            float reach = P_SELF_DIST + P_SLACK +\n"
"                          max(max(apart_move(e.idx.x, f.idx.x), apart_move(e.idx.x, f.idx.y)),\n"
"                              max(apart_move(e.idx.y, f.idx.x), apart_move(e.idx.y, f.idx.y)));\n"
"            if (segment_distance(pos[e.idx.x].xyz, pos[e.idx.y].xyz, pos[f.idx.x].xyz, pos[f.idx.y].xyz) <= reach) {\n"
"                if (((flags[e.idx.x] & flags[e.idx.y] & flags[f.idx.x] & flags[f.idx.y]) & TANGLED) == 0u) {\n"
"                    uint at_idx = atomicAdd(counts[0], 1u);\n"
"                    if (at_idx < P_CONTACT_CAP) contacts[at_idx] = uvec4(e.idx.x | EDGE_EDGE, e.idx.y, f.idx.x, f.idx.y);\n"
"                }\n"
"            }\n"
"        }\n"
"    }\n"
"}\n";

static const char* kGlesLimitCounts =
"layout(local_size_x = 1) in;\n"
"layout(std430, binding = 0) coherent buffer CountBuf { uint counts[]; };\n"
"void main() {\n"
"    counts[0] = min(counts[0], P_CONTACT_CAP);\n"
"    counts[1] = min(counts[1], P_CROSSING_CAP);\n"
"}\n";

static const char* kGlesIntegrate =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 2) buffer VelBuf { vec4 vel[]; };\n"
"layout(std430, binding = 3) readonly buffer DynBuf { Dyn dyn[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    vec4 at_p = pos[i];\n"
"    prev_pos[i] = at_p;\n"
"    if (at_p.w <= 0.0) {\n"
"        float left = float(P_SUBSTEPS - u_range.z);\n"
"        pos[i] = vec4(dyn[i].anchor_bs.xyz - dyn[i].carried.xyz * left, 0.0);\n"
"        return;\n"
"    }\n"
"    vec3 v = (vel[i].xyz + (P_GRAVITY + dyn[i].push_v.xyz) * P_H) * P_DRAG;\n"
"    vel[i] = vec4(v, 0.0);\n"
"    pos[i] = vec4(at_p.xyz + v * P_H, at_p.w);\n"
"}\n";

static const char* kGlesReleaseButtons =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer VelBuf { vec4 vel[]; };\n"
"layout(std430, binding = 2) readonly buffer PullBuf { uvec4 button_pulls[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_PULL_COUNT) return;\n"
"    uvec4 pair = button_pulls[i];\n"
"    vec4 eye = pos[pair.x];\n"
"    vec4 btn = pos[pair.y];\n"
"    vec3 axis = (eye.xyz - pos[pair.z].xyz) - (btn.xyz - pos[pair.w].xyz);\n"
"    float phase = (P_REL_STEP + float(u_range.z) - 0.5) / max(P_REL_STEPS, 1.0);\n"
"    vec3 dir = axis / max(length(axis), 1e-9);\n"
"    float speed = dot(vel[pair.x].xyz - vel[pair.y].xyz, dir);\n"
"    vec3 force = dir * P_REL_FORCE * sin(PI_VAL * phase) * clamp(1.0 - speed / 0.65, 0.0, 1.0);\n"
"    vec3 disp = force * P_H * P_H;\n"
"    if (eye.w > 0.0) pos[pair.x] = vec4(eye.xyz + disp * eye.w, eye.w);\n"
"    if (btn.w > 0.0) pos[pair.y] = vec4(btn.xyz - disp * btn.w, btn.w);\n"
"}\n";

static const char* kGlesWeave =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) buffer WeaveBuf { WeaveElem weave_elems[]; };\n"
"void main() {\n"
"    uint gid = gl_GlobalInvocationID.x;\n"
"    if (gid >= u_range.y) return;\n"
"    uint k = u_range.x + gid;\n"
"    WeaveElem e = weave_elems[k];\n"
"    vec3 prev_l = (u_range.w != 0u) ? vec3(0.0) : vec3(uintBitsToFloat(e.ids_lu.w), e.du_lv.w, e.dv_ls.w);\n"
"    vec4 a = pos[e.ids_lu.x], b = pos[e.ids_lu.y], c = pos[e.ids_lu.z];\n"
"    vec3 w = vec3(a.w, b.w, c.w);\n"
"    vec3 edu = e.du_lv.xyz;\n"
"    vec3 edv = e.dv_ls.xyz;\n"
"    vec3 u = (b.xyz - a.xyz) * edu.y + (c.xyz - a.xyz) * edu.z;\n"
"    vec3 v = (b.xyz - a.xyz) * edv.y + (c.xyz - a.xyz) * edv.z;\n"
"    vec2 l = max(vec2(length(u), length(v)), vec2(1e-7));\n"
"    float s = dot(u, v);\n"
"    float uu = dot(edu * w, edu);\n"
"    float vv = dot(edv * w, edv);\n"
"    float uv = dot(edu * w, edv);\n"
"    float uv_entry = uv * s / (l.x * l.y);\n"
"    float us = uu * s / l.x + uv * l.x;\n"
"    float vs = vv * s / l.y + uv * l.y;\n"
"    float ss = uu * l.y * l.y + vv * l.x * l.x + 2.0 * uv * s;\n"
"    float h_ratio = SUBSTEP_REF / max(P_H, 1e-6);\n"
"    vec4 alpha = e.alpha * (h_ratio * h_ratio);\n"
"    vec3 gp = vec3(\n"
"        uu * prev_l.x + uv_entry * prev_l.y + us * prev_l.z,\n"
"        uv_entry * prev_l.x + vv * prev_l.y + vs * prev_l.z,\n"
"        us * prev_l.x + vs * prev_l.y + ss * prev_l.z\n"
"    );\n"
"    vec3 rhs = vec3(vec2(1.0) - l, -s) + gp;\n"
"    vec2 coupling = vec2(us, vs);\n"
"    float z = ss + alpha.z;\n"
"    if (z <= 1e-12) return;\n"
"    vec2 diag = vec2(uu, vv) - coupling * coupling / z;\n"
"    float off = uv_entry - us * vs / z;\n"
"    vec2 f = rhs.xy - coupling * (rhs.z / z);\n"
"    vec2 trial_a = vec2(f.x < 0.0 ? alpha.x : alpha.w, f.y < 0.0 ? alpha.y : alpha.w);\n"
"    vec2 trial = f / max(diag + trial_a, vec2(1e-12));\n"
"    vec2 tf = f - off * trial.yx;\n"
"    vec2 d = diag + vec2(tf.x < 0.0 ? alpha.x : alpha.w, tf.y < 0.0 ? alpha.y : alpha.w);\n"
"    float det2 = d.x * d.y - off * off;\n"
"    if (abs(det2) <= 1e-20) return;\n"
"    vec2 yarn = (f * d.yx - off * f.yx) / det2;\n"
"    vec3 total = vec3(yarn, (rhs.z - dot(coupling, yarn)) / z);\n"
"    weave_elems[k].ids_lu.w = floatBitsToUint(total.x);\n"
"    weave_elems[k].du_lv.w = total.y;\n"
"    weave_elems[k].dv_ls.w = total.z;\n"
"    vec3 dlam = total - prev_l;\n"
"    vec3 du_v = u * (dlam.x / l.x) + v * dlam.z;\n"
"    vec3 dv_v = v * (dlam.y / l.y) + u * dlam.z;\n"
"    if (a.w > 0.0) pos[e.ids_lu.x] = vec4(a.xyz + (du_v * edu.x + dv_v * edv.x) * a.w, a.w);\n"
"    if (b.w > 0.0) pos[e.ids_lu.y] = vec4(b.xyz + (du_v * edu.y + dv_v * edv.y) * b.w, b.w);\n"
"    if (c.w > 0.0) pos[e.ids_lu.z] = vec4(c.xyz + (du_v * edu.z + dv_v * edv.z) * c.w, c.w);\n"
"}\n";

static const char* kGlesStretch =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer EdgeBuf { Edge edges[]; };\n"
"void main() {\n"
"    uint gid = gl_GlobalInvocationID.x;\n"
"    if (gid >= u_range.y) return;\n"
"    Edge e = edges[u_range.x + gid];\n"
"    vec4 p0 = pos[e.idx.x], p1 = pos[e.idx.y];\n"
"    vec3 d = p0.xyz - p1.xyz;\n"
"    float l = length(d);\n"
"    bool limit_only = (u_range.w != 0u);\n"
"    float rest_l = limit_only ? (e.rest.x + 2.0 * P_GRIP_LIMIT) : e.rest.x;\n"
"    if (l < 1e-9 || (limit_only && l <= rest_l)) return;\n"
"    float comp = (l > e.rest.x) ? P_TENSION : max(P_COMPRESSION / max(e.rest.w, 1e-4), P_TENSION);\n"
"    float denom = l * (e.rest.y + e.rest.z + comp);\n"
"    if (denom <= 1e-12) return;\n"
"    vec3 s = d * ((rest_l - l) / denom);\n"
"    if (e.rest.y > 0.0) pos[e.idx.x] = vec4(p0.xyz + s * e.rest.y, p0.w);\n"
"    if (e.rest.z > 0.0) pos[e.idx.y] = vec4(p1.xyz - s * e.rest.z, p1.w);\n"
"}\n";

static const char* kGlesBend =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer HingeBuf { Hinge hinges[]; };\n"
"void main() {\n"
"    uint gid = gl_GlobalInvocationID.x;\n"
"    if (gid >= u_range.y) return;\n"
"    Hinge h = hinges[u_range.x + gid];\n"
"    vec4 a = pos[h.idx.x], b = pos[h.idx.y], p = pos[h.idx.z], r = pos[h.idx.w];\n"
"    vec3 e = b.xyz - a.xyz;\n"
"    float l = length(e);\n"
"    vec3 n0 = cross(p.xyz - a.xyz, p.xyz - b.xyz);\n"
"    vec3 n1 = cross(r.xyz - b.xyz, r.xyz - a.xyz);\n"
"    float l0 = length(n0), l1 = length(n1);\n"
"    if (l0 < 1e-12 || l1 < 1e-12 || l < 1e-9) return;\n"
"    vec3 u0 = n0 / l0, u1 = n1 / l1, axis = e / l;\n"
"    float turned = atan(dot(cross(u1, u0), axis), clamp(dot(u0, u1), -1.0, 1.0)) - h.w.z;\n"
"    bool cf = abs(h.w.z) > TAU * 0.25 && h.idx.x < P_COLLAR_START && h.idx.y < P_COLLAR_START && h.idx.z < P_COLLAR_START && h.idx.w < P_COLLAR_START;\n"
"    float angle = cf ? turned : (turned - TAU * round(turned / TAU));\n"
"    vec3 g2 = u0 * (l / l0), g3 = u1 * (l / l1);\n"
"    vec3 g0 = u0 * (dot(p.xyz - b.xyz, axis) / l0) + u1 * (dot(r.xyz - b.xyz, axis) / l1);\n"
"    vec3 g1 = u0 * (-dot(p.xyz - a.xyz, axis) / l0) + u1 * (-dot(r.xyz - a.xyz, axis) / l1);\n"
"    float y = max(1.0, abs(angle) / max(P_CREASE * h.w.y, 1e-5));\n"
"    float denom = a.w * dot(g0, g0) + b.w * dot(g1, g1) + p.w * dot(g2, g2) + r.w * dot(g3, g3) + h.w.x * P_BEND_SCALE * y * y;\n"
"    if (denom <= 1e-12) return;\n"
"    float s = -angle / denom;\n"
"    if (a.w > 0.0) pos[h.idx.x] = vec4(a.xyz + g0 * (a.w * s), a.w);\n"
"    if (b.w > 0.0) pos[h.idx.y] = vec4(b.xyz + g1 * (b.w * s), b.w);\n"
"    if (p.w > 0.0) pos[h.idx.z] = vec4(p.xyz + g2 * (p.w * s), p.w);\n"
"    if (r.w > 0.0) pos[h.idx.w] = vec4(r.xyz + g3 * (r.w * s), r.w);\n"
"}\n";

static const char* kGlesButtons =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer ClosureBuf { Closure closures[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_CLOSURE_COUNT) return;\n"
"    Closure f = closures[i];\n"
"    vec4 btn = pos[f.ends.x], eye = pos[f.ends.y];\n"
"    vec3 av = pos[f.axis_slot.y].xyz - pos[f.axis_slot.x].xyz;\n"
"    float al = length(av);\n"
"    if (al < 1e-9) return;\n"
"    vec3 along = av / al;\n"
"    vec3 nv = cross(pos[f.ends.w].xyz - pos[f.ends.z].xyz, along);\n"
"    float nl = length(nv);\n"
"    if (nl < 1e-9) return;\n"
"    vec3 nrm = nv / nl;\n"
"    vec3 delta = btn.xyz - eye.xyz;\n"
"    float height = dot(delta, nrm);\n"
"    float slot_h = uintBitsToFloat(f.axis_slot.z);\n"
"    float slot_r = uintBitsToFloat(f.axis_slot.w);\n"
"    float oa = clamp(dot(delta, along), -slot_h, slot_h);\n"
"    vec3 rad = delta - height * nrm - oa * along;\n"
"    vec3 pull = rad * max(0.0, 1.0 - slot_r / max(length(rad), 1e-9)) + nrm * min(0.0, height + P_SHANK_LEN);\n"
"    float denom = btn.w + eye.w + P_TENSION;\n"
"    if (denom <= 1e-12) return;\n"
"    vec3 corr = pull / denom;\n"
"    if (btn.w > 0.0) pos[f.ends.x] = vec4(btn.xyz - corr * btn.w, btn.w);\n"
"    if (eye.w > 0.0) pos[f.ends.y] = vec4(eye.xyz + corr * eye.w, eye.w);\n"
"}\n";

static const char* kGlesConstrain =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 2) readonly buffer DynBuf { Dyn dyn[]; };\n"
"layout(std430, binding = 3) readonly buffer PlaneBuf { Plane planes[]; };\n"
"layout(std430, binding = 4) coherent buffer FlagBuf { uint flags[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    vec4 at_p = pos[i];\n"
"    if (at_p.w <= 0.0) return;\n"
"    float left = float(P_SUBSTEPS - u_range.z);\n"
"    vec3 anchor = dyn[i].anchor_bs.xyz;\n"
"    if (P_HAS_FLOOR != 0u) anchor -= dyn[i].carried.xyz * left;\n"
"    vec3 p = at_p.xyz;\n"
"    vec3 away = p - anchor;\n"
"    float far = length(away);\n"
"    float leash = dyn[i].normal_leash.w;\n"
"    if (leash > 0.0 && far > leash) p = anchor + away * (leash / far);\n"
"    float backstop = dyn[i].anchor_bs.w;\n"
"    if (backstop < 10.0) {\n"
"        vec3 an = dyn[i].normal_leash.xyz;\n"
"        float along = dot(p - anchor, an);\n"
"        if (along < -backstop) p += an * (-backstop - along);\n"
"    }\n"
"    vec3 sl_dir = dyn[i].slide.xyz;\n"
"    float sd = dot(p - anchor, sl_dir);\n"
"    if (sd < 0.0) p += sl_dir * (-sd);\n"
"    float t = float(u_range.z) / max(1.0, float(P_SUBSTEPS));\n"
"    float top = mix(P_STOOL_FROM, P_STOOL_TO, t);\n"
"    bool hit = false;\n"
"    if (top > P_FLOOR_Y) {\n"
"        vec3 drift = vec3(0.0, (P_STOOL_TO - P_STOOL_FROM) / max(1.0, float(P_SUBSTEPS)), 0.0);\n"
"        bool hb = P_BOARD_ROUND > 0.0;\n"
"        if (hb) {\n"
"            vec3 np = on_board(p, prev_pos[i].xyz, top, drift);\n"
"            if (any(notEqual(np, p))) hit = true;\n"
"            p = np;\n"
"        }\n"
"        float ctop = hb ? (top - 2.0 * P_BOARD_Y) : top;\n"
"        float r = hb ? 0.0 : P_STOOL_ROUND;\n"
"        vec2 axis = vec2(p.x, p.z - P_STOOL_Z);\n"
"        float d = length(axis);\n"
"        vec2 out2 = axis / max(d, 1e-9);\n"
"        vec2 q = vec2(d - P_STOOL_R + r, p.y - ctop + r);\n"
"        float corner = length(max(q, vec2(0.0)));\n"
"        float depth = P_THICKNESS - (corner + min(max(q.x, q.y), 0.0) - r);\n"
"        if (depth > 0.0) {\n"
"            vec2 n2 = (corner > 0.0) ? (max(q, vec2(0.0)) / corner) : ((q.x > q.y) ? vec2(1.0, 0.0) : vec2(0.0, 1.0));\n"
"            p = apply_rest(p, prev_pos[i].xyz, vec3(out2.x * n2.x, n2.y, out2.y * n2.x), depth, drift);\n"
"            hit = true;\n"
"        }\n"
"    }\n"
"    if (P_HAS_FLOOR != 0u) {\n"
"        float sunk = P_FLOOR_Y + P_THICKNESS - p.y;\n"
"        if (sunk > 0.0) {\n"
"            p = apply_rest(p, prev_pos[i].xyz, vec3(0.0, 1.0, 0.0), sunk, vec3(0.0));\n"
"            hit = true;\n"
"        }\n"
"    }\n"
"    Plane pl = planes[i];\n"
"    if (pl.sw_act.w > 0.5) {\n"
"        float depth = P_THICKNESS - (dot(pl.n_off.xyz, p) + pl.n_off.w + (1.0 - t) * dot(pl.n_off.xyz, pl.sw_act.xyz));\n"
"        if (depth > 0.0) {\n"
"            p = apply_rest(p, prev_pos[i].xyz, pl.n_off.xyz, depth, pl.sw_act.xyz / max(1.0, float(P_SUBSTEPS)));\n"
"            hit = true;\n"
"        }\n"
"    }\n"
"    if (hit) atomicOr(flags[i], TOUCHED);\n"
"    pos[i] = vec4(p, at_p.w);\n"
"}\n";

static const char* kGlesMeasureStart =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 1) readonly buffer ContactBuf { uvec4 contacts[]; };\n"
"layout(std430, binding = 2) readonly buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 3) buffer SepBuf { float sep_start[]; };\n"
"layout(std430, binding = 4) buffer GapBuf { vec4 gap_start[]; };\n"
"void main() {\n"
"    uint total_c = counts[0];\n"
"    uint stride = max(u_range.y, 64u);\n"
"    for (uint c = gl_GlobalInvocationID.x; c < total_c; c += stride) {\n"
"        uvec4 raw = contacts[c];\n"
"        bool ee = (raw.x & EDGE_EDGE) != 0u;\n"
"        uvec4 v = uvec4(raw.x & (~EDGE_EDGE), raw.yzw);\n"
"        vec3 a = prev_pos[v.x].xyz, b = prev_pos[v.y].xyz, p = prev_pos[v.z].xyz, q = prev_pos[v.w].xyz;\n"
"        sep_start[c] = separation_dist(ee, a, b, p, q);\n"
"        Gap g = measure_gap(ee, a, b, p, q, false);\n"
"        gap_start[c] = vec4(g.nrm, g.dist);\n"
"    }\n"
"}\n";

static const char* kGlesFollowTogether =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 1) readonly buffer ContactBuf { uvec4 contacts[]; };\n"
"layout(std430, binding = 2) readonly buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 3) readonly buffer SepBuf { float sep_start[]; };\n"
"layout(std430, binding = 4) readonly buffer LedBuf { vec4 led[]; };\n"
"layout(std430, binding = 5) coherent buffer SumBuf { int sum_buf[]; };\n"
GLES_SUM_FNS
"void main() {\n"
"    uint total_c = counts[0];\n"
"    uint stride = max(u_range.y, 64u);\n"
"    for (uint c = gl_GlobalInvocationID.x; c < total_c; c += stride) {\n"
"        uvec4 raw = contacts[c];\n"
"        bool ee = (raw.x & EDGE_EDGE) != 0u;\n"
"        uvec4 v = uvec4(raw.x & (~EDGE_EDGE), raw.yzw);\n"
"        float apart = spread_dist(ee, led[v.x].xyz, led[v.y].xyz, led[v.z].xyz, led[v.w].xyz);\n"
"        float room = sep_start[c] * DRIFT_RATIO;\n"
"        if (apart <= room) continue;\n"
"        vec4 pinned = vec4(\n"
"            prev_pos[v.x].w == 0.0 ? 1.0 : 0.0,\n"
"            prev_pos[v.y].w == 0.0 ? 1.0 : 0.0,\n"
"            prev_pos[v.z].w == 0.0 ? 1.0 : 0.0,\n"
"            prev_pos[v.w].w == 0.0 ? 1.0 : 0.0\n"
"        );\n"
"        float fix_cnt = dot(pinned, vec4(1.0));\n"
"        vec4 share = (fix_cnt > 0.0) ? (pinned / max(fix_cnt, 1.0)) : vec4(0.25);\n"
"        vec3 together = led[v.x].xyz * share.x + led[v.y].xyz * share.y + led[v.z].xyz * share.z + led[v.w].xyz * share.w;\n"
"        float ratio = 1.0 - room / apart;\n"
"        if (pinned.x == 0.0) accumulate_sum(v.x, (together - led[v.x].xyz) * ratio, FIXED_POS);\n"
"        if (pinned.y == 0.0) accumulate_sum(v.y, (together - led[v.y].xyz) * ratio, FIXED_POS);\n"
"        if (pinned.z == 0.0) accumulate_sum(v.z, (together - led[v.z].xyz) * ratio, FIXED_POS);\n"
"        if (pinned.w == 0.0) accumulate_sum(v.w, (together - led[v.w].xyz) * ratio, FIXED_POS);\n"
"    }\n"
"}\n";

static const char* kGlesApplyTogether =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 1) buffer LedBuf { vec4 led[]; };\n"
"layout(std430, binding = 2) coherent buffer SumBuf { int sum_buf[]; };\n"
GLES_SUM_FNS
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    vec3 movement = led[i].xyz + collect_sum(i, FIXED_POS);\n"
"    movement += board_correction(prev_pos[i].xyz + movement, u_range.z);\n"
"    led[i] = vec4(movement.x, max(movement.y, P_FLOOR_Y - prev_pos[i].y), movement.z, 0.0);\n"
"}\n";

static const char* kGlesBoundMoves =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 1) readonly buffer ContactBuf { uvec4 contacts[]; };\n"
"layout(std430, binding = 2) readonly buffer SepBuf { float sep_start[]; };\n"
"layout(std430, binding = 3) readonly buffer LedBuf { vec4 led[]; };\n"
"layout(std430, binding = 4) buffer TouchBuf { vec4 touching[]; };\n"
"layout(std430, binding = 5) coherent buffer BoundBuf { uint bound[]; };\n"
"void main() {\n"
"    uint total_c = counts[0];\n"
"    uint stride = max(u_range.y, 64u);\n"
"    for (uint c = gl_GlobalInvocationID.x; c < total_c; c += stride) {\n"
"        touching[c] = vec4(0.0);\n"
"        uvec4 raw = contacts[c];\n"
"        bool ee = (raw.x & EDGE_EDGE) != 0u;\n"
"        uvec4 v = uvec4(raw.x & (~EDGE_EDGE), raw.yzw);\n"
"        float drift = spread_dist(ee, led[v.x].xyz, led[v.y].xyz, led[v.z].xyz, led[v.w].xyz);\n"
"        uint room = uint(max(sep_start[c] - drift, 0.0) * SHARE_GAP * 0.5 * FIXED_POS);\n"
"        atomicMin(bound[v.x], room);\n"
"        atomicMin(bound[v.y], room);\n"
"        atomicMin(bound[v.z], room);\n"
"        atomicMin(bound[v.w], room);\n"
"    }\n"
"}\n";

static const char* kGlesUntangle =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 1) readonly buffer CrossBuf { uvec2 crossings[]; };\n"
"layout(std430, binding = 2) readonly buffer EdgeBuf { Edge edges[]; };\n"
"layout(std430, binding = 3) readonly buffer FaceBuf { uvec4 faces[]; };\n"
"layout(std430, binding = 4) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 5) coherent buffer SumBuf { int sum_buf[]; };\n"
GLES_SUM_FNS
"void main() {\n"
"    uint total_p = counts[1];\n"
"    uint stride = max(u_range.y, 64u);\n"
"    for (uint c = gl_GlobalInvocationID.x; c < total_p; c += stride) {\n"
"        uvec2 pair = crossings[c];\n"
"        Edge e = edges[pair.x];\n"
"        uvec3 f = faces[pair.y].xyz;\n"
"        vec4 a = pos[e.idx.x], b = pos[e.idx.y];\n"
"        Hit hit = pierce_tri(a.xyz, b.xyz, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz);\n"
"        if (!hit.valid) continue;\n"
"        vec3 n = hit.nrm;\n"
"        vec3 ab = b.xyz - a.xyz;\n"
"        float abl = length(ab);\n"
"        if (abl < 1e-12) continue;\n"
"        vec3 along = ab / abl;\n"
"        float en = dot(along, n);\n"
"        float steep = (abs(en) < GRAZING_SIN) ? ((en < 0.0) ? -GRAZING_SIN : GRAZING_SIN) : en;\n"
"        vec3 g = vec3(0.0);\n"
"        uvec2 opps = uvec2(e.idx.z, e.idx.w);\n"
"        for (uint side = 0u; side < 2u; ++side) {\n"
"            uint o = (side == 0u) ? opps.x : opps.y;\n"
"            if (o == NO_VERTEX) continue;\n"
"            vec3 m = cross(along, pos[o].xyz - a.xyz);\n"
"            vec3 r = cross(m, n);\n"
"            float l = length(r);\n"
"            if (l < 1e-9) continue;\n"
"            r *= ((dot(r, cross(m, along)) < 0.0) ? -1.0 : 1.0) / l;\n"
"            g += r - n * (2.0 * dot(along, r) / steep);\n"
"        }\n"
"        float l = length(g);\n"
"        vec3 wf = vec3(pos[f.x].w, pos[f.y].w, pos[f.z].w);\n"
"        float total = a.w * (1.0 - hit.s) * (1.0 - hit.s) + b.w * hit.s * hit.s + dot(wf, hit.weight * hit.weight);\n"
"        if (l < 1e-9 || total <= 0.0) continue;\n"
"        vec3 by = g * (P_UNTANGLE / (l * total));\n"
"        accumulate_sum(e.idx.x, by * (a.w * (1.0 - hit.s)), FIXED_POS);\n"
"        accumulate_sum(e.idx.y, by * (b.w * hit.s), FIXED_POS);\n"
"        accumulate_sum(f.x, -by * (wf.x * hit.weight.x), FIXED_POS);\n"
"        accumulate_sum(f.y, -by * (wf.y * hit.weight.y), FIXED_POS);\n"
"        accumulate_sum(f.z, -by * (wf.z * hit.weight.z), FIXED_POS);\n"
"    }\n"
"}\n";

static const char* kGlesSelfColl =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 1) readonly buffer ContactBuf { uvec4 contacts[]; };\n"
"layout(std430, binding = 2) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 3) readonly buffer RestBuf { vec4 rest_pos[]; };\n"
"layout(std430, binding = 4) readonly buffer LedBuf { vec4 led[]; };\n"
"layout(std430, binding = 5) readonly buffer GapBuf { vec4 gap_start[]; };\n"
"layout(std430, binding = 6) buffer TouchBuf { vec4 touching[]; };\n"
"layout(std430, binding = 7) coherent buffer SumBuf { int sum_buf[]; };\n"
GLES_SUM_FNS
"void main() {\n"
"    uint total_c = counts[0];\n"
"    uint stride = max(u_range.y, 64u);\n"
"    for (uint c = gl_GlobalInvocationID.x; c < total_c; c += stride) {\n"
"        uvec4 raw = contacts[c];\n"
"        bool ee = (raw.x & EDGE_EDGE) != 0u;\n"
"        uvec4 v = uvec4(raw.x & (~EDGE_EDGE), raw.yzw);\n"
"        vec4 w = vec4(pos[v.x].w, pos[v.y].w, pos[v.z].w, pos[v.w].w);\n"
"        if (led[v.x].w + led[v.y].w + led[v.z].w + led[v.w].w == 4.0 && all(equal(touching[c], vec4(0.0)))) continue;\n"
"        Gap gap = measure_gap(ee, pos[v.x].xyz, pos[v.y].xyz, pos[v.z].xyz, pos[v.w].xyz, true);\n"
"        if (!gap.valid) continue;\n"
"        vec4 before = gap_start[c];\n"
"        if (dot(before.xyz, before.xyz) == 0.0) continue;\n"
"        if ((dot(gap.nrm, before.xyz) < 0.0) != (before.w < 0.0)) {\n"
"            gap.nrm = -gap.nrm;\n"
"            gap.dist = -gap.dist;\n"
"        }\n"
"        float total = dot(w, gap.weight * gap.weight);\n"
"        if (total <= 0.0) continue;\n"
"        vec4 rw = vec4(rest_pos[v.x].w, rest_pos[v.y].w, rest_pos[v.z].w, rest_pos[v.w].w);\n"
"        vec4 mask = vec4(rw.x <= 0.0 ? 1.0 : 0.0, rw.y <= 0.0 ? 1.0 : 0.0, rw.z <= 0.0 ? 1.0 : 0.0, rw.w <= 0.0 ? 1.0 : 0.0);\n"
"        float overlap = max(dot(abs(gap.weight), mask) - 1.0, 0.0);\n"
"        float button = dot(abs(gap.weight), max(-rw, vec4(0.0)));\n"
"        vec4 mov_mask = vec4(w.x > 0.0 ? 1.0 : 0.0, w.y > 0.0 ? 1.0 : 0.0, w.z > 0.0 ? 1.0 : 0.0, w.w > 0.0 ? 1.0 : 0.0);\n"
"        float movable = dot(abs(gap.weight), mov_mask);\n"
"        float spacing = P_SELF_DIST;\n"
"        if (movable < 1.0) {\n"
"            float rsep = separation_dist(ee, rest_pos[v.x].xyz, rest_pos[v.y].xyz, rest_pos[v.z].xyz, rest_pos[v.w].xyz);\n"
"            spacing = mix(min(P_SELF_DIST, rsep), P_SELF_DIST, movable * movable);\n"
"        }\n"
"        float free_g = mix(spacing, P_PLACKET_GAP + button, overlap);\n"
"        float limit_g = mix(spacing, P_COMPRESSED_GAP + button, overlap);\n"
"        float rec = abs(before.w) + P_RECOVERY;\n"
"        float elastic = (free_g - gap.dist) * total / (total + P_COMPRESSION * overlap);\n"
"        float depth = min(rec - gap.dist, max(limit_g - gap.dist, elastic));\n"
"        if (depth <= 0.0) continue;\n"
"        touching[c] = gap.weight;\n"
"        if (w.x > 0.0) accumulate_sum(v.x, gap.nrm * (w.x * gap.weight.x * depth / total), FIXED_POS);\n"
"        if (w.y > 0.0) accumulate_sum(v.y, gap.nrm * (w.y * gap.weight.y * depth / total), FIXED_POS);\n"
"        if (w.z > 0.0) accumulate_sum(v.z, gap.nrm * (w.z * gap.weight.z * depth / total), FIXED_POS);\n"
"        if (w.w > 0.0) accumulate_sum(v.w, gap.nrm * (w.w * gap.weight.w * depth / total), FIXED_POS);\n"
"    }\n"
"}\n";

static const char* kGlesApplyPushes =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 2) readonly buffer SearchedBuf { vec4 searched[]; };\n"
"layout(std430, binding = 3) readonly buffer MoveBuf { ClothMove moves[]; };\n"
"layout(std430, binding = 4) buffer LedBuf { vec4 led[]; };\n"
"layout(std430, binding = 5) coherent buffer BoundBuf { uint bound[]; };\n"
"layout(std430, binding = 6) coherent buffer SumBuf { int sum_buf[]; };\n"
GLES_SUM_FNS
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    vec3 by = collect_sum(i, FIXED_POS);\n"
"    uint room = bound[i];\n"
"    vec4 at_p = pos[i];\n"
"    if (at_p.w <= 0.0) return;\n"
"    uint interval_u = max(uint(P_SEARCH_INTERVAL), 1u);\n"
"    float share = (float((u_range.z - 1u) % interval_u) + 1.0) / max(P_SEARCH_INTERVAL, 1.0);\n"
"    vec3 start_p = searched[i].xyz + moves[i].led.xyz * share;\n"
"    vec3 own = moves[i].own.xyz;\n"
"    vec3 cand = at_p.xyz + by;\n"
"    vec3 proposed = cand + board_correction(cand, u_range.z);\n"
"    float gone = clamp(dot(proposed - start_p, own) / max(dot(own, own), 1e-12), 0.0, share);\n"
"    vec3 p = within_sphere(proposed, start_p + own * gone, P_SLACK * 0.5);\n"
"    if (room != FREE_BOUND) {\n"
"        p = within_sphere(p, prev_pos[i].xyz + led[i].xyz, float(room) / FIXED_POS);\n"
"    }\n"
"    led[i].w = all(equal(p, at_p.xyz)) ? 1.0 : 0.0;\n"
"    pos[i] = vec4(p, at_p.w);\n"
"}\n";

static const char* kGlesSweepDrag =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 1) readonly buffer ContactBuf { uvec4 contacts[]; };\n"
"layout(std430, binding = 2) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 3) readonly buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 4) readonly buffer DynBuf { Dyn dyn[]; };\n"
"layout(std430, binding = 5) readonly buffer SepBuf { float sep_start[]; };\n"
"layout(std430, binding = 6) readonly buffer GapBuf { vec4 gap_start[]; };\n"
"layout(std430, binding = 7) coherent buffer SumBuf { int sum_buf[]; };\n"
"void main() {\n"
"    uint total_c = counts[0];\n"
"    uint stride = max(u_range.y, 64u);\n"
"    for (uint c = gl_GlobalInvocationID.x; c < total_c; c += stride) {\n"
"        uvec4 raw = contacts[c];\n"
"        bool ee = (raw.x & EDGE_EDGE) != 0u;\n"
"        uint v[4];\n"
"        v[0] = raw.x & (~EDGE_EDGE); v[1] = raw.y; v[2] = raw.z; v[3] = raw.w;\n"
"        vec4 gap = gap_start[c];\n"
"        float drift = spread_dist(ee, dyn[v[0]].carried.xyz, dyn[v[1]].carried.xyz, dyn[v[2]].carried.xyz, dyn[v[3]].carried.xyz);\n"
"        float room = max(0.0, sep_start[c] - drift) * SHARE_GAP * 0.5;\n"
"        float normal_room = (abs(gap.w) - drift) * SHARE_GAP * 0.5;\n"
"        float radial[4];\n"
"        float projected[4];\n"
"        float g_sgn = sign(gap.w);\n"
"        for (uint k = 0u; k < 4u; ++k) {\n"
"            radial[k] = 1.0;\n"
"            projected[k] = 1.0;\n"
"            uint vi = v[k];\n"
"            vec3 disp = pos[vi].xyz - prev_pos[vi].xyz - dyn[vi].carried.xyz;\n"
"            float tr = length(disp);\n"
"            float side = (k == 0u || (k == 1u && ee)) ? 1.0 : -1.0;\n"
"            float closing = -side * g_sgn * dot(disp, gap.xyz);\n"
"            if (tr > room && tr > 1e-12) radial[k] = room / tr;\n"
"            if (normal_room > 0.0 && closing > normal_room) projected[k] = normal_room / closing;\n"
"        }\n"
"        float sum_p = projected[0] + projected[1] + projected[2] + projected[3];\n"
"        float sum_r = radial[0] + radial[1] + radial[2] + radial[3];\n"
"        bool use_n = normal_room > 0.0 && sum_p > sum_r;\n"
"        for (uint k = 0u; k < 4u; ++k) {\n"
"            float safe_k = use_n ? projected[k] : radial[k];\n"
"            if (safe_k < 1.0) {\n"
"                atomicMax(sum_buf[4u * v[k]], int(ceil((1.0 - safe_k) * FIXED_POS)));\n"
"            }\n"
"        }\n"
"    }\n"
"}\n";

static const char* kGlesLimitDrag =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 2) readonly buffer DynBuf { Dyn dyn[]; };\n"
"layout(std430, binding = 3) coherent buffer SumBuf { int sum_buf[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    int undo = sum_buf[4u * i];\n"
"    sum_buf[4u * i] = 0;\n"
"    if (undo <= 0 || pos[i].w <= 0.0) return;\n"
"    vec3 base = prev_pos[i].xyz + dyn[i].carried.xyz;\n"
"    pos[i] = vec4(mix(pos[i].xyz, base, clamp(float(undo) / FIXED_POS, 0.0, 1.0)), pos[i].w);\n"
"}\n";

static const char* kGlesUpdateVel =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) readonly buffer PrevBuf { vec4 prev_pos[]; };\n"
"layout(std430, binding = 2) buffer VelBuf { vec4 vel[]; };\n"
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    vel[i] = vec4((pos[i].xyz - prev_pos[i].xyz) / max(P_H, 1e-6), 0.0);\n"
"}\n";

static const char* kGlesDampContacts =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) coherent buffer CountBuf { uint counts[]; };\n"
"layout(std430, binding = 1) readonly buffer ContactBuf { uvec4 contacts[]; };\n"
"layout(std430, binding = 2) readonly buffer TouchBuf { vec4 touching[]; };\n"
"layout(std430, binding = 3) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 4) readonly buffer VelBuf { vec4 vel[]; };\n"
"layout(std430, binding = 5) readonly buffer RestBuf { vec4 rest_pos[]; };\n"
"layout(std430, binding = 6) coherent buffer SumBuf { int sum_buf[]; };\n"
GLES_SUM_FNS
"void main() {\n"
"    uint total_c = counts[0];\n"
"    uint stride = max(u_range.y, 64u);\n"
"    for (uint c = gl_GlobalInvocationID.x; c < total_c; c += stride) {\n"
"        vec4 k = touching[c];\n"
"        if (all(equal(k, vec4(0.0)))) continue;\n"
"        uvec4 raw = contacts[c];\n"
"        bool ee = (raw.x & EDGE_EDGE) != 0u;\n"
"        uvec4 v = uvec4(raw.x & (~EDGE_EDGE), raw.yzw);\n"
"        vec4 w = vec4(pos[v.x].w, pos[v.y].w, pos[v.z].w, pos[v.w].w);\n"
"        float total = dot(w, k * k);\n"
"        if (total <= 0.0) continue;\n"
"        vec3 relative = vel[v.x].xyz * k.x + vel[v.y].xyz * k.y + vel[v.z].xyz * k.z + vel[v.w].xyz * k.w;\n"
"        vec4 rw = vec4(rest_pos[v.x].w, rest_pos[v.y].w, rest_pos[v.z].w, rest_pos[v.w].w);\n"
"        vec4 mask = vec4(rw.x <= 0.0 ? 1.0 : 0.0, rw.y <= 0.0 ? 1.0 : 0.0, rw.z <= 0.0 ? 1.0 : 0.0, rw.w <= 0.0 ? 1.0 : 0.0);\n"
"        if (dot(abs(k), mask) > 1.0) {\n"
"            vec3 n = measure_gap(ee, pos[v.x].xyz, pos[v.y].xyz, pos[v.z].xyz, pos[v.w].xyz, false).nrm;\n"
"            float impact = dot(relative, n);\n"
"            vec3 sl = relative - n * impact;\n"
"            relative = n * impact + sl * min(1.0, P_FRICTION * abs(impact) / max(length(sl), 1e-9));\n"
"        }\n"
"        if (w.x > 0.0) accumulate_sum(v.x, -relative * (w.x * k.x / total), FIXED_SPEED);\n"
"        if (w.y > 0.0) accumulate_sum(v.y, -relative * (w.y * k.y / total), FIXED_SPEED);\n"
"        if (w.z > 0.0) accumulate_sum(v.z, -relative * (w.z * k.z / total), FIXED_SPEED);\n"
"        if (w.w > 0.0) accumulate_sum(v.w, -relative * (w.w * k.w / total), FIXED_SPEED);\n"
"    }\n"
"}\n";

static const char* kGlesApplyDamping =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) readonly buffer PosBuf { vec4 pos[]; };\n"
"layout(std430, binding = 1) buffer VelBuf { vec4 vel[]; };\n"
"layout(std430, binding = 2) coherent buffer FlagBuf { uint flags[]; };\n"
"layout(std430, binding = 3) coherent buffer BoundBuf { uint bound[]; };\n"
"layout(std430, binding = 4) coherent buffer SumBuf { int sum_buf[]; };\n"
GLES_SUM_FNS
"void main() {\n"
"    uint i = gl_GlobalInvocationID.x;\n"
"    if (i >= P_VERTEX_COUNT) return;\n"
"    if (sum_buf[i * 4u + 3u] != 0) flags[i] = flags[i] | TOUCHED;\n"
"    vec3 dv = collect_sum(i, FIXED_SPEED);\n"
"    if (pos[i].w > 0.0) vel[i] = vec4(vel[i].xyz + dv, 0.0);\n"
"    bound[i] = FREE_BOUND;\n"
"}\n";

static const char* kGlesDampInternal =
"layout(local_size_x = 64) in;\n"
"layout(std430, binding = 0) buffer VelBuf { vec4 vel[]; };\n"
"layout(std430, binding = 1) readonly buffer EdgeBuf { Edge edges[]; };\n"
"void main() {\n"
"    uint gid = gl_GlobalInvocationID.x;\n"
"    if (gid >= u_range.y) return;\n"
"    Edge e = edges[u_range.x + gid];\n"
"    float w0 = e.rest.y, w1 = e.rest.z;\n"
"    float wsum = w0 + w1;\n"
"    if (wsum <= 1e-12) return;\n"
"    vec3 v0 = vel[e.idx.x].xyz, v1 = vel[e.idx.y].xyz;\n"
"    vec3 s = (v0 - v1) * (P_INTERNAL_DAMPING / wsum);\n"
"    if (w0 > 0.0) vel[e.idx.x] = vec4(v0 - s * w0, 0.0);\n"
"    if (w1 > 0.0) vel[e.idx.y] = vec4(v1 + s * w1, 0.0);\n"
"}\n";

typedef struct GlesProg {
    GLuint id;
    GLint  loc_range;
} GlesProg;

#define GLES_CLOTH_BUF_COUNT 29u

typedef struct GlesClothContext {
    GlesClothFuncs f;
    EGLDisplay display;
    EGLSurface surface;
    EGLContext context;

    GlesProg prog_init_frame;
    GlesProg prog_pull;
    GlesProg prog_hold;
    GlesProg prog_follow_anchors;
    GlesProg prog_follow_drag;
    GlesProg prog_transport;
    GlesProg prog_predict_moves;
    GlesProg prog_clear_counts;
    GlesProg prog_clear_hash;
    GlesProg prog_build_hash;
    GlesProg prog_find_crowded;
    GlesProg prog_grid_faces;
    GlesProg prog_find_crossings;
    GlesProg prog_find_face_contacts;
    GlesProg prog_grid_edges;
    GlesProg prog_find_edge_contacts;
    GlesProg prog_limit_counts;
    GlesProg prog_integrate;
    GlesProg prog_release_buttons;
    GlesProg prog_weave;
    GlesProg prog_stretch;
    GlesProg prog_bend;
    GlesProg prog_buttons;
    GlesProg prog_constrain;
    GlesProg prog_measure_start;
    GlesProg prog_follow_together;
    GlesProg prog_apply_together;
    GlesProg prog_bound_moves;
    GlesProg prog_untangle;
    GlesProg prog_self_coll;
    GlesProg prog_apply_pushes;
    GlesProg prog_sweep_drag;
    GlesProg prog_limit_drag;
    GlesProg prog_update_vel;
    GlesProg prog_damp_contacts;
    GlesProg prog_apply_damping;
    GlesProg prog_damp_internal;

    GLuint bufs[GLES_CLOTH_BUF_COUNT];
    GLuint ubo_params;
    GLuint ssbo_pos, ssbo_prev, ssbo_vel, ssbo_rest_pos;
    GLuint ssbo_faces, ssbo_edges, ssbo_hinges, ssbo_weave;
    GLuint ssbo_closures, ssbo_pulls, ssbo_dyn, ssbo_planes;
    GLuint ssbo_grip, ssbo_grip_state, ssbo_led, ssbo_moves;
    GLuint ssbo_searched, ssbo_grid, ssbo_balls, ssbo_flags;
    GLuint ssbo_contacts, ssbo_crossings, ssbo_counts, ssbo_sep_start;
    GLuint ssbo_gap_start, ssbo_touching, ssbo_sum, ssbo_bound;

    uint32_t vertex_count;
    uint32_t face_count;
    uint32_t edge_count;
    uint32_t hinge_count;
    uint32_t weave_count;
    uint32_t closure_count;
    uint32_t pull_count;
    uint32_t grounded;
    uint32_t contact_capacity;
    uint32_t crossing_capacity;
    size_t   grip_buf_bytes;

    GpuClothGroup* edge_groups;
    uint32_t       edge_group_count;
    GpuClothGroup* hinge_groups;
    uint32_t       hinge_group_count;
    GpuClothGroup* weave_groups;
    uint32_t       weave_group_count;
} GlesClothContext;

static int gles_compile_prog(GlesClothFuncs* f, GlesProg* out_p, const char* body) {
    const GLchar* srcs[4] = { kGlesVersion, kGlesCommonA, kGlesCommonB, body };
    out_p->id = 0;
    out_p->loc_range = -1;
    GLuint sh = f->glCreateShader(GL_COMPUTE_SHADER);
    if (!sh) return 0;
    f->glShaderSource(sh, 4, srcs, NULL);
    f->glCompileShader(sh);
    GLint ok = 0;
    f->glGetShaderiv(sh, GL_COMPILE_STATUS, &ok);
    if (!ok) { f->glDeleteShader(sh); return 0; }
    GLuint prog = f->glCreateProgram();
    f->glAttachShader(prog, sh);
    f->glLinkProgram(prog);
    f->glDeleteShader(sh);
    f->glGetProgramiv(prog, GL_LINK_STATUS, &ok);
    if (!ok) { f->glDeleteProgram(prog); return 0; }
    out_p->id = prog;
    out_p->loc_range = f->glGetUniformLocation(prog, "u_range");
    return 1;
}

static int gles_make_current(GlesClothContext* c) {
    return c->f.eglMakeCurrent(c->display, c->surface, c->surface, c->context) == EGL_TRUE;
}

static void gles_release_current(GlesClothContext* c) {
    c->f.eglMakeCurrent(c->display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
}

static uint32_t gles_max_u32(uint32_t a, uint32_t b) {
    return a > b ? a : b;
}

static int gles_alloc_ssbo(GlesClothContext* c, GLuint buf, size_t bytes, const void* data) {
    size_t sz = bytes > 16u ? bytes : 16u;
    c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, buf);
    if (data && bytes > 0u) {
        c->f.glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)bytes, data, GL_DYNAMIC_DRAW);
    } else {
        c->f.glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)sz, NULL, GL_DYNAMIC_DRAW);
    }
    return 1;
}

static int gles_fill_ssbo_byte(GlesClothContext* c, GLuint buf, size_t bytes, int fill_val) {
    size_t sz = bytes > 16u ? bytes : 16u;
    void* tmp = malloc(sz);
    if (!tmp) return 0;
    memset(tmp, fill_val, sz);
    c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, buf);
    c->f.glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)sz, tmp, GL_DYNAMIC_DRAW);
    free(tmp);
    return 1;
}

static int gles_copy_groups(GpuClothGroup** dst, uint32_t* dst_cnt, const GpuClothGroup* src, uint32_t cnt) {
    free(*dst);
    *dst = NULL;
    *dst_cnt = 0;
    if (cnt == 0 || !src) return 1;
    GpuClothGroup* mem = (GpuClothGroup*)malloc((size_t)cnt * sizeof(GpuClothGroup));
    if (!mem) return 0;
    memcpy(mem, src, (size_t)cnt * sizeof(GpuClothGroup));
    *dst = mem;
    *dst_cnt = cnt;
    return 1;
}

static void gles_ensure_contact_buffers(GlesClothContext* c, uint32_t contact_cap, uint32_t crossing_cap) {
    if (contact_cap > c->contact_capacity) {
        uint32_t cap = gles_max_u32(contact_cap, 1u << 17);
        gles_alloc_ssbo(c, c->ssbo_contacts, (size_t)cap * 16u, NULL);
        gles_alloc_ssbo(c, c->ssbo_sep_start, (size_t)cap * 4u, NULL);
        gles_alloc_ssbo(c, c->ssbo_gap_start, (size_t)cap * 16u, NULL);
        gles_alloc_ssbo(c, c->ssbo_touching, (size_t)cap * 16u, NULL);
        c->contact_capacity = cap;
    }
    if (crossing_cap > c->crossing_capacity) {
        uint32_t cap = gles_max_u32(crossing_cap, 1u << 12);
        gles_alloc_ssbo(c, c->ssbo_crossings, (size_t)cap * 8u, NULL);
        c->crossing_capacity = cap;
    }
}

static void gles_dispatch(
    GlesClothContext* c,
    const GlesProg* prog,
    const GLuint* ssbos,
    uint32_t ssbo_count,
    uint32_t groups_x,
    int has_range,
    uint32_t r_start,
    uint32_t r_count,
    uint32_t r_sub,
    uint32_t r_flags
) {
    if (groups_x == 0u) return;
    c->f.glUseProgram(prog->id);
    if (has_range && prog->loc_range >= 0) {
        c->f.glUniform4ui(prog->loc_range, r_start, r_count, r_sub, r_flags);
    }
    for (uint32_t i = 0u; i < ssbo_count; ++i) {
        c->f.glBindBufferBase(GL_SHADER_STORAGE_BUFFER, i, ssbos[i]);
    }
    c->f.glDispatchCompute(groups_x, 1u, 1u);
    c->f.glMemoryBarrier(GL_SHADER_STORAGE_BARRIER_BIT);
}

static void gles_sweep_stretch(GlesClothContext* c, uint32_t s, int reverse, int limit_only) {
    const GLuint b[2] = { c->ssbo_pos, c->ssbo_edges };
    uint32_t flag = limit_only ? 1u : 0u;
    for (uint32_t gi = 0u; gi < c->edge_group_count; ++gi) {
        uint32_t idx = reverse ? (c->edge_group_count - 1u - gi) : gi;
        GpuClothGroup g = c->edge_groups[idx];
        if (g.count == 0u) continue;
        gles_dispatch(c, &c->prog_stretch, b, 2u, (g.count + 63u) / 64u, 1, g.start, g.count, s, flag);
    }
}

static void gles_sweep_weave(GlesClothContext* c, uint32_t s, int reverse, int first_pass) {
    const GLuint b[2] = { c->ssbo_pos, c->ssbo_weave };
    uint32_t flag = first_pass ? 1u : 0u;
    for (uint32_t gi = 0u; gi < c->weave_group_count; ++gi) {
        uint32_t idx = reverse ? (c->weave_group_count - 1u - gi) : gi;
        GpuClothGroup g = c->weave_groups[idx];
        if (g.count == 0u) continue;
        gles_dispatch(c, &c->prog_weave, b, 2u, (g.count + 63u) / 64u, 1, g.start, g.count, s, flag);
    }
}

static void gles_hold_fabric(GlesClothContext* c) {
    const GLuint b[4] = { c->ssbo_pos, c->ssbo_prev, c->ssbo_grip, c->ssbo_grip_state };
    gles_dispatch(c, &c->prog_hold, b, 4u, 1u, 0, 0u, 0u, 0u, 0u);
}

#endif /* __ANDROID__ */

int32_t misarin_gpu_cloth_is_available(void) {
#ifdef __ANDROID__
    void* ctx = misarin_gpu_cloth_create_context();
    if (!ctx) return 0;
    misarin_gpu_cloth_destroy_context(ctx);
    return 1;
#else
    return 0;
#endif
}

const char* misarin_gpu_cloth_backend_name(void) {
    return "GLES 3.1";
}

void* misarin_gpu_cloth_create_context(void) {
#ifdef __ANDROID__
    GlesClothContext* c = (GlesClothContext*)calloc(1, sizeof(GlesClothContext));
    if (!c) return NULL;
    if (!gles_load_funcs(&c->f)) { free(c); return NULL; }

    c->display = c->f.eglGetDisplay(EGL_DEFAULT_DISPLAY);
    if (c->display == EGL_NO_DISPLAY) {
        if (c->f.lib_gles) dlclose(c->f.lib_gles);
        if (c->f.lib_egl) dlclose(c->f.lib_egl);
        free(c);
        return NULL;
    }
    EGLint maj = 0, min = 0;
    if (!c->f.eglInitialize(c->display, &maj, &min) || !c->f.eglBindAPI(EGL_OPENGL_ES_API)) {
        if (c->f.lib_gles) dlclose(c->f.lib_gles);
        if (c->f.lib_egl) dlclose(c->f.lib_egl);
        free(c);
        return NULL;
    }

    EGLint cfg_attr[] = {
        EGL_SURFACE_TYPE, EGL_PBUFFER_BIT,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8,
        EGL_NONE
    };
    EGLConfig cfg = NULL;
    EGLint ncfg = 0;
    if (!c->f.eglChooseConfig(c->display, cfg_attr, &cfg, 1, &ncfg) || ncfg < 1) {
        c->f.eglTerminate(c->display);
        if (c->f.lib_gles) dlclose(c->f.lib_gles);
        if (c->f.lib_egl) dlclose(c->f.lib_egl);
        free(c);
        return NULL;
    }
    EGLint pb_attr[] = { EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE };
    c->surface = c->f.eglCreatePbufferSurface(c->display, cfg, pb_attr);
    EGLint ctx_attr[] = {
        EGL_CONTEXT_CLIENT_VERSION, 3,
        EGL_CONTEXT_MINOR_VERSION, 1,
        EGL_NONE
    };
    c->context = c->f.eglCreateContext(c->display, cfg, EGL_NO_CONTEXT, ctx_attr);
    if (c->context == EGL_NO_CONTEXT || c->surface == EGL_NO_SURFACE || !gles_make_current(c)) {
        misarin_gpu_cloth_destroy_context(c);
        return NULL;
    }

    GLint gl_maj = 0, gl_min = 0, max_ssbo = 0;
    c->f.glGetIntegerv(GL_MAJOR_VERSION, &gl_maj);
    c->f.glGetIntegerv(GL_MINOR_VERSION, &gl_min);
    c->f.glGetIntegerv(GL_MAX_COMPUTE_SHADER_STORAGE_BLOCKS, &max_ssbo);
    if (gl_maj < 3 || (gl_maj == 3 && gl_min < 1) || max_ssbo < 8) {
        gles_release_current(c);
        misarin_gpu_cloth_destroy_context(c);
        return NULL;
    }

    int ok = 1;
    ok = ok && gles_compile_prog(&c->f, &c->prog_init_frame, kGlesInitFrame);
    ok = ok && gles_compile_prog(&c->f, &c->prog_pull, kGlesPull);
    ok = ok && gles_compile_prog(&c->f, &c->prog_hold, kGlesHold);
    ok = ok && gles_compile_prog(&c->f, &c->prog_follow_anchors, kGlesFollowAnchors);
    ok = ok && gles_compile_prog(&c->f, &c->prog_follow_drag, kGlesFollowDrag);
    ok = ok && gles_compile_prog(&c->f, &c->prog_transport, kGlesTransport);
    ok = ok && gles_compile_prog(&c->f, &c->prog_predict_moves, kGlesPredictMoves);
    ok = ok && gles_compile_prog(&c->f, &c->prog_clear_counts, kGlesClearCounts);
    ok = ok && gles_compile_prog(&c->f, &c->prog_clear_hash, kGlesClearHash);
    ok = ok && gles_compile_prog(&c->f, &c->prog_build_hash, kGlesBuildHash);
    ok = ok && gles_compile_prog(&c->f, &c->prog_find_crowded, kGlesFindCrowded);
    ok = ok && gles_compile_prog(&c->f, &c->prog_grid_faces, kGlesGridFaces);
    ok = ok && gles_compile_prog(&c->f, &c->prog_find_crossings, kGlesFindCrossings);
    ok = ok && gles_compile_prog(&c->f, &c->prog_find_face_contacts, kGlesFindFaceContacts);
    ok = ok && gles_compile_prog(&c->f, &c->prog_grid_edges, kGlesGridEdges);
    ok = ok && gles_compile_prog(&c->f, &c->prog_find_edge_contacts, kGlesFindEdgeContacts);
    ok = ok && gles_compile_prog(&c->f, &c->prog_limit_counts, kGlesLimitCounts);
    ok = ok && gles_compile_prog(&c->f, &c->prog_integrate, kGlesIntegrate);
    ok = ok && gles_compile_prog(&c->f, &c->prog_release_buttons, kGlesReleaseButtons);
    ok = ok && gles_compile_prog(&c->f, &c->prog_weave, kGlesWeave);
    ok = ok && gles_compile_prog(&c->f, &c->prog_stretch, kGlesStretch);
    ok = ok && gles_compile_prog(&c->f, &c->prog_bend, kGlesBend);
    ok = ok && gles_compile_prog(&c->f, &c->prog_buttons, kGlesButtons);
    ok = ok && gles_compile_prog(&c->f, &c->prog_constrain, kGlesConstrain);
    ok = ok && gles_compile_prog(&c->f, &c->prog_measure_start, kGlesMeasureStart);
    ok = ok && gles_compile_prog(&c->f, &c->prog_follow_together, kGlesFollowTogether);
    ok = ok && gles_compile_prog(&c->f, &c->prog_apply_together, kGlesApplyTogether);
    ok = ok && gles_compile_prog(&c->f, &c->prog_bound_moves, kGlesBoundMoves);
    ok = ok && gles_compile_prog(&c->f, &c->prog_untangle, kGlesUntangle);
    ok = ok && gles_compile_prog(&c->f, &c->prog_self_coll, kGlesSelfColl);
    ok = ok && gles_compile_prog(&c->f, &c->prog_apply_pushes, kGlesApplyPushes);
    ok = ok && gles_compile_prog(&c->f, &c->prog_sweep_drag, kGlesSweepDrag);
    ok = ok && gles_compile_prog(&c->f, &c->prog_limit_drag, kGlesLimitDrag);
    ok = ok && gles_compile_prog(&c->f, &c->prog_update_vel, kGlesUpdateVel);
    ok = ok && gles_compile_prog(&c->f, &c->prog_damp_contacts, kGlesDampContacts);
    ok = ok && gles_compile_prog(&c->f, &c->prog_apply_damping, kGlesApplyDamping);
    ok = ok && gles_compile_prog(&c->f, &c->prog_damp_internal, kGlesDampInternal);

    if (!ok) {
        gles_release_current(c);
        misarin_gpu_cloth_destroy_context(c);
        return NULL;
    }

    c->f.glGenBuffers((GLsizei)GLES_CLOTH_BUF_COUNT, c->bufs);
    c->ubo_params     = c->bufs[0];
    c->ssbo_pos       = c->bufs[1];
    c->ssbo_prev      = c->bufs[2];
    c->ssbo_vel       = c->bufs[3];
    c->ssbo_rest_pos  = c->bufs[4];
    c->ssbo_faces     = c->bufs[5];
    c->ssbo_edges     = c->bufs[6];
    c->ssbo_hinges    = c->bufs[7];
    c->ssbo_weave     = c->bufs[8];
    c->ssbo_closures  = c->bufs[9];
    c->ssbo_pulls     = c->bufs[10];
    c->ssbo_dyn       = c->bufs[11];
    c->ssbo_planes    = c->bufs[12];
    c->ssbo_grip      = c->bufs[13];
    c->ssbo_grip_state= c->bufs[14];
    c->ssbo_led       = c->bufs[15];
    c->ssbo_moves     = c->bufs[16];
    c->ssbo_searched  = c->bufs[17];
    c->ssbo_grid      = c->bufs[18];
    c->ssbo_balls     = c->bufs[19];
    c->ssbo_flags     = c->bufs[20];
    c->ssbo_contacts  = c->bufs[21];
    c->ssbo_crossings = c->bufs[22];
    c->ssbo_counts    = c->bufs[23];
    c->ssbo_sep_start = c->bufs[24];
    c->ssbo_gap_start = c->bufs[25];
    c->ssbo_touching  = c->bufs[26];
    c->ssbo_sum       = c->bufs[27];
    c->ssbo_bound     = c->bufs[28];

    c->f.glBindBuffer(GL_UNIFORM_BUFFER, c->ubo_params);
    c->f.glBufferData(GL_UNIFORM_BUFFER, sizeof(GpuClothParams), NULL, GL_DYNAMIC_DRAW);

    c->grip_buf_bytes = 64u * sizeof(GpuClothGripItem);
    gles_alloc_ssbo(c, c->ssbo_grip, c->grip_buf_bytes, NULL);
    gles_fill_ssbo_byte(c, c->ssbo_grip_state, 16u, 0);
    gles_fill_ssbo_byte(c, c->ssbo_counts, 8u, 0);

    gles_release_current(c);
    return c;
#else
    return NULL;
#endif
}

void misarin_gpu_cloth_destroy_context(void* raw) {
#ifdef __ANDROID__
    if (!raw) return;
    GlesClothContext* c = (GlesClothContext*)raw;
    if (c->display != EGL_NO_DISPLAY && c->context != EGL_NO_CONTEXT && gles_make_current(c)) {
        const GlesProg* progs[] = {
            &c->prog_init_frame, &c->prog_pull, &c->prog_hold, &c->prog_follow_anchors,
            &c->prog_follow_drag, &c->prog_transport, &c->prog_predict_moves,
            &c->prog_clear_counts, &c->prog_clear_hash, &c->prog_build_hash,
            &c->prog_find_crowded, &c->prog_grid_faces, &c->prog_find_crossings,
            &c->prog_find_face_contacts, &c->prog_grid_edges, &c->prog_find_edge_contacts,
            &c->prog_limit_counts, &c->prog_integrate, &c->prog_release_buttons,
            &c->prog_weave, &c->prog_stretch, &c->prog_bend, &c->prog_buttons,
            &c->prog_constrain, &c->prog_measure_start, &c->prog_follow_together,
            &c->prog_apply_together, &c->prog_bound_moves, &c->prog_untangle,
            &c->prog_self_coll, &c->prog_apply_pushes, &c->prog_sweep_drag,
            &c->prog_limit_drag, &c->prog_update_vel, &c->prog_damp_contacts,
            &c->prog_apply_damping, &c->prog_damp_internal
        };
        for (size_t i = 0; i < sizeof(progs) / sizeof(progs[0]); ++i) {
            if (progs[i]->id) c->f.glDeleteProgram(progs[i]->id);
        }
        if (c->bufs[0]) {
            c->f.glDeleteBuffers((GLsizei)GLES_CLOTH_BUF_COUNT, c->bufs);
        }
        gles_release_current(c);
    }
    if (c->surface != EGL_NO_SURFACE && c->f.eglDestroySurface) c->f.eglDestroySurface(c->display, c->surface);
    if (c->context != EGL_NO_CONTEXT && c->f.eglDestroyContext) c->f.eglDestroyContext(c->display, c->context);
    if (c->display != EGL_NO_DISPLAY && c->f.eglTerminate) c->f.eglTerminate(c->display);
    if (c->f.lib_gles) dlclose(c->f.lib_gles);
    if (c->f.lib_egl) dlclose(c->f.lib_egl);
    free(c->edge_groups);
    free(c->hinge_groups);
    free(c->weave_groups);
    free(c);
#else
    (void)raw;
#endif
}

int32_t misarin_gpu_cloth_upload_mesh(
    void*                        raw,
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
) {
#ifdef __ANDROID__
    if (!raw || !pos_inv_mass_xyzw || !vel_xyz0 || !rest_pos_xyzw || vertex_count == 0) return 0;
    GlesClothContext* c = (GlesClothContext*)raw;
    if (!gles_make_current(c)) return 0;

    size_t vb = (size_t)vertex_count * 16u;
    uint32_t max_prim = gles_max_u32(gles_max_u32(vertex_count, face_count), gles_max_u32(edge_count, 1u));
    uint32_t max_ball = gles_max_u32(gles_max_u32(face_count, edge_count), 1u);
    uint32_t contact_cap = grounded ? gles_max_u32(1u << 17, 36u * vertex_count) : (1u << 17);
    uint32_t crossing_cap = gles_max_u32(1u << 12, edge_count);

    gles_alloc_ssbo(c, c->ssbo_pos, vb, pos_inv_mass_xyzw);
    gles_alloc_ssbo(c, c->ssbo_prev, vb, pos_inv_mass_xyzw);
    gles_alloc_ssbo(c, c->ssbo_searched, vb, pos_inv_mass_xyzw);
    gles_alloc_ssbo(c, c->ssbo_vel, vb, vel_xyz0);
    gles_alloc_ssbo(c, c->ssbo_rest_pos, vb, rest_pos_xyzw);
    gles_alloc_ssbo(c, c->ssbo_faces, (size_t)face_count * 16u, (face_count && faces_xyzw) ? faces_xyzw : NULL);
    gles_alloc_ssbo(c, c->ssbo_edges, (size_t)edge_count * sizeof(GpuClothEdge), (edge_count && edges) ? edges : NULL);
    gles_alloc_ssbo(c, c->ssbo_hinges, (size_t)hinge_count * sizeof(GpuClothHinge), (hinge_count && hinges) ? hinges : NULL);
    gles_alloc_ssbo(c, c->ssbo_weave, (size_t)weave_count * sizeof(GpuClothWeaveElement), (weave_count && weave_elements) ? weave_elements : NULL);
    gles_alloc_ssbo(c, c->ssbo_closures, (size_t)closure_count * sizeof(GpuClothClosure), (closure_count && closures) ? closures : NULL);
    gles_alloc_ssbo(c, c->ssbo_pulls, (size_t)pull_count * sizeof(GpuClothButtonPull), (pull_count && button_pulls) ? button_pulls : NULL);
    gles_alloc_ssbo(c, c->ssbo_dyn, (size_t)vertex_count * sizeof(GpuClothVertexDyn), NULL);
    gles_alloc_ssbo(c, c->ssbo_planes, (size_t)vertex_count * sizeof(GpuClothPlane), NULL);
    gles_alloc_ssbo(c, c->ssbo_grid, (size_t)(GPU_CLOTH_GRID_HEADERS + max_prim) * sizeof(uint32_t), NULL);
    gles_alloc_ssbo(c, c->ssbo_balls, (size_t)max_ball * 16u, NULL);

    gles_fill_ssbo_byte(c, c->ssbo_led, vb, 0);
    gles_fill_ssbo_byte(c, c->ssbo_moves, (size_t)vertex_count * 32u, 0);
    gles_fill_ssbo_byte(c, c->ssbo_flags, (size_t)vertex_count * sizeof(uint32_t), 0);
    gles_fill_ssbo_byte(c, c->ssbo_counts, 8u, 0);
    gles_fill_ssbo_byte(c, c->ssbo_sum, (size_t)vertex_count * 16u, 0);
    gles_fill_ssbo_byte(c, c->ssbo_bound, (size_t)vertex_count * sizeof(uint32_t), 0xFF);
    gles_fill_ssbo_byte(c, c->ssbo_grip_state, 16u, 0);

    c->contact_capacity = 0;
    c->crossing_capacity = 0;
    gles_ensure_contact_buffers(c, contact_cap, crossing_cap);

    if (!gles_copy_groups(&c->edge_groups, &c->edge_group_count, edge_groups, edge_group_count) ||
        !gles_copy_groups(&c->hinge_groups, &c->hinge_group_count, hinge_groups, hinge_group_count) ||
        !gles_copy_groups(&c->weave_groups, &c->weave_group_count, weave_groups, weave_group_count)) {
        gles_release_current(c);
        return 0;
    }

    c->vertex_count = vertex_count;
    c->face_count = face_count;
    c->edge_count = edge_count;
    c->hinge_count = hinge_count;
    c->weave_count = weave_count;
    c->closure_count = closure_count;
    c->pull_count = pull_count;
    c->grounded = grounded;

    gles_release_current(c);
    return 1;
#else
    (void)raw; (void)pos_inv_mass_xyzw; (void)vel_xyz0; (void)rest_pos_xyzw; (void)vertex_count;
    (void)faces_xyzw; (void)face_count; (void)edges; (void)edge_count; (void)edge_groups; (void)edge_group_count;
    (void)hinges; (void)hinge_count; (void)hinge_groups; (void)hinge_group_count;
    (void)weave_elements; (void)weave_count; (void)weave_groups; (void)weave_group_count;
    (void)closures; (void)closure_count; (void)button_pulls; (void)pull_count; (void)grounded;
    return 0;
#endif
}

int32_t misarin_gpu_cloth_upload_state(
    void*        raw,
    const float* pos_inv_mass_xyzw,
    const float* vel_xyz0,
    uint32_t     vertex_count
) {
#ifdef __ANDROID__
    if (!raw || !pos_inv_mass_xyzw || !vel_xyz0 || vertex_count == 0) return 0;
    GlesClothContext* c = (GlesClothContext*)raw;
    if (c->vertex_count != vertex_count) return 0;
    if (!gles_make_current(c)) return 0;

    size_t vb = (size_t)vertex_count * 16u;
    c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_pos);
    c->f.glBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)vb, pos_inv_mass_xyzw);
    c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_prev);
    c->f.glBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)vb, pos_inv_mass_xyzw);
    c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_searched);
    c->f.glBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)vb, pos_inv_mass_xyzw);
    c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_vel);
    c->f.glBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)vb, vel_xyz0);

    gles_fill_ssbo_byte(c, c->ssbo_led, vb, 0);
    gles_fill_ssbo_byte(c, c->ssbo_moves, (size_t)vertex_count * 32u, 0);
    gles_fill_ssbo_byte(c, c->ssbo_flags, (size_t)vertex_count * sizeof(uint32_t), 0);
    gles_fill_ssbo_byte(c, c->ssbo_counts, 8u, 0);
    gles_fill_ssbo_byte(c, c->ssbo_sum, (size_t)vertex_count * 16u, 0);
    gles_fill_ssbo_byte(c, c->ssbo_bound, (size_t)vertex_count * sizeof(uint32_t), 0xFF);
    gles_fill_ssbo_byte(c, c->ssbo_grip_state, 16u, 0);

    gles_release_current(c);
    return 1;
#else
    (void)raw; (void)pos_inv_mass_xyzw; (void)vel_xyz0; (void)vertex_count;
    return 0;
#endif
}

int32_t misarin_gpu_cloth_step(
    void*                    raw,
    const GpuClothParams*    in_params,
    const GpuClothVertexDyn* vertex_dyn,
    const GpuClothPlane*     planes,
    const GpuClothGripItem*  grip_items,
    uint32_t                 grip_count,
    uint32_t                 substeps,
    float*                   out_positions_xyz,
    float*                   out_velocities_xyz,
    uint8_t*                 out_touched
) {
#ifdef __ANDROID__
    if (!raw || !in_params || !vertex_dyn || !planes || !out_positions_xyz || substeps == 0) return 0;
    GlesClothContext* c = (GlesClothContext*)raw;
    if (c->vertex_count == 0 || in_params->vertex_count != c->vertex_count) return 0;
    if (!gles_make_current(c)) return 0;

    GpuClothParams p = *in_params;
    p.substeps = substeps;
    p.grip_count = grip_count;
    if (p.grid_table_size == 0u) p.grid_table_size = GPU_CLOTH_GRID_TABLE_SIZE;
    gles_ensure_contact_buffers(c, p.contact_capacity, p.crossing_capacity);
    p.contact_capacity = c->contact_capacity;
    p.crossing_capacity = c->crossing_capacity;

    c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_dyn);
    c->f.glBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)((size_t)c->vertex_count * sizeof(GpuClothVertexDyn)), vertex_dyn);
    c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_planes);
    c->f.glBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)((size_t)c->vertex_count * sizeof(GpuClothPlane)), planes);
    if (grip_count > 0u && grip_items) {
        size_t gb = (size_t)grip_count * sizeof(GpuClothGripItem);
        c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_grip);
        if (gb > c->grip_buf_bytes) {
            c->f.glBufferData(GL_SHADER_STORAGE_BUFFER, (GLsizeiptr)gb, grip_items, GL_DYNAMIC_DRAW);
            c->grip_buf_bytes = gb;
        } else {
            c->f.glBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)gb, grip_items);
        }
    }

    c->f.glBindBuffer(GL_UNIFORM_BUFFER, c->ubo_params);
    c->f.glBufferSubData(GL_UNIFORM_BUFFER, 0, sizeof(GpuClothParams), &p);
    c->f.glBindBufferBase(GL_UNIFORM_BUFFER, 0, c->ubo_params);

    uint32_t vg = (c->vertex_count + 63u) / 64u;
    uint32_t strided_threads = gles_max_u32(64u, vg * 64u);
    uint32_t sg = strided_threads / 64u;

    {
        const GLuint b_init[4] = { c->ssbo_planes, c->ssbo_flags, c->ssbo_bound, c->ssbo_sum };
        gles_dispatch(c, &c->prog_init_frame, b_init, 4u, vg, 0, 0u, 0u, 0u, 0u);
    }

    int drive_grab = ((p.sim_flags & GPU_CLOTH_FLAG_DRIVE_GRAB) != 0u) && (grip_count > 0u);
    int drive_lift = ((p.sim_flags & GPU_CLOTH_FLAG_DRIVE_LIFT) != 0u);
    int has_drive = drive_grab || drive_lift;
    int follow = ((p.sim_flags & GPU_CLOTH_FLAG_FOLLOW) != 0u);
    int directional = ((p.sim_flags & GPU_CLOTH_FLAG_DIRECTIONAL) != 0u);
    int woven = ((p.sim_flags & GPU_CLOTH_FLAG_WOVEN) != 0u) && (c->weave_count > 0u);
    int grounded = (p.has_floor != 0u);
    uint32_t interval = p.search_interval >= 1.0f ? (uint32_t)p.search_interval : 1u;
    uint32_t rel_cur = p.release_step >= 0.0f ? (uint32_t)p.release_step : 0u;
    uint32_t rel_lim = p.release_steps >= 0.0f ? (uint32_t)p.release_steps : 0u;

    for (uint32_t s0 = 0u; s0 < substeps; ++s0) {
        uint32_t s = s0 + 1u;

        if (drive_grab) {
            const GLuint b[4] = { c->ssbo_pos, c->ssbo_vel, c->ssbo_grip, c->ssbo_grip_state };
            gles_dispatch(c, &c->prog_pull, b, 4u, 1u, 0, 0u, 0u, 0u, 0u);
        } else if (!has_drive && (s0 == 0u || !grounded || !follow)) {
            const GLuint b[2] = { c->ssbo_dyn, c->ssbo_led };
            gles_dispatch(c, &c->prog_follow_anchors, b, 2u, vg, 0, 0u, 0u, 0u, 0u);
        }

        if (p.self_collision_enabled != 0u && (s0 % interval == 0u)) {
            if (has_drive) {
                const GLuint b_fd[4] = { c->ssbo_pos, c->ssbo_vel, c->ssbo_dyn, c->ssbo_led };
                gles_dispatch(c, &c->prog_follow_drag, b_fd, 4u, vg, 0, 0u, 0u, 0u, 0u);

                const GLuint b_tr[3] = { c->ssbo_pos, c->ssbo_edges, c->ssbo_led };
                for (int dir = 0; dir < 2; ++dir) {
                    for (uint32_t gi = 0u; gi < c->edge_group_count; ++gi) {
                        uint32_t idx = (dir == 1) ? (c->edge_group_count - 1u - gi) : gi;
                        GpuClothGroup g = c->edge_groups[idx];
                        if (g.count == 0u) continue;
                        gles_dispatch(c, &c->prog_transport, b_tr, 3u, (g.count + 63u) / 64u, 1, g.start, g.count, s, 0u);
                    }
                }
            }

            {
                const GLuint b[5] = { c->ssbo_pos, c->ssbo_vel, c->ssbo_led, c->ssbo_moves, c->ssbo_searched };
                gles_dispatch(c, &c->prog_predict_moves, b, 5u, vg, 0, 0u, 0u, 0u, 0u);
            }
            {
                const GLuint b[1] = { c->ssbo_counts };
                gles_dispatch(c, &c->prog_clear_counts, b, 1u, 1u, 0, 0u, 0u, 0u, 0u);
            }
            {
                const GLuint b[1] = { c->ssbo_grid };
                gles_dispatch(c, &c->prog_clear_hash, b, 1u, (GPU_CLOTH_GRID_TABLE_SIZE + 63u) / 64u, 1, 0u, GPU_CLOTH_GRID_TABLE_SIZE, s, 0u);
            }
            {
                const GLuint b[3] = { c->ssbo_pos, c->ssbo_grid, c->ssbo_flags };
                gles_dispatch(c, &c->prog_build_hash, b, 3u, vg, 0, 0u, 0u, 0u, 0u);
            }
            {
                const GLuint b[5] = { c->ssbo_pos, c->ssbo_rest_pos, c->ssbo_moves, c->ssbo_grid, c->ssbo_flags };
                gles_dispatch(c, &c->prog_find_crowded, b, 5u, vg, 0, 0u, 0u, 0u, 0u);
            }
            {
                const GLuint b[1] = { c->ssbo_grid };
                gles_dispatch(c, &c->prog_clear_hash, b, 1u, (GPU_CLOTH_GRID_HEADERS + 63u) / 64u, 1, 0u, GPU_CLOTH_GRID_HEADERS, s, 0u);
            }

            if (c->face_count > 0u) {
                {
                    const GLuint b[5] = { c->ssbo_pos, c->ssbo_faces, c->ssbo_flags, c->ssbo_balls, c->ssbo_grid };
                    gles_dispatch(c, &c->prog_grid_faces, b, 5u, (c->face_count + 63u) / 64u, 0, 0u, 0u, 0u, 0u);
                }
                if (c->edge_count > 0u) {
                    const GLuint b[8] = {
                        c->ssbo_pos, c->ssbo_edges, c->ssbo_faces, c->ssbo_balls,
                        c->ssbo_grid, c->ssbo_flags, c->ssbo_counts, c->ssbo_crossings
                    };
                    gles_dispatch(c, &c->prog_find_crossings, b, 8u, (GPU_CLOTH_SEARCH_LANES * c->edge_count + 63u) / 64u, 0, 0u, 0u, 0u, 0u);
                }
                {
                    const GLuint b[8] = {
                        c->ssbo_pos, c->ssbo_faces, c->ssbo_balls, c->ssbo_moves,
                        c->ssbo_grid, c->ssbo_flags, c->ssbo_counts, c->ssbo_contacts
                    };
                    gles_dispatch(c, &c->prog_find_face_contacts, b, 8u, (GPU_CLOTH_SEARCH_LANES * c->vertex_count + 63u) / 64u, 0, 0u, 0u, 0u, 0u);
                }
            }

            {
                const GLuint b[1] = { c->ssbo_grid };
                gles_dispatch(c, &c->prog_clear_hash, b, 1u, (GPU_CLOTH_GRID_HEADERS + 63u) / 64u, 1, 0u, GPU_CLOTH_GRID_HEADERS, s, 0u);
            }

            if (c->edge_count > 0u) {
                {
                    const GLuint b[5] = { c->ssbo_pos, c->ssbo_edges, c->ssbo_flags, c->ssbo_balls, c->ssbo_grid };
                    gles_dispatch(c, &c->prog_grid_edges, b, 5u, (c->edge_count + 63u) / 64u, 0, 0u, 0u, 0u, 0u);
                }
                {
                    const GLuint b[8] = {
                        c->ssbo_pos, c->ssbo_edges, c->ssbo_balls, c->ssbo_moves,
                        c->ssbo_grid, c->ssbo_flags, c->ssbo_counts, c->ssbo_contacts
                    };
                    gles_dispatch(c, &c->prog_find_edge_contacts, b, 8u, (GPU_CLOTH_SEARCH_LANES * c->edge_count + 63u) / 64u, 0, 0u, 0u, 0u, 0u);
                }
            }

            {
                const GLuint b[1] = { c->ssbo_counts };
                gles_dispatch(c, &c->prog_limit_counts, b, 1u, 1u, 0, 0u, 0u, 0u, 0u);
            }
        }

        {
            const GLuint b[4] = { c->ssbo_pos, c->ssbo_prev, c->ssbo_vel, c->ssbo_dyn };
            gles_dispatch(c, &c->prog_integrate, b, 4u, vg, 1, 0u, c->vertex_count, s, 0u);
        }

        if (c->pull_count > 0u && rel_cur < rel_lim) {
            const GLuint b[3] = { c->ssbo_pos, c->ssbo_vel, c->ssbo_pulls };
            gles_dispatch(c, &c->prog_release_buttons, b, 3u, (c->pull_count + 63u) / 64u, 1, 0u, c->pull_count, s, 0u);
            rel_cur += 1u;
        }

        int reverse = directional && ((s0 & 1u) != 0u);
        if (woven) {
            gles_sweep_weave(c, s, 0, 1);
        } else {
            gles_sweep_stretch(c, s, reverse, 0);
        }

        {
            const GLuint b_bend[2] = { c->ssbo_pos, c->ssbo_hinges };
            for (uint32_t gi = 0u; gi < c->hinge_group_count; ++gi) {
                GpuClothGroup g = c->hinge_groups[gi];
                if (g.count == 0u) continue;
                gles_dispatch(c, &c->prog_bend, b_bend, 2u, (g.count + 63u) / 64u, 1, g.start, g.count, s, 0u);
            }
        }

        if (woven) {
            gles_sweep_weave(c, s, 1, 0);
        } else {
            gles_sweep_stretch(c, s, !reverse, 0);
        }

        if (drive_grab || woven) {
            if (drive_grab) gles_hold_fabric(c);
            if (woven) gles_sweep_weave(c, s, 0, 0);
            else gles_sweep_stretch(c, s, 0, 0);

            if (drive_grab) gles_hold_fabric(c);
            if (woven) gles_sweep_weave(c, s, 1, 0);
            else gles_sweep_stretch(c, s, 1, 0);
        }

        if (drive_grab && !woven) {
            gles_hold_fabric(c);
            gles_sweep_stretch(c, s, 0, 1);
        }

        if (c->closure_count > 0u) {
            const GLuint b[2] = { c->ssbo_pos, c->ssbo_closures };
            gles_dispatch(c, &c->prog_buttons, b, 2u, (c->closure_count + 63u) / 64u, 0, 0u, 0u, 0u, 0u);
        }

        {
            const GLuint b[5] = { c->ssbo_pos, c->ssbo_prev, c->ssbo_dyn, c->ssbo_planes, c->ssbo_flags };
            gles_dispatch(c, &c->prog_constrain, b, 5u, vg, 1, 0u, c->vertex_count, s, 0u);
        }

        if (p.self_collision_enabled != 0u) {
            {
                const GLuint b[5] = { c->ssbo_counts, c->ssbo_contacts, c->ssbo_prev, c->ssbo_sep_start, c->ssbo_gap_start };
                gles_dispatch(c, &c->prog_measure_start, b, 5u, sg, 1, 0u, strided_threads, s, 0u);
            }

            uint32_t together_iters = grounded ? (s0 == 0u ? GLES_TOGETHER_FIRST : GLES_TOGETHER_REPEAT) : GLES_SLEEVE_PASSES;
            for (uint32_t k = 0u; follow && k < together_iters; ++k) {
                const GLuint b_ft[6] = { c->ssbo_counts, c->ssbo_contacts, c->ssbo_prev, c->ssbo_sep_start, c->ssbo_led, c->ssbo_sum };
                gles_dispatch(c, &c->prog_follow_together, b_ft, 6u, sg, 1, 0u, strided_threads, s, 0u);

                const GLuint b_at[3] = { c->ssbo_prev, c->ssbo_led, c->ssbo_sum };
                gles_dispatch(c, &c->prog_apply_together, b_at, 3u, vg, 1, 0u, c->vertex_count, s, 0u);
            }

            {
                const GLuint b[6] = { c->ssbo_counts, c->ssbo_contacts, c->ssbo_sep_start, c->ssbo_led, c->ssbo_touching, c->ssbo_bound };
                gles_dispatch(c, &c->prog_bound_moves, b, 6u, sg, 1, 0u, strided_threads, s, 0u);
            }
            {
                const GLuint b[6] = { c->ssbo_counts, c->ssbo_crossings, c->ssbo_edges, c->ssbo_faces, c->ssbo_pos, c->ssbo_sum };
                gles_dispatch(c, &c->prog_untangle, b, 6u, sg, 1, 0u, strided_threads, s, 0u);
            }

            for (uint32_t k = 0u; k < GLES_PUSH_PASSES; ++k) {
                const GLuint b_sc[8] = {
                    c->ssbo_counts, c->ssbo_contacts, c->ssbo_pos, c->ssbo_rest_pos,
                    c->ssbo_led, c->ssbo_gap_start, c->ssbo_touching, c->ssbo_sum
                };
                gles_dispatch(c, &c->prog_self_coll, b_sc, 8u, sg, 1, 0u, strided_threads, s, 0u);

                const GLuint b_ap[7] = {
                    c->ssbo_pos, c->ssbo_prev, c->ssbo_searched, c->ssbo_moves,
                    c->ssbo_led, c->ssbo_bound, c->ssbo_sum
                };
                gles_dispatch(c, &c->prog_apply_pushes, b_ap, 7u, vg, 1, 0u, c->vertex_count, s, 0u);
            }

            if (has_drive) {
                const GLuint b_sd[8] = {
                    c->ssbo_counts, c->ssbo_contacts, c->ssbo_pos, c->ssbo_prev,
                    c->ssbo_dyn, c->ssbo_sep_start, c->ssbo_gap_start, c->ssbo_sum
                };
                gles_dispatch(c, &c->prog_sweep_drag, b_sd, 8u, sg, 1, 0u, strided_threads, s, 0u);

                const GLuint b_ld[4] = { c->ssbo_pos, c->ssbo_prev, c->ssbo_dyn, c->ssbo_sum };
                gles_dispatch(c, &c->prog_limit_drag, b_ld, 4u, vg, 0, 0u, 0u, 0u, 0u);
            }
        }

        {
            const GLuint b[3] = { c->ssbo_pos, c->ssbo_prev, c->ssbo_vel };
            gles_dispatch(c, &c->prog_update_vel, b, 3u, vg, 0, 0u, 0u, 0u, 0u);
        }

        if (p.self_collision_enabled != 0u) {
            const GLuint b_dc[7] = {
                c->ssbo_counts, c->ssbo_contacts, c->ssbo_touching,
                c->ssbo_pos, c->ssbo_vel, c->ssbo_rest_pos, c->ssbo_sum
            };
            gles_dispatch(c, &c->prog_damp_contacts, b_dc, 7u, sg, 1, 0u, strided_threads, s, 0u);

            const GLuint b_ad[5] = { c->ssbo_pos, c->ssbo_vel, c->ssbo_flags, c->ssbo_bound, c->ssbo_sum };
            gles_dispatch(c, &c->prog_apply_damping, b_ad, 5u, vg, 0, 0u, 0u, 0u, 0u);
        }

        if (p.internal_damping > 0.0f) {
            const GLuint b_di[2] = { c->ssbo_vel, c->ssbo_edges };
            for (uint32_t gi = 0u; gi < c->edge_group_count; ++gi) {
                GpuClothGroup g = c->edge_groups[gi];
                if (g.count == 0u) continue;
                gles_dispatch(c, &c->prog_damp_internal, b_di, 2u, (g.count + 63u) / 64u, 1, g.start, g.count, s, 0u);
            }
        }
    }

    c->f.glFinish();
    size_t vb = (size_t)c->vertex_count * 16u;
    c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_pos);
    const float* pos_ptr = (const float*)c->f.glMapBufferRange(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)vb, GL_MAP_READ_BIT);
    if (!pos_ptr) { gles_release_current(c); return 0; }
    for (uint32_t i = 0u; i < c->vertex_count; ++i) {
        out_positions_xyz[i * 3u + 0u] = pos_ptr[i * 4u + 0u];
        out_positions_xyz[i * 3u + 1u] = pos_ptr[i * 4u + 1u];
        out_positions_xyz[i * 3u + 2u] = pos_ptr[i * 4u + 2u];
    }
    c->f.glUnmapBuffer(GL_SHADER_STORAGE_BUFFER);

    if (out_velocities_xyz) {
        c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_vel);
        const float* vel_ptr = (const float*)c->f.glMapBufferRange(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)vb, GL_MAP_READ_BIT);
        if (vel_ptr) {
            for (uint32_t i = 0u; i < c->vertex_count; ++i) {
                out_velocities_xyz[i * 3u + 0u] = vel_ptr[i * 4u + 0u];
                out_velocities_xyz[i * 3u + 1u] = vel_ptr[i * 4u + 1u];
                out_velocities_xyz[i * 3u + 2u] = vel_ptr[i * 4u + 2u];
            }
            c->f.glUnmapBuffer(GL_SHADER_STORAGE_BUFFER);
        }
    }

    if (out_touched) {
        size_t fb = (size_t)c->vertex_count * sizeof(uint32_t);
        c->f.glBindBuffer(GL_SHADER_STORAGE_BUFFER, c->ssbo_flags);
        const uint32_t* flg_ptr = (const uint32_t*)c->f.glMapBufferRange(GL_SHADER_STORAGE_BUFFER, 0, (GLsizeiptr)fb, GL_MAP_READ_BIT);
        if (flg_ptr) {
            for (uint32_t i = 0u; i < c->vertex_count; ++i) {
                out_touched[i] = ((flg_ptr[i] & 6u) != 0u) ? 1u : 0u;
            }
            c->f.glUnmapBuffer(GL_SHADER_STORAGE_BUFFER);
        }
    }

    gles_release_current(c);
    return 1;
#else
    (void)raw; (void)in_params; (void)vertex_dyn; (void)planes;
    (void)grip_items; (void)grip_count; (void)substeps;
    (void)out_positions_xyz; (void)out_velocities_xyz; (void)out_touched;
    return 0;
#endif
}
