// MisaRin2 HandRef M3 Windows Direct3D 11 Compute Shader (cs_5_0) 1:1 Cloth Physics Backend
// Hardware-only D3D11 (never WARP). Links exclusively against d3d11.lib + d3dcompiler.lib.
// - Every embedded HLSL chunk is strictly < 7.5 KB to avoid MSVC C2026.
// - Every compute kernel binds <= 4 UAVs (u0..u3) and <= 10 SRVs (t0..t9), well within
//   D3D11_FEATURE_LEVEL_11_0 cs_5_0 limits (8 UAVs, 128 SRVs).

#include "gpu_cloth_abi.h"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include <string>
#include <vector>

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

#ifdef _WIN32
static constexpr uint32_t kTogetherFirst = 16u;
static constexpr uint32_t kTogetherRepeat = 4u;
static constexpr uint32_t kSleevePasses = 6u;
static constexpr uint32_t kPushPasses = 8u;
#endif

struct alignas(16) DispatchRangeCB {
    uint32_t start;
    uint32_t count;
    uint32_t substep;
    uint32_t flags;
};

static_assert(sizeof(DispatchRangeCB) == 16, "DispatchRangeCB must be 16 bytes");
static_assert(sizeof(GpuClothParams) == 256, "GpuClothParams must be 256 bytes");

#ifdef _WIN32

// Chunk 1: Common constants, cbuffers, structs & motion/grid helpers (< 6.5 KB)
static const char* const kHlslCommon = R"HLSL(
static const uint NO_VERTEX = 0xFFFFFFFFu;
static const uint FREE_BOUND = 0xFFFFFFFFu;
static const uint EDGE_EDGE = 0x80000000u;
static const uint GRID_TABLE = 16384u;
static const uint GRID_HEADERS = 32768u;
static const uint SEARCH_LANES = 4u;

static const uint CROWDED = 1u;
static const uint TANGLED = 2u;
static const uint TOUCHED = 4u;

static const float TAU = 6.283185307179586f;
static const float PI_VAL = 3.141592653589793f;
static const float GRIP_PRESSURE = 3000.0f;
static const float PARALLEL_SIN = 0.05f;
static const float FOLDED_RATIO = 0.85f;
static const float FIXED_POS = 1e8f;
static const float FIXED_SPEED = 1e5f;
static const float SHARE_GAP = 0.9f;
static const float DRIFT_RATIO = 0.2f;
static const float GRAZING_SIN = 0.2f;
static const float SUBSTEP_REF = 0.0016666667f;

cbuffer ClothParamsCB : register(b0) {
    float3 cb_gravity;
    float  cb_h;

    float  cb_drag;
    float  cb_tension;
    float  cb_compression;
    float  cb_bend_scale;

    float  cb_crease;
    float  cb_thickness;
    float  cb_friction;
    float  cb_floor_y;

    float  cb_internal_damping;
    float  cb_self_distance;
    float  cb_recovery;
    float  cb_grip_travel_limit;

    float  cb_stool_z;
    float  cb_stool_radius;
    float  cb_stool_round;
    float  cb_stool_from;

    float  cb_stool_to;
    float  cb_board_x;
    float  cb_board_y;
    float  cb_board_z;

    float  cb_board_round;
    float  cb_shank_length;
    float  cb_density;
    float  cb_release_force;

    uint   cb_vertex_count;
    uint   cb_edge_count;
    uint   cb_hinge_count;
    uint   cb_closure_count;

    uint   cb_edge_group_count;
    uint   cb_hinge_group_count;
    uint   cb_collar_start;
    uint   cb_substeps;

    float  cb_cell_size;
    uint   cb_grid_table_size;
    uint   cb_self_collision_enabled;
    uint   cb_has_floor;

    float  cb_release_step;
    float  cb_release_steps;
    uint   cb_stretch_iters;
    uint   cb_substep_index;

    float3 cb_grip_goal;
    uint   cb_grip_count;

    float  cb_slack;
    float  cb_untangle;
    float  cb_longest_edge;
    float  cb_travel;

    float  cb_search_interval;
    float  cb_vertex_cell;
    float  cb_face_cell;
    float  cb_edge_cell;

    float  cb_placket_gap;
    float  cb_compressed_gap;
    uint   cb_face_count;
    uint   cb_pull_count;

    uint   cb_weave_count;
    uint   cb_contact_capacity;
    uint   cb_crossing_capacity;
    uint   cb_sim_flags;
};

cbuffer DispatchRangeCB : register(b1) {
    uint r_start;
    uint r_count;
    uint r_substep;
    uint r_flags;
};

struct ClothEdge {
    uint v0, v1, opp0, opp1;
    float rest_len, inv_mass0, inv_mass1, stiffness;
};

struct ClothHinge {
    uint e0, e1, w0, w1;
    float compliance_ratio, yield_mult, rest_angle, pad0;
};

struct ClothWeaveElement {
    uint v0, v1, v2;
    float lambda_u;
    float du0, du1, du2;
    float lambda_v;
    float dv0, dv1, dv2;
    float lambda_s;
    float4 alpha;
};

struct ClothClosure {
    uint button_v, eye_v, left_v, right_v;
    uint down_v, up_v;
    float slot_half, slot_radius;
};

struct ClothPlane {
    float3 normal;
    float offset;
    float3 sweep;
    float active;
};

struct ClothVertexDyn {
    float3 anchor;
    float backstop;
    float3 anchor_normal;
    float leash;
    float3 carried;
    float pad0;
    float3 slide;
    float pad1;
    float3 push;
    float pad2;
};

struct ClothGripItem {
    uint vertex_idx;
    float weight;
    uint pad0, pad1;
};

struct ClothMove {
    float4 led;
    float4 own;
};

float3 limited_vec(float3 dv, float lim) {
    return dv * min(1.0f, lim / max(1e-9f, length(dv)));
}

float3 within_sphere(float3 p, float3 center, float radius) {
    float3 away = p - center;
    return center + away * min(1.0f, radius / max(length(away), 1e-12f));
}

float grip_travel_val() {
    return min(0.5f * cb_self_distance, cb_travel / max(cb_search_interval, 1.0f));
}

float3 grip_step_val(float3 center) {
    float3 off = (cb_grip_goal - center) * (1.0f - exp(-100.0f * cb_h));
    return limited_vec(off, min(grip_travel_val(), cb_grip_travel_limit));
}

float3 apply_rest(float3 p, float3 from_p, float3 normal, float depth, float3 drift) {
    float3 out_p = p + normal * depth;
    float3 moved = out_p - from_p - drift;
    float3 sl = moved - normal * dot(moved, normal);
    float dist = length(sl);
    if (dist <= 1e-12f) return out_p;
    return out_p - sl * min(1.0f, cb_friction * depth / dist);
}

float3 on_board(float3 p, float3 prev_p, float top, float3 drift) {
    float r = cb_board_round;
    float3 delta = p - float3(0.0f, top - cb_board_y, cb_stool_z);
    float3 q = abs(delta) - float3(cb_board_x, cb_board_y, cb_board_z) + r;
    float3 outside = max(q, float3(0.0f, 0.0f, 0.0f));
    float d = length(outside);
    float nearest = max(q.x, max(q.y, q.z));
    float depth = cb_thickness + r - d - min(nearest, 0.0f);
    if (depth <= 0.0f) return p;
    float3 n = float3(0.0f, 1.0f, 0.0f);
    if (d > 0.0f) n = outside / d;
    else if (nearest == q.x) n = float3(1.0f, 0.0f, 0.0f);
    else if (nearest == q.z) n = float3(0.0f, 0.0f, 1.0f);
    float3 sgn = float3(
        delta.x >= 0.0f ? 1.0f : -1.0f,
        delta.y >= 0.0f ? 1.0f : -1.0f,
        delta.z >= 0.0f ? 1.0f : -1.0f
    );
    return apply_rest(p, prev_p, n * sgn, depth, drift);
}

float3 board_correction(float3 p, uint substep) {
    if (cb_board_round > 0.0f) {
        float top = lerp(cb_stool_from, cb_stool_to, (float)substep / max(1.0f, (float)cb_substeps));
        if (top > cb_floor_y && abs(p.y - top + cb_board_y) < cb_board_y + cb_thickness) {
            return on_board(p, p, top, float3(0.0f, 0.0f, 0.0f)) - p;
        }
    }
    return float3(0.0f, 0.0f, 0.0f);
}

int3 cell_of(float3 p, float size) {
    return (int3)floor(p / max(size, 1e-4f));
}

uint bucket_of(int3 c) {
    return (((uint)c.x * 92837111u) ^ ((uint)c.y * 689287499u) ^ ((uint)c.z * 283923481u)) & (GRID_TABLE - 1u);
}

int3 neighbor_offset(uint k) {
    return int3((int)(k % 3u) - 1, (int)((k / 3u) % 3u) - 1, (int)(k / 9u) - 1);
}
)HLSL";

// Chunk 2: Contact geometry functions (< 4.5 KB)
static const char* const kHlslGeom = R"HLSL(
struct Gap {
    float3 normal;
    float distance;
    float4 weight;
    bool valid;
};

struct Hit {
    float3 normal;
    float s;
    float3 weight;
    bool valid;
};

Gap face_gap(float3 p, float3 a, float3 b, float3 c, bool inside) {
    Gap out_g = (Gap)0;
    float3 u = b - a;
    float3 v = c - a;
    float3 w = p - a;
    float3 n = cross(u, v);
    float l = length(n);
    if (l < 1e-9f) return out_g;
    out_g.normal = n / l;
    float beta = dot(cross(w, v), out_g.normal) / l;
    float gamma = dot(cross(u, w), out_g.normal) / l;
    out_g.weight = float4(1.0f, beta + gamma - 1.0f, -beta, -gamma);
    out_g.distance = dot(w, out_g.normal);
    out_g.valid = !inside || (beta >= 0.0f && gamma >= 0.0f && beta + gamma <= 1.0f);
    return out_g;
}

Gap edge_gap(float3 a, float3 b, float3 p, float3 q, bool inside) {
    Gap out_g = (Gap)0;
    float3 u = b - a;
    float3 v = q - p;
    float3 r = a - p;
    float uu = dot(u, u);
    float vv = dot(v, v);
    float uv = dot(u, v);
    float3 n = cross(u, v);
    float n2 = dot(n, n);
    if (n2 <= PARALLEL_SIN * PARALLEL_SIN * uu * vv) return out_g;
    float s = (uv * dot(v, r) - vv * dot(u, r)) / n2;
    float t = (uu * dot(v, r) - uv * dot(u, r)) / n2;
    out_g.normal = n / sqrt(n2);
    out_g.distance = dot(r, out_g.normal);
    out_g.weight = float4(1.0f - s, s, t - 1.0f, -t);
    out_g.valid = !inside || (s >= 0.0f && s <= 1.0f && t >= 0.0f && t <= 1.0f);
    return out_g;
}

Gap measure_gap(bool ee, float3 a, float3 b, float3 c, float3 d, bool inside) {
    if (ee) return edge_gap(a, b, c, d, inside);
    return face_gap(a, b, c, d, inside);
}

float segment_distance(float3 a, float3 b, float3 p, float3 q) {
    float3 u = b - a;
    float3 v = q - p;
    float3 r = a - p;
    float uu = dot(u, u);
    float vv = dot(v, v);
    float uv = dot(u, v);
    float ur = dot(u, r);
    float vr = dot(v, r);
    float n2 = uu * vv - uv * uv;
    float s = 0.0f;
    if (n2 > 1e-6f * uu * vv) s = clamp((uv * vr - ur * vv) / n2, 0.0f, 1.0f);
    float t = (vv > 1e-18f) ? ((uv * s + vr) / max(vv, 1e-18f)) : 0.0f;
    if (t < 0.0f || t > 1.0f) {
        t = clamp(t, 0.0f, 1.0f);
        s = (uu > 1e-18f) ? clamp((uv * t - ur) / max(uu, 1e-18f), 0.0f, 1.0f) : 0.0f;
    }
    return length(r + u * s - v * t);
}

float point_segment_distance(float3 p, float3 a, float3 b) {
    float3 u = b - a;
    float uu = dot(u, u);
    float t = (uu > 1e-18f) ? clamp(dot(p - a, u) / max(uu, 1e-18f), 0.0f, 1.0f) : 0.0f;
    return length(p - a - u * t);
}

float triangle_distance(float3 p, float3 a, float3 b, float3 c) {
    Gap g = face_gap(p, a, b, c, true);
    if (g.valid) return abs(g.distance);
    return min(point_segment_distance(p, a, b), min(point_segment_distance(p, b, c), point_segment_distance(p, c, a)));
}

float separation_dist(bool ee, float3 a, float3 b, float3 c, float3 d) {
    if (ee) return segment_distance(a, b, c, d);
    return triangle_distance(a, b, c, d);
}

float spread_dist(bool ee, float3 a, float3 b, float3 c, float3 d) {
    float first = max(distance(a, c), distance(a, d));
    return max(first, ee ? max(distance(b, c), distance(b, d)) : distance(a, b));
}

Hit pierce_tri(float3 a, float3 b, float3 p, float3 q, float3 r) {
    Hit out_h = (Hit)0;
    float3 u = q - p;
    float3 v = r - p;
    float3 n = cross(u, v);
    float l = length(n);
    if (l < 1e-9f) return out_h;
    out_h.normal = n / l;
    float da = dot(out_h.normal, a - p);
    float db = dot(out_h.normal, b - p);
    if (da * db >= 0.0f) return out_h;
    out_h.s = da / (da - db);
    float3 w = lerp(a, b, out_h.s) - p;
    float kq = dot(cross(w, v), out_h.normal) / l;
    float kr = dot(cross(u, w), out_h.normal) / l;
    out_h.weight = float3(1.0f - kq - kr, kq, kr);
    out_h.valid = (kq >= 0.0f && kr >= 0.0f && kq + kr <= 1.0f);
    return out_h;
}

bool near_ball(float4 own, float4 ball, float reach, int3 cell, float size) {
    float3 d = own.xyz - ball.xyz;
    float far = own.w + ball.w + reach;
    int3 bc = cell_of(ball.xyz, size);
    return dot(d, d) <= far * far && bc.x == cell.x && bc.y == cell.y && bc.z == cell.z;
}
)HLSL";

// Chunk 3A: Frame init (< 1 KB)
static const char* const kHlslMotionA = R"HLSL(
RWStructuredBuffer<uint> u_m0_flags : register(u0);
RWStructuredBuffer<uint> u_m0_bound : register(u1);
RWStructuredBuffer<int>  u_m0_sum   : register(u2);
StructuredBuffer<ClothPlane> t_m0_planes : register(t0);

[numthreads(64, 1, 1)]
void cs_init_frame(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    u_m0_flags[i] = (t_m0_planes[i].active > 0.5f) ? TOUCHED : 0u;
    u_m0_bound[i] = FREE_BOUND;
    u_m0_sum[i * 4u + 0u] = 0;
    u_m0_sum[i * 4u + 1u] = 0;
    u_m0_sum[i * 4u + 2u] = 0;
    u_m0_sum[i * 4u + 3u] = 0;
}
)HLSL";

// Chunk 3B: Pull, hold, integrate, update_velocity (< 3.5 KB)
static const char* const kHlslMotionB = R"HLSL(
RWStructuredBuffer<float4> u_pos        : register(u0);
RWStructuredBuffer<float4> u_prev       : register(u1);
RWStructuredBuffer<float4> u_vel        : register(u2);
RWStructuredBuffer<float4> u_grip_state : register(u3);
StructuredBuffer<ClothVertexDyn> t_dyn  : register(t0);
StructuredBuffer<ClothGripItem>  t_grip : register(t1);

[numthreads(1, 1, 1)]
void cs_pull_fabric(uint3 tid : SV_DispatchThreadID) {
    if (tid.x != 0u || cb_grip_count == 0u) return;
    float3 center = float3(0.0f, 0.0f, 0.0f);
    float3 motion = float3(0.0f, 0.0f, 0.0f);
    for (uint i = 0u; i < cb_grip_count; ++i) {
        uint v = t_grip[i].vertex_idx;
        float w = t_grip[i].weight;
        if (v < cb_vertex_count) {
            center += u_pos[v].xyz * w;
            motion += u_vel[v].xyz * w;
        }
    }
    float3 delta = grip_step_val(center);
    float lim = GRIP_PRESSURE * cb_friction * cb_h / max(cb_density, 1e-4f);
    float3 dv = limited_vec(delta / max(cb_h, 1e-6f) - motion, lim);
    u_grip_state[0] = float4(dv, lim);
    for (uint i = 0u; i < cb_grip_count; ++i) {
        uint v = t_grip[i].vertex_idx;
        float w = t_grip[i].weight;
        if (v < cb_vertex_count && u_pos[v].w > 0.0f && w > 0.0f) {
            u_vel[v] = float4(u_vel[v].xyz + dv, 0.0f);
        }
    }
}

[numthreads(1, 1, 1)]
void cs_hold_fabric(uint3 tid : SV_DispatchThreadID) {
    if (tid.x != 0u || cb_grip_count == 0u) return;
    float3 start_p = float3(0.0f, 0.0f, 0.0f);
    float3 now_p = float3(0.0f, 0.0f, 0.0f);
    for (uint i = 0u; i < cb_grip_count; ++i) {
        uint v = t_grip[i].vertex_idx;
        float w = t_grip[i].weight;
        if (v < cb_vertex_count) {
            start_p += u_prev[v].xyz * w;
            now_p += u_pos[v].xyz * w;
        }
    }
    float4 applied = u_grip_state[0];
    float3 dv = (start_p + grip_step_val(start_p) - now_p) / max(cb_h, 1e-6f);
    float3 total = limited_vec(applied.xyz + dv, applied.w);
    float3 corr = (total - applied.xyz) * cb_h;
    u_grip_state[0] = float4(total, applied.w);
    for (uint i = 0u; i < cb_grip_count; ++i) {
        uint v = t_grip[i].vertex_idx;
        float w = t_grip[i].weight;
        if (v < cb_vertex_count && u_pos[v].w > 0.0f && w > 0.0f) {
            u_pos[v] = float4(u_pos[v].xyz + corr, u_pos[v].w);
        }
    }
}

[numthreads(64, 1, 1)]
void cs_integrate(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    float4 at = u_pos[i];
    u_prev[i] = at;
    if (at.w <= 0.0f) {
        float left = (float)(cb_substeps - r_substep);
        u_pos[i] = float4(t_dyn[i].anchor - t_dyn[i].carried * left, 0.0f);
        return;
    }
    float3 v = (u_vel[i].xyz + (cb_gravity + t_dyn[i].push) * cb_h) * cb_drag;
    u_vel[i] = float4(v, 0.0f);
    u_pos[i] = float4(at.xyz + v * cb_h, at.w);
}

[numthreads(64, 1, 1)]
void cs_update_velocity(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    u_vel[i] = float4((u_pos[i].xyz - u_prev[i].xyz) / max(cb_h, 1e-6f), 0.0f);
}
)HLSL";

// Chunk 3C: Follow anchors/drag, transport, predict_moves (< 2.5 KB)
static const char* const kHlslMotionC = R"HLSL(
RWStructuredBuffer<float4>    u_led      : register(u0);
RWStructuredBuffer<ClothMove> u_moves    : register(u1);
RWStructuredBuffer<float4>    u_searched : register(u2);
StructuredBuffer<float4>         t_pos   : register(t0);
StructuredBuffer<float4>         t_vel   : register(t1);
StructuredBuffer<ClothVertexDyn> t_dyn   : register(t2);
StructuredBuffer<ClothEdge>      t_edges : register(t3);

[numthreads(64, 1, 1)]
void cs_follow_anchors(uint3 tid : SV_DispatchThreadID) {
    if (tid.x < cb_vertex_count) {
        u_led[tid.x] = float4(t_dyn[tid.x].carried, 0.0f);
    }
}

[numthreads(64, 1, 1)]
void cs_follow_drag(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    float3 base = t_dyn[i].carried;
    float3 disp = within_sphere(t_vel[i].xyz * cb_h, base, grip_travel_val());
    u_led[i] = float4((t_pos[i].w > 0.0f) ? disp : base, 0.0f);
}

[numthreads(64, 1, 1)]
void cs_transport(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= r_count) return;
    ClothEdge e = t_edges[r_start + tid.x];
    float wsum = e.inv_mass0 + e.inv_mass1;
    if (wsum <= 1e-12f) return;
    float3 edge_v = t_pos[e.v0].xyz - t_pos[e.v1].xyz;
    float3 next_v = edge_v + u_led[e.v0].xyz - u_led[e.v1].xyz;
    float l = length(next_v);
    float extra = l - max(length(edge_v), e.rest_len);
    if (extra <= 0.0f || l <= 1e-12f) return;
    float3 corr = next_v * (extra / (l * wsum));
    if (e.inv_mass0 > 0.0f) u_led[e.v0] = float4(u_led[e.v0].xyz - corr * e.inv_mass0, u_led[e.v0].w);
    if (e.inv_mass1 > 0.0f) u_led[e.v1] = float4(u_led[e.v1].xyz + corr * e.inv_mass1, u_led[e.v1].w);
}

[numthreads(64, 1, 1)]
void cs_predict_moves(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    float3 together = u_led[i].xyz * cb_search_interval;
    float3 own = t_vel[i].xyz * cb_h * cb_search_interval - together;
    float sc = min(1.0f, cb_travel / max(length(own), 1e-12f));
    ClothMove mv;
    mv.led = float4(together, 0.0f);
    mv.own = float4(own * sc, 0.0f);
    u_moves[i] = mv;
    u_searched[i] = t_pos[i];
}
)HLSL";

// Chunk 3D: Constrain (< 3.5 KB)
static const char* const kHlslConstrain = R"HLSL(
RWStructuredBuffer<float4> u_pos   : register(u0);
RWStructuredBuffer<uint>   u_flags : register(u1);
StructuredBuffer<float4>         t_prev   : register(t0);
StructuredBuffer<ClothVertexDyn> t_dyn    : register(t1);
StructuredBuffer<ClothPlane>     t_planes : register(t2);

[numthreads(64, 1, 1)]
void cs_constrain(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    float4 at = u_pos[i];
    if (at.w <= 0.0f) return;
    float left = (float)(cb_substeps - r_substep);
    float3 anchor = t_dyn[i].anchor;
    if (cb_has_floor != 0u) anchor -= t_dyn[i].carried * left;
    float3 p = at.xyz;
    float3 away = p - anchor;
    float far = length(away);
    if (t_dyn[i].leash > 0.0f && far > t_dyn[i].leash) {
        p = anchor + away * (t_dyn[i].leash / far);
    }
    if (t_dyn[i].backstop < 10.0f) {
        float along = dot(p - anchor, t_dyn[i].anchor_normal);
        if (along < -t_dyn[i].backstop) {
            p += t_dyn[i].anchor_normal * (-t_dyn[i].backstop - along);
        }
    }
    float sd = dot(p - anchor, t_dyn[i].slide);
    if (sd < 0.0f) p += t_dyn[i].slide * (-sd);
    float t = (float)r_substep / max(1.0f, (float)cb_substeps);
    float top = lerp(cb_stool_from, cb_stool_to, t);
    bool hit = false;
    if (top > cb_floor_y) {
        float3 drift = float3(0.0f, (cb_stool_to - cb_stool_from) / max(1.0f, (float)cb_substeps), 0.0f);
        bool hb = cb_board_round > 0.0f;
        if (hb) {
            float3 np = on_board(p, t_prev[i].xyz, top, drift);
            if (np.x != p.x || np.y != p.y || np.z != p.z) hit = true;
            p = np;
        }
        float ctop = hb ? (top - 2.0f * cb_board_y) : top;
        float r = hb ? 0.0f : cb_stool_round;
        float2 axis = float2(p.x, p.z - cb_stool_z);
        float d = length(axis);
        float2 out2 = axis / max(d, 1e-9f);
        float2 q = float2(d - cb_stool_radius + r, p.y - ctop + r);
        float corner = length(max(q, float2(0.0f, 0.0f)));
        float depth = cb_thickness - (corner + min(max(q.x, q.y), 0.0f) - r);
        if (depth > 0.0f) {
            float2 n2 = (q.x > q.y) ? float2(1.0f, 0.0f) : float2(0.0f, 1.0f);
            if (corner > 0.0f) n2 = max(q, float2(0.0f, 0.0f)) / corner;
            p = apply_rest(p, t_prev[i].xyz, float3(out2.x * n2.x, n2.y, out2.y * n2.x), depth, drift);
            hit = true;
        }
    }
    if (cb_has_floor != 0u) {
        float sunk = cb_floor_y + cb_thickness - p.y;
        if (sunk > 0.0f) {
            p = apply_rest(p, t_prev[i].xyz, float3(0.0f, 1.0f, 0.0f), sunk, float3(0.0f, 0.0f, 0.0f));
            hit = true;
        }
    }
    ClothPlane pl = t_planes[i];
    if (pl.active > 0.5f) {
        float depth = cb_thickness - (dot(pl.normal, p) + pl.offset + (1.0f - t) * dot(pl.normal, pl.sweep));
        if (depth > 0.0f) {
            p = apply_rest(p, t_prev[i].xyz, pl.normal, depth, pl.sweep / max(1.0f, (float)cb_substeps));
            hit = true;
        }
    }
    if (hit) InterlockedOr(u_flags[i], TOUCHED);
    u_pos[i] = float4(p, at.w);
}
)HLSL";

// Chunk 4: Membrane (solveWeave, solveStretch), solveBend, solveButtons, releaseButtons, dampInternal (< 7.2 KB)
static const char* const kHlslConstraints = R"HLSL(
RWStructuredBuffer<float4>            u_pos   : register(u0);
RWStructuredBuffer<ClothWeaveElement> u_weave : register(u1);
RWStructuredBuffer<float4>            u_vel   : register(u2);
StructuredBuffer<ClothEdge>    t_edges    : register(t0);
StructuredBuffer<ClothHinge>   t_hinges   : register(t1);
StructuredBuffer<ClothClosure> t_closures : register(t2);
StructuredBuffer<uint4>        t_pulls    : register(t3);
StructuredBuffer<float4>       t_vel_ro   : register(t4);

[numthreads(64, 1, 1)]
void cs_release_buttons(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= cb_pull_count) return;
    uint4 pair = t_pulls[tid.x];
    float4 eye = u_pos[pair.x];
    float4 btn = u_pos[pair.y];
    float3 axis = (eye.xyz - u_pos[pair.z].xyz) - (btn.xyz - u_pos[pair.w].xyz);
    float phase = (cb_release_step + (float)r_substep - 0.5f) / max(cb_release_steps, 1.0f);
    float3 dir = axis / max(length(axis), 1e-9f);
    float speed = dot(t_vel_ro[pair.x].xyz - t_vel_ro[pair.y].xyz, dir);
    float3 force = dir * cb_release_force * sin(PI_VAL * phase) * clamp(1.0f - speed / 0.65f, 0.0f, 1.0f);
    float3 disp = force * cb_h * cb_h;
    if (eye.w > 0.0f) u_pos[pair.x] = float4(eye.xyz + disp * eye.w, eye.w);
    if (btn.w > 0.0f) u_pos[pair.y] = float4(btn.xyz - disp * btn.w, btn.w);
}

[numthreads(64, 1, 1)]
void cs_solve_weave(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= r_count) return;
    uint k = r_start + tid.x;
    ClothWeaveElement e = u_weave[k];
    float3 prev = (r_flags != 0u) ? float3(0.0f, 0.0f, 0.0f) : float3(e.lambda_u, e.lambda_v, e.lambda_s);
    float4 a = u_pos[e.v0];
    float4 b = u_pos[e.v1];
    float4 c = u_pos[e.v2];
    float3 w = float3(a.w, b.w, c.w);
    float3 edu = float3(e.du0, e.du1, e.du2);
    float3 edv = float3(e.dv0, e.dv1, e.dv2);
    float3 u = (b.xyz - a.xyz) * edu.y + (c.xyz - a.xyz) * edu.z;
    float3 v = (b.xyz - a.xyz) * edv.y + (c.xyz - a.xyz) * edv.z;
    float2 l = max(float2(length(u), length(v)), float2(1e-7f, 1e-7f));
    float s = dot(u, v);

    float uu = dot(edu * w, edu);
    float vv = dot(edv * w, edv);
    float uv = dot(edu * w, edv);
    float uv_entry = uv * s / (l.x * l.y);
    float us = uu * s / l.x + uv * l.x;
    float vs = vv * s / l.y + uv * l.y;
    float ss = uu * l.y * l.y + vv * l.x * l.x + 2.0f * uv * s;

    float h_ratio = SUBSTEP_REF / max(cb_h, 1e-6f);
    float4 alpha = e.alpha * (h_ratio * h_ratio);
    float3 gp = float3(
        uu * prev.x + uv_entry * prev.y + us * prev.z,
        uv_entry * prev.x + vv * prev.y + vs * prev.z,
        us * prev.x + vs * prev.y + ss * prev.z
    );
    float3 rhs = float3(1.0f - l.x, 1.0f - l.y, -s) + gp;
    float2 coupling = float2(us, vs);
    float z = ss + alpha.z;
    if (z <= 1e-12f) return;
    float2 diag = float2(uu, vv) - coupling * coupling / z;
    float off = uv_entry - us * vs / z;
    float2 f = rhs.xy - coupling * (rhs.z / z);
    float2 trial_a = float2(f.x < 0.0f ? alpha.x : alpha.w, f.y < 0.0f ? alpha.y : alpha.w);
    float2 trial = f / max(diag + trial_a, float2(1e-12f, 1e-12f));
    float2 rem = f - off * trial.yx;
    float2 d = diag + float2(rem.x < 0.0f ? alpha.x : alpha.w, rem.y < 0.0f ? alpha.y : alpha.w);
    float det2 = d.x * d.y - off * off;
    if (abs(det2) <= 1e-20f) return;
    float2 yarn = (f * d.yx - off * f.yx) / det2;
    float3 total = float3(yarn, (rhs.z - dot(coupling, yarn)) / z);
    u_weave[k].lambda_u = total.x;
    u_weave[k].lambda_v = total.y;
    u_weave[k].lambda_s = total.z;
    float3 dlam = total - prev;
    float3 du_v = u * (dlam.x / l.x) + v * dlam.z;
    float3 dv_v = v * (dlam.y / l.y) + u * dlam.z;
    if (a.w > 0.0f) u_pos[e.v0] = float4(a.xyz + (du_v * edu.x + dv_v * edv.x) * a.w, a.w);
    if (b.w > 0.0f) u_pos[e.v1] = float4(b.xyz + (du_v * edu.y + dv_v * edv.y) * b.w, b.w);
    if (c.w > 0.0f) u_pos[e.v2] = float4(c.xyz + (du_v * edu.z + dv_v * edv.z) * c.w, c.w);
}

[numthreads(64, 1, 1)]
void cs_solve_stretch(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= r_count) return;
    ClothEdge e = t_edges[r_start + tid.x];
    float4 p0 = u_pos[e.v0];
    float4 p1 = u_pos[e.v1];
    float3 d = p0.xyz - p1.xyz;
    float l = length(d);
    bool limit_only = (r_flags != 0u);
    float rest_len = limit_only ? (e.rest_len + 2.0f * cb_grip_travel_limit) : e.rest_len;
    if (l < 1e-9f || (limit_only && l <= rest_len)) return;
    float comp = (l > e.rest_len) ? cb_tension : max(cb_compression / max(e.stiffness, 1e-4f), cb_tension);
    float denom = l * (e.inv_mass0 + e.inv_mass1 + comp);
    if (denom <= 1e-12f) return;
    float3 s = d * ((rest_len - l) / denom);
    if (e.inv_mass0 > 0.0f) u_pos[e.v0] = float4(p0.xyz + s * e.inv_mass0, p0.w);
    if (e.inv_mass1 > 0.0f) u_pos[e.v1] = float4(p1.xyz - s * e.inv_mass1, p1.w);
}

[numthreads(64, 1, 1)]
void cs_solve_bend(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= r_count) return;
    ClothHinge hg = t_hinges[r_start + tid.x];
    float4 a = u_pos[hg.e0];
    float4 b = u_pos[hg.e1];
    float4 p = u_pos[hg.w0];
    float4 r = u_pos[hg.w1];
    float3 e = b.xyz - a.xyz;
    float l = length(e);
    float3 n0 = cross(p.xyz - a.xyz, p.xyz - b.xyz);
    float3 n1 = cross(r.xyz - b.xyz, r.xyz - a.xyz);
    float l0 = length(n0);
    float l1 = length(n1);
    if (l0 < 1e-12f || l1 < 1e-12f || l < 1e-9f) return;
    float3 u0 = n0 / l0;
    float3 u1 = n1 / l1;
    float3 axis = e / l;
    float turned = atan2(dot(cross(u1, u0), axis), clamp(dot(u0, u1), -1.0f, 1.0f)) - hg.rest_angle;
    bool cf = (abs(hg.rest_angle) > TAU * 0.25f) &&
              (hg.e0 < cb_collar_start) && (hg.e1 < cb_collar_start) &&
              (hg.w0 < cb_collar_start) && (hg.w1 < cb_collar_start);
    float angle = cf ? turned : (turned - TAU * round(turned / TAU));
    float3 g2 = u0 * (l / l0);
    float3 g3 = u1 * (l / l1);
    float3 g0 = u0 * (dot(p.xyz - b.xyz, axis) / l0) + u1 * (dot(r.xyz - b.xyz, axis) / l1);
    float3 g1 = u0 * (-dot(p.xyz - a.xyz, axis) / l0) + u1 * (-dot(r.xyz - a.xyz, axis) / l1);
    float y = max(1.0f, abs(angle) / max(cb_crease * hg.yield_mult, 1e-5f));
    float denom = a.w * dot(g0, g0) + b.w * dot(g1, g1) + p.w * dot(g2, g2) + r.w * dot(g3, g3) +
                  hg.compliance_ratio * cb_bend_scale * y * y;
    if (denom <= 1e-12f) return;
    float s = -angle / denom;
    if (a.w > 0.0f) u_pos[hg.e0] = float4(a.xyz + g0 * (a.w * s), a.w);
    if (b.w > 0.0f) u_pos[hg.e1] = float4(b.xyz + g1 * (b.w * s), b.w);
    if (p.w > 0.0f) u_pos[hg.w0] = float4(p.xyz + g2 * (p.w * s), p.w);
    if (r.w > 0.0f) u_pos[hg.w1] = float4(r.xyz + g3 * (r.w * s), r.w);
}

[numthreads(64, 1, 1)]
void cs_solve_buttons(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= cb_closure_count) return;
    ClothClosure f = t_closures[tid.x];
    float4 button = u_pos[f.button_v];
    float4 eye = u_pos[f.eye_v];
    float3 along_v = u_pos[f.up_v].xyz - u_pos[f.down_v].xyz;
    float al = length(along_v);
    if (al < 1e-9f) return;
    float3 along = along_v / al;
    float3 norm_v = cross(u_pos[f.right_v].xyz - u_pos[f.left_v].xyz, along);
    float nl = length(norm_v);
    if (nl < 1e-9f) return;
    float3 normal = norm_v / nl;
    float3 delta = button.xyz - eye.xyz;
    float height = dot(delta, normal);
    float oa = clamp(dot(delta, along), -f.slot_half, f.slot_half);
    float3 rad = delta - height * normal - oa * along;
    float3 pull = rad * max(0.0f, 1.0f - f.slot_radius / max(length(rad), 1e-9f)) +
                  normal * min(0.0f, height + cb_shank_length);
    float denom = button.w + eye.w + cb_tension;
    if (denom <= 1e-12f) return;
    float3 corr = pull / denom;
    if (button.w > 0.0f) u_pos[f.button_v] = float4(button.xyz - corr * button.w, button.w);
    if (eye.w > 0.0f) u_pos[f.eye_v] = float4(eye.xyz + corr * eye.w, eye.w);
}

[numthreads(64, 1, 1)]
void cs_damp_internal(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= r_count) return;
    ClothEdge e = t_edges[r_start + tid.x];
    float wsum = e.inv_mass0 + e.inv_mass1;
    if (wsum <= 1e-12f) return;
    float3 v0 = u_vel[e.v0].xyz;
    float3 v1 = u_vel[e.v1].xyz;
    float3 s = (v0 - v1) * (cb_internal_damping / wsum);
    if (e.inv_mass0 > 0.0f) u_vel[e.v0] = float4(v0 - s * e.inv_mass0, 0.0f);
    if (e.inv_mass1 > 0.0f) u_vel[e.v1] = float4(v1 + s * e.inv_mass1, 0.0f);
}
)HLSL";

// Chunk 5A: Spatial-hash enrollment & find_crowded (< 4.5 KB)
static const char* const kHlslFindA = R"HLSL(
RWStructuredBuffer<uint>   u_grid   : register(u0);
RWStructuredBuffer<uint>   u_flags  : register(u1);
RWStructuredBuffer<float4> u_balls  : register(u2);
RWStructuredBuffer<uint>   u_counts : register(u3);
StructuredBuffer<float4>    t_pos      : register(t0);
StructuredBuffer<float4>    t_rest_pos : register(t1);
StructuredBuffer<ClothMove> t_moves    : register(t2);
StructuredBuffer<uint4>     t_faces    : register(t3);
StructuredBuffer<ClothEdge> t_edges    : register(t4);

void enroll_item(uint item, int3 cell, float radius) {
    uint bucket = bucket_of(cell);
    uint prev_h = 0u;
    InterlockedExchange(u_grid[bucket], item + 1u, prev_h);
    u_grid[GRID_HEADERS + item] = prev_h;
    if (radius > 0.0f) {
        InterlockedMax(u_grid[GRID_TABLE + bucket], asuint(radius));
    }
}

float apart_move_ro(uint a, uint b) {
    float3 p = t_moves[a].own.xyz;
    float3 q = t_moves[b].own.xyz;
    return distance(t_moves[a].led.xyz, t_moves[b].led.xyz) + max(distance(p, q), max(length(p), length(q)));
}

[numthreads(1, 1, 1)]
void cs_clear_counts(uint3 tid : SV_DispatchThreadID) {
    if (tid.x == 0u) {
        u_counts[0] = 0u;
        u_counts[1] = 0u;
    }
}

[numthreads(1, 1, 1)]
void cs_limit_counts(uint3 tid : SV_DispatchThreadID) {
    if (tid.x == 0u) {
        u_counts[0] = min(u_counts[0], cb_contact_capacity);
        u_counts[1] = min(u_counts[1], cb_crossing_capacity);
    }
}

[numthreads(64, 1, 1)]
void cs_clear_hash(uint3 tid : SV_DispatchThreadID) {
    if (tid.x < r_count) u_grid[tid.x] = 0u;
}

[numthreads(64, 1, 1)]
void cs_build_hash(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    InterlockedAnd(u_flags[i], TOUCHED);
    enroll_item(i, cell_of(t_pos[i].xyz, cb_vertex_cell), 0.0f);
}

[numthreads(64, 1, 1)]
void cs_find_crowded(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    if (t_rest_pos[i].w <= 0.0f || i >= cb_collar_start) {
        InterlockedOr(u_flags[i], CROWDED);
        return;
    }
    float3 p = t_pos[i].xyz;
    int3 home = cell_of(p, cb_vertex_cell);
    float half_e2 = cb_longest_edge * cb_longest_edge * 0.5f;
    for (uint k = 0u; k < 27u; ++k) {
        int3 cell = home + neighbor_offset(k);
        for (uint n = u_grid[bucket_of(cell)]; n != 0u; n = u_grid[GRID_HEADERS + n - 1u]) {
            uint j = n - 1u;
            float3 d = p - t_pos[j].xyz;
            float d2 = dot(d, d);
            float3 r = (t_rest_pos[i].xyz - t_rest_pos[j].xyz) * max(t_rest_pos[i].w, t_rest_pos[j].w);
            if (j < cb_collar_start && d2 >= FOLDED_RATIO * FOLDED_RATIO * dot(r, r)) continue;
            float reach = cb_self_distance + cb_slack + apart_move_ro(i, j);
            if (d2 <= reach * reach + half_e2) {
                InterlockedOr(u_flags[i], CROWDED);
                return;
            }
        }
    }
}

[numthreads(64, 1, 1)]
void cs_grid_faces(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= cb_face_count) return;
    uint3 f = t_faces[tid.x].xyz;
    if (((u_flags[f.x] | u_flags[f.y] | u_flags[f.z]) & CROWDED) != 0u) {
        float3 a = t_pos[f.x].xyz;
        float3 b = t_pos[f.y].xyz;
        float3 c = t_pos[f.z].xyz;
        float3 center = (a + b + c) / 3.0f;
        float rad = max(distance(a, center), max(distance(b, center), distance(c, center)));
        u_balls[tid.x] = float4(center, rad);
        enroll_item(tid.x, cell_of(center, cb_face_cell), rad);
    }
}

[numthreads(64, 1, 1)]
void cs_grid_edges(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= cb_edge_count) return;
    ClothEdge e = t_edges[tid.x];
    if (((u_flags[e.v0] | u_flags[e.v1]) & CROWDED) != 0u) {
        float3 a = t_pos[e.v0].xyz;
        float3 b = t_pos[e.v1].xyz;
        float4 ball = float4((a + b) * 0.5f, distance(a, b) * 0.5f);
        u_balls[tid.x] = ball;
        enroll_item(tid.x, cell_of(ball.xyz, cb_edge_cell), ball.w);
    }
}
)HLSL";

// Chunk 5B: Crossings, face contacts, edge contacts (< 5.2 KB)
static const char* const kHlslFindB = R"HLSL(
RWStructuredBuffer<uint>  u_counts    : register(u0);
RWStructuredBuffer<uint4> u_contacts  : register(u1);
RWStructuredBuffer<uint2> u_crossings : register(u2);
RWStructuredBuffer<uint>  u_flags     : register(u3);
StructuredBuffer<float4>    t_pos   : register(t0);
StructuredBuffer<uint4>     t_faces : register(t1);
StructuredBuffer<ClothEdge> t_edges : register(t2);
StructuredBuffer<float4>    t_balls : register(t3);
StructuredBuffer<uint>      t_grid  : register(t4);
StructuredBuffer<ClothMove> t_moves : register(t5);

bool in_reach_ro(float3 center, int3 cell, float size, float radius) {
    float3 d = max(abs(center - ((float3)cell + 0.5f) * size) - 0.5f * size, float3(0.0f, 0.0f, 0.0f));
    float reach = radius + asfloat(t_grid[GRID_TABLE + bucket_of(cell)]);
    return dot(d, d) <= reach * reach;
}

float apart_move_b(uint a, uint b) {
    float3 p = t_moves[a].own.xyz;
    float3 q = t_moves[b].own.xyz;
    return distance(t_moves[a].led.xyz, t_moves[b].led.xyz) + max(distance(p, q), max(length(p), length(q)));
}

[numthreads(64, 1, 1)]
void cs_find_crossings(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x / SEARCH_LANES;
    if (i >= cb_edge_count) return;
    ClothEdge e = t_edges[i];
    if (((u_flags[e.v0] | u_flags[e.v1]) & CROWDED) == 0u) return;
    float3 pa = t_pos[e.v0].xyz;
    float3 pb = t_pos[e.v1].xyz;
    float4 own = float4((pa + pb) * 0.5f, distance(pa, pb) * 0.5f);
    int3 home = cell_of(own.xyz, cb_face_cell);
    for (uint k = tid.x % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
        int3 cell = home + neighbor_offset(k);
        if (!in_reach_ro(own.xyz, cell, cb_face_cell, own.w)) continue;
        for (uint n = t_grid[bucket_of(cell)]; n != 0u; n = t_grid[GRID_HEADERS + n - 1u]) {
            uint item = n - 1u;
            if (!near_ball(own, t_balls[item], 0.0f, cell, cb_face_cell)) continue;
            uint3 f = t_faces[item].xyz;
            if (f.x == e.v0 || f.y == e.v0 || f.z == e.v0 ||
                f.x == e.v1 || f.y == e.v1 || f.z == e.v1 ||
                !pierce_tri(pa, pb, t_pos[f.x].xyz, t_pos[f.y].xyz, t_pos[f.z].xyz).valid) {
                continue;
            }
            uint at = 0u;
            InterlockedAdd(u_counts[1], 1u, at);
            if (at < cb_crossing_capacity) u_crossings[at] = uint2(i, item);
            InterlockedOr(u_flags[f.x], TANGLED);
            InterlockedOr(u_flags[f.y], TANGLED);
            InterlockedOr(u_flags[f.z], TANGLED);
            InterlockedOr(u_flags[e.v0], TANGLED);
            InterlockedOr(u_flags[e.v1], TANGLED);
        }
    }
}

[numthreads(64, 1, 1)]
void cs_find_face_contacts(uint3 tid : SV_DispatchThreadID) {
    uint p = tid.x / SEARCH_LANES;
    if (p >= cb_vertex_count || (u_flags[p] & CROWDED) == 0u) return;
    float4 own = float4(t_pos[p].xyz, 0.0f);
    float widest = cb_self_distance + cb_slack + 2.0f * cb_travel;
    int3 home = cell_of(own.xyz, cb_face_cell);
    for (uint k = tid.x % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
        int3 cell = home + neighbor_offset(k);
        if (!in_reach_ro(own.xyz, cell, cb_face_cell, widest)) continue;
        for (uint n = t_grid[bucket_of(cell)]; n != 0u; n = t_grid[GRID_HEADERS + n - 1u]) {
            uint item = n - 1u;
            if (!near_ball(own, t_balls[item], widest, cell, cb_face_cell)) continue;
            uint3 f = t_faces[item].xyz;
            if (f.x == p || f.y == p || f.z == p) continue;
            float reach = cb_self_distance + cb_slack +
                          max(apart_move_b(p, f.x), max(apart_move_b(p, f.y), apart_move_b(p, f.z)));
            if (triangle_distance(own.xyz, t_pos[f.x].xyz, t_pos[f.y].xyz, t_pos[f.z].xyz) <= reach) {
                if (((u_flags[p] & u_flags[f.x] & u_flags[f.y] & u_flags[f.z]) & TANGLED) == 0u) {
                    uint at = 0u;
                    InterlockedAdd(u_counts[0], 1u, at);
                    if (at < cb_contact_capacity) u_contacts[at] = uint4(p, f);
                }
            }
        }
    }
}

[numthreads(64, 1, 1)]
void cs_find_edge_contacts(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x / SEARCH_LANES;
    if (i >= cb_edge_count) return;
    ClothEdge e = t_edges[i];
    if (((u_flags[e.v0] | u_flags[e.v1]) & CROWDED) == 0u) return;
    float4 own = t_balls[i];
    float widest = cb_self_distance + cb_slack + 2.0f * cb_travel;
    int3 home = cell_of(own.xyz, cb_edge_cell);
    for (uint k = tid.x % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
        int3 cell = home + neighbor_offset(k);
        if (!in_reach_ro(own.xyz, cell, cb_edge_cell, own.w + widest)) continue;
        for (uint n = t_grid[bucket_of(cell)]; n != 0u; n = t_grid[GRID_HEADERS + n - 1u]) {
            uint item = n - 1u;
            if (item <= i || !near_ball(own, t_balls[item], widest, cell, cb_edge_cell)) continue;
            ClothEdge f = t_edges[item];
            if (f.v0 == e.v0 || f.v1 == e.v0 || f.v0 == e.v1 || f.v1 == e.v1) continue;
            float reach = cb_self_distance + cb_slack +
                          max(max(apart_move_b(e.v0, f.v0), apart_move_b(e.v0, f.v1)),
                              max(apart_move_b(e.v1, f.v0), apart_move_b(e.v1, f.v1)));
            if (segment_distance(t_pos[e.v0].xyz, t_pos[e.v1].xyz, t_pos[f.v0].xyz, t_pos[f.v1].xyz) <= reach) {
                if (((u_flags[e.v0] & u_flags[e.v1] & u_flags[f.v0] & u_flags[f.v1]) & TANGLED) == 0u) {
                    uint at = 0u;
                    InterlockedAdd(u_counts[0], 1u, at);
                    if (at < cb_contact_capacity) u_contacts[at] = uint4(e.v0 | EDGE_EDGE, e.v1, f.v0, f.v1);
                }
            }
        }
    }
}
)HLSL";

// Chunk 6A: measure_start, follow_together, push_apart (< 5.6 KB)
static const char* const kHlslSolveA = R"HLSL(
RWStructuredBuffer<float>  u_sep_start : register(u0);
RWStructuredBuffer<float4> u_gap_start : register(u1);
RWStructuredBuffer<float4> u_touching  : register(u2);
RWStructuredBuffer<int>    u_sum       : register(u3);
StructuredBuffer<uint>   t_counts   : register(t0);
StructuredBuffer<uint4>  t_contacts : register(t1);
StructuredBuffer<float4> t_pos      : register(t2);
StructuredBuffer<float4> t_prev     : register(t3);
StructuredBuffer<float4> t_rest_pos : register(t4);
StructuredBuffer<float4> t_led      : register(t5);

void accumulate_sum_a(uint v, float3 by, float unit) {
    int3 q = (int3)round(by * unit);
    InterlockedAdd(u_sum[v * 4u + 0u], q.x);
    InterlockedAdd(u_sum[v * 4u + 1u], q.y);
    InterlockedAdd(u_sum[v * 4u + 2u], q.z);
    InterlockedAdd(u_sum[v * 4u + 3u], 1);
}

[numthreads(64, 1, 1)]
void cs_measure_start(uint3 tid : SV_DispatchThreadID) {
    uint total_c = t_counts[0];
    uint stride = max(r_count, 64u);
    for (uint c = tid.x; c < total_c; c += stride) {
        uint4 raw = t_contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float3 a = t_prev[v.x].xyz;
        float3 b = t_prev[v.y].xyz;
        float3 p = t_prev[v.z].xyz;
        float3 q = t_prev[v.w].xyz;
        u_sep_start[c] = separation_dist(ee, a, b, p, q);
        Gap g = measure_gap(ee, a, b, p, q, false);
        u_gap_start[c] = float4(g.normal, g.distance);
    }
}

[numthreads(64, 1, 1)]
void cs_follow_together(uint3 tid : SV_DispatchThreadID) {
    uint total_c = t_counts[0];
    uint stride = max(r_count, 64u);
    for (uint c = tid.x; c < total_c; c += stride) {
        uint4 raw = t_contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float apart = spread_dist(ee, t_led[v.x].xyz, t_led[v.y].xyz, t_led[v.z].xyz, t_led[v.w].xyz);
        float room = u_sep_start[c] * DRIFT_RATIO;
        if (apart <= room) continue;
        float4 pinned = float4(
            t_prev[v.x].w == 0.0f ? 1.0f : 0.0f,
            t_prev[v.y].w == 0.0f ? 1.0f : 0.0f,
            t_prev[v.z].w == 0.0f ? 1.0f : 0.0f,
            t_prev[v.w].w == 0.0f ? 1.0f : 0.0f
        );
        float fixed_cnt = pinned.x + pinned.y + pinned.z + pinned.w;
        float4 share = (fixed_cnt > 0.0f) ? (pinned / max(fixed_cnt, 1.0f)) : float4(0.25f, 0.25f, 0.25f, 0.25f);
        float3 together = t_led[v.x].xyz * share.x + t_led[v.y].xyz * share.y + t_led[v.z].xyz * share.z + t_led[v.w].xyz * share.w;
        float ratio = 1.0f - room / apart;
        if (pinned.x == 0.0f) accumulate_sum_a(v.x, (together - t_led[v.x].xyz) * ratio, FIXED_POS);
        if (pinned.y == 0.0f) accumulate_sum_a(v.y, (together - t_led[v.y].xyz) * ratio, FIXED_POS);
        if (pinned.z == 0.0f) accumulate_sum_a(v.z, (together - t_led[v.z].xyz) * ratio, FIXED_POS);
        if (pinned.w == 0.0f) accumulate_sum_a(v.w, (together - t_led[v.w].xyz) * ratio, FIXED_POS);
    }
}

[numthreads(64, 1, 1)]
void cs_solve_self_collision(uint3 tid : SV_DispatchThreadID) {
    uint total_c = t_counts[0];
    uint stride = max(r_count, 64u);
    for (uint c = tid.x; c < total_c; c += stride) {
        uint4 raw = t_contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float4 w = float4(t_pos[v.x].w, t_pos[v.y].w, t_pos[v.z].w, t_pos[v.w].w);
        float4 tc = u_touching[c];
        bool tc_zero = (tc.x == 0.0f && tc.y == 0.0f && tc.z == 0.0f && tc.w == 0.0f);
        if (t_led[v.x].w + t_led[v.y].w + t_led[v.z].w + t_led[v.w].w == 4.0f && tc_zero) continue;
        Gap gap = measure_gap(ee, t_pos[v.x].xyz, t_pos[v.y].xyz, t_pos[v.z].xyz, t_pos[v.w].xyz, true);
        if (!gap.valid) continue;
        float4 before = u_gap_start[c];
        if (dot(before.xyz, before.xyz) == 0.0f) continue;
        if ((dot(gap.normal, before.xyz) < 0.0f) != (before.w < 0.0f)) {
            gap.normal = -gap.normal;
            gap.distance = -gap.distance;
        }
        float total = dot(w, gap.weight * gap.weight);
        if (total <= 0.0f) continue;
        float4 rw = float4(t_rest_pos[v.x].w, t_rest_pos[v.y].w, t_rest_pos[v.z].w, t_rest_pos[v.w].w);
        float4 mask = float4(rw.x <= 0.0f ? 1.0f : 0.0f, rw.y <= 0.0f ? 1.0f : 0.0f, rw.z <= 0.0f ? 1.0f : 0.0f, rw.w <= 0.0f ? 1.0f : 0.0f);
        float overlap = max(dot(abs(gap.weight), mask) - 1.0f, 0.0f);
        float button = dot(abs(gap.weight), max(-rw, float4(0.0f, 0.0f, 0.0f, 0.0f)));
        float4 mov_m = float4(w.x > 0.0f ? 1.0f : 0.0f, w.y > 0.0f ? 1.0f : 0.0f, w.z > 0.0f ? 1.0f : 0.0f, w.w > 0.0f ? 1.0f : 0.0f);
        float movable = dot(abs(gap.weight), mov_m);
        float spacing = cb_self_distance;
        if (movable < 1.0f) {
            float rsep = separation_dist(ee, t_rest_pos[v.x].xyz, t_rest_pos[v.y].xyz, t_rest_pos[v.z].xyz, t_rest_pos[v.w].xyz);
            spacing = lerp(min(cb_self_distance, rsep), cb_self_distance, movable * movable);
        }
        float free_g = lerp(spacing, cb_placket_gap + button, overlap);
        float limit_g = lerp(spacing, cb_compressed_gap + button, overlap);
        float rec = abs(before.w) + cb_recovery;
        float elastic = (free_g - gap.distance) * total / (total + cb_compression * overlap);
        float depth = min(rec - gap.distance, max(limit_g - gap.distance, elastic));
        if (depth <= 0.0f) continue;
        u_touching[c] = gap.weight;
        if (w.x > 0.0f) accumulate_sum_a(v.x, gap.normal * (w.x * gap.weight.x * depth / total), FIXED_POS);
        if (w.y > 0.0f) accumulate_sum_a(v.y, gap.normal * (w.y * gap.weight.y * depth / total), FIXED_POS);
        if (w.z > 0.0f) accumulate_sum_a(v.z, gap.normal * (w.z * gap.weight.z * depth / total), FIXED_POS);
        if (w.w > 0.0f) accumulate_sum_a(v.w, gap.normal * (w.w * gap.weight.w * depth / total), FIXED_POS);
    }
}
)HLSL";

// Chunk 6B: bound_moves, untangle (< 3.8 KB)
static const char* const kHlslSolveB = R"HLSL(
RWStructuredBuffer<float4> u_touching : register(u0);
RWStructuredBuffer<uint>   u_bound    : register(u1);
RWStructuredBuffer<int>    u_sum      : register(u2);
StructuredBuffer<uint>      t_counts    : register(t0);
StructuredBuffer<uint4>     t_contacts  : register(t1);
StructuredBuffer<uint2>     t_crossings : register(t2);
StructuredBuffer<ClothEdge> t_edges     : register(t3);
StructuredBuffer<uint4>     t_faces     : register(t4);
StructuredBuffer<float4>    t_pos       : register(t5);
StructuredBuffer<float>     t_sep_start : register(t6);
StructuredBuffer<float4>    t_led       : register(t7);

void accumulate_sum_b(uint v, float3 by, float unit) {
    int3 q = (int3)round(by * unit);
    InterlockedAdd(u_sum[v * 4u + 0u], q.x);
    InterlockedAdd(u_sum[v * 4u + 1u], q.y);
    InterlockedAdd(u_sum[v * 4u + 2u], q.z);
    InterlockedAdd(u_sum[v * 4u + 3u], 1);
}

[numthreads(64, 1, 1)]
void cs_bound_moves(uint3 tid : SV_DispatchThreadID) {
    uint total_c = t_counts[0];
    uint stride = max(r_count, 64u);
    for (uint c = tid.x; c < total_c; c += stride) {
        u_touching[c] = float4(0.0f, 0.0f, 0.0f, 0.0f);
        uint4 raw = t_contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float drift = spread_dist(ee, t_led[v.x].xyz, t_led[v.y].xyz, t_led[v.z].xyz, t_led[v.w].xyz);
        uint room = (uint)(max(t_sep_start[c] - drift, 0.0f) * SHARE_GAP * 0.5f * FIXED_POS);
        InterlockedMin(u_bound[v.x], room);
        InterlockedMin(u_bound[v.y], room);
        InterlockedMin(u_bound[v.z], room);
        InterlockedMin(u_bound[v.w], room);
    }
}

[numthreads(64, 1, 1)]
void cs_untangle(uint3 tid : SV_DispatchThreadID) {
    uint total_p = t_counts[1];
    uint stride = max(r_count, 64u);
    for (uint c = tid.x; c < total_p; c += stride) {
        uint2 pair = t_crossings[c];
        ClothEdge e = t_edges[pair.x];
        uint3 f = t_faces[pair.y].xyz;
        float4 a = t_pos[e.v0];
        float4 b = t_pos[e.v1];
        Hit hit = pierce_tri(a.xyz, b.xyz, t_pos[f.x].xyz, t_pos[f.y].xyz, t_pos[f.z].xyz);
        if (!hit.valid) continue;
        float3 n = hit.normal;
        float3 ab = b.xyz - a.xyz;
        float abl = length(ab);
        if (abl < 1e-12f) continue;
        float3 along = ab / abl;
        float en = dot(along, n);
        float steep = (abs(en) < GRAZING_SIN) ? ((en < 0.0f) ? -GRAZING_SIN : GRAZING_SIN) : en;
        float3 g = float3(0.0f, 0.0f, 0.0f);
        uint opps[2] = {e.opp0, e.opp1};
        for (uint side = 0u; side < 2u; ++side) {
            uint o = opps[side];
            if (o == NO_VERTEX) continue;
            float3 m = cross(along, t_pos[o].xyz - a.xyz);
            float3 r = cross(m, n);
            float l = length(r);
            if (l < 1e-9f) continue;
            r *= ((dot(r, cross(m, along)) < 0.0f) ? -1.0f : 1.0f) / l;
            g += r - n * (2.0f * dot(along, r) / steep);
        }
        float l = length(g);
        float3 wf = float3(t_pos[f.x].w, t_pos[f.y].w, t_pos[f.z].w);
        float total = a.w * (1.0f - hit.s) * (1.0f - hit.s) + b.w * hit.s * hit.s + dot(wf, hit.weight * hit.weight);
        if (l < 1e-9f || total <= 0.0f) continue;
        float3 by = g * (cb_untangle / (l * total));
        accumulate_sum_b(e.v0, by * (a.w * (1.0f - hit.s)), FIXED_POS);
        accumulate_sum_b(e.v1, by * (b.w * hit.s), FIXED_POS);
        accumulate_sum_b(f.x, -by * (wf.x * hit.weight.x), FIXED_POS);
        accumulate_sum_b(f.y, -by * (wf.y * hit.weight.y), FIXED_POS);
        accumulate_sum_b(f.z, -by * (wf.z * hit.weight.z), FIXED_POS);
    }
}
)HLSL";

// Chunk 6C: sweep_drag, damp_contacts (< 4.2 KB)
static const char* const kHlslSolveC = R"HLSL(
RWStructuredBuffer<int> u_sum : register(u0);
StructuredBuffer<uint>           t_counts    : register(t0);
StructuredBuffer<uint4>          t_contacts  : register(t1);
StructuredBuffer<float4>         t_pos       : register(t2);
StructuredBuffer<float4>         t_prev      : register(t3);
StructuredBuffer<float4>         t_vel       : register(t4);
StructuredBuffer<float4>         t_rest_pos  : register(t5);
StructuredBuffer<float>          t_sep_start : register(t6);
StructuredBuffer<float4>         t_gap_start : register(t7);
StructuredBuffer<float4>         t_touching  : register(t8);
StructuredBuffer<ClothVertexDyn> t_dyn       : register(t9);

void accumulate_sum_c(uint v, float3 by, float unit) {
    int3 q = (int3)round(by * unit);
    InterlockedAdd(u_sum[v * 4u + 0u], q.x);
    InterlockedAdd(u_sum[v * 4u + 1u], q.y);
    InterlockedAdd(u_sum[v * 4u + 2u], q.z);
    InterlockedAdd(u_sum[v * 4u + 3u], 1);
}

[numthreads(64, 1, 1)]
void cs_sweep_drag(uint3 tid : SV_DispatchThreadID) {
    uint total_c = t_counts[0];
    uint stride = max(r_count, 64u);
    for (uint c = tid.x; c < total_c; c += stride) {
        uint4 raw = t_contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint v[4] = {raw.x & ~EDGE_EDGE, raw.y, raw.z, raw.w};
        float4 gap = t_gap_start[c];
        float drift = spread_dist(ee, t_dyn[v[0]].carried, t_dyn[v[1]].carried, t_dyn[v[2]].carried, t_dyn[v[3]].carried);
        float room = max(0.0f, t_sep_start[c] - drift) * SHARE_GAP * 0.5f;
        float normal_room = (abs(gap.w) - drift) * SHARE_GAP * 0.5f;
        float radial[4] = {1.0f, 1.0f, 1.0f, 1.0f};
        float projected[4] = {1.0f, 1.0f, 1.0f, 1.0f};
        float g_sgn = (gap.w > 0.0f) ? 1.0f : ((gap.w < 0.0f) ? -1.0f : 0.0f);
        for (uint k = 0u; k < 4u; ++k) {
            uint vi = v[k];
            float3 disp = t_pos[vi].xyz - t_prev[vi].xyz - t_dyn[vi].carried;
            float tr = length(disp);
            float side = (k == 0u || (k == 1u && ee)) ? 1.0f : -1.0f;
            float closing = -side * g_sgn * dot(disp, gap.xyz);
            if (tr > room && tr > 1e-12f) radial[k] = room / tr;
            if (normal_room > 0.0f && closing > normal_room) projected[k] = normal_room / closing;
        }
        float sum_p = projected[0] + projected[1] + projected[2] + projected[3];
        float sum_r = radial[0] + radial[1] + radial[2] + radial[3];
        bool use_n = normal_room > 0.0f && sum_p > sum_r;
        for (uint k = 0u; k < 4u; ++k) {
            float safe_k = use_n ? projected[k] : radial[k];
            if (safe_k < 1.0f) {
                int undo = (int)ceil((1.0f - safe_k) * FIXED_POS);
                InterlockedMax(u_sum[4u * v[k]], undo);
            }
        }
    }
}

[numthreads(64, 1, 1)]
void cs_damp_contacts(uint3 tid : SV_DispatchThreadID) {
    uint total_c = t_counts[0];
    uint stride = max(r_count, 64u);
    for (uint c = tid.x; c < total_c; c += stride) {
        float4 k = t_touching[c];
        if (k.x == 0.0f && k.y == 0.0f && k.z == 0.0f && k.w == 0.0f) continue;
        uint4 raw = t_contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float4 w = float4(t_pos[v.x].w, t_pos[v.y].w, t_pos[v.z].w, t_pos[v.w].w);
        float total = dot(w, k * k);
        if (total <= 0.0f) continue;
        float3 relative = t_vel[v.x].xyz * k.x + t_vel[v.y].xyz * k.y + t_vel[v.z].xyz * k.z + t_vel[v.w].xyz * k.w;
        float4 rw = float4(t_rest_pos[v.x].w, t_rest_pos[v.y].w, t_rest_pos[v.z].w, t_rest_pos[v.w].w);
        float4 mask = float4(rw.x <= 0.0f ? 1.0f : 0.0f, rw.y <= 0.0f ? 1.0f : 0.0f, rw.z <= 0.0f ? 1.0f : 0.0f, rw.w <= 0.0f ? 1.0f : 0.0f);
        if (dot(abs(k), mask) > 1.0f) {
            float3 n = measure_gap(ee, t_pos[v.x].xyz, t_pos[v.y].xyz, t_pos[v.z].xyz, t_pos[v.w].xyz, false).normal;
            float impact = dot(relative, n);
            float3 sl = relative - n * impact;
            relative = n * impact + sl * min(1.0f, cb_friction * abs(impact) / max(length(sl), 1e-9f));
        }
        if (w.x > 0.0f) accumulate_sum_c(v.x, -relative * (w.x * k.x / total), FIXED_SPEED);
        if (w.y > 0.0f) accumulate_sum_c(v.y, -relative * (w.y * k.y / total), FIXED_SPEED);
        if (w.z > 0.0f) accumulate_sum_c(v.z, -relative * (w.z * k.z / total), FIXED_SPEED);
        if (w.w > 0.0f) accumulate_sum_c(v.w, -relative * (w.w * k.w / total), FIXED_SPEED);
    }
}
)HLSL";

// Chunk 6D: Per-vertex accumulator apply passes (< 4.2 KB)
static const char* const kHlslSolveD = R"HLSL(
RWStructuredBuffer<float4> u_pos : register(u0);
RWStructuredBuffer<float4> u_led : register(u1);
RWStructuredBuffer<int>    u_sum : register(u2);
StructuredBuffer<float4>         t_prev     : register(t0);
StructuredBuffer<float4>         t_searched : register(t1);
StructuredBuffer<ClothMove>      t_moves    : register(t2);
StructuredBuffer<uint>           t_bound    : register(t3);
StructuredBuffer<ClothVertexDyn> t_dyn      : register(t4);

float3 collect_sum_d(uint v, float unit) {
    int n = u_sum[v * 4u + 3u];
    if (n == 0) return float3(0.0f, 0.0f, 0.0f);
    int3 q = int3(u_sum[v * 4u + 0u], u_sum[v * 4u + 1u], u_sum[v * 4u + 2u]);
    u_sum[v * 4u + 0u] = 0;
    u_sum[v * 4u + 1u] = 0;
    u_sum[v * 4u + 2u] = 0;
    u_sum[v * 4u + 3u] = 0;
    return (float3)q / (unit * (float)max(n, 1));
}

[numthreads(64, 1, 1)]
void cs_apply_together(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    float3 movement = u_led[i].xyz + collect_sum_d(i, FIXED_POS);
    movement += board_correction(t_prev[i].xyz + movement, r_substep);
    u_led[i] = float4(movement.x, max(movement.y, cb_floor_y - t_prev[i].y), movement.z, 0.0f);
}

[numthreads(64, 1, 1)]
void cs_apply_pushes(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    float3 by = collect_sum_d(i, FIXED_POS);
    uint room = t_bound[i];
    float4 at = u_pos[i];
    if (at.w <= 0.0f) return;
    uint interval_u = max((uint)cb_search_interval, 1u);
    float share = ((float)((r_substep - 1u) % interval_u) + 1.0f) / max(cb_search_interval, 1.0f);
    float3 start_p = t_searched[i].xyz + t_moves[i].led.xyz * share;
    float3 own = t_moves[i].own.xyz;
    float3 cand = at.xyz + by;
    float3 proposed = cand + board_correction(cand, r_substep);
    float gone = clamp(dot(proposed - start_p, own) / max(dot(own, own), 1e-12f), 0.0f, share);
    float3 p = within_sphere(proposed, start_p + own * gone, cb_slack * 0.5f);
    if (room != FREE_BOUND) {
        p = within_sphere(p, t_prev[i].xyz + u_led[i].xyz, (float)room / FIXED_POS);
    }
    u_led[i].w = (p.x == at.x && p.y == at.y && p.z == at.z) ? 1.0f : 0.0f;
    u_pos[i] = float4(p, at.w);
}

[numthreads(64, 1, 1)]
void cs_limit_drag(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    int undo = u_sum[4u * i];
    u_sum[4u * i] = 0;
    if (undo <= 0 || u_pos[i].w <= 0.0f) return;
    float3 base = t_prev[i].xyz + t_dyn[i].carried;
    u_pos[i] = float4(lerp(u_pos[i].xyz, base, clamp((float)undo / FIXED_POS, 0.0f, 1.0f)), u_pos[i].w);
}
)HLSL";

// Chunk 6E: apply_damping (< 1.5 KB)
static const char* const kHlslSolveE = R"HLSL(
RWStructuredBuffer<float4> u_vel   : register(u0);
RWStructuredBuffer<uint>   u_flags : register(u1);
RWStructuredBuffer<uint>   u_bound : register(u2);
RWStructuredBuffer<int>    u_sum   : register(u3);
StructuredBuffer<float4> t_pos : register(t0);

[numthreads(64, 1, 1)]
void cs_apply_damping(uint3 tid : SV_DispatchThreadID) {
    uint i = tid.x;
    if (i >= cb_vertex_count) return;
    int n = u_sum[i * 4u + 3u];
    if (n != 0) {
        InterlockedOr(u_flags[i], TOUCHED);
        int3 q = int3(u_sum[i * 4u + 0u], u_sum[i * 4u + 1u], u_sum[i * 4u + 2u]);
        u_sum[i * 4u + 0u] = 0;
        u_sum[i * 4u + 1u] = 0;
        u_sum[i * 4u + 2u] = 0;
        u_sum[i * 4u + 3u] = 0;
        if (t_pos[i].w > 0.0f) {
            float3 dv = (float3)q / (FIXED_SPEED * (float)max(n, 1));
            u_vel[i] = float4(u_vel[i].xyz + dv, 0.0f);
        }
    }
    u_bound[i] = FREE_BOUND;
}
)HLSL";

template <typename T>
static void SafeRelease(T*& ptr) {
    if (ptr) {
        ptr->Release();
        ptr = nullptr;
    }
}

struct D3D11BufPair {
    ID3D11Buffer* buf = nullptr;
    ID3D11ShaderResourceView* srv = nullptr;
    ID3D11UnorderedAccessView* uav = nullptr;
    uint32_t capacity = 0;
    uint32_t stride = 0;

    void Release() {
        SafeRelease(uav);
        SafeRelease(srv);
        SafeRelease(buf);
        capacity = 0;
        stride = 0;
    }
};

struct D3D11ClothContext {
    ID3D11Device* device = nullptr;
    ID3D11DeviceContext* dc = nullptr;
    ID3D11Buffer* cb_params = nullptr;
    ID3D11Buffer* cb_range = nullptr;

    ID3D11ComputeShader* cs_init_frame = nullptr;
    ID3D11ComputeShader* cs_pull = nullptr;
    ID3D11ComputeShader* cs_hold = nullptr;
    ID3D11ComputeShader* cs_follow_anchors = nullptr;
    ID3D11ComputeShader* cs_follow_drag = nullptr;
    ID3D11ComputeShader* cs_transport = nullptr;
    ID3D11ComputeShader* cs_predict_moves = nullptr;
    ID3D11ComputeShader* cs_clear_counts = nullptr;
    ID3D11ComputeShader* cs_clear_hash = nullptr;
    ID3D11ComputeShader* cs_build_hash = nullptr;
    ID3D11ComputeShader* cs_find_crowded = nullptr;
    ID3D11ComputeShader* cs_grid_faces = nullptr;
    ID3D11ComputeShader* cs_find_crossings = nullptr;
    ID3D11ComputeShader* cs_find_face_contacts = nullptr;
    ID3D11ComputeShader* cs_grid_edges = nullptr;
    ID3D11ComputeShader* cs_find_edge_contacts = nullptr;
    ID3D11ComputeShader* cs_limit_counts = nullptr;
    ID3D11ComputeShader* cs_integrate = nullptr;
    ID3D11ComputeShader* cs_release_buttons = nullptr;
    ID3D11ComputeShader* cs_weave = nullptr;
    ID3D11ComputeShader* cs_stretch = nullptr;
    ID3D11ComputeShader* cs_bend = nullptr;
    ID3D11ComputeShader* cs_buttons = nullptr;
    ID3D11ComputeShader* cs_constrain = nullptr;
    ID3D11ComputeShader* cs_measure_start = nullptr;
    ID3D11ComputeShader* cs_follow_together = nullptr;
    ID3D11ComputeShader* cs_apply_together = nullptr;
    ID3D11ComputeShader* cs_bound_moves = nullptr;
    ID3D11ComputeShader* cs_untangle = nullptr;
    ID3D11ComputeShader* cs_self_coll = nullptr;
    ID3D11ComputeShader* cs_apply_pushes = nullptr;
    ID3D11ComputeShader* cs_sweep_drag = nullptr;
    ID3D11ComputeShader* cs_limit_drag = nullptr;
    ID3D11ComputeShader* cs_update_vel = nullptr;
    ID3D11ComputeShader* cs_damp_contacts = nullptr;
    ID3D11ComputeShader* cs_apply_damping = nullptr;
    ID3D11ComputeShader* cs_damp_internal = nullptr;

    D3D11BufPair pos;
    D3D11BufPair prev;
    D3D11BufPair vel;
    D3D11BufPair rest_pos;
    D3D11BufPair faces;
    D3D11BufPair edges;
    D3D11BufPair hinges;
    D3D11BufPair weave;
    D3D11BufPair closures;
    D3D11BufPair pulls;
    D3D11BufPair dyn;
    D3D11BufPair planes;
    D3D11BufPair grip;
    D3D11BufPair grip_state;
    D3D11BufPair led;
    D3D11BufPair moves;
    D3D11BufPair searched;
    D3D11BufPair grid;
    D3D11BufPair balls;
    D3D11BufPair flags;
    D3D11BufPair contacts;
    D3D11BufPair crossings;
    D3D11BufPair counts;
    D3D11BufPair sep_start;
    D3D11BufPair gap_start;
    D3D11BufPair touching;
    D3D11BufPair sum;
    D3D11BufPair bound;

    ID3D11Buffer* staging_pos = nullptr;
    ID3D11Buffer* staging_vel = nullptr;
    ID3D11Buffer* staging_flags = nullptr;
    uint32_t staging_cap = 0;

    uint32_t vertex_count = 0;
    uint32_t face_count = 0;
    uint32_t edge_count = 0;
    uint32_t hinge_count = 0;
    uint32_t weave_count = 0;
    uint32_t closure_count = 0;
    uint32_t pull_count = 0;
    uint32_t grounded = 0;

    std::vector<GpuClothGroup> edge_groups;
    std::vector<GpuClothGroup> hinge_groups;
    std::vector<GpuClothGroup> weave_groups;

    ~D3D11ClothContext() {
        SafeRelease(staging_pos);
        SafeRelease(staging_vel);
        SafeRelease(staging_flags);
        pos.Release(); prev.Release(); vel.Release(); rest_pos.Release();
        faces.Release(); edges.Release(); hinges.Release(); weave.Release();
        closures.Release(); pulls.Release(); dyn.Release(); planes.Release();
        grip.Release(); grip_state.Release(); led.Release(); moves.Release();
        searched.Release(); grid.Release(); balls.Release(); flags.Release();
        contacts.Release(); crossings.Release(); counts.Release(); sep_start.Release();
        gap_start.Release(); touching.Release(); sum.Release(); bound.Release();

        SafeRelease(cs_init_frame); SafeRelease(cs_pull); SafeRelease(cs_hold);
        SafeRelease(cs_follow_anchors); SafeRelease(cs_follow_drag); SafeRelease(cs_transport);
        SafeRelease(cs_predict_moves); SafeRelease(cs_clear_counts); SafeRelease(cs_clear_hash);
        SafeRelease(cs_build_hash); SafeRelease(cs_find_crowded); SafeRelease(cs_grid_faces);
        SafeRelease(cs_find_crossings); SafeRelease(cs_find_face_contacts); SafeRelease(cs_grid_edges);
        SafeRelease(cs_find_edge_contacts); SafeRelease(cs_limit_counts); SafeRelease(cs_integrate);
        SafeRelease(cs_release_buttons); SafeRelease(cs_weave); SafeRelease(cs_stretch);
        SafeRelease(cs_bend); SafeRelease(cs_buttons); SafeRelease(cs_constrain);
        SafeRelease(cs_measure_start); SafeRelease(cs_follow_together); SafeRelease(cs_apply_together);
        SafeRelease(cs_bound_moves); SafeRelease(cs_untangle); SafeRelease(cs_self_coll);
        SafeRelease(cs_apply_pushes); SafeRelease(cs_sweep_drag); SafeRelease(cs_limit_drag);
        SafeRelease(cs_update_vel); SafeRelease(cs_damp_contacts); SafeRelease(cs_apply_damping);
        SafeRelease(cs_damp_internal);

        SafeRelease(cb_params);
        SafeRelease(cb_range);
        SafeRelease(dc);
        SafeRelease(device);
    }
};

static ID3D11ComputeShader* CompileCS(ID3D11Device* dev, const std::string& src, const char* entry) {
    ID3DBlob* blob = nullptr;
    ID3DBlob* err = nullptr;
    HRESULT hr = D3DCompile(
        src.data(), src.size(), "gpu_cloth.hlsl", nullptr, nullptr,
        entry, "cs_5_0", D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &blob, &err
    );
    if (FAILED(hr) || !blob) {
        if (err) {
            fprintf(stderr, "[gpu_cloth_d3d11] HLSL compile failed (%s): %s\n",
                    entry, static_cast<const char*>(err->GetBufferPointer()));
        }
        SafeRelease(err);
        SafeRelease(blob);
        return nullptr;
    }
    SafeRelease(err);
    ID3D11ComputeShader* cs = nullptr;
    hr = dev->CreateComputeShader(blob->GetBufferPointer(), blob->GetBufferSize(), nullptr, &cs);
    SafeRelease(blob);
    return SUCCEEDED(hr) ? cs : nullptr;
}

static bool EnsureStructured(ID3D11Device* dev, D3D11BufPair& bp, uint32_t count, uint32_t stride, bool need_uav) {
    uint32_t n = count > 0 ? count : 1;
    if (bp.buf && bp.capacity >= n && bp.stride == stride && (!need_uav || bp.uav != nullptr)) {
        return true;
    }
    bp.Release();
    D3D11_BUFFER_DESC desc{};
    desc.ByteWidth = n * stride;
    desc.Usage = D3D11_USAGE_DEFAULT;
    desc.BindFlags = D3D11_BIND_SHADER_RESOURCE | (need_uav ? D3D11_BIND_UNORDERED_ACCESS : 0);
    desc.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED;
    desc.StructureByteStride = stride;
    if (FAILED(dev->CreateBuffer(&desc, nullptr, &bp.buf))) return false;

    D3D11_SHADER_RESOURCE_VIEW_DESC srvd{};
    srvd.Format = DXGI_FORMAT_UNKNOWN;
    srvd.ViewDimension = D3D11_SRV_DIMENSION_BUFFER;
    srvd.Buffer.FirstElement = 0;
    srvd.Buffer.NumElements = n;
    if (FAILED(dev->CreateShaderResourceView(bp.buf, &srvd, &bp.srv))) {
        bp.Release();
        return false;
    }
    if (need_uav) {
        D3D11_UNORDERED_ACCESS_VIEW_DESC uavd{};
        uavd.Format = DXGI_FORMAT_UNKNOWN;
        uavd.ViewDimension = D3D11_UAV_DIMENSION_BUFFER;
        uavd.Buffer.FirstElement = 0;
        uavd.Buffer.NumElements = n;
        if (FAILED(dev->CreateUnorderedAccessView(bp.buf, &uavd, &bp.uav))) {
            bp.Release();
            return false;
        }
    }
    bp.capacity = n;
    bp.stride = stride;
    return true;
}

static bool EnsureContactBuffers(D3D11ClothContext* ctx, uint32_t contact_cap, uint32_t crossing_cap) {
    uint32_t c_cap = std::max(contact_cap, 1u << 17);
    uint32_t x_cap = std::max(crossing_cap, 1u << 12);
    return EnsureStructured(ctx->device, ctx->contacts, c_cap, 16u, true) &&
           EnsureStructured(ctx->device, ctx->sep_start, c_cap, 4u, true) &&
           EnsureStructured(ctx->device, ctx->gap_start, c_cap, 16u, true) &&
           EnsureStructured(ctx->device, ctx->touching, c_cap, 16u, true) &&
           EnsureStructured(ctx->device, ctx->crossings, x_cap, 8u, true);
}

static void ClearBindings(ID3D11DeviceContext* dc) {
    ID3D11UnorderedAccessView* null_uavs[4] = {nullptr};
    ID3D11ShaderResourceView* null_srvs[10] = {nullptr};
    dc->CSSetUnorderedAccessViews(0, 4, null_uavs, nullptr);
    dc->CSSetShaderResources(0, 10, null_srvs);
}

static void UpdateRange(ID3D11DeviceContext* dc, ID3D11Buffer* cb, uint32_t start, uint32_t count, uint32_t sub, uint32_t flags) {
    DispatchRangeCB r{start, count, sub, flags};
    dc->UpdateSubresource(cb, 0, nullptr, &r, 0, 0);
}

static void ResetAccumulators(D3D11ClothContext* ctx) {
    if (ctx->vertex_count == 0) return;
    const uint32_t zero_uav[4] = {0u, 0u, 0u, 0u};
    const uint32_t ff_uav[4] = {0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu};
    if (ctx->led.uav) ctx->dc->ClearUnorderedAccessViewUint(ctx->led.uav, zero_uav);
    if (ctx->moves.uav) ctx->dc->ClearUnorderedAccessViewUint(ctx->moves.uav, zero_uav);
    if (ctx->sum.uav) ctx->dc->ClearUnorderedAccessViewUint(ctx->sum.uav, zero_uav);
    if (ctx->flags.uav) ctx->dc->ClearUnorderedAccessViewUint(ctx->flags.uav, zero_uav);
    if (ctx->counts.uav) ctx->dc->ClearUnorderedAccessViewUint(ctx->counts.uav, zero_uav);
    if (ctx->bound.uav) ctx->dc->ClearUnorderedAccessViewUint(ctx->bound.uav, ff_uav);
}

static void DispatchStretchSweep(
    D3D11ClothContext* ctx,
    uint32_t s_one_based,
    bool reverse,
    bool limit_only
) {
    ID3D11UnorderedAccessView* uavs[1] = {ctx->pos.uav};
    ID3D11ShaderResourceView* srvs[1] = {ctx->edges.srv};
    ctx->dc->CSSetUnorderedAccessViews(0, 1, uavs, nullptr);
    ctx->dc->CSSetShaderResources(0, 1, srvs);
    ctx->dc->CSSetShader(ctx->cs_stretch, nullptr, 0);
    size_t ng = ctx->edge_groups.size();
    uint32_t flag = limit_only ? 1u : 0u;
    for (size_t gi = 0; gi < ng; ++gi) {
        const GpuClothGroup& g = ctx->edge_groups[reverse ? (ng - 1 - gi) : gi];
        if (g.count == 0) continue;
        UpdateRange(ctx->dc, ctx->cb_range, g.start, g.count, s_one_based, flag);
        ctx->dc->Dispatch((g.count + 63u) / 64u, 1, 1);
    }
    ClearBindings(ctx->dc);
}

static void DispatchWeaveSweep(
    D3D11ClothContext* ctx,
    uint32_t s_one_based,
    bool reverse,
    bool first_pass
) {
    ID3D11UnorderedAccessView* uavs[2] = {ctx->pos.uav, ctx->weave.uav};
    ctx->dc->CSSetUnorderedAccessViews(0, 2, uavs, nullptr);
    ctx->dc->CSSetShader(ctx->cs_weave, nullptr, 0);
    size_t ng = ctx->weave_groups.size();
    uint32_t flag = first_pass ? 1u : 0u;
    for (size_t gi = 0; gi < ng; ++gi) {
        const GpuClothGroup& g = ctx->weave_groups[reverse ? (ng - 1 - gi) : gi];
        if (g.count == 0) continue;
        UpdateRange(ctx->dc, ctx->cb_range, g.start, g.count, s_one_based, flag);
        ctx->dc->Dispatch((g.count + 63u) / 64u, 1, 1);
    }
    ClearBindings(ctx->dc);
}

static void DispatchHoldFabric(D3D11ClothContext* ctx) {
    ID3D11UnorderedAccessView* uavs[4] = {ctx->pos.uav, ctx->prev.uav, nullptr, ctx->grip_state.uav};
    ID3D11ShaderResourceView* srvs[2] = {nullptr, ctx->grip.srv};
    ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs, nullptr);
    ctx->dc->CSSetShaderResources(0, 2, srvs);
    ctx->dc->CSSetShader(ctx->cs_hold, nullptr, 0);
    ctx->dc->Dispatch(1, 1, 1);
    ClearBindings(ctx->dc);
}

#endif // _WIN32

} // namespace

extern "C" {

int32_t misarin_gpu_cloth_is_available(void) {
#ifdef _WIN32
    D3D_FEATURE_LEVEL levels[] = {D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0};
    D3D_FEATURE_LEVEL got = D3D_FEATURE_LEVEL_11_0;
    ID3D11Device* dev = nullptr;
    ID3D11DeviceContext* dc = nullptr;
    HRESULT hr = D3D11CreateDevice(
        nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0,
        levels, 2, D3D11_SDK_VERSION, &dev, &got, &dc
    );
    SafeRelease(dc);
    SafeRelease(dev);
    return (SUCCEEDED(hr) && got >= D3D_FEATURE_LEVEL_11_0) ? 1 : 0;
#else
    return 0;
#endif
}

const char* misarin_gpu_cloth_backend_name(void) {
    return "D3D11";
}

void* misarin_gpu_cloth_create_context(void) {
#ifdef _WIN32
    D3D_FEATURE_LEVEL levels[] = {D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0};
    D3D_FEATURE_LEVEL got = D3D_FEATURE_LEVEL_11_0;
    auto* ctx = new (std::nothrow) D3D11ClothContext();
    if (!ctx) return nullptr;

    HRESULT hr = D3D11CreateDevice(
        nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0,
        levels, 2, D3D11_SDK_VERSION, &ctx->device, &got, &ctx->dc
    );
    if (FAILED(hr) || got < D3D_FEATURE_LEVEL_11_0) {
        delete ctx;
        return nullptr;
    }

    D3D11_BUFFER_DESC cbd{};
    cbd.Usage = D3D11_USAGE_DEFAULT;
    cbd.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
    cbd.ByteWidth = sizeof(GpuClothParams);
    if (FAILED(ctx->device->CreateBuffer(&cbd, nullptr, &ctx->cb_params))) { delete ctx; return nullptr; }
    cbd.ByteWidth = sizeof(DispatchRangeCB);
    if (FAILED(ctx->device->CreateBuffer(&cbd, nullptr, &ctx->cb_range))) { delete ctx; return nullptr; }

    const std::string base = std::string(kHlslCommon);
    const std::string base_geom = base + kHlslGeom;

    const std::string s_mot_a = base + kHlslMotionA;
    const std::string s_mot_b = base + kHlslMotionB;
    const std::string s_mot_c = base + kHlslMotionC;
    const std::string s_constrain = base + kHlslConstrain;
    const std::string s_cons = base + kHlslConstraints;
    const std::string s_find_a = base_geom + kHlslFindA;
    const std::string s_find_b = base_geom + kHlslFindB;
    const std::string s_solve_a = base_geom + kHlslSolveA;
    const std::string s_solve_b = base_geom + kHlslSolveB;
    const std::string s_solve_c = base_geom + kHlslSolveC;
    const std::string s_solve_d = base + kHlslSolveD;
    const std::string s_solve_e = base + kHlslSolveE;

    ctx->cs_init_frame = CompileCS(ctx->device, s_mot_a, "cs_init_frame");
    ctx->cs_pull = CompileCS(ctx->device, s_mot_b, "cs_pull_fabric");
    ctx->cs_hold = CompileCS(ctx->device, s_mot_b, "cs_hold_fabric");
    ctx->cs_integrate = CompileCS(ctx->device, s_mot_b, "cs_integrate");
    ctx->cs_update_vel = CompileCS(ctx->device, s_mot_b, "cs_update_velocity");
    ctx->cs_follow_anchors = CompileCS(ctx->device, s_mot_c, "cs_follow_anchors");
    ctx->cs_follow_drag = CompileCS(ctx->device, s_mot_c, "cs_follow_drag");
    ctx->cs_transport = CompileCS(ctx->device, s_mot_c, "cs_transport");
    ctx->cs_predict_moves = CompileCS(ctx->device, s_mot_c, "cs_predict_moves");
    ctx->cs_constrain = CompileCS(ctx->device, s_constrain, "cs_constrain");

    ctx->cs_release_buttons = CompileCS(ctx->device, s_cons, "cs_release_buttons");
    ctx->cs_weave = CompileCS(ctx->device, s_cons, "cs_solve_weave");
    ctx->cs_stretch = CompileCS(ctx->device, s_cons, "cs_solve_stretch");
    ctx->cs_bend = CompileCS(ctx->device, s_cons, "cs_solve_bend");
    ctx->cs_buttons = CompileCS(ctx->device, s_cons, "cs_solve_buttons");
    ctx->cs_damp_internal = CompileCS(ctx->device, s_cons, "cs_damp_internal");

    ctx->cs_clear_counts = CompileCS(ctx->device, s_find_a, "cs_clear_counts");
    ctx->cs_limit_counts = CompileCS(ctx->device, s_find_a, "cs_limit_counts");
    ctx->cs_clear_hash = CompileCS(ctx->device, s_find_a, "cs_clear_hash");
    ctx->cs_build_hash = CompileCS(ctx->device, s_find_a, "cs_build_hash");
    ctx->cs_find_crowded = CompileCS(ctx->device, s_find_a, "cs_find_crowded");
    ctx->cs_grid_faces = CompileCS(ctx->device, s_find_a, "cs_grid_faces");
    ctx->cs_grid_edges = CompileCS(ctx->device, s_find_a, "cs_grid_edges");

    ctx->cs_find_crossings = CompileCS(ctx->device, s_find_b, "cs_find_crossings");
    ctx->cs_find_face_contacts = CompileCS(ctx->device, s_find_b, "cs_find_face_contacts");
    ctx->cs_find_edge_contacts = CompileCS(ctx->device, s_find_b, "cs_find_edge_contacts");

    ctx->cs_measure_start = CompileCS(ctx->device, s_solve_a, "cs_measure_start");
    ctx->cs_follow_together = CompileCS(ctx->device, s_solve_a, "cs_follow_together");
    ctx->cs_self_coll = CompileCS(ctx->device, s_solve_a, "cs_solve_self_collision");
    ctx->cs_bound_moves = CompileCS(ctx->device, s_solve_b, "cs_bound_moves");
    ctx->cs_untangle = CompileCS(ctx->device, s_solve_b, "cs_untangle");
    ctx->cs_sweep_drag = CompileCS(ctx->device, s_solve_c, "cs_sweep_drag");
    ctx->cs_damp_contacts = CompileCS(ctx->device, s_solve_c, "cs_damp_contacts");
    ctx->cs_apply_together = CompileCS(ctx->device, s_solve_d, "cs_apply_together");
    ctx->cs_apply_pushes = CompileCS(ctx->device, s_solve_d, "cs_apply_pushes");
    ctx->cs_limit_drag = CompileCS(ctx->device, s_solve_d, "cs_limit_drag");
    ctx->cs_apply_damping = CompileCS(ctx->device, s_solve_e, "cs_apply_damping");

    if (!ctx->cs_init_frame || !ctx->cs_pull || !ctx->cs_hold || !ctx->cs_follow_anchors ||
        !ctx->cs_follow_drag || !ctx->cs_transport || !ctx->cs_predict_moves ||
        !ctx->cs_clear_counts || !ctx->cs_clear_hash || !ctx->cs_build_hash ||
        !ctx->cs_find_crowded || !ctx->cs_grid_faces || !ctx->cs_find_crossings ||
        !ctx->cs_find_face_contacts || !ctx->cs_grid_edges || !ctx->cs_find_edge_contacts ||
        !ctx->cs_limit_counts || !ctx->cs_integrate || !ctx->cs_release_buttons ||
        !ctx->cs_weave || !ctx->cs_stretch || !ctx->cs_bend || !ctx->cs_buttons ||
        !ctx->cs_constrain || !ctx->cs_measure_start || !ctx->cs_follow_together ||
        !ctx->cs_apply_together || !ctx->cs_bound_moves || !ctx->cs_untangle ||
        !ctx->cs_self_coll || !ctx->cs_apply_pushes || !ctx->cs_sweep_drag ||
        !ctx->cs_limit_drag || !ctx->cs_update_vel || !ctx->cs_damp_contacts ||
        !ctx->cs_apply_damping || !ctx->cs_damp_internal) {
        delete ctx;
        return nullptr;
    }
    return ctx;
#else
    return nullptr;
#endif
}

void misarin_gpu_cloth_destroy_context(void* raw) {
#ifdef _WIN32
    delete static_cast<D3D11ClothContext*>(raw);
#else
    (void)raw;
#endif
}

int32_t misarin_gpu_cloth_upload_mesh(
    void* raw,
    const float* pos_inv_mass_xyzw,
    const float* vel_xyz0,
    const float* rest_pos_xyzw,
    uint32_t vertex_count,
    const uint32_t* faces_xyzw,
    uint32_t face_count,
    const GpuClothEdge* edges,
    uint32_t edge_count,
    const GpuClothGroup* edge_groups,
    uint32_t edge_group_count,
    const GpuClothHinge* hinges,
    uint32_t hinge_count,
    const GpuClothGroup* hinge_groups,
    uint32_t hinge_group_count,
    const GpuClothWeaveElement* weave_elements,
    uint32_t weave_count,
    const GpuClothGroup* weave_groups,
    uint32_t weave_group_count,
    const GpuClothClosure* closures,
    uint32_t closure_count,
    const GpuClothButtonPull* button_pulls,
    uint32_t pull_count,
    uint32_t grounded
) {
#ifdef _WIN32
    if (!raw || !pos_inv_mass_xyzw || !vel_xyz0 || !rest_pos_xyzw || vertex_count == 0) return 0;
    auto* ctx = static_cast<D3D11ClothContext*>(raw);

    const uint32_t max_prim = std::max({vertex_count, face_count, edge_count, 1u});
    const uint32_t max_ball = std::max({face_count, edge_count, 1u});
    const uint32_t contact_cap = grounded ? std::max(1u << 17, 36u * vertex_count) : (1u << 17);
    const uint32_t crossing_cap = std::max(1u << 12, edge_count);

    if (!EnsureStructured(ctx->device, ctx->pos, vertex_count, 16u, true) ||
        !EnsureStructured(ctx->device, ctx->prev, vertex_count, 16u, true) ||
        !EnsureStructured(ctx->device, ctx->vel, vertex_count, 16u, true) ||
        !EnsureStructured(ctx->device, ctx->rest_pos, vertex_count, 16u, false) ||
        !EnsureStructured(ctx->device, ctx->faces, face_count, 16u, false) ||
        !EnsureStructured(ctx->device, ctx->edges, edge_count, sizeof(GpuClothEdge), false) ||
        !EnsureStructured(ctx->device, ctx->hinges, hinge_count, sizeof(GpuClothHinge), false) ||
        !EnsureStructured(ctx->device, ctx->weave, weave_count, sizeof(GpuClothWeaveElement), true) ||
        !EnsureStructured(ctx->device, ctx->closures, closure_count, sizeof(GpuClothClosure), false) ||
        !EnsureStructured(ctx->device, ctx->pulls, pull_count, sizeof(GpuClothButtonPull), false) ||
        !EnsureStructured(ctx->device, ctx->dyn, vertex_count, sizeof(GpuClothVertexDyn), false) ||
        !EnsureStructured(ctx->device, ctx->planes, vertex_count, sizeof(GpuClothPlane), false) ||
        !EnsureStructured(ctx->device, ctx->grip, 64u, sizeof(GpuClothGripItem), false) ||
        !EnsureStructured(ctx->device, ctx->grip_state, 1u, 16u, true) ||
        !EnsureStructured(ctx->device, ctx->led, vertex_count, 16u, true) ||
        !EnsureStructured(ctx->device, ctx->moves, vertex_count, 32u, true) ||
        !EnsureStructured(ctx->device, ctx->searched, vertex_count, 16u, true) ||
        !EnsureStructured(ctx->device, ctx->grid, GPU_CLOTH_GRID_HEADERS + max_prim, 4u, true) ||
        !EnsureStructured(ctx->device, ctx->balls, max_ball, 16u, true) ||
        !EnsureStructured(ctx->device, ctx->flags, vertex_count, 4u, true) ||
        !EnsureStructured(ctx->device, ctx->counts, 2u, 4u, true) ||
        !EnsureStructured(ctx->device, ctx->sum, vertex_count * 4u, 4u, true) ||
        !EnsureStructured(ctx->device, ctx->bound, vertex_count, 4u, true) ||
        !EnsureContactBuffers(ctx, contact_cap, crossing_cap)) {
        return 0;
    }

    if (ctx->staging_cap < vertex_count) {
        SafeRelease(ctx->staging_pos);
        SafeRelease(ctx->staging_vel);
        SafeRelease(ctx->staging_flags);
        D3D11_BUFFER_DESC sd{};
        sd.ByteWidth = vertex_count * 16u;
        sd.Usage = D3D11_USAGE_STAGING;
        sd.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
        if (FAILED(ctx->device->CreateBuffer(&sd, nullptr, &ctx->staging_pos)) ||
            FAILED(ctx->device->CreateBuffer(&sd, nullptr, &ctx->staging_vel))) {
            return 0;
        }
        sd.ByteWidth = vertex_count * 4u;
        if (FAILED(ctx->device->CreateBuffer(&sd, nullptr, &ctx->staging_flags))) {
            return 0;
        }
        ctx->staging_cap = vertex_count;
    }

    D3D11_BOX v_box{0, 0, 0, vertex_count * 16u, 1, 1};
    ctx->dc->UpdateSubresource(ctx->pos.buf, 0, &v_box, pos_inv_mass_xyzw, 0, 0);
    ctx->dc->UpdateSubresource(ctx->prev.buf, 0, &v_box, pos_inv_mass_xyzw, 0, 0);
    ctx->dc->UpdateSubresource(ctx->searched.buf, 0, &v_box, pos_inv_mass_xyzw, 0, 0);
    ctx->dc->UpdateSubresource(ctx->vel.buf, 0, &v_box, vel_xyz0, 0, 0);
    ctx->dc->UpdateSubresource(ctx->rest_pos.buf, 0, &v_box, rest_pos_xyzw, 0, 0);

    if (face_count > 0 && faces_xyzw) {
        D3D11_BOX fb{0, 0, 0, face_count * 16u, 1, 1};
        ctx->dc->UpdateSubresource(ctx->faces.buf, 0, &fb, faces_xyzw, 0, 0);
    }
    if (edge_count > 0 && edges) {
        D3D11_BOX eb{0, 0, 0, edge_count * static_cast<uint32_t>(sizeof(GpuClothEdge)), 1, 1};
        ctx->dc->UpdateSubresource(ctx->edges.buf, 0, &eb, edges, 0, 0);
    }
    if (hinge_count > 0 && hinges) {
        D3D11_BOX hb{0, 0, 0, hinge_count * static_cast<uint32_t>(sizeof(GpuClothHinge)), 1, 1};
        ctx->dc->UpdateSubresource(ctx->hinges.buf, 0, &hb, hinges, 0, 0);
    }
    if (weave_count > 0 && weave_elements) {
        D3D11_BOX wb{0, 0, 0, weave_count * static_cast<uint32_t>(sizeof(GpuClothWeaveElement)), 1, 1};
        ctx->dc->UpdateSubresource(ctx->weave.buf, 0, &wb, weave_elements, 0, 0);
    }
    if (closure_count > 0 && closures) {
        D3D11_BOX cb{0, 0, 0, closure_count * static_cast<uint32_t>(sizeof(GpuClothClosure)), 1, 1};
        ctx->dc->UpdateSubresource(ctx->closures.buf, 0, &cb, closures, 0, 0);
    }
    if (pull_count > 0 && button_pulls) {
        D3D11_BOX pb{0, 0, 0, pull_count * static_cast<uint32_t>(sizeof(GpuClothButtonPull)), 1, 1};
        ctx->dc->UpdateSubresource(ctx->pulls.buf, 0, &pb, button_pulls, 0, 0);
    }

    ctx->vertex_count = vertex_count;
    ctx->face_count = face_count;
    ctx->edge_count = edge_count;
    ctx->hinge_count = hinge_count;
    ctx->weave_count = weave_count;
    ctx->closure_count = closure_count;
    ctx->pull_count = pull_count;
    ctx->grounded = grounded;

    if (edge_group_count > 0 && edge_groups) ctx->edge_groups.assign(edge_groups, edge_groups + edge_group_count);
    else ctx->edge_groups.clear();
    if (hinge_group_count > 0 && hinge_groups) ctx->hinge_groups.assign(hinge_groups, hinge_groups + hinge_group_count);
    else ctx->hinge_groups.clear();
    if (weave_group_count > 0 && weave_groups) ctx->weave_groups.assign(weave_groups, weave_groups + weave_group_count);
    else ctx->weave_groups.clear();

    ResetAccumulators(ctx);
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
    void* raw,
    const float* pos_inv_mass_xyzw,
    const float* vel_xyz0,
    uint32_t vertex_count
) {
#ifdef _WIN32
    if (!raw || !pos_inv_mass_xyzw || !vel_xyz0 || vertex_count == 0) return 0;
    auto* ctx = static_cast<D3D11ClothContext*>(raw);
    if (ctx->vertex_count != vertex_count || !ctx->pos.buf || !ctx->prev.buf || !ctx->vel.buf || !ctx->searched.buf) {
        return 0;
    }
    D3D11_BOX v_box{0, 0, 0, vertex_count * 16u, 1, 1};
    ctx->dc->UpdateSubresource(ctx->pos.buf, 0, &v_box, pos_inv_mass_xyzw, 0, 0);
    ctx->dc->UpdateSubresource(ctx->prev.buf, 0, &v_box, pos_inv_mass_xyzw, 0, 0);
    ctx->dc->UpdateSubresource(ctx->searched.buf, 0, &v_box, pos_inv_mass_xyzw, 0, 0);
    ctx->dc->UpdateSubresource(ctx->vel.buf, 0, &v_box, vel_xyz0, 0, 0);
    ResetAccumulators(ctx);
    return 1;
#else
    (void)raw; (void)pos_inv_mass_xyzw; (void)vel_xyz0; (void)vertex_count;
    return 0;
#endif
}

int32_t misarin_gpu_cloth_step(
    void* raw,
    const GpuClothParams* in_params,
    const GpuClothVertexDyn* vertex_dyn,
    const GpuClothPlane* planes,
    const GpuClothGripItem* grip_items,
    uint32_t grip_count,
    uint32_t substeps,
    float* out_positions_xyz,
    float* out_velocities_xyz,
    uint8_t* out_touched
) {
#ifdef _WIN32
    if (!raw || !in_params || !vertex_dyn || !planes || !out_positions_xyz || substeps == 0) return 0;
    auto* ctx = static_cast<D3D11ClothContext*>(raw);
    if (ctx->vertex_count == 0 || in_params->vertex_count != ctx->vertex_count) return 0;

    GpuClothParams p = *in_params;
    p.substeps = substeps;
    p.grip_count = grip_count;
    if (p.grid_table_size == 0) p.grid_table_size = GPU_CLOTH_GRID_TABLE_SIZE;
    if (!EnsureContactBuffers(ctx, p.contact_capacity, p.crossing_capacity)) return 0;
    p.contact_capacity = ctx->contacts.capacity;
    p.crossing_capacity = ctx->crossings.capacity;

    D3D11_BOX db{0, 0, 0, ctx->vertex_count * static_cast<uint32_t>(sizeof(GpuClothVertexDyn)), 1, 1};
    ctx->dc->UpdateSubresource(ctx->dyn.buf, 0, &db, vertex_dyn, 0, 0);
    D3D11_BOX pb{0, 0, 0, ctx->vertex_count * static_cast<uint32_t>(sizeof(GpuClothPlane)), 1, 1};
    ctx->dc->UpdateSubresource(ctx->planes.buf, 0, &pb, planes, 0, 0);
    if (grip_count > 0 && grip_items) {
        if (!EnsureStructured(ctx->device, ctx->grip, grip_count, sizeof(GpuClothGripItem), false)) return 0;
        D3D11_BOX gb{0, 0, 0, grip_count * static_cast<uint32_t>(sizeof(GpuClothGripItem)), 1, 1};
        ctx->dc->UpdateSubresource(ctx->grip.buf, 0, &gb, grip_items, 0, 0);
    }

    ID3D11Buffer* cbs[2] = {ctx->cb_params, ctx->cb_range};
    ctx->dc->CSSetConstantBuffers(0, 2, cbs);
    ctx->dc->UpdateSubresource(ctx->cb_params, 0, nullptr, &p, 0, 0);

    const uint32_t v_groups = (ctx->vertex_count + 63u) / 64u;
    const uint32_t strided_threads = std::max<uint32_t>(64u, v_groups * 64u);
    const uint32_t s_groups = strided_threads / 64u;

    // 0. Frame init
    {
        ID3D11UnorderedAccessView* uavs[3] = {ctx->flags.uav, ctx->bound.uav, ctx->sum.uav};
        ID3D11ShaderResourceView* srvs[1] = {ctx->planes.srv};
        ctx->dc->CSSetUnorderedAccessViews(0, 3, uavs, nullptr);
        ctx->dc->CSSetShaderResources(0, 1, srvs);
        ctx->dc->CSSetShader(ctx->cs_init_frame, nullptr, 0);
        ctx->dc->Dispatch(v_groups, 1, 1);
        ClearBindings(ctx->dc);
    }

    const bool drive_grab = (p.sim_flags & GPU_CLOTH_FLAG_DRIVE_GRAB) != 0u && grip_count > 0;
    const bool drive_lift = (p.sim_flags & GPU_CLOTH_FLAG_DRIVE_LIFT) != 0u;
    const bool has_drive = drive_grab || drive_lift;
    const bool follow = (p.sim_flags & GPU_CLOTH_FLAG_FOLLOW) != 0u;
    const bool directional = (p.sim_flags & GPU_CLOTH_FLAG_DIRECTIONAL) != 0u;
    const bool woven = (p.sim_flags & GPU_CLOTH_FLAG_WOVEN) != 0u && ctx->weave_count > 0;
    const bool grounded = (p.has_floor != 0u);
    const uint32_t interval = std::max<uint32_t>(1u, static_cast<uint32_t>(p.search_interval));
    uint32_t rel_cur = static_cast<uint32_t>(p.release_step >= 0.0f ? p.release_step : 0.0f);
    const uint32_t rel_limit = static_cast<uint32_t>(p.release_steps >= 0.0f ? p.release_steps : 0.0f);

    for (uint32_t s0 = 0; s0 < substeps; ++s0) {
        const uint32_t s = s0 + 1u;

        // 1. Grip pullFabric or followAnchors
        if (drive_grab) {
            ID3D11UnorderedAccessView* uavs[4] = {ctx->pos.uav, nullptr, ctx->vel.uav, ctx->grip_state.uav};
            ID3D11ShaderResourceView* srvs[2] = {nullptr, ctx->grip.srv};
            ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs, nullptr);
            ctx->dc->CSSetShaderResources(0, 2, srvs);
            ctx->dc->CSSetShader(ctx->cs_pull, nullptr, 0);
            ctx->dc->Dispatch(1, 1, 1);
            ClearBindings(ctx->dc);
        } else if (!has_drive && (s0 == 0u || !grounded || !follow)) {
            ID3D11UnorderedAccessView* uavs[1] = {ctx->led.uav};
            ID3D11ShaderResourceView* srvs[3] = {nullptr, nullptr, ctx->dyn.srv};
            ctx->dc->CSSetUnorderedAccessViews(0, 1, uavs, nullptr);
            ctx->dc->CSSetShaderResources(0, 3, srvs);
            ctx->dc->CSSetShader(ctx->cs_follow_anchors, nullptr, 0);
            ctx->dc->Dispatch(v_groups, 1, 1);
            ClearBindings(ctx->dc);
        }

        // 2. Adaptive continuous spatial-hash contact & crossing search
        if (p.self_collision_enabled != 0u && (s0 % interval == 0u)) {
            if (has_drive) {
                ID3D11UnorderedAccessView* uavs[1] = {ctx->led.uav};
                ID3D11ShaderResourceView* srvs[4] = {ctx->pos.srv, ctx->vel.srv, ctx->dyn.srv, ctx->edges.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 1, uavs, nullptr);
                ctx->dc->CSSetShaderResources(0, 4, srvs);
                ctx->dc->CSSetShader(ctx->cs_follow_drag, nullptr, 0);
                ctx->dc->Dispatch(v_groups, 1, 1);

                ctx->dc->CSSetShader(ctx->cs_transport, nullptr, 0);
                size_t ng = ctx->edge_groups.size();
                for (int pass_dir = 0; pass_dir < 2; ++pass_dir) {
                    bool rev = (pass_dir == 1);
                    for (size_t gi = 0; gi < ng; ++gi) {
                        const GpuClothGroup& g = ctx->edge_groups[rev ? (ng - 1 - gi) : gi];
                        if (g.count == 0) continue;
                        UpdateRange(ctx->dc, ctx->cb_range, g.start, g.count, s, 0u);
                        ctx->dc->Dispatch((g.count + 63u) / 64u, 1, 1);
                    }
                }
                ClearBindings(ctx->dc);
            }

            {
                ID3D11UnorderedAccessView* uavs[3] = {ctx->led.uav, ctx->moves.uav, ctx->searched.uav};
                ID3D11ShaderResourceView* srvs[2] = {ctx->pos.srv, ctx->vel.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 3, uavs, nullptr);
                ctx->dc->CSSetShaderResources(0, 2, srvs);
                ctx->dc->CSSetShader(ctx->cs_predict_moves, nullptr, 0);
                ctx->dc->Dispatch(v_groups, 1, 1);
                ClearBindings(ctx->dc);
            }

            {
                ID3D11UnorderedAccessView* uavs[4] = {ctx->grid.uav, ctx->flags.uav, ctx->balls.uav, ctx->counts.uav};
                ID3D11ShaderResourceView* srvs[5] = {ctx->pos.srv, ctx->rest_pos.srv, ctx->moves.srv, ctx->faces.srv, ctx->edges.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs, nullptr);
                ctx->dc->CSSetShaderResources(0, 5, srvs);

                ctx->dc->CSSetShader(ctx->cs_clear_counts, nullptr, 0);
                ctx->dc->Dispatch(1, 1, 1);

                UpdateRange(ctx->dc, ctx->cb_range, 0u, GPU_CLOTH_GRID_TABLE_SIZE, s, 0u);
                ctx->dc->CSSetShader(ctx->cs_clear_hash, nullptr, 0);
                ctx->dc->Dispatch(GPU_CLOTH_GRID_TABLE_SIZE / 64u, 1, 1);

                ctx->dc->CSSetShader(ctx->cs_build_hash, nullptr, 0);
                ctx->dc->Dispatch(v_groups, 1, 1);

                ctx->dc->CSSetShader(ctx->cs_find_crowded, nullptr, 0);
                ctx->dc->Dispatch(v_groups, 1, 1);

                UpdateRange(ctx->dc, ctx->cb_range, 0u, GPU_CLOTH_GRID_HEADERS, s, 0u);
                ctx->dc->CSSetShader(ctx->cs_clear_hash, nullptr, 0);
                ctx->dc->Dispatch(GPU_CLOTH_GRID_HEADERS / 64u, 1, 1);

                if (ctx->face_count > 0) {
                    ctx->dc->CSSetShader(ctx->cs_grid_faces, nullptr, 0);
                    ctx->dc->Dispatch((ctx->face_count + 63u) / 64u, 1, 1);
                }
                ClearBindings(ctx->dc);
            }

            if (ctx->face_count > 0) {
                ID3D11UnorderedAccessView* uavs[4] = {ctx->counts.uav, ctx->contacts.uav, ctx->crossings.uav, ctx->flags.uav};
                ID3D11ShaderResourceView* srvs[6] = {ctx->pos.srv, ctx->faces.srv, ctx->edges.srv, ctx->balls.srv, ctx->grid.srv, ctx->moves.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs, nullptr);
                ctx->dc->CSSetShaderResources(0, 6, srvs);

                if (ctx->edge_count > 0) {
                    ctx->dc->CSSetShader(ctx->cs_find_crossings, nullptr, 0);
                    ctx->dc->Dispatch((GPU_CLOTH_SEARCH_LANES * ctx->edge_count + 63u) / 64u, 1, 1);
                }
                ctx->dc->CSSetShader(ctx->cs_find_face_contacts, nullptr, 0);
                ctx->dc->Dispatch((GPU_CLOTH_SEARCH_LANES * ctx->vertex_count + 63u) / 64u, 1, 1);
                ClearBindings(ctx->dc);
            }

            {
                ID3D11UnorderedAccessView* uavs[4] = {ctx->grid.uav, ctx->flags.uav, ctx->balls.uav, ctx->counts.uav};
                ID3D11ShaderResourceView* srvs[5] = {ctx->pos.srv, nullptr, nullptr, nullptr, ctx->edges.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs, nullptr);
                ctx->dc->CSSetShaderResources(0, 5, srvs);

                UpdateRange(ctx->dc, ctx->cb_range, 0u, GPU_CLOTH_GRID_HEADERS, s, 0u);
                ctx->dc->CSSetShader(ctx->cs_clear_hash, nullptr, 0);
                ctx->dc->Dispatch(GPU_CLOTH_GRID_HEADERS / 64u, 1, 1);

                if (ctx->edge_count > 0) {
                    ctx->dc->CSSetShader(ctx->cs_grid_edges, nullptr, 0);
                    ctx->dc->Dispatch((ctx->edge_count + 63u) / 64u, 1, 1);
                }
                ClearBindings(ctx->dc);
            }

            if (ctx->edge_count > 0) {
                ID3D11UnorderedAccessView* uavs[4] = {ctx->counts.uav, ctx->contacts.uav, nullptr, ctx->flags.uav};
                ID3D11ShaderResourceView* srvs[6] = {ctx->pos.srv, nullptr, ctx->edges.srv, ctx->balls.srv, ctx->grid.srv, ctx->moves.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs, nullptr);
                ctx->dc->CSSetShaderResources(0, 6, srvs);
                ctx->dc->CSSetShader(ctx->cs_find_edge_contacts, nullptr, 0);
                ctx->dc->Dispatch((GPU_CLOTH_SEARCH_LANES * ctx->edge_count + 63u) / 64u, 1, 1);
                ClearBindings(ctx->dc);
            }

            {
                ID3D11UnorderedAccessView* uavs[4] = {nullptr, nullptr, nullptr, ctx->counts.uav};
                ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs, nullptr);
                ctx->dc->CSSetShader(ctx->cs_limit_counts, nullptr, 0);
                ctx->dc->Dispatch(1, 1, 1);
                ClearBindings(ctx->dc);
            }
        }

        // 3. Integrate
        {
            UpdateRange(ctx->dc, ctx->cb_range, 0u, ctx->vertex_count, s, 0u);
            ID3D11UnorderedAccessView* uavs[3] = {ctx->pos.uav, ctx->prev.uav, ctx->vel.uav};
            ID3D11ShaderResourceView* srvs[1] = {ctx->dyn.srv};
            ctx->dc->CSSetUnorderedAccessViews(0, 3, uavs, nullptr);
            ctx->dc->CSSetShaderResources(0, 1, srvs);
            ctx->dc->CSSetShader(ctx->cs_integrate, nullptr, 0);
            ctx->dc->Dispatch(v_groups, 1, 1);
            ClearBindings(ctx->dc);
        }

        // 4. releaseButtons
        if (ctx->pull_count > 0 && rel_cur < rel_limit) {
            UpdateRange(ctx->dc, ctx->cb_range, 0u, ctx->pull_count, s, 0u);
            ID3D11UnorderedAccessView* uavs[1] = {ctx->pos.uav};
            ID3D11ShaderResourceView* srvs[5] = {nullptr, nullptr, nullptr, ctx->pulls.srv, ctx->vel.srv};
            ctx->dc->CSSetUnorderedAccessViews(0, 1, uavs, nullptr);
            ctx->dc->CSSetShaderResources(0, 5, srvs);
            ctx->dc->CSSetShader(ctx->cs_release_buttons, nullptr, 0);
            ctx->dc->Dispatch((ctx->pull_count + 63u) / 64u, 1, 1);
            ClearBindings(ctx->dc);
            rel_cur += 1u;
        }

        // 5. Membrane (3x3 weave OR directional stretch) + bend + holdFabric + limitStretch
        bool reverse = directional && ((s0 & 1u) != 0u);
        if (woven) {
            DispatchWeaveSweep(ctx, s, false, true);
        } else {
            DispatchStretchSweep(ctx, s, reverse, false);
        }

        if (!ctx->hinge_groups.empty()) {
            ID3D11UnorderedAccessView* uavs[1] = {ctx->pos.uav};
            ID3D11ShaderResourceView* srvs[2] = {nullptr, ctx->hinges.srv};
            ctx->dc->CSSetUnorderedAccessViews(0, 1, uavs, nullptr);
            ctx->dc->CSSetShaderResources(0, 2, srvs);
            ctx->dc->CSSetShader(ctx->cs_bend, nullptr, 0);
            for (const GpuClothGroup& g : ctx->hinge_groups) {
                if (g.count == 0) continue;
                UpdateRange(ctx->dc, ctx->cb_range, g.start, g.count, s, 0u);
                ctx->dc->Dispatch((g.count + 63u) / 64u, 1, 1);
            }
            ClearBindings(ctx->dc);
        }

        if (woven) {
            DispatchWeaveSweep(ctx, s, true, false);
        } else {
            DispatchStretchSweep(ctx, s, !reverse, false);
        }

        if (drive_grab || woven) {
            if (drive_grab) DispatchHoldFabric(ctx);
            if (woven) DispatchWeaveSweep(ctx, s, false, false);
            else DispatchStretchSweep(ctx, s, false, false);

            if (drive_grab) DispatchHoldFabric(ctx);
            if (woven) DispatchWeaveSweep(ctx, s, true, false);
            else DispatchStretchSweep(ctx, s, true, false);
        }

        if (drive_grab && !woven) {
            DispatchHoldFabric(ctx);
            DispatchStretchSweep(ctx, s, false, true);
        }

        // 6. Button closures
        if (ctx->closure_count > 0) {
            ID3D11UnorderedAccessView* uavs[1] = {ctx->pos.uav};
            ID3D11ShaderResourceView* srvs[3] = {nullptr, nullptr, ctx->closures.srv};
            ctx->dc->CSSetUnorderedAccessViews(0, 1, uavs, nullptr);
            ctx->dc->CSSetShaderResources(0, 3, srvs);
            ctx->dc->CSSetShader(ctx->cs_buttons, nullptr, 0);
            ctx->dc->Dispatch((ctx->closure_count + 63u) / 64u, 1, 1);
            ClearBindings(ctx->dc);
        }

        // 7. Constrain
        {
            UpdateRange(ctx->dc, ctx->cb_range, 0u, ctx->vertex_count, s, 0u);
            ID3D11UnorderedAccessView* uavs[2] = {ctx->pos.uav, ctx->flags.uav};
            ID3D11ShaderResourceView* srvs[3] = {ctx->prev.srv, ctx->dyn.srv, ctx->planes.srv};
            ctx->dc->CSSetUnorderedAccessViews(0, 2, uavs, nullptr);
            ctx->dc->CSSetShaderResources(0, 3, srvs);
            ctx->dc->CSSetShader(ctx->cs_constrain, nullptr, 0);
            ctx->dc->Dispatch(v_groups, 1, 1);
            ClearBindings(ctx->dc);
        }

        // 8. Continuous self-collision
        if (p.self_collision_enabled != 0u) {
            // measure_start
            {
                UpdateRange(ctx->dc, ctx->cb_range, 0u, strided_threads, s, 0u);
                ID3D11UnorderedAccessView* uavs[2] = {ctx->sep_start.uav, ctx->gap_start.uav};
                ID3D11ShaderResourceView* srvs[4] = {ctx->counts.srv, ctx->contacts.srv, nullptr, ctx->prev.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 2, uavs, nullptr);
                ctx->dc->CSSetShaderResources(0, 4, srvs);
                ctx->dc->CSSetShader(ctx->cs_measure_start, nullptr, 0);
                ctx->dc->Dispatch(s_groups, 1, 1);
                ClearBindings(ctx->dc);
            }

            uint32_t together_iters = grounded ? (s0 == 0u ? kTogetherFirst : kTogetherRepeat) : kSleevePasses;
            for (uint32_t k = 0; follow && k < together_iters; ++k) {
                UpdateRange(ctx->dc, ctx->cb_range, 0u, strided_threads, s, 0u);
                ID3D11UnorderedAccessView* uavs_f[4] = {ctx->sep_start.uav, nullptr, nullptr, ctx->sum.uav};
                ID3D11ShaderResourceView* srvs_f[6] = {ctx->counts.srv, ctx->contacts.srv, nullptr, ctx->prev.srv, nullptr, ctx->led.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs_f, nullptr);
                ctx->dc->CSSetShaderResources(0, 6, srvs_f);
                ctx->dc->CSSetShader(ctx->cs_follow_together, nullptr, 0);
                ctx->dc->Dispatch(s_groups, 1, 1);
                ClearBindings(ctx->dc);

                UpdateRange(ctx->dc, ctx->cb_range, 0u, ctx->vertex_count, s, 0u);
                ID3D11UnorderedAccessView* uavs_a[3] = {nullptr, ctx->led.uav, ctx->sum.uav};
                ID3D11ShaderResourceView* srvs_a[1] = {ctx->prev.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 3, uavs_a, nullptr);
                ctx->dc->CSSetShaderResources(0, 1, srvs_a);
                ctx->dc->CSSetShader(ctx->cs_apply_together, nullptr, 0);
                ctx->dc->Dispatch(v_groups, 1, 1);
                ClearBindings(ctx->dc);
            }

            // bound_moves + untangle
            {
                UpdateRange(ctx->dc, ctx->cb_range, 0u, strided_threads, s, 0u);
                ID3D11UnorderedAccessView* uavs[3] = {ctx->touching.uav, ctx->bound.uav, ctx->sum.uav};
                ID3D11ShaderResourceView* srvs[8] = {
                    ctx->counts.srv, ctx->contacts.srv, ctx->crossings.srv,
                    ctx->edges.srv, ctx->faces.srv, ctx->pos.srv, ctx->sep_start.srv, ctx->led.srv
                };
                ctx->dc->CSSetUnorderedAccessViews(0, 3, uavs, nullptr);
                ctx->dc->CSSetShaderResources(0, 8, srvs);
                ctx->dc->CSSetShader(ctx->cs_bound_moves, nullptr, 0);
                ctx->dc->Dispatch(s_groups, 1, 1);
                ctx->dc->CSSetShader(ctx->cs_untangle, nullptr, 0);
                ctx->dc->Dispatch(s_groups, 1, 1);
                ClearBindings(ctx->dc);
            }

            // 8-pass push_apart + apply_pushes
            for (uint32_t k = 0; k < kPushPasses; ++k) {
                UpdateRange(ctx->dc, ctx->cb_range, 0u, strided_threads, s, 0u);
                ID3D11UnorderedAccessView* uavs_p[4] = {nullptr, ctx->gap_start.uav, ctx->touching.uav, ctx->sum.uav};
                ID3D11ShaderResourceView* srvs_p[6] = {
                    ctx->counts.srv, ctx->contacts.srv, ctx->pos.srv,
                    nullptr, ctx->rest_pos.srv, ctx->led.srv
                };
                ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs_p, nullptr);
                ctx->dc->CSSetShaderResources(0, 6, srvs_p);
                ctx->dc->CSSetShader(ctx->cs_self_coll, nullptr, 0);
                ctx->dc->Dispatch(s_groups, 1, 1);
                ClearBindings(ctx->dc);

                UpdateRange(ctx->dc, ctx->cb_range, 0u, ctx->vertex_count, s, 0u);
                ID3D11UnorderedAccessView* uavs_a[3] = {ctx->pos.uav, ctx->led.uav, ctx->sum.uav};
                ID3D11ShaderResourceView* srvs_a[4] = {ctx->prev.srv, ctx->searched.srv, ctx->moves.srv, ctx->bound.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 3, uavs_a, nullptr);
                ctx->dc->CSSetShaderResources(0, 4, srvs_a);
                ctx->dc->CSSetShader(ctx->cs_apply_pushes, nullptr, 0);
                ctx->dc->Dispatch(v_groups, 1, 1);
                ClearBindings(ctx->dc);
            }

            if (has_drive) {
                UpdateRange(ctx->dc, ctx->cb_range, 0u, strided_threads, s, 0u);
                ID3D11UnorderedAccessView* uavs_s[1] = {ctx->sum.uav};
                ID3D11ShaderResourceView* srvs_s[10] = {
                    ctx->counts.srv, ctx->contacts.srv, ctx->pos.srv, ctx->prev.srv,
                    nullptr, nullptr, ctx->sep_start.srv, ctx->gap_start.srv, nullptr, ctx->dyn.srv
                };
                ctx->dc->CSSetUnorderedAccessViews(0, 1, uavs_s, nullptr);
                ctx->dc->CSSetShaderResources(0, 10, srvs_s);
                ctx->dc->CSSetShader(ctx->cs_sweep_drag, nullptr, 0);
                ctx->dc->Dispatch(s_groups, 1, 1);
                ClearBindings(ctx->dc);

                ID3D11UnorderedAccessView* uavs_l[3] = {ctx->pos.uav, nullptr, ctx->sum.uav};
                ID3D11ShaderResourceView* srvs_l[5] = {ctx->prev.srv, nullptr, nullptr, nullptr, ctx->dyn.srv};
                ctx->dc->CSSetUnorderedAccessViews(0, 3, uavs_l, nullptr);
                ctx->dc->CSSetShaderResources(0, 5, srvs_l);
                ctx->dc->CSSetShader(ctx->cs_limit_drag, nullptr, 0);
                ctx->dc->Dispatch(v_groups, 1, 1);
                ClearBindings(ctx->dc);
            }
        }

        // 9. Update velocity + contact damping + internal damping
        {
            ID3D11UnorderedAccessView* uavs[3] = {ctx->pos.uav, ctx->prev.uav, ctx->vel.uav};
            ctx->dc->CSSetUnorderedAccessViews(0, 3, uavs, nullptr);
            ctx->dc->CSSetShader(ctx->cs_update_vel, nullptr, 0);
            ctx->dc->Dispatch(v_groups, 1, 1);
            ClearBindings(ctx->dc);
        }

        if (p.self_collision_enabled != 0u) {
            UpdateRange(ctx->dc, ctx->cb_range, 0u, strided_threads, s, 0u);
            ID3D11UnorderedAccessView* uavs_d[1] = {ctx->sum.uav};
            ID3D11ShaderResourceView* srvs_d[9] = {
                ctx->counts.srv, ctx->contacts.srv, ctx->pos.srv, nullptr,
                ctx->vel.srv, ctx->rest_pos.srv, nullptr, nullptr, ctx->touching.srv
            };
            ctx->dc->CSSetUnorderedAccessViews(0, 1, uavs_d, nullptr);
            ctx->dc->CSSetShaderResources(0, 9, srvs_d);
            ctx->dc->CSSetShader(ctx->cs_damp_contacts, nullptr, 0);
            ctx->dc->Dispatch(s_groups, 1, 1);
            ClearBindings(ctx->dc);

            ID3D11UnorderedAccessView* uavs_a[4] = {ctx->vel.uav, ctx->flags.uav, ctx->bound.uav, ctx->sum.uav};
            ID3D11ShaderResourceView* srvs_a[1] = {ctx->pos.srv};
            ctx->dc->CSSetUnorderedAccessViews(0, 4, uavs_a, nullptr);
            ctx->dc->CSSetShaderResources(0, 1, srvs_a);
            ctx->dc->CSSetShader(ctx->cs_apply_damping, nullptr, 0);
            ctx->dc->Dispatch(v_groups, 1, 1);
            ClearBindings(ctx->dc);
        }

        if (p.internal_damping > 0.0f && !ctx->edge_groups.empty()) {
            ID3D11UnorderedAccessView* uavs[3] = {nullptr, nullptr, ctx->vel.uav};
            ID3D11ShaderResourceView* srvs[1] = {ctx->edges.srv};
            ctx->dc->CSSetUnorderedAccessViews(0, 3, uavs, nullptr);
            ctx->dc->CSSetShaderResources(0, 1, srvs);
            ctx->dc->CSSetShader(ctx->cs_damp_internal, nullptr, 0);
            for (const GpuClothGroup& g : ctx->edge_groups) {
                if (g.count == 0) continue;
                UpdateRange(ctx->dc, ctx->cb_range, g.start, g.count, s, 0u);
                ctx->dc->Dispatch((g.count + 63u) / 64u, 1, 1);
            }
            ClearBindings(ctx->dc);
        }
    }

    D3D11_BOX copy_box{0, 0, 0, ctx->vertex_count * 16u, 1, 1};
    ctx->dc->CopySubresourceRegion(ctx->staging_pos, 0, 0, 0, 0, ctx->pos.buf, 0, &copy_box);
    D3D11_MAPPED_SUBRESOURCE mapped{};
    if (FAILED(ctx->dc->Map(ctx->staging_pos, 0, D3D11_MAP_READ, 0, &mapped))) return 0;
    const float* pos_ptr = static_cast<const float*>(mapped.pData);
    for (uint32_t i = 0; i < ctx->vertex_count; ++i) {
        out_positions_xyz[i * 3 + 0] = pos_ptr[i * 4 + 0];
        out_positions_xyz[i * 3 + 1] = pos_ptr[i * 4 + 1];
        out_positions_xyz[i * 3 + 2] = pos_ptr[i * 4 + 2];
    }
    ctx->dc->Unmap(ctx->staging_pos, 0);

    if (out_velocities_xyz) {
        ctx->dc->CopySubresourceRegion(ctx->staging_vel, 0, 0, 0, 0, ctx->vel.buf, 0, &copy_box);
        if (SUCCEEDED(ctx->dc->Map(ctx->staging_vel, 0, D3D11_MAP_READ, 0, &mapped))) {
            const float* vel_ptr = static_cast<const float*>(mapped.pData);
            for (uint32_t i = 0; i < ctx->vertex_count; ++i) {
                out_velocities_xyz[i * 3 + 0] = vel_ptr[i * 4 + 0];
                out_velocities_xyz[i * 3 + 1] = vel_ptr[i * 4 + 1];
                out_velocities_xyz[i * 3 + 2] = vel_ptr[i * 4 + 2];
            }
            ctx->dc->Unmap(ctx->staging_vel, 0);
        }
    }

    if (out_touched) {
        D3D11_BOX flag_box{0, 0, 0, ctx->vertex_count * 4u, 1, 1};
        ctx->dc->CopySubresourceRegion(ctx->staging_flags, 0, 0, 0, 0, ctx->flags.buf, 0, &flag_box);
        if (SUCCEEDED(ctx->dc->Map(ctx->staging_flags, 0, D3D11_MAP_READ, 0, &mapped))) {
            const uint32_t* flags_ptr = static_cast<const uint32_t*>(mapped.pData);
            for (uint32_t i = 0; i < ctx->vertex_count; ++i) {
                out_touched[i] = ((flags_ptr[i] & 6u) != 0u) ? 1u : 0u;
            }
            ctx->dc->Unmap(ctx->staging_flags, 0);
        }
    }
    return 1;
#else
    (void)raw; (void)in_params; (void)vertex_dyn; (void)planes;
    (void)grip_items; (void)grip_count; (void)substeps;
    (void)out_positions_xyz; (void)out_velocities_xyz; (void)out_touched;
    return 0;
#endif
}

} // extern "C"
