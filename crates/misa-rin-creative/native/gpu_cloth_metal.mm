// MisaRin2 HandRef M3 macOS + iOS 原生 Metal Compute 布料物理引擎后端（1:1 对齐 HandRef WGSL 管线）
// 同时支持 target_os = "macos" 与 target_os = "ios"，零第三方依赖。

#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <TargetConditionals.h>

#include "gpu_cloth_abi.h"

#include <algorithm>
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <vector>

__asm__(".linker_option \"-lc++\"");

namespace {

static constexpr uint32_t kTogetherFirst = 16u;
static constexpr uint32_t kTogetherRepeat = 4u;
static constexpr uint32_t kSleevePasses = 6u;
static constexpr uint32_t kPushPasses = 8u;

struct alignas(16) MetalDispatchRange {
    uint32_t start;
    uint32_t count;
    uint32_t substep;
    uint32_t flags;
};

static_assert(sizeof(MetalDispatchRange) == 16, "MetalDispatchRange must be 16 bytes");

static const char* const kMetalClothShaderSource = R"MSL(
#include <metal_stdlib>
using namespace metal;

constant uint NO_VERTEX = 0xFFFFFFFFu;
constant uint FREE_BOUND = 0xFFFFFFFFu;
constant uint EDGE_EDGE = 0x80000000u;
constant uint GRID_TABLE = 16384u;
constant uint GRID_HEADERS = 32768u;
constant uint SEARCH_LANES = 4u;

constant uint CROWDED = 1u;
constant uint TANGLED = 2u;
constant uint TOUCHED = 4u;

constant float TAU = 6.283185307179586f;
constant float PI = 3.141592653589793f;
constant float GRIP_PRESSURE = 3000.0f;
constant float PARALLEL_SIN = 0.05f;
constant float FOLDED_RATIO = 0.85f;
constant float FIXED_POS = 1e8f;
constant float FIXED_SPEED = 1e5f;
constant float SHARE_GAP = 0.9f;
constant float DRIFT_RATIO = 0.2f;
constant float GRAZING_SIN = 0.2f;
constant float SUBSTEP_REF = 0.0016666667f;

struct ClothParams {
    packed_float3 gravity;
    float h;

    float drag;
    float tension;
    float compression;
    float bend_scale;

    float crease;
    float thickness;
    float friction;
    float floor_y;

    float internal_damping;
    float self_distance;
    float recovery;
    float grip_travel_limit;

    float stool_z;
    float stool_radius;
    float stool_round;
    float stool_from;

    float stool_to;
    float board_x;
    float board_y;
    float board_z;

    float board_round;
    float shank_length;
    float density;
    float release_force;

    uint vertex_count;
    uint edge_count;
    uint hinge_count;
    uint closure_count;

    uint edge_group_count;
    uint hinge_group_count;
    uint collar_start;
    uint substeps;

    float cell_size;
    uint grid_table_size;
    uint self_collision_enabled;
    uint has_floor;

    float release_step;
    float release_steps;
    uint stretch_iters;
    uint substep_index;

    packed_float3 grip_goal;
    uint grip_count;

    float slack;
    float untangle;
    float longest_edge;
    float travel;

    float search_interval;
    float vertex_cell;
    float face_cell;
    float edge_cell;

    float placket_gap;
    float compressed_gap;
    uint face_count;
    uint pull_count;

    uint weave_count;
    uint contact_capacity;
    uint crossing_capacity;
    uint sim_flags;
};

struct DispatchRange {
    uint start;
    uint count;
    uint substep;
    uint flags;
};

struct ClothEdge {
    uint v0;
    uint v1;
    uint opp0;
    uint opp1;
    float rest_len;
    float inv_mass0;
    float inv_mass1;
    float stiffness;
};

struct ClothHinge {
    uint e0;
    uint e1;
    uint w0;
    uint w1;
    float compliance_ratio;
    float yield_mult;
    float rest_angle;
    float pad0;
};

struct ClothWeaveElement {
    uint v0;
    uint v1;
    uint v2;
    float lambda_u;
    float du0;
    float du1;
    float du2;
    float lambda_v;
    float dv0;
    float dv1;
    float dv2;
    float lambda_s;
    float4 alpha;
};

struct ClothClosure {
    uint button_v;
    uint eye_v;
    uint left_v;
    uint right_v;
    uint down_v;
    uint up_v;
    float slot_half;
    float slot_radius;
};

struct ClothPlane {
    packed_float3 normal;
    float offset;
    packed_float3 sweep;
    float active;
};

struct ClothVertexDyn {
    packed_float3 anchor;
    float backstop;
    packed_float3 anchor_normal;
    float leash;
    packed_float3 carried;
    float pad0;
    packed_float3 slide;
    float pad1;
    packed_float3 push;
    float pad2;
};

struct ClothGripItem {
    uint vertex_idx;
    float weight;
    uint pad0;
    uint pad1;
};

struct ClothMove {
    float4 led;
    float4 own;
};

static_assert(sizeof(ClothParams) == 256, "MSL ClothParams must be 256 bytes");
static_assert(sizeof(DispatchRange) == 16, "MSL DispatchRange must be 16 bytes");
static_assert(sizeof(ClothEdge) == 32, "MSL ClothEdge must be 32 bytes");
static_assert(sizeof(ClothHinge) == 32, "MSL ClothHinge must be 32 bytes");
static_assert(sizeof(ClothWeaveElement) == 64, "MSL ClothWeaveElement must be 64 bytes");
static_assert(sizeof(ClothClosure) == 32, "MSL ClothClosure must be 32 bytes");
static_assert(sizeof(ClothPlane) == 32, "MSL ClothPlane must be 32 bytes");
static_assert(sizeof(ClothVertexDyn) == 80, "MSL ClothVertexDyn must be 80 bytes");
static_assert(sizeof(ClothGripItem) == 16, "MSL ClothGripItem must be 16 bytes");
static_assert(sizeof(ClothMove) == 32, "MSL ClothMove must be 32 bytes");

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

static inline float3 limited_vec(float3 dv, float lim) {
    return dv * min(1.0f, lim / max(1e-9f, length(dv)));
}

static inline float3 within_sphere(float3 p, float3 center, float radius) {
    float3 away = p - center;
    return center + away * min(1.0f, radius / max(length(away), 1e-12f));
}

static inline float grip_travel(constant ClothParams& params) {
    return min(0.5f * params.self_distance, params.travel / max(params.search_interval, 1.0f));
}

static inline float3 grip_step(float3 center, constant ClothParams& params) {
    float3 offset = (float3(params.grip_goal) - center) * (1.0f - exp(-100.0f * params.h));
    return limited_vec(offset, min(grip_travel(params), params.grip_travel_limit));
}

static inline float3 apply_rest(float3 p, float3 from_p, float3 normal, float depth, float3 drift, float friction) {
    float3 out_p = p + normal * depth;
    float3 moved = out_p - from_p - drift;
    float3 sl = moved - normal * dot(moved, normal);
    float dist = length(sl);
    if (dist <= 1e-12f) {
        return out_p;
    }
    return out_p - sl * min(1.0f, friction * depth / dist);
}

static inline float3 on_board(float3 p, float3 prev_p, float top, float3 drift, constant ClothParams& params) {
    float r = params.board_round;
    float3 delta = p - float3(0.0f, top - params.board_y, params.stool_z);
    float3 q = abs(delta) - float3(params.board_x, params.board_y, params.board_z) + r;
    float3 outside = max(q, float3(0.0f));
    float d = length(outside);
    float nearest = max(q.x, max(q.y, q.z));
    float depth = params.thickness + r - d - min(nearest, 0.0f);
    if (depth <= 0.0f) {
        return p;
    }
    float3 n = float3(0.0f, 1.0f, 0.0f);
    if (d > 0.0f) {
        n = outside / d;
    } else if (nearest == q.x) {
        n = float3(1.0f, 0.0f, 0.0f);
    } else if (nearest == q.z) {
        n = float3(0.0f, 0.0f, 1.0f);
    }
    float3 sgn = float3(
        delta.x >= 0.0f ? 1.0f : -1.0f,
        delta.y >= 0.0f ? 1.0f : -1.0f,
        delta.z >= 0.0f ? 1.0f : -1.0f
    );
    return apply_rest(p, prev_p, n * sgn, depth, drift, params.friction);
}

static inline float3 board_correction(float3 p, uint substep, constant ClothParams& params) {
    if (params.board_round > 0.0f) {
        float top = mix(params.stool_from, params.stool_to, float(substep) / max(1.0f, float(params.substeps)));
        if (top > params.floor_y && fabs(p.y - top + params.board_y) < params.board_y + params.thickness) {
            return on_board(p, p, top, float3(0.0f), params) - p;
        }
    }
    return float3(0.0f);
}

static inline int3 cell_of(float3 p, float size) {
    return int3(floor(p / max(size, 1e-4f)));
}

static inline uint bucket_of(int3 c) {
    return ((uint(c.x) * 92837111u) ^ (uint(c.y) * 689287499u) ^ (uint(c.z) * 283923481u)) & (GRID_TABLE - 1u);
}

static inline int3 neighbor_offset(uint k) {
    return int3(int(k % 3u) - 1, int((k / 3u) % 3u) - 1, int(k / 9u) - 1);
}

static inline void enroll_item(uint item, int3 cell, float radius, device atomic_uint* grid) {
    uint bucket = bucket_of(cell);
    uint prev = atomic_exchange_explicit(&grid[bucket], item + 1u, memory_order_relaxed);
    atomic_store_explicit(&grid[GRID_HEADERS + item], prev, memory_order_relaxed);
    if (radius > 0.0f) {
        atomic_fetch_max_explicit(&grid[GRID_TABLE + bucket], as_type<uint>(radius), memory_order_relaxed);
    }
}

static inline uint first_in(int3 cell, device atomic_uint* grid) {
    return atomic_load_explicit(&grid[bucket_of(cell)], memory_order_relaxed);
}

static inline uint next_of(uint n, device atomic_uint* grid) {
    return atomic_load_explicit(&grid[GRID_HEADERS + n - 1u], memory_order_relaxed);
}

static inline bool in_reach(float3 center, int3 cell, float size, float radius, device atomic_uint* grid) {
    float3 d = max(abs(center - (float3(cell) + 0.5f) * size) - 0.5f * size, float3(0.0f));
    float max_r = as_type<float>(atomic_load_explicit(&grid[GRID_TABLE + bucket_of(cell)], memory_order_relaxed));
    float reach = radius + max_r;
    return dot(d, d) <= reach * reach;
}

static inline bool near_ball(float4 own, float4 ball, float reach, int3 cell, float size) {
    float3 d = own.xyz - ball.xyz;
    float far = own.w + ball.w + reach;
    return dot(d, d) <= far * far && all(cell_of(ball.xyz, size) == cell);
}

static inline bool is_crowded(uint v, device atomic_uint* flags) {
    return (atomic_load_explicit(&flags[v], memory_order_relaxed) & CROWDED) != 0u;
}

static inline bool is_tangled(uint v, device atomic_uint* flags) {
    return (atomic_load_explicit(&flags[v], memory_order_relaxed) & TANGLED) != 0u;
}

static inline float apart_move(uint a, uint b, const device ClothMove* moves) {
    float3 p = moves[a].own.xyz;
    float3 q = moves[b].own.xyz;
    return distance(moves[a].led.xyz, moves[b].led.xyz) + max(distance(p, q), max(length(p), length(q)));
}

static inline Gap face_gap(float3 p, float3 a, float3 b, float3 c, bool inside) {
    Gap out{float3(0.0f), 0.0f, float4(0.0f), false};
    float3 u = b - a;
    float3 v = c - a;
    float3 w = p - a;
    float3 n = cross(u, v);
    float l = length(n);
    if (l < 1e-9f) {
        return out;
    }
    out.normal = n / l;
    float beta = dot(cross(w, v), out.normal) / l;
    float gamma = dot(cross(u, w), out.normal) / l;
    out.weight = float4(1.0f, beta + gamma - 1.0f, -beta, -gamma);
    out.distance = dot(w, out.normal);
    out.valid = !inside || (beta >= 0.0f && gamma >= 0.0f && beta + gamma <= 1.0f);
    return out;
}

static inline Gap edge_gap(float3 a, float3 b, float3 p, float3 q, bool inside) {
    Gap out{float3(0.0f), 0.0f, float4(0.0f), false};
    float3 u = b - a;
    float3 v = q - p;
    float3 r = a - p;
    float uu = dot(u, u);
    float vv = dot(v, v);
    float uv = dot(u, v);
    float3 n = cross(u, v);
    float n2 = dot(n, n);
    if (n2 <= PARALLEL_SIN * PARALLEL_SIN * uu * vv) {
        return out;
    }
    float s = (uv * dot(v, r) - vv * dot(u, r)) / n2;
    float t = (uu * dot(v, r) - uv * dot(u, r)) / n2;
    out.normal = n / sqrt(n2);
    out.distance = dot(r, out.normal);
    out.weight = float4(1.0f - s, s, t - 1.0f, -t);
    out.valid = !inside || (s >= 0.0f && s <= 1.0f && t >= 0.0f && t <= 1.0f);
    return out;
}

static inline Gap measure_gap(bool ee, float3 a, float3 b, float3 c, float3 d, bool inside) {
    return ee ? edge_gap(a, b, c, d, inside) : face_gap(a, b, c, d, inside);
}

static inline float segment_distance(float3 a, float3 b, float3 p, float3 q) {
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
    if (n2 > 1e-6f * uu * vv) {
        s = clamp((uv * vr - ur * vv) / n2, 0.0f, 1.0f);
    }
    float t = (vv > 1e-18f) ? ((uv * s + vr) / max(vv, 1e-18f)) : 0.0f;
    if (t < 0.0f || t > 1.0f) {
        t = clamp(t, 0.0f, 1.0f);
        s = (uu > 1e-18f) ? clamp((uv * t - ur) / max(uu, 1e-18f), 0.0f, 1.0f) : 0.0f;
    }
    return length(r + u * s - v * t);
}

static inline float point_segment_distance(float3 p, float3 a, float3 b) {
    float3 u = b - a;
    float uu = dot(u, u);
    float t = (uu > 1e-18f) ? clamp(dot(p - a, u) / max(uu, 1e-18f), 0.0f, 1.0f) : 0.0f;
    return length(p - a - u * t);
}

static inline float triangle_distance(float3 p, float3 a, float3 b, float3 c) {
    Gap g = face_gap(p, a, b, c, true);
    if (g.valid) {
        return fabs(g.distance);
    }
    return min(point_segment_distance(p, a, b), min(point_segment_distance(p, b, c), point_segment_distance(p, c, a)));
}

static inline float separation_dist(bool ee, float3 a, float3 b, float3 c, float3 d) {
    return ee ? segment_distance(a, b, c, d) : triangle_distance(a, b, c, d);
}

static inline float spread_dist(bool ee, float3 a, float3 b, float3 c, float3 d) {
    float first = max(distance(a, c), distance(a, d));
    return max(first, ee ? max(distance(b, c), distance(b, d)) : distance(a, b));
}

static inline Hit pierce_tri(float3 a, float3 b, float3 p, float3 q, float3 r) {
    Hit out{float3(0.0f), 0.0f, float3(0.0f), false};
    float3 u = q - p;
    float3 v = r - p;
    float3 n = cross(u, v);
    float l = length(n);
    if (l < 1e-9f) {
        return out;
    }
    out.normal = n / l;
    float da = dot(out.normal, a - p);
    float db = dot(out.normal, b - p);
    if (da * db >= 0.0f) {
        return out;
    }
    out.s = da / (da - db);
    float3 w = mix(a, b, out.s) - p;
    float kq = dot(cross(w, v), out.normal) / l;
    float kr = dot(cross(u, w), out.normal) / l;
    out.weight = float3(1.0f - kq - kr, kq, kr);
    out.valid = (kq >= 0.0f && kr >= 0.0f && kq + kr <= 1.0f);
    return out;
}

static inline void accumulate_sum(uint v, float3 by, float unit, device atomic_int* sum) {
    int3 q = int3(rint(by * unit));
    atomic_fetch_add_explicit(&sum[v * 4u + 0u], q.x, memory_order_relaxed);
    atomic_fetch_add_explicit(&sum[v * 4u + 1u], q.y, memory_order_relaxed);
    atomic_fetch_add_explicit(&sum[v * 4u + 2u], q.z, memory_order_relaxed);
    atomic_fetch_add_explicit(&sum[v * 4u + 3u], 1, memory_order_relaxed);
}

static inline float3 collect_sum(uint v, float unit, device atomic_int* sum) {
    if (atomic_load_explicit(&sum[v * 4u + 3u], memory_order_relaxed) == 0) {
        return float3(0.0f);
    }
    int qx = atomic_exchange_explicit(&sum[v * 4u + 0u], 0, memory_order_relaxed);
    int qy = atomic_exchange_explicit(&sum[v * 4u + 1u], 0, memory_order_relaxed);
    int qz = atomic_exchange_explicit(&sum[v * 4u + 2u], 0, memory_order_relaxed);
    int n = atomic_exchange_explicit(&sum[v * 4u + 3u], 0, memory_order_relaxed);
    return float3(float(qx), float(qy), float(qz)) / (unit * float(max(n, 1)));
}

kernel void cloth_init_frame(
    constant ClothParams& params [[buffer(0)]],
    const device ClothPlane* planes [[buffer(1)]],
    device atomic_uint* flags [[buffer(2)]],
    device atomic_uint* bound [[buffer(3)]],
    device atomic_int* sum [[buffer(4)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    uint f = (planes[gid].active > 0.5f) ? TOUCHED : 0u;
    atomic_store_explicit(&flags[gid], f, memory_order_relaxed);
    atomic_store_explicit(&bound[gid], FREE_BOUND, memory_order_relaxed);
    atomic_store_explicit(&sum[gid * 4u + 0u], 0, memory_order_relaxed);
    atomic_store_explicit(&sum[gid * 4u + 1u], 0, memory_order_relaxed);
    atomic_store_explicit(&sum[gid * 4u + 2u], 0, memory_order_relaxed);
    atomic_store_explicit(&sum[gid * 4u + 3u], 0, memory_order_relaxed);
}

kernel void cloth_pull_fabric(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    device float4* vel [[buffer(2)]],
    const device ClothGripItem* grip_items [[buffer(3)]],
    device float4* grip_state [[buffer(4)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid != 0u || params.grip_count == 0u) return;
    float3 center = float3(0.0f);
    float3 motion = float3(0.0f);
    for (uint i = 0u; i < params.grip_count; ++i) {
        uint v = grip_items[i].vertex_idx;
        float w = grip_items[i].weight;
        if (v < params.vertex_count) {
            center += pos[v].xyz * w;
            motion += vel[v].xyz * w;
        }
    }
    float3 delta = grip_step(center, params);
    float lim = GRIP_PRESSURE * params.friction * params.h / max(params.density, 1e-4f);
    float3 dv = limited_vec(delta / max(params.h, 1e-6f) - motion, lim);
    grip_state[0] = float4(dv, lim);
    for (uint i = 0u; i < params.grip_count; ++i) {
        uint v = grip_items[i].vertex_idx;
        float w = grip_items[i].weight;
        if (v < params.vertex_count && pos[v].w > 0.0f && w > 0.0f) {
            vel[v] = float4(vel[v].xyz + dv, 0.0f);
        }
    }
}

kernel void cloth_hold_fabric(
    constant ClothParams& params [[buffer(0)]],
    device float4* pos [[buffer(1)]],
    const device float4* prev_pos [[buffer(2)]],
    const device ClothGripItem* grip_items [[buffer(3)]],
    device float4* grip_state [[buffer(4)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid != 0u || params.grip_count == 0u) return;
    float3 start_p = float3(0.0f);
    float3 now_p = float3(0.0f);
    for (uint i = 0u; i < params.grip_count; ++i) {
        uint v = grip_items[i].vertex_idx;
        float w = grip_items[i].weight;
        if (v < params.vertex_count) {
            start_p += prev_pos[v].xyz * w;
            now_p += pos[v].xyz * w;
        }
    }
    float4 applied = grip_state[0];
    float3 dv = (start_p + grip_step(start_p, params) - now_p) / max(params.h, 1e-6f);
    float3 total = limited_vec(applied.xyz + dv, applied.w);
    float3 corr = (total - applied.xyz) * params.h;
    grip_state[0] = float4(total, applied.w);
    for (uint i = 0u; i < params.grip_count; ++i) {
        uint v = grip_items[i].vertex_idx;
        float w = grip_items[i].weight;
        if (v < params.vertex_count && pos[v].w > 0.0f && w > 0.0f) {
            pos[v] = float4(pos[v].xyz + corr, pos[v].w);
        }
    }
}

kernel void cloth_follow_anchors(
    constant ClothParams& params [[buffer(0)]],
    const device ClothVertexDyn* dyn [[buffer(1)]],
    device float4* led [[buffer(2)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid < params.vertex_count) {
        led[gid] = float4(float3(dyn[gid].carried), 0.0f);
    }
}

kernel void cloth_follow_drag(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    const device float4* vel [[buffer(2)]],
    const device ClothVertexDyn* dyn [[buffer(3)]],
    device float4* led [[buffer(4)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    float3 base = float3(dyn[gid].carried);
    float3 disp = within_sphere(vel[gid].xyz * params.h, base, grip_travel(params));
    led[gid] = float4((pos[gid].w > 0.0f) ? disp : base, 0.0f);
}

kernel void cloth_transport(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    const device float4* pos [[buffer(2)]],
    const device ClothEdge* edges [[buffer(3)]],
    device float4* led [[buffer(4)]],
    uint gid [[thread_position_in_grid]]
) {
    (void)params;
    if (gid >= range.count) return;
    ClothEdge e = edges[range.start + gid];
    float wsum = e.inv_mass0 + e.inv_mass1;
    if (wsum <= 1e-12f) return;
    float3 edge_v = pos[e.v0].xyz - pos[e.v1].xyz;
    float3 next_v = edge_v + led[e.v0].xyz - led[e.v1].xyz;
    float l = length(next_v);
    float extra = l - max(length(edge_v), e.rest_len);
    if (extra <= 0.0f || l <= 1e-12f) return;
    float3 corr = next_v * (extra / (l * wsum));
    if (e.inv_mass0 > 0.0f) led[e.v0] = float4(led[e.v0].xyz - corr * e.inv_mass0, led[e.v0].w);
    if (e.inv_mass1 > 0.0f) led[e.v1] = float4(led[e.v1].xyz + corr * e.inv_mass1, led[e.v1].w);
}

kernel void cloth_predict_moves(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    const device float4* vel [[buffer(2)]],
    const device float4* led [[buffer(3)]],
    device ClothMove* moves [[buffer(4)]],
    device float4* searched [[buffer(5)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    float3 together = led[gid].xyz * params.search_interval;
    float3 own = vel[gid].xyz * params.h * params.search_interval - together;
    float sc = min(1.0f, params.travel / max(length(own), 1e-12f));
    moves[gid] = ClothMove{float4(together, 0.0f), float4(own * sc, 0.0f)};
    searched[gid] = pos[gid];
}

kernel void cloth_clear_counts(
    device atomic_uint* counts [[buffer(0)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid == 0u) {
        atomic_store_explicit(&counts[0], 0u, memory_order_relaxed);
        atomic_store_explicit(&counts[1], 0u, memory_order_relaxed);
    }
}

kernel void cloth_clear_hash(
    constant DispatchRange& range [[buffer(0)]],
    device atomic_uint* grid [[buffer(1)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid < range.count) {
        atomic_store_explicit(&grid[gid], 0u, memory_order_relaxed);
    }
}

kernel void cloth_build_hash(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    device atomic_uint* grid [[buffer(2)]],
    device atomic_uint* flags [[buffer(3)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    atomic_fetch_and_explicit(&flags[gid], TOUCHED, memory_order_relaxed);
    enroll_item(gid, cell_of(pos[gid].xyz, params.vertex_cell), 0.0f, grid);
}

kernel void cloth_find_crowded(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    const device float4* rest_pos [[buffer(2)]],
    const device ClothMove* moves [[buffer(3)]],
    device atomic_uint* grid [[buffer(4)]],
    device atomic_uint* flags [[buffer(5)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    if (rest_pos[gid].w <= 0.0f || gid >= params.collar_start) {
        atomic_fetch_or_explicit(&flags[gid], CROWDED, memory_order_relaxed);
        return;
    }
    float3 p = pos[gid].xyz;
    int3 home = cell_of(p, params.vertex_cell);
    float half2 = params.longest_edge * params.longest_edge * 0.5f;
    for (uint k = 0u; k < 27u; ++k) {
        for (uint n = first_in(home + neighbor_offset(k), grid); n != 0u; n = next_of(n, grid)) {
            uint j = n - 1u;
            float3 d = p - pos[j].xyz;
            float d2 = dot(d, d);
            float3 r = (rest_pos[gid].xyz - rest_pos[j].xyz) * max(rest_pos[gid].w, rest_pos[j].w);
            if (j < params.collar_start && d2 >= FOLDED_RATIO * FOLDED_RATIO * dot(r, r)) {
                continue;
            }
            float reach = params.self_distance + params.slack + apart_move(gid, j, moves);
            if (d2 <= reach * reach + half2) {
                atomic_fetch_or_explicit(&flags[gid], CROWDED, memory_order_relaxed);
                return;
            }
        }
    }
}

kernel void cloth_grid_faces(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    const device uint4* faces [[buffer(2)]],
    device atomic_uint* flags [[buffer(3)]],
    device float4* balls [[buffer(4)]],
    device atomic_uint* grid [[buffer(5)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.face_count) return;
    uint3 f = faces[gid].xyz;
    if (is_crowded(f.x, flags) || is_crowded(f.y, flags) || is_crowded(f.z, flags)) {
        float3 a = pos[f.x].xyz;
        float3 b = pos[f.y].xyz;
        float3 c = pos[f.z].xyz;
        float3 center = (a + b + c) / 3.0f;
        float rad = max(distance(a, center), max(distance(b, center), distance(c, center)));
        balls[gid] = float4(center, rad);
        enroll_item(gid, cell_of(center, params.face_cell), rad, grid);
    }
}

kernel void cloth_find_crossings(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    const device ClothEdge* edges [[buffer(2)]],
    const device uint4* faces [[buffer(3)]],
    const device float4* balls [[buffer(4)]],
    device atomic_uint* grid [[buffer(5)]],
    device atomic_uint* flags [[buffer(6)]],
    device atomic_uint* counts [[buffer(7)]],
    device uint2* crossings [[buffer(8)]],
    uint gid [[thread_position_in_grid]]
) {
    uint i = gid / SEARCH_LANES;
    if (i >= params.edge_count) return;
    ClothEdge e = edges[i];
    if (!is_crowded(e.v0, flags) && !is_crowded(e.v1, flags)) return;
    float3 pa = pos[e.v0].xyz;
    float3 pb = pos[e.v1].xyz;
    float4 own = float4((pa + pb) * 0.5f, distance(pa, pb) * 0.5f);
    int3 home = cell_of(own.xyz, params.face_cell);
    for (uint k = gid % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
        int3 cell = home + neighbor_offset(k);
        if (!in_reach(own.xyz, cell, params.face_cell, own.w, grid)) continue;
        for (uint n = first_in(cell, grid); n != 0u; n = next_of(n, grid)) {
            uint item = n - 1u;
            if (!near_ball(own, balls[item], 0.0f, cell, params.face_cell)) continue;
            uint3 f = faces[item].xyz;
            if (f.x == e.v0 || f.y == e.v0 || f.z == e.v0 ||
                f.x == e.v1 || f.y == e.v1 || f.z == e.v1 ||
                !pierce_tri(pa, pb, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz).valid) {
                continue;
            }
            uint at = atomic_fetch_add_explicit(&counts[1], 1u, memory_order_relaxed);
            if (at < params.crossing_capacity) {
                crossings[at] = uint2(i, item);
            }
            atomic_fetch_or_explicit(&flags[f.x], TANGLED, memory_order_relaxed);
            atomic_fetch_or_explicit(&flags[f.y], TANGLED, memory_order_relaxed);
            atomic_fetch_or_explicit(&flags[f.z], TANGLED, memory_order_relaxed);
            atomic_fetch_or_explicit(&flags[e.v0], TANGLED, memory_order_relaxed);
            atomic_fetch_or_explicit(&flags[e.v1], TANGLED, memory_order_relaxed);
        }
    }
}

kernel void cloth_find_face_contacts(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    const device uint4* faces [[buffer(2)]],
    const device float4* balls [[buffer(3)]],
    const device ClothMove* moves [[buffer(4)]],
    device atomic_uint* grid [[buffer(5)]],
    device atomic_uint* flags [[buffer(6)]],
    device atomic_uint* counts [[buffer(7)]],
    device uint4* contacts [[buffer(8)]],
    uint gid [[thread_position_in_grid]]
) {
    uint p = gid / SEARCH_LANES;
    if (p >= params.vertex_count || !is_crowded(p, flags)) return;
    float4 own = float4(pos[p].xyz, 0.0f);
    float widest = params.self_distance + params.slack + 2.0f * params.travel;
    int3 home = cell_of(own.xyz, params.face_cell);
    for (uint k = gid % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
        int3 cell = home + neighbor_offset(k);
        if (!in_reach(own.xyz, cell, params.face_cell, widest, grid)) continue;
        for (uint n = first_in(cell, grid); n != 0u; n = next_of(n, grid)) {
            uint item = n - 1u;
            if (!near_ball(own, balls[item], widest, cell, params.face_cell)) continue;
            uint3 f = faces[item].xyz;
            if (f.x == p || f.y == p || f.z == p) continue;
            float reach = params.self_distance + params.slack +
                          max(apart_move(p, f.x, moves), max(apart_move(p, f.y, moves), apart_move(p, f.z, moves)));
            if (triangle_distance(own.xyz, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz) <= reach) {
                if (!(is_tangled(p, flags) && is_tangled(f.x, flags) && is_tangled(f.y, flags) && is_tangled(f.z, flags))) {
                    uint at = atomic_fetch_add_explicit(&counts[0], 1u, memory_order_relaxed);
                    if (at < params.contact_capacity) {
                        contacts[at] = uint4(p, f);
                    }
                }
            }
        }
    }
}

kernel void cloth_grid_edges(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    const device ClothEdge* edges [[buffer(2)]],
    device atomic_uint* flags [[buffer(3)]],
    device float4* balls [[buffer(4)]],
    device atomic_uint* grid [[buffer(5)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.edge_count) return;
    ClothEdge e = edges[gid];
    if (is_crowded(e.v0, flags) || is_crowded(e.v1, flags)) {
        float3 a = pos[e.v0].xyz;
        float3 b = pos[e.v1].xyz;
        float4 ball = float4((a + b) * 0.5f, distance(a, b) * 0.5f);
        balls[gid] = ball;
        enroll_item(gid, cell_of(ball.xyz, params.edge_cell), ball.w, grid);
    }
}

kernel void cloth_find_edge_contacts(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    const device ClothEdge* edges [[buffer(2)]],
    const device float4* balls [[buffer(3)]],
    const device ClothMove* moves [[buffer(4)]],
    device atomic_uint* grid [[buffer(5)]],
    device atomic_uint* flags [[buffer(6)]],
    device atomic_uint* counts [[buffer(7)]],
    device uint4* contacts [[buffer(8)]],
    uint gid [[thread_position_in_grid]]
) {
    uint i = gid / SEARCH_LANES;
    if (i >= params.edge_count) return;
    ClothEdge e = edges[i];
    if (!is_crowded(e.v0, flags) && !is_crowded(e.v1, flags)) return;
    float4 own = balls[i];
    float widest = params.self_distance + params.slack + 2.0f * params.travel;
    int3 home = cell_of(own.xyz, params.edge_cell);
    for (uint k = gid % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
        int3 cell = home + neighbor_offset(k);
        if (!in_reach(own.xyz, cell, params.edge_cell, own.w + widest, grid)) continue;
        for (uint n = first_in(cell, grid); n != 0u; n = next_of(n, grid)) {
            uint item = n - 1u;
            if (item <= i || !near_ball(own, balls[item], widest, cell, params.edge_cell)) continue;
            ClothEdge f = edges[item];
            if (f.v0 == e.v0 || f.v1 == e.v0 || f.v0 == e.v1 || f.v1 == e.v1) continue;
            float reach = params.self_distance + params.slack +
                          max(max(apart_move(e.v0, f.v0, moves), apart_move(e.v0, f.v1, moves)),
                              max(apart_move(e.v1, f.v0, moves), apart_move(e.v1, f.v1, moves)));
            if (segment_distance(pos[e.v0].xyz, pos[e.v1].xyz, pos[f.v0].xyz, pos[f.v1].xyz) <= reach) {
                if (!(is_tangled(e.v0, flags) && is_tangled(e.v1, flags) && is_tangled(f.v0, flags) && is_tangled(f.v1, flags))) {
                    uint at = atomic_fetch_add_explicit(&counts[0], 1u, memory_order_relaxed);
                    if (at < params.contact_capacity) {
                        contacts[at] = uint4(e.v0 | EDGE_EDGE, e.v1, f.v0, f.v1);
                    }
                }
            }
        }
    }
}

kernel void cloth_limit_counts(
    constant ClothParams& params [[buffer(0)]],
    device atomic_uint* counts [[buffer(1)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid == 0u) {
        uint c = min(atomic_load_explicit(&counts[0], memory_order_relaxed), params.contact_capacity);
        uint p = min(atomic_load_explicit(&counts[1], memory_order_relaxed), params.crossing_capacity);
        atomic_store_explicit(&counts[0], c, memory_order_relaxed);
        atomic_store_explicit(&counts[1], p, memory_order_relaxed);
    }
}

kernel void cloth_integrate(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device float4* pos [[buffer(2)]],
    device float4* prev_pos [[buffer(3)]],
    device float4* vel [[buffer(4)]],
    const device ClothVertexDyn* dyn [[buffer(5)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    float4 at = pos[gid];
    prev_pos[gid] = at;
    if (at.w <= 0.0f) {
        float left = float(params.substeps - range.substep);
        pos[gid] = float4(float3(dyn[gid].anchor) - float3(dyn[gid].carried) * left, 0.0f);
        return;
    }
    float3 acc = float3(params.gravity) + float3(dyn[gid].push);
    float3 v = (vel[gid].xyz + acc * params.h) * params.drag;
    vel[gid] = float4(v, 0.0f);
    pos[gid] = float4(at.xyz + v * params.h, at.w);
}

kernel void cloth_release_buttons(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device float4* pos [[buffer(2)]],
    const device float4* vel [[buffer(3)]],
    const device uint4* button_pulls [[buffer(4)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.pull_count) return;
    uint4 pair = button_pulls[gid];
    float4 eye = pos[pair.x];
    float4 btn = pos[pair.y];
    float3 axis = (eye.xyz - pos[pair.z].xyz) - (btn.xyz - pos[pair.w].xyz);
    float phase = (params.release_step + float(range.substep) - 0.5f) / max(params.release_steps, 1.0f);
    float3 dir = axis / max(length(axis), 1e-9f);
    float speed = dot(vel[pair.x].xyz - vel[pair.y].xyz, dir);
    float3 force = dir * params.release_force * sin(PI * phase) * clamp(1.0f - speed / 0.65f, 0.0f, 1.0f);
    float3 disp = force * params.h * params.h;
    if (eye.w > 0.0f) pos[pair.x] = float4(eye.xyz + disp * eye.w, eye.w);
    if (btn.w > 0.0f) pos[pair.y] = float4(btn.xyz - disp * btn.w, btn.w);
}

kernel void cloth_solve_weave(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device float4* pos [[buffer(2)]],
    device ClothWeaveElement* weave_elems [[buffer(3)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= range.count) return;
    uint k = range.start + gid;
    ClothWeaveElement e = weave_elems[k];
    float3 prev = (range.flags != 0u) ? float3(0.0f) : float3(e.lambda_u, e.lambda_v, e.lambda_s);
    float4 a = pos[e.v0];
    float4 b = pos[e.v1];
    float4 c = pos[e.v2];
    float3 w = float3(a.w, b.w, c.w);
    float3 edu = float3(e.du0, e.du1, e.du2);
    float3 edv = float3(e.dv0, e.dv1, e.dv2);
    float3 u = (b.xyz - a.xyz) * edu.y + (c.xyz - a.xyz) * edu.z;
    float3 v = (b.xyz - a.xyz) * edv.y + (c.xyz - a.xyz) * edv.z;
    float2 l = max(float2(length(u), length(v)), float2(1e-7f));
    float s = dot(u, v);

    float uu = dot(edu * w, edu);
    float vv = dot(edv * w, edv);
    float uv = dot(edu * w, edv);
    float uv_entry = uv * s / (l.x * l.y);
    float us = uu * s / l.x + uv * l.x;
    float vs = vv * s / l.y + uv * l.y;
    float ss = uu * l.y * l.y + vv * l.x * l.x + 2.0f * uv * s;

    float h_ratio = SUBSTEP_REF / max(params.h, 1e-6f);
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
    float2 trial = f / max(diag + trial_a, float2(1e-12f));
    float2 rem = f - off * trial.yx;
    float2 d = diag + float2(rem.x < 0.0f ? alpha.x : alpha.w, rem.y < 0.0f ? alpha.y : alpha.w);
    float det2 = d.x * d.y - off * off;
    if (fabs(det2) <= 1e-20f) return;
    float2 yarn = (f * d.yx - off * f.yx) / det2;
    float3 total = float3(yarn, (rhs.z - dot(coupling, yarn)) / z);
    weave_elems[k].lambda_u = total.x;
    weave_elems[k].lambda_v = total.y;
    weave_elems[k].lambda_s = total.z;
    float3 dlam = total - prev;
    float3 du_v = u * (dlam.x / l.x) + v * dlam.z;
    float3 dv_v = v * (dlam.y / l.y) + u * dlam.z;
    if (a.w > 0.0f) pos[e.v0] = float4(a.xyz + (du_v * edu.x + dv_v * edv.x) * a.w, a.w);
    if (b.w > 0.0f) pos[e.v1] = float4(b.xyz + (du_v * edu.y + dv_v * edv.y) * b.w, b.w);
    if (c.w > 0.0f) pos[e.v2] = float4(c.xyz + (du_v * edu.z + dv_v * edv.z) * c.w, c.w);
}

kernel void cloth_solve_stretch(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device float4* pos [[buffer(2)]],
    const device ClothEdge* edges [[buffer(3)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= range.count) return;
    ClothEdge e = edges[range.start + gid];
    float4 p0 = pos[e.v0];
    float4 p1 = pos[e.v1];
    float3 d = p0.xyz - p1.xyz;
    float l = length(d);
    bool limit_only = (range.flags != 0u);
    float rest_len = limit_only ? (e.rest_len + 2.0f * params.grip_travel_limit) : e.rest_len;
    if (l < 1e-9f || (limit_only && l <= rest_len)) return;
    float comp = (l > e.rest_len) ? params.tension : max(params.compression / max(e.stiffness, 1e-4f), params.tension);
    float denom = l * (e.inv_mass0 + e.inv_mass1 + comp);
    if (denom <= 1e-12f) return;
    float3 s = d * ((rest_len - l) / denom);
    if (e.inv_mass0 > 0.0f) pos[e.v0] = float4(p0.xyz + s * e.inv_mass0, p0.w);
    if (e.inv_mass1 > 0.0f) pos[e.v1] = float4(p1.xyz - s * e.inv_mass1, p1.w);
}

kernel void cloth_solve_bend(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device float4* pos [[buffer(2)]],
    const device ClothHinge* hinges [[buffer(3)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= range.count) return;
    ClothHinge h = hinges[range.start + gid];
    float4 a = pos[h.e0];
    float4 b = pos[h.e1];
    float4 p = pos[h.w0];
    float4 r = pos[h.w1];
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
    float turned = atan2(dot(cross(u1, u0), axis), clamp(dot(u0, u1), -1.0f, 1.0f)) - h.rest_angle;
    bool closed_fold = (fabs(h.rest_angle) > TAU * 0.25f) &&
                       (h.e0 < params.collar_start) && (h.e1 < params.collar_start) &&
                       (h.w0 < params.collar_start) && (h.w1 < params.collar_start);
    float angle = closed_fold ? turned : (turned - TAU * rint(turned / TAU));
    float3 g2 = u0 * (l / l0);
    float3 g3 = u1 * (l / l1);
    float3 g0 = u0 * (dot(p.xyz - b.xyz, axis) / l0) + u1 * (dot(r.xyz - b.xyz, axis) / l1);
    float3 g1 = u0 * (-dot(p.xyz - a.xyz, axis) / l0) + u1 * (-dot(r.xyz - a.xyz, axis) / l1);
    float yielded = max(1.0f, fabs(angle) / max(params.crease * h.yield_mult, 1e-5f));
    float denom = a.w * dot(g0, g0) + b.w * dot(g1, g1) + p.w * dot(g2, g2) + r.w * dot(g3, g3) +
                  h.compliance_ratio * params.bend_scale * yielded * yielded;
    if (denom <= 1e-12f) return;
    float s = -angle / denom;
    if (a.w > 0.0f) pos[h.e0] = float4(a.xyz + g0 * (a.w * s), a.w);
    if (b.w > 0.0f) pos[h.e1] = float4(b.xyz + g1 * (b.w * s), b.w);
    if (p.w > 0.0f) pos[h.w0] = float4(p.xyz + g2 * (p.w * s), p.w);
    if (r.w > 0.0f) pos[h.w1] = float4(r.xyz + g3 * (r.w * s), r.w);
}

kernel void cloth_solve_buttons(
    constant ClothParams& params [[buffer(0)]],
    device float4* pos [[buffer(1)]],
    const device ClothClosure* closures [[buffer(2)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.closure_count) return;
    ClothClosure f = closures[gid];
    float4 button = pos[f.button_v];
    float4 eye = pos[f.eye_v];
    float3 along_v = pos[f.up_v].xyz - pos[f.down_v].xyz;
    float along_len = length(along_v);
    if (along_len < 1e-9f) return;
    float3 along = along_v / along_len;
    float3 across = pos[f.right_v].xyz - pos[f.left_v].xyz;
    float3 norm_v = cross(across, along);
    float norm_len = length(norm_v);
    if (norm_len < 1e-9f) return;
    float3 normal = norm_v / norm_len;
    float3 delta = button.xyz - eye.xyz;
    float height = dot(delta, normal);
    float on_axis = clamp(dot(delta, along), -f.slot_half, f.slot_half);
    float3 radial = delta - height * normal - on_axis * along;
    float3 pull = radial * max(0.0f, 1.0f - f.slot_radius / max(length(radial), 1e-9f))
                + normal * min(0.0f, height + params.shank_length);
    float denom = button.w + eye.w + params.tension;
    if (denom <= 1e-12f) return;
    float3 corr = pull / denom;
    if (button.w > 0.0f) pos[f.button_v] = float4(button.xyz - corr * button.w, button.w);
    if (eye.w > 0.0f) pos[f.eye_v] = float4(eye.xyz + corr * eye.w, eye.w);
}

kernel void cloth_constrain(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device float4* pos [[buffer(2)]],
    const device float4* prev_pos [[buffer(3)]],
    const device ClothVertexDyn* dyn [[buffer(4)]],
    const device ClothPlane* planes [[buffer(5)]],
    device atomic_uint* flags [[buffer(6)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    float4 at = pos[gid];
    if (at.w <= 0.0f) return;
    float left = float(params.substeps - range.substep);
    float3 anchor = float3(dyn[gid].anchor);
    if (params.has_floor != 0u) {
        anchor -= float3(dyn[gid].carried) * left;
    }
    float3 p = at.xyz;
    float3 away = p - anchor;
    float far = length(away);
    float leash = dyn[gid].leash;
    if (leash > 0.0f && far > leash) {
        p = anchor + away * (leash / far);
    }
    float3 an = float3(dyn[gid].anchor_normal);
    float backstop = dyn[gid].backstop;
    if (backstop < 10.0f) {
        float along = dot(p - anchor, an);
        if (along < -backstop) {
            p += an * (-backstop - along);
        }
    }
    float3 s = float3(dyn[gid].slide);
    float s_dot = dot(p - anchor, s);
    if (s_dot < 0.0f) {
        p += s * (-s_dot);
    }
    float t = float(range.substep) / max(1.0f, float(params.substeps));
    float top = mix(params.stool_from, params.stool_to, t);
    bool hit = false;
    if (top > params.floor_y) {
        float3 drift = float3(0.0f, (params.stool_to - params.stool_from) / max(1.0f, float(params.substeps)), 0.0f);
        bool has_board = params.board_round > 0.0f;
        if (has_board) {
            float3 np = on_board(p, prev_pos[gid].xyz, top, drift, params);
            if (any(np != p)) hit = true;
            p = np;
        }
        float column_top = has_board ? (top - 2.0f * params.board_y) : top;
        float r = has_board ? 0.0f : params.stool_round;
        float2 axis = float2(p.x, p.z - params.stool_z);
        float d = length(axis);
        float2 outward = axis / max(d, 1e-9f);
        float2 q = float2(d - params.stool_radius + r, p.y - column_top + r);
        float corner = length(max(q, float2(0.0f)));
        float depth = params.thickness - (corner + min(max(q.x, q.y), 0.0f) - r);
        if (depth > 0.0f) {
            float2 n2 = (q.x > q.y) ? float2(1.0f, 0.0f) : float2(0.0f, 1.0f);
            if (corner > 0.0f) {
                n2 = max(q, float2(0.0f)) / corner;
            }
            p = apply_rest(p, prev_pos[gid].xyz, float3(outward.x * n2.x, n2.y, outward.y * n2.x), depth, drift, params.friction);
            hit = true;
        }
    }
    if (params.has_floor != 0u) {
        float sunk = params.floor_y + params.thickness - p.y;
        if (sunk > 0.0f) {
            p = apply_rest(p, prev_pos[gid].xyz, float3(0.0f, 1.0f, 0.0f), sunk, float3(0.0f), params.friction);
            hit = true;
        }
    }
    ClothPlane pl = planes[gid];
    if (pl.active > 0.5f) {
        float3 m = float3(pl.normal);
        float3 sw = float3(pl.sweep);
        float depth = params.thickness - (dot(m, p) + pl.offset + (1.0f - t) * dot(m, sw));
        if (depth > 0.0f) {
            p = apply_rest(p, prev_pos[gid].xyz, m, depth, sw / max(1.0f, float(params.substeps)), params.friction);
            hit = true;
        }
    }
    if (hit) {
        atomic_fetch_or_explicit(&flags[gid], TOUCHED, memory_order_relaxed);
    }
    pos[gid] = float4(p, at.w);
}

kernel void cloth_measure_start(
    constant DispatchRange& range [[buffer(0)]],
    device atomic_uint* counts [[buffer(1)]],
    const device uint4* contacts [[buffer(2)]],
    const device float4* prev_pos [[buffer(3)]],
    device float* sep_start [[buffer(4)]],
    device float4* gap_start [[buffer(5)]],
    uint gid [[thread_position_in_grid]]
) {
    uint total_c = atomic_load_explicit(&counts[0], memory_order_relaxed);
    uint stride = max(range.count, 64u);
    for (uint c = gid; c < total_c; c += stride) {
        uint4 raw = contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float3 a = prev_pos[v.x].xyz;
        float3 b = prev_pos[v.y].xyz;
        float3 p = prev_pos[v.z].xyz;
        float3 q = prev_pos[v.w].xyz;
        sep_start[c] = separation_dist(ee, a, b, p, q);
        Gap g = measure_gap(ee, a, b, p, q, false);
        gap_start[c] = float4(g.normal, g.distance);
    }
}

kernel void cloth_follow_together(
    constant DispatchRange& range [[buffer(0)]],
    device atomic_uint* counts [[buffer(1)]],
    const device uint4* contacts [[buffer(2)]],
    const device float4* prev_pos [[buffer(3)]],
    const device float* sep_start [[buffer(4)]],
    const device float4* led [[buffer(5)]],
    device atomic_int* sum [[buffer(6)]],
    uint gid [[thread_position_in_grid]]
) {
    uint total_c = atomic_load_explicit(&counts[0], memory_order_relaxed);
    uint stride = max(range.count, 64u);
    for (uint c = gid; c < total_c; c += stride) {
        uint4 raw = contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float apart = spread_dist(ee, led[v.x].xyz, led[v.y].xyz, led[v.z].xyz, led[v.w].xyz);
        float room = sep_start[c] * DRIFT_RATIO;
        if (apart <= room) continue;
        float4 pinned = float4(
            prev_pos[v.x].w == 0.0f ? 1.0f : 0.0f,
            prev_pos[v.y].w == 0.0f ? 1.0f : 0.0f,
            prev_pos[v.z].w == 0.0f ? 1.0f : 0.0f,
            prev_pos[v.w].w == 0.0f ? 1.0f : 0.0f
        );
        float fixed = pinned.x + pinned.y + pinned.z + pinned.w;
        float4 share = (fixed > 0.0f) ? (pinned / max(fixed, 1.0f)) : float4(0.25f);
        float3 together = led[v.x].xyz * share.x + led[v.y].xyz * share.y + led[v.z].xyz * share.z + led[v.w].xyz * share.w;
        float ratio = 1.0f - room / apart;
        if (pinned.x == 0.0f) accumulate_sum(v.x, (together - led[v.x].xyz) * ratio, FIXED_POS, sum);
        if (pinned.y == 0.0f) accumulate_sum(v.y, (together - led[v.y].xyz) * ratio, FIXED_POS, sum);
        if (pinned.z == 0.0f) accumulate_sum(v.z, (together - led[v.z].xyz) * ratio, FIXED_POS, sum);
        if (pinned.w == 0.0f) accumulate_sum(v.w, (together - led[v.w].xyz) * ratio, FIXED_POS, sum);
    }
}

kernel void cloth_apply_together(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    const device float4* prev_pos [[buffer(2)]],
    device float4* led [[buffer(3)]],
    device atomic_int* sum [[buffer(4)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    float3 movement = led[gid].xyz + collect_sum(gid, FIXED_POS, sum);
    movement += board_correction(prev_pos[gid].xyz + movement, range.substep, params);
    led[gid] = float4(movement.x, max(movement.y, params.floor_y - prev_pos[gid].y), movement.z, 0.0f);
}

kernel void cloth_bound_moves(
    constant DispatchRange& range [[buffer(0)]],
    device atomic_uint* counts [[buffer(1)]],
    const device uint4* contacts [[buffer(2)]],
    const device float* sep_start [[buffer(3)]],
    const device float4* led [[buffer(4)]],
    device float4* touching [[buffer(5)]],
    device atomic_uint* bound [[buffer(6)]],
    uint gid [[thread_position_in_grid]]
) {
    uint total_c = atomic_load_explicit(&counts[0], memory_order_relaxed);
    uint stride = max(range.count, 64u);
    for (uint c = gid; c < total_c; c += stride) {
        touching[c] = float4(0.0f);
        uint4 raw = contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float drift = spread_dist(ee, led[v.x].xyz, led[v.y].xyz, led[v.z].xyz, led[v.w].xyz);
        uint room = uint(max(sep_start[c] - drift, 0.0f) * SHARE_GAP * 0.5f * FIXED_POS);
        atomic_fetch_min_explicit(&bound[v.x], room, memory_order_relaxed);
        atomic_fetch_min_explicit(&bound[v.y], room, memory_order_relaxed);
        atomic_fetch_min_explicit(&bound[v.z], room, memory_order_relaxed);
        atomic_fetch_min_explicit(&bound[v.w], room, memory_order_relaxed);
    }
}

kernel void cloth_untangle(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device atomic_uint* counts [[buffer(2)]],
    const device uint2* crossings [[buffer(3)]],
    const device ClothEdge* edges [[buffer(4)]],
    const device uint4* faces [[buffer(5)]],
    const device float4* pos [[buffer(6)]],
    device atomic_int* sum [[buffer(7)]],
    uint gid [[thread_position_in_grid]]
) {
    uint total_p = atomic_load_explicit(&counts[1], memory_order_relaxed);
    uint stride = max(range.count, 64u);
    for (uint c = gid; c < total_p; c += stride) {
        uint2 pair = crossings[c];
        ClothEdge e = edges[pair.x];
        uint3 f = faces[pair.y].xyz;
        float4 a = pos[e.v0];
        float4 b = pos[e.v1];
        Hit hit = pierce_tri(a.xyz, b.xyz, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz);
        if (!hit.valid) continue;
        float3 n = hit.normal;
        float3 ab = b.xyz - a.xyz;
        float abl = length(ab);
        if (abl < 1e-12f) continue;
        float3 along = ab / abl;
        float en = dot(along, n);
        float steep = (fabs(en) < GRAZING_SIN) ? ((en < 0.0f) ? -GRAZING_SIN : GRAZING_SIN) : en;
        float3 g = float3(0.0f);
        uint opps[2] = {e.opp0, e.opp1};
        for (uint side = 0u; side < 2u; ++side) {
            uint o = opps[side];
            if (o == NO_VERTEX) continue;
            float3 m = cross(along, pos[o].xyz - a.xyz);
            float3 r = cross(m, n);
            float l = length(r);
            if (l < 1e-9f) continue;
            r *= ((dot(r, cross(m, along)) < 0.0f) ? -1.0f : 1.0f) / l;
            g += r - n * (2.0f * dot(along, r) / steep);
        }
        float l = length(g);
        float3 wf = float3(pos[f.x].w, pos[f.y].w, pos[f.z].w);
        float total = a.w * (1.0f - hit.s) * (1.0f - hit.s) + b.w * hit.s * hit.s + dot(wf, hit.weight * hit.weight);
        if (l < 1e-9f || total <= 0.0f) continue;
        float3 by = g * (params.untangle / (l * total));
        accumulate_sum(e.v0, by * (a.w * (1.0f - hit.s)), FIXED_POS, sum);
        accumulate_sum(e.v1, by * (b.w * hit.s), FIXED_POS, sum);
        accumulate_sum(f.x, -by * (wf.x * hit.weight.x), FIXED_POS, sum);
        accumulate_sum(f.y, -by * (wf.y * hit.weight.y), FIXED_POS, sum);
        accumulate_sum(f.z, -by * (wf.z * hit.weight.z), FIXED_POS, sum);
    }
}

kernel void cloth_solve_self_collision(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device atomic_uint* counts [[buffer(2)]],
    const device uint4* contacts [[buffer(3)]],
    const device float4* pos [[buffer(4)]],
    const device float4* rest_pos [[buffer(5)]],
    const device float4* led [[buffer(6)]],
    const device float4* gap_start [[buffer(7)]],
    device float4* touching [[buffer(8)]],
    device atomic_int* sum [[buffer(9)]],
    uint gid [[thread_position_in_grid]]
) {
    uint total_c = atomic_load_explicit(&counts[0], memory_order_relaxed);
    uint stride = max(range.count, 64u);
    for (uint c = gid; c < total_c; c += stride) {
        uint4 raw = contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float4 w = float4(pos[v.x].w, pos[v.y].w, pos[v.z].w, pos[v.w].w);
        if (led[v.x].w + led[v.y].w + led[v.z].w + led[v.w].w == 4.0f && all(touching[c] == float4(0.0f))) {
            continue;
        }
        Gap gap = measure_gap(ee, pos[v.x].xyz, pos[v.y].xyz, pos[v.z].xyz, pos[v.w].xyz, true);
        if (!gap.valid) continue;
        float4 before = gap_start[c];
        if (dot(before.xyz, before.xyz) == 0.0f) continue;
        if ((dot(gap.normal, before.xyz) < 0.0f) != (before.w < 0.0f)) {
            gap.normal = -gap.normal;
            gap.distance = -gap.distance;
        }
        float total = dot(w, gap.weight * gap.weight);
        if (total <= 0.0f) continue;
        float4 rw = float4(rest_pos[v.x].w, rest_pos[v.y].w, rest_pos[v.z].w, rest_pos[v.w].w);
        float4 mask = float4(rw.x <= 0.0f ? 1.0f : 0.0f, rw.y <= 0.0f ? 1.0f : 0.0f, rw.z <= 0.0f ? 1.0f : 0.0f, rw.w <= 0.0f ? 1.0f : 0.0f);
        float overlap = max(dot(abs(gap.weight), mask) - 1.0f, 0.0f);
        float button = dot(abs(gap.weight), max(-rw, float4(0.0f)));
        float4 mov_mask = float4(w.x > 0.0f ? 1.0f : 0.0f, w.y > 0.0f ? 1.0f : 0.0f, w.z > 0.0f ? 1.0f : 0.0f, w.w > 0.0f ? 1.0f : 0.0f);
        float movable = dot(abs(gap.weight), mov_mask);
        float spacing = params.self_distance;
        if (movable < 1.0f) {
            float rsep = separation_dist(ee, rest_pos[v.x].xyz, rest_pos[v.y].xyz, rest_pos[v.z].xyz, rest_pos[v.w].xyz);
            spacing = mix(min(params.self_distance, rsep), params.self_distance, movable * movable);
        }
        float free_g = mix(spacing, params.placket_gap + button, overlap);
        float limit_g = mix(spacing, params.compressed_gap + button, overlap);
        float rec = fabs(before.w) + params.recovery;
        float elastic = (free_g - gap.distance) * total / (total + params.compression * overlap);
        float depth = min(rec - gap.distance, max(limit_g - gap.distance, elastic));
        if (depth <= 0.0f) continue;
        touching[c] = gap.weight;
        if (w.x > 0.0f) accumulate_sum(v.x, gap.normal * (w.x * gap.weight.x * depth / total), FIXED_POS, sum);
        if (w.y > 0.0f) accumulate_sum(v.y, gap.normal * (w.y * gap.weight.y * depth / total), FIXED_POS, sum);
        if (w.z > 0.0f) accumulate_sum(v.z, gap.normal * (w.z * gap.weight.z * depth / total), FIXED_POS, sum);
        if (w.w > 0.0f) accumulate_sum(v.w, gap.normal * (w.w * gap.weight.w * depth / total), FIXED_POS, sum);
    }
}

kernel void cloth_apply_pushes(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device float4* pos [[buffer(2)]],
    const device float4* prev_pos [[buffer(3)]],
    const device float4* searched [[buffer(4)]],
    const device ClothMove* moves [[buffer(5)]],
    device float4* led [[buffer(6)]],
    device atomic_uint* bound [[buffer(7)]],
    device atomic_int* sum [[buffer(8)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    float3 by = collect_sum(gid, FIXED_POS, sum);
    uint room = atomic_load_explicit(&bound[gid], memory_order_relaxed);
    float4 at = pos[gid];
    if (at.w <= 0.0f) return;
    uint interval_u = max(uint(params.search_interval), 1u);
    float share = (float((range.substep - 1u) % interval_u) + 1.0f) / max(params.search_interval, 1.0f);
    float3 start_p = searched[gid].xyz + moves[gid].led.xyz * share;
    float3 own = moves[gid].own.xyz;
    float3 cand = at.xyz + by;
    float3 proposed = cand + board_correction(cand, range.substep, params);
    float gone = clamp(dot(proposed - start_p, own) / max(dot(own, own), 1e-12f), 0.0f, share);
    float3 p = within_sphere(proposed, start_p + own * gone, params.slack * 0.5f);
    if (room != FREE_BOUND) {
        p = within_sphere(p, prev_pos[gid].xyz + led[gid].xyz, float(room) / FIXED_POS);
    }
    led[gid].w = all(p == at.xyz) ? 1.0f : 0.0f;
    pos[gid] = float4(p, at.w);
}

kernel void cloth_sweep_drag(
    constant DispatchRange& range [[buffer(0)]],
    device atomic_uint* counts [[buffer(1)]],
    const device uint4* contacts [[buffer(2)]],
    const device float4* pos [[buffer(3)]],
    const device float4* prev_pos [[buffer(4)]],
    const device ClothVertexDyn* dyn [[buffer(5)]],
    const device float* sep_start [[buffer(6)]],
    const device float4* gap_start [[buffer(7)]],
    device atomic_int* sum [[buffer(8)]],
    uint gid [[thread_position_in_grid]]
) {
    uint total_c = atomic_load_explicit(&counts[0], memory_order_relaxed);
    uint stride = max(range.count, 64u);
    for (uint c = gid; c < total_c; c += stride) {
        uint4 raw = contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint v[4] = {raw.x & ~EDGE_EDGE, raw.y, raw.z, raw.w};
        float4 gap = gap_start[c];
        float drift = spread_dist(ee, float3(dyn[v[0]].carried), float3(dyn[v[1]].carried), float3(dyn[v[2]].carried), float3(dyn[v[3]].carried));
        float room = max(0.0f, sep_start[c] - drift) * SHARE_GAP * 0.5f;
        float normal_room = (fabs(gap.w) - drift) * SHARE_GAP * 0.5f;
        float radial[4] = {1.0f, 1.0f, 1.0f, 1.0f};
        float projected[4] = {1.0f, 1.0f, 1.0f, 1.0f};
        float g_sgn = (gap.w > 0.0f) ? 1.0f : ((gap.w < 0.0f) ? -1.0f : 0.0f);
        for (uint k = 0u; k < 4u; ++k) {
            uint vi = v[k];
            float3 disp = pos[vi].xyz - prev_pos[vi].xyz - float3(dyn[vi].carried);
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
                int undo = int(ceil((1.0f - safe_k) * FIXED_POS));
                atomic_fetch_max_explicit(&sum[4u * v[k]], undo, memory_order_relaxed);
            }
        }
    }
}

kernel void cloth_limit_drag(
    constant ClothParams& params [[buffer(0)]],
    device float4* pos [[buffer(1)]],
    const device float4* prev_pos [[buffer(2)]],
    const device ClothVertexDyn* dyn [[buffer(3)]],
    device atomic_int* sum [[buffer(4)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    int undo = atomic_exchange_explicit(&sum[4u * gid], 0, memory_order_relaxed);
    if (undo <= 0 || pos[gid].w <= 0.0f) return;
    float3 base = prev_pos[gid].xyz + float3(dyn[gid].carried);
    pos[gid] = float4(mix(pos[gid].xyz, base, clamp(float(undo) / FIXED_POS, 0.0f, 1.0f)), pos[gid].w);
}

kernel void cloth_update_velocity(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    const device float4* prev_pos [[buffer(2)]],
    device float4* vel [[buffer(3)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    float3 v = (pos[gid].xyz - prev_pos[gid].xyz) / max(params.h, 1e-6f);
    vel[gid] = float4(v, 0.0f);
}

kernel void cloth_damp_contacts(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device atomic_uint* counts [[buffer(2)]],
    const device uint4* contacts [[buffer(3)]],
    const device float4* touching [[buffer(4)]],
    const device float4* pos [[buffer(5)]],
    const device float4* vel [[buffer(6)]],
    const device float4* rest_pos [[buffer(7)]],
    device atomic_int* sum [[buffer(8)]],
    uint gid [[thread_position_in_grid]]
) {
    uint total_c = atomic_load_explicit(&counts[0], memory_order_relaxed);
    uint stride = max(range.count, 64u);
    for (uint c = gid; c < total_c; c += stride) {
        float4 k = touching[c];
        if (all(k == float4(0.0f))) continue;
        uint4 raw = contacts[c];
        bool ee = (raw.x & EDGE_EDGE) != 0u;
        uint4 v = uint4(raw.x & ~EDGE_EDGE, raw.yzw);
        float4 w = float4(pos[v.x].w, pos[v.y].w, pos[v.z].w, pos[v.w].w);
        float total = dot(w, k * k);
        if (total <= 0.0f) continue;
        float3 relative = vel[v.x].xyz * k.x + vel[v.y].xyz * k.y + vel[v.z].xyz * k.z + vel[v.w].xyz * k.w;
        float4 rw = float4(rest_pos[v.x].w, rest_pos[v.y].w, rest_pos[v.z].w, rest_pos[v.w].w);
        float4 mask = float4(rw.x <= 0.0f ? 1.0f : 0.0f, rw.y <= 0.0f ? 1.0f : 0.0f, rw.z <= 0.0f ? 1.0f : 0.0f, rw.w <= 0.0f ? 1.0f : 0.0f);
        if (dot(abs(k), mask) > 1.0f) {
            float3 n = measure_gap(ee, pos[v.x].xyz, pos[v.y].xyz, pos[v.z].xyz, pos[v.w].xyz, false).normal;
            float impact = dot(relative, n);
            float3 sl = relative - n * impact;
            relative = n * impact + sl * min(1.0f, params.friction * fabs(impact) / max(length(sl), 1e-9f));
        }
        if (w.x > 0.0f) accumulate_sum(v.x, -relative * (w.x * k.x / total), FIXED_SPEED, sum);
        if (w.y > 0.0f) accumulate_sum(v.y, -relative * (w.y * k.y / total), FIXED_SPEED, sum);
        if (w.z > 0.0f) accumulate_sum(v.z, -relative * (w.z * k.z / total), FIXED_SPEED, sum);
        if (w.w > 0.0f) accumulate_sum(v.w, -relative * (w.w * k.w / total), FIXED_SPEED, sum);
    }
}

kernel void cloth_apply_damping(
    constant ClothParams& params [[buffer(0)]],
    const device float4* pos [[buffer(1)]],
    device float4* vel [[buffer(2)]],
    device atomic_uint* flags [[buffer(3)]],
    device atomic_uint* bound [[buffer(4)]],
    device atomic_int* sum [[buffer(5)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= params.vertex_count) return;
    if (atomic_load_explicit(&sum[gid * 4u + 3u], memory_order_relaxed) != 0) {
        atomic_fetch_or_explicit(&flags[gid], TOUCHED, memory_order_relaxed);
    }
    float3 dv = collect_sum(gid, FIXED_SPEED, sum);
    if (pos[gid].w > 0.0f) {
        vel[gid] = float4(vel[gid].xyz + dv, 0.0f);
    }
    atomic_store_explicit(&bound[gid], FREE_BOUND, memory_order_relaxed);
}

kernel void cloth_damp_internal(
    constant ClothParams& params [[buffer(0)]],
    constant DispatchRange& range [[buffer(1)]],
    device float4* vel [[buffer(2)]],
    const device ClothEdge* edges [[buffer(3)]],
    uint gid [[thread_position_in_grid]]
) {
    if (gid >= range.count) return;
    ClothEdge e = edges[range.start + gid];
    float wsum = e.inv_mass0 + e.inv_mass1;
    if (wsum <= 1e-12f) return;
    float3 v0 = vel[e.v0].xyz;
    float3 v1 = vel[e.v1].xyz;
    float3 s = (v0 - v1) * (params.internal_damping / wsum);
    if (e.inv_mass0 > 0.0f) vel[e.v0] = float4(v0 - s * e.inv_mass0, 0.0f);
    if (e.inv_mass1 > 0.0f) vel[e.v1] = float4(v1 + s * e.inv_mass1, 0.0f);
}
)MSL";

struct MetalClothContext {
    id<MTLDevice> device = nil;
    id<MTLCommandQueue> queue = nil;

    id<MTLComputePipelineState> pso_init_frame = nil;
    id<MTLComputePipelineState> pso_pull = nil;
    id<MTLComputePipelineState> pso_hold = nil;
    id<MTLComputePipelineState> pso_follow_anchors = nil;
    id<MTLComputePipelineState> pso_follow_drag = nil;
    id<MTLComputePipelineState> pso_transport = nil;
    id<MTLComputePipelineState> pso_predict_moves = nil;
    id<MTLComputePipelineState> pso_clear_counts = nil;
    id<MTLComputePipelineState> pso_clear_hash = nil;
    id<MTLComputePipelineState> pso_build_hash = nil;
    id<MTLComputePipelineState> pso_find_crowded = nil;
    id<MTLComputePipelineState> pso_grid_faces = nil;
    id<MTLComputePipelineState> pso_find_crossings = nil;
    id<MTLComputePipelineState> pso_find_face_contacts = nil;
    id<MTLComputePipelineState> pso_grid_edges = nil;
    id<MTLComputePipelineState> pso_find_edge_contacts = nil;
    id<MTLComputePipelineState> pso_limit_counts = nil;
    id<MTLComputePipelineState> pso_integrate = nil;
    id<MTLComputePipelineState> pso_release_buttons = nil;
    id<MTLComputePipelineState> pso_weave = nil;
    id<MTLComputePipelineState> pso_stretch = nil;
    id<MTLComputePipelineState> pso_bend = nil;
    id<MTLComputePipelineState> pso_buttons = nil;
    id<MTLComputePipelineState> pso_constrain = nil;
    id<MTLComputePipelineState> pso_measure_start = nil;
    id<MTLComputePipelineState> pso_follow_together = nil;
    id<MTLComputePipelineState> pso_apply_together = nil;
    id<MTLComputePipelineState> pso_bound_moves = nil;
    id<MTLComputePipelineState> pso_untangle = nil;
    id<MTLComputePipelineState> pso_self_coll = nil;
    id<MTLComputePipelineState> pso_apply_pushes = nil;
    id<MTLComputePipelineState> pso_sweep_drag = nil;
    id<MTLComputePipelineState> pso_limit_drag = nil;
    id<MTLComputePipelineState> pso_update_vel = nil;
    id<MTLComputePipelineState> pso_damp_contacts = nil;
    id<MTLComputePipelineState> pso_apply_damping = nil;
    id<MTLComputePipelineState> pso_damp_internal = nil;

    id<MTLBuffer> buf_pos = nil;
    id<MTLBuffer> buf_prev = nil;
    id<MTLBuffer> buf_vel = nil;
    id<MTLBuffer> buf_rest_pos = nil;
    id<MTLBuffer> buf_faces = nil;
    id<MTLBuffer> buf_edges = nil;
    id<MTLBuffer> buf_hinges = nil;
    id<MTLBuffer> buf_weave = nil;
    id<MTLBuffer> buf_closures = nil;
    id<MTLBuffer> buf_pulls = nil;
    id<MTLBuffer> buf_dyn = nil;
    id<MTLBuffer> buf_planes = nil;
    id<MTLBuffer> buf_grip = nil;
    id<MTLBuffer> buf_grip_state = nil;
    id<MTLBuffer> buf_led = nil;
    id<MTLBuffer> buf_moves = nil;
    id<MTLBuffer> buf_searched = nil;
    id<MTLBuffer> buf_grid = nil;
    id<MTLBuffer> buf_balls = nil;
    id<MTLBuffer> buf_flags = nil;
    id<MTLBuffer> buf_contacts = nil;
    id<MTLBuffer> buf_crossings = nil;
    id<MTLBuffer> buf_counts = nil;
    id<MTLBuffer> buf_sep_start = nil;
    id<MTLBuffer> buf_gap_start = nil;
    id<MTLBuffer> buf_touching = nil;
    id<MTLBuffer> buf_sum = nil;
    id<MTLBuffer> buf_bound = nil;

    uint32_t vertex_count = 0;
    uint32_t face_count = 0;
    uint32_t edge_count = 0;
    uint32_t hinge_count = 0;
    uint32_t weave_count = 0;
    uint32_t closure_count = 0;
    uint32_t pull_count = 0;
    uint32_t grounded = 0;
    uint32_t contact_capacity = 0;
    uint32_t crossing_capacity = 0;

    std::vector<GpuClothGroup> edge_groups;
    std::vector<GpuClothGroup> hinge_groups;
    std::vector<GpuClothGroup> weave_groups;
};

static id<MTLComputePipelineState> make_pipeline(id<MTLDevice> device, id<MTLLibrary> lib, NSString* name) {
    id<MTLFunction> fn = [lib newFunctionWithName:name];
    if (!fn) return nil;
    NSError* err = nil;
    id<MTLComputePipelineState> pso = [device newComputePipelineStateWithFunction:fn error:&err];
    if (err != nil) return nil;
    return pso;
}

static void dispatch_1d(id<MTLComputeCommandEncoder> enc, id<MTLComputePipelineState> pso, uint32_t count) {
    if (count == 0) return;
    [enc setComputePipelineState:pso];
    NSUInteger tg = pso.maxTotalThreadsPerThreadgroup;
    if (tg > 64) tg = 64;
    if (tg == 0) tg = 1;
#if TARGET_OS_IOS
    MTLSize threads = MTLSizeMake(count, 1, 1);
    MTLSize group = MTLSizeMake(tg, 1, 1);
    [enc dispatchThreads:threads threadsPerThreadgroup:group];
#else
    NSUInteger groups = (count + tg - 1) / tg;
    [enc dispatchThreadgroups:MTLSizeMake(groups, 1, 1) threadsPerThreadgroup:MTLSizeMake(tg, 1, 1)];
#endif
}

static id<MTLBuffer> ensure_buffer(id<MTLDevice> device, id<MTLBuffer> cur, size_t bytes) {
    size_t alloc_bytes = bytes > 16 ? bytes : 16;
    if (cur != nil && cur.length >= alloc_bytes) {
        return cur;
    }
    return [device newBufferWithLength:alloc_bytes options:MTLResourceStorageModeShared];
}

static bool ensure_contact_buffers(MetalClothContext* ctx, uint32_t contact_cap, uint32_t crossing_cap) {
    if (contact_cap > ctx->contact_capacity || !ctx->buf_contacts || !ctx->buf_sep_start || !ctx->buf_gap_start || !ctx->buf_touching) {
        uint32_t cap = std::max(contact_cap, 1u << 17);
        ctx->buf_contacts = ensure_buffer(ctx->device, ctx->buf_contacts, static_cast<size_t>(cap) * 16u);
        ctx->buf_sep_start = ensure_buffer(ctx->device, ctx->buf_sep_start, static_cast<size_t>(cap) * 4u);
        ctx->buf_gap_start = ensure_buffer(ctx->device, ctx->buf_gap_start, static_cast<size_t>(cap) * 16u);
        ctx->buf_touching = ensure_buffer(ctx->device, ctx->buf_touching, static_cast<size_t>(cap) * 16u);
        if (!ctx->buf_contacts || !ctx->buf_sep_start || !ctx->buf_gap_start || !ctx->buf_touching) {
            return false;
        }
        ctx->contact_capacity = cap;
    }
    if (crossing_cap > ctx->crossing_capacity || !ctx->buf_crossings) {
        uint32_t cap = std::max(crossing_cap, 1u << 12);
        ctx->buf_crossings = ensure_buffer(ctx->device, ctx->buf_crossings, static_cast<size_t>(cap) * 8u);
        if (!ctx->buf_crossings) {
            return false;
        }
        ctx->crossing_capacity = cap;
    }
    return true;
}

static void reset_accumulators_host(MetalClothContext* ctx) {
    const size_t n = static_cast<size_t>(ctx->vertex_count);
    if (ctx->buf_led) memset(ctx->buf_led.contents, 0, n * 16u);
    if (ctx->buf_moves) memset(ctx->buf_moves.contents, 0, n * 32u);
    if (ctx->buf_sum) memset(ctx->buf_sum.contents, 0, n * 16u);
    if (ctx->buf_flags) memset(ctx->buf_flags.contents, 0, n * 4u);
    if (ctx->buf_counts) memset(ctx->buf_counts.contents, 0, 8u);
    if (ctx->buf_bound) memset(ctx->buf_bound.contents, 0xFF, n * 4u);
}

static void encode_stretch_sweep(
    id<MTLComputeCommandEncoder> enc,
    MetalClothContext* ctx,
    const GpuClothParams& p,
    uint32_t s_one_based,
    bool reverse,
    bool limit_only
) {
    size_t ng = ctx->edge_groups.size();
    uint32_t flag = limit_only ? 1u : 0u;
    for (size_t gi = 0; gi < ng; ++gi) {
        const GpuClothGroup& g = ctx->edge_groups[reverse ? (ng - 1 - gi) : gi];
        if (g.count == 0) continue;
        MetalDispatchRange rg{g.start, g.count, s_one_based, flag};
        [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
        [enc setBytes:&rg length:sizeof(MetalDispatchRange) atIndex:1];
        [enc setBuffer:ctx->buf_pos offset:0 atIndex:2];
        [enc setBuffer:ctx->buf_edges offset:0 atIndex:3];
        dispatch_1d(enc, ctx->pso_stretch, g.count);
    }
}

static void encode_weave_sweep(
    id<MTLComputeCommandEncoder> enc,
    MetalClothContext* ctx,
    const GpuClothParams& p,
    uint32_t s_one_based,
    bool reverse,
    bool first_pass
) {
    size_t ng = ctx->weave_groups.size();
    uint32_t flag = first_pass ? 1u : 0u;
    for (size_t gi = 0; gi < ng; ++gi) {
        const GpuClothGroup& g = ctx->weave_groups[reverse ? (ng - 1 - gi) : gi];
        if (g.count == 0) continue;
        MetalDispatchRange rg{g.start, g.count, s_one_based, flag};
        [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
        [enc setBytes:&rg length:sizeof(MetalDispatchRange) atIndex:1];
        [enc setBuffer:ctx->buf_pos offset:0 atIndex:2];
        [enc setBuffer:ctx->buf_weave offset:0 atIndex:3];
        dispatch_1d(enc, ctx->pso_weave, g.count);
    }
}

static void encode_hold_fabric(
    id<MTLComputeCommandEncoder> enc,
    MetalClothContext* ctx,
    const GpuClothParams& p
) {
    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
    [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
    [enc setBuffer:ctx->buf_prev offset:0 atIndex:2];
    [enc setBuffer:ctx->buf_grip offset:0 atIndex:3];
    [enc setBuffer:ctx->buf_grip_state offset:0 atIndex:4];
    dispatch_1d(enc, ctx->pso_hold, 1);
}

} // namespace

extern "C" {

int32_t misarin_gpu_cloth_is_available(void) {
    @autoreleasepool {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        return dev != nil ? 1 : 0;
    }
}

const char* misarin_gpu_cloth_backend_name(void) {
    return "Metal";
}

void* misarin_gpu_cloth_create_context(void) {
    @autoreleasepool {
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        if (!device) return nullptr;
        id<MTLCommandQueue> queue = [device newCommandQueue];
        if (!queue) return nullptr;

        NSString* src = [NSString stringWithUTF8String:kMetalClothShaderSource];
        MTLCompileOptions* opts = [[MTLCompileOptions alloc] init];
        NSError* err = nil;
        id<MTLLibrary> lib = [device newLibraryWithSource:src options:opts error:&err];
        if (!lib) {
            if (err) {
                fprintf(stderr, "[gpu_cloth_metal] MSL compile failed: %s\n", [[err localizedDescription] UTF8String]);
            }
            return nullptr;
        }

        auto* ctx = new MetalClothContext();
        ctx->device = device;
        ctx->queue = queue;

        ctx->pso_init_frame = make_pipeline(device, lib, @"cloth_init_frame");
        ctx->pso_pull = make_pipeline(device, lib, @"cloth_pull_fabric");
        ctx->pso_hold = make_pipeline(device, lib, @"cloth_hold_fabric");
        ctx->pso_follow_anchors = make_pipeline(device, lib, @"cloth_follow_anchors");
        ctx->pso_follow_drag = make_pipeline(device, lib, @"cloth_follow_drag");
        ctx->pso_transport = make_pipeline(device, lib, @"cloth_transport");
        ctx->pso_predict_moves = make_pipeline(device, lib, @"cloth_predict_moves");
        ctx->pso_clear_counts = make_pipeline(device, lib, @"cloth_clear_counts");
        ctx->pso_clear_hash = make_pipeline(device, lib, @"cloth_clear_hash");
        ctx->pso_build_hash = make_pipeline(device, lib, @"cloth_build_hash");
        ctx->pso_find_crowded = make_pipeline(device, lib, @"cloth_find_crowded");
        ctx->pso_grid_faces = make_pipeline(device, lib, @"cloth_grid_faces");
        ctx->pso_find_crossings = make_pipeline(device, lib, @"cloth_find_crossings");
        ctx->pso_find_face_contacts = make_pipeline(device, lib, @"cloth_find_face_contacts");
        ctx->pso_grid_edges = make_pipeline(device, lib, @"cloth_grid_edges");
        ctx->pso_find_edge_contacts = make_pipeline(device, lib, @"cloth_find_edge_contacts");
        ctx->pso_limit_counts = make_pipeline(device, lib, @"cloth_limit_counts");
        ctx->pso_integrate = make_pipeline(device, lib, @"cloth_integrate");
        ctx->pso_release_buttons = make_pipeline(device, lib, @"cloth_release_buttons");
        ctx->pso_weave = make_pipeline(device, lib, @"cloth_solve_weave");
        ctx->pso_stretch = make_pipeline(device, lib, @"cloth_solve_stretch");
        ctx->pso_bend = make_pipeline(device, lib, @"cloth_solve_bend");
        ctx->pso_buttons = make_pipeline(device, lib, @"cloth_solve_buttons");
        ctx->pso_constrain = make_pipeline(device, lib, @"cloth_constrain");
        ctx->pso_measure_start = make_pipeline(device, lib, @"cloth_measure_start");
        ctx->pso_follow_together = make_pipeline(device, lib, @"cloth_follow_together");
        ctx->pso_apply_together = make_pipeline(device, lib, @"cloth_apply_together");
        ctx->pso_bound_moves = make_pipeline(device, lib, @"cloth_bound_moves");
        ctx->pso_untangle = make_pipeline(device, lib, @"cloth_untangle");
        ctx->pso_self_coll = make_pipeline(device, lib, @"cloth_solve_self_collision");
        ctx->pso_apply_pushes = make_pipeline(device, lib, @"cloth_apply_pushes");
        ctx->pso_sweep_drag = make_pipeline(device, lib, @"cloth_sweep_drag");
        ctx->pso_limit_drag = make_pipeline(device, lib, @"cloth_limit_drag");
        ctx->pso_update_vel = make_pipeline(device, lib, @"cloth_update_velocity");
        ctx->pso_damp_contacts = make_pipeline(device, lib, @"cloth_damp_contacts");
        ctx->pso_apply_damping = make_pipeline(device, lib, @"cloth_apply_damping");
        ctx->pso_damp_internal = make_pipeline(device, lib, @"cloth_damp_internal");

        if (!ctx->pso_init_frame || !ctx->pso_pull || !ctx->pso_hold || !ctx->pso_follow_anchors ||
            !ctx->pso_follow_drag || !ctx->pso_transport || !ctx->pso_predict_moves ||
            !ctx->pso_clear_counts || !ctx->pso_clear_hash || !ctx->pso_build_hash ||
            !ctx->pso_find_crowded || !ctx->pso_grid_faces || !ctx->pso_find_crossings ||
            !ctx->pso_find_face_contacts || !ctx->pso_grid_edges || !ctx->pso_find_edge_contacts ||
            !ctx->pso_limit_counts || !ctx->pso_integrate || !ctx->pso_release_buttons ||
            !ctx->pso_weave || !ctx->pso_stretch || !ctx->pso_bend || !ctx->pso_buttons ||
            !ctx->pso_constrain || !ctx->pso_measure_start || !ctx->pso_follow_together ||
            !ctx->pso_apply_together || !ctx->pso_bound_moves || !ctx->pso_untangle ||
            !ctx->pso_self_coll || !ctx->pso_apply_pushes || !ctx->pso_sweep_drag ||
            !ctx->pso_limit_drag || !ctx->pso_update_vel || !ctx->pso_damp_contacts ||
            !ctx->pso_apply_damping || !ctx->pso_damp_internal) {
            delete ctx;
            return nullptr;
        }
        return ctx;
    }
}

void misarin_gpu_cloth_destroy_context(void* raw) {
    if (!raw) return;
    @autoreleasepool {
        auto* ctx = static_cast<MetalClothContext*>(raw);
        delete ctx;
    }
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
    if (!raw || !pos_inv_mass_xyzw || !vel_xyz0 || !rest_pos_xyzw || vertex_count == 0) {
        return 0;
    }
    @autoreleasepool {
        auto* ctx = static_cast<MetalClothContext*>(raw);
        ctx->vertex_count = vertex_count;
        ctx->face_count = face_count;
        ctx->edge_count = edge_count;
        ctx->hinge_count = hinge_count;
        ctx->weave_count = weave_count;
        ctx->closure_count = closure_count;
        ctx->pull_count = pull_count;
        ctx->grounded = grounded;

        const size_t v_bytes = static_cast<size_t>(vertex_count) * 4u * sizeof(float);
        const uint32_t max_prim = std::max({vertex_count, face_count, edge_count, 1u});
        const uint32_t max_ball = std::max({face_count, edge_count, 1u});
        const uint32_t contact_cap = grounded ? std::max(1u << 17, 36u * vertex_count) : (1u << 17);
        const uint32_t crossing_cap = std::max(1u << 12, edge_count);

        ctx->buf_pos = ensure_buffer(ctx->device, ctx->buf_pos, v_bytes);
        ctx->buf_prev = ensure_buffer(ctx->device, ctx->buf_prev, v_bytes);
        ctx->buf_vel = ensure_buffer(ctx->device, ctx->buf_vel, v_bytes);
        ctx->buf_rest_pos = ensure_buffer(ctx->device, ctx->buf_rest_pos, v_bytes);
        ctx->buf_faces = ensure_buffer(ctx->device, ctx->buf_faces, static_cast<size_t>(std::max(face_count, 1u)) * 16u);
        ctx->buf_edges = ensure_buffer(ctx->device, ctx->buf_edges, static_cast<size_t>(std::max(edge_count, 1u)) * sizeof(GpuClothEdge));
        ctx->buf_hinges = ensure_buffer(ctx->device, ctx->buf_hinges, static_cast<size_t>(std::max(hinge_count, 1u)) * sizeof(GpuClothHinge));
        ctx->buf_weave = ensure_buffer(ctx->device, ctx->buf_weave, static_cast<size_t>(std::max(weave_count, 1u)) * sizeof(GpuClothWeaveElement));
        ctx->buf_closures = ensure_buffer(ctx->device, ctx->buf_closures, static_cast<size_t>(std::max(closure_count, 1u)) * sizeof(GpuClothClosure));
        ctx->buf_pulls = ensure_buffer(ctx->device, ctx->buf_pulls, static_cast<size_t>(std::max(pull_count, 1u)) * sizeof(GpuClothButtonPull));
        ctx->buf_dyn = ensure_buffer(ctx->device, ctx->buf_dyn, static_cast<size_t>(vertex_count) * sizeof(GpuClothVertexDyn));
        ctx->buf_planes = ensure_buffer(ctx->device, ctx->buf_planes, static_cast<size_t>(vertex_count) * sizeof(GpuClothPlane));
        ctx->buf_grip = ensure_buffer(ctx->device, ctx->buf_grip, 64u * sizeof(GpuClothGripItem));
        ctx->buf_grip_state = ensure_buffer(ctx->device, ctx->buf_grip_state, 16u);
        ctx->buf_led = ensure_buffer(ctx->device, ctx->buf_led, v_bytes);
        ctx->buf_moves = ensure_buffer(ctx->device, ctx->buf_moves, static_cast<size_t>(vertex_count) * 32u);
        ctx->buf_searched = ensure_buffer(ctx->device, ctx->buf_searched, v_bytes);
        ctx->buf_grid = ensure_buffer(ctx->device, ctx->buf_grid, static_cast<size_t>(GPU_CLOTH_GRID_HEADERS + max_prim) * sizeof(uint32_t));
        ctx->buf_balls = ensure_buffer(ctx->device, ctx->buf_balls, static_cast<size_t>(max_ball) * 16u);
        ctx->buf_flags = ensure_buffer(ctx->device, ctx->buf_flags, static_cast<size_t>(vertex_count) * sizeof(uint32_t));
        ctx->buf_counts = ensure_buffer(ctx->device, ctx->buf_counts, 2u * sizeof(uint32_t));
        ctx->buf_sum = ensure_buffer(ctx->device, ctx->buf_sum, static_cast<size_t>(vertex_count) * 4u * sizeof(int32_t));
        ctx->buf_bound = ensure_buffer(ctx->device, ctx->buf_bound, static_cast<size_t>(vertex_count) * sizeof(uint32_t));

        if (!ctx->buf_pos || !ctx->buf_prev || !ctx->buf_vel || !ctx->buf_rest_pos ||
            !ctx->buf_faces || !ctx->buf_edges || !ctx->buf_hinges || !ctx->buf_weave ||
            !ctx->buf_closures || !ctx->buf_pulls || !ctx->buf_dyn || !ctx->buf_planes ||
            !ctx->buf_grip || !ctx->buf_grip_state || !ctx->buf_led || !ctx->buf_moves ||
            !ctx->buf_searched || !ctx->buf_grid || !ctx->buf_balls || !ctx->buf_flags ||
            !ctx->buf_counts || !ctx->buf_sum || !ctx->buf_bound ||
            !ensure_contact_buffers(ctx, contact_cap, crossing_cap)) {
            return 0;
        }

        memcpy(ctx->buf_pos.contents, pos_inv_mass_xyzw, v_bytes);
        memcpy(ctx->buf_prev.contents, pos_inv_mass_xyzw, v_bytes);
        memcpy(ctx->buf_searched.contents, pos_inv_mass_xyzw, v_bytes);
        memcpy(ctx->buf_vel.contents, vel_xyz0, v_bytes);
        memcpy(ctx->buf_rest_pos.contents, rest_pos_xyzw, v_bytes);

        if (face_count > 0 && faces_xyzw) {
            memcpy(ctx->buf_faces.contents, faces_xyzw, static_cast<size_t>(face_count) * 16u);
        }
        if (edge_count > 0 && edges) {
            memcpy(ctx->buf_edges.contents, edges, static_cast<size_t>(edge_count) * sizeof(GpuClothEdge));
        }
        if (hinge_count > 0 && hinges) {
            memcpy(ctx->buf_hinges.contents, hinges, static_cast<size_t>(hinge_count) * sizeof(GpuClothHinge));
        }
        if (weave_count > 0 && weave_elements) {
            memcpy(ctx->buf_weave.contents, weave_elements, static_cast<size_t>(weave_count) * sizeof(GpuClothWeaveElement));
        }
        if (closure_count > 0 && closures) {
            memcpy(ctx->buf_closures.contents, closures, static_cast<size_t>(closure_count) * sizeof(GpuClothClosure));
        }
        if (pull_count > 0 && button_pulls) {
            memcpy(ctx->buf_pulls.contents, button_pulls, static_cast<size_t>(pull_count) * sizeof(GpuClothButtonPull));
        }

        if (edge_group_count > 0 && edge_groups) {
            ctx->edge_groups.assign(edge_groups, edge_groups + edge_group_count);
        } else {
            ctx->edge_groups.clear();
        }
        if (hinge_group_count > 0 && hinge_groups) {
            ctx->hinge_groups.assign(hinge_groups, hinge_groups + hinge_group_count);
        } else {
            ctx->hinge_groups.clear();
        }
        if (weave_group_count > 0 && weave_groups) {
            ctx->weave_groups.assign(weave_groups, weave_groups + weave_group_count);
        } else {
            ctx->weave_groups.clear();
        }

        reset_accumulators_host(ctx);
        return 1;
    }
}

int32_t misarin_gpu_cloth_upload_state(
    void* raw,
    const float* pos_inv_mass_xyzw,
    const float* vel_xyz0,
    uint32_t vertex_count
) {
    if (!raw || !pos_inv_mass_xyzw || !vel_xyz0 || vertex_count == 0) {
        return 0;
    }
    @autoreleasepool {
        auto* ctx = static_cast<MetalClothContext*>(raw);
        if (ctx->vertex_count != vertex_count || !ctx->buf_pos || !ctx->buf_prev || !ctx->buf_vel || !ctx->buf_searched) {
            return 0;
        }
        const size_t v_bytes = static_cast<size_t>(vertex_count) * 4u * sizeof(float);
        memcpy(ctx->buf_pos.contents, pos_inv_mass_xyzw, v_bytes);
        memcpy(ctx->buf_prev.contents, pos_inv_mass_xyzw, v_bytes);
        memcpy(ctx->buf_searched.contents, pos_inv_mass_xyzw, v_bytes);
        memcpy(ctx->buf_vel.contents, vel_xyz0, v_bytes);
        reset_accumulators_host(ctx);
        return 1;
    }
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
    if (!raw || !in_params || !vertex_dyn || !planes || !out_positions_xyz || substeps == 0) {
        return 0;
    }
    @autoreleasepool {
        auto* ctx = static_cast<MetalClothContext*>(raw);
        if (ctx->vertex_count == 0 || in_params->vertex_count != ctx->vertex_count) {
            return 0;
        }

        GpuClothParams p = *in_params;
        p.substeps = substeps;
        p.grip_count = grip_count;
        if (p.grid_table_size == 0) p.grid_table_size = GPU_CLOTH_GRID_TABLE_SIZE;
        if (!ensure_contact_buffers(ctx, p.contact_capacity, p.crossing_capacity)) {
            return 0;
        }
        p.contact_capacity = ctx->contact_capacity;
        p.crossing_capacity = ctx->crossing_capacity;

        memcpy(ctx->buf_dyn.contents, vertex_dyn, static_cast<size_t>(ctx->vertex_count) * sizeof(GpuClothVertexDyn));
        memcpy(ctx->buf_planes.contents, planes, static_cast<size_t>(ctx->vertex_count) * sizeof(GpuClothPlane));
        if (grip_count > 0 && grip_items) {
            ctx->buf_grip = ensure_buffer(ctx->device, ctx->buf_grip, static_cast<size_t>(grip_count) * sizeof(GpuClothGripItem));
            if (!ctx->buf_grip) return 0;
            memcpy(ctx->buf_grip.contents, grip_items, static_cast<size_t>(grip_count) * sizeof(GpuClothGripItem));
        }

        id<MTLCommandBuffer> cmd = [ctx->queue commandBuffer];
        if (!cmd) return 0;
        id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
        if (!enc) return 0;

        // 0. Frame init: seed TOUCHED flags from active body planes, reset bound & sum
        [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
        [enc setBuffer:ctx->buf_planes offset:0 atIndex:1];
        [enc setBuffer:ctx->buf_flags offset:0 atIndex:2];
        [enc setBuffer:ctx->buf_bound offset:0 atIndex:3];
        [enc setBuffer:ctx->buf_sum offset:0 atIndex:4];
        dispatch_1d(enc, ctx->pso_init_frame, ctx->vertex_count);

        const bool drive_grab = (p.sim_flags & GPU_CLOTH_FLAG_DRIVE_GRAB) != 0u && grip_count > 0;
        const bool drive_lift = (p.sim_flags & GPU_CLOTH_FLAG_DRIVE_LIFT) != 0u;
        const bool has_drive = drive_grab || drive_lift;
        const bool follow = (p.sim_flags & GPU_CLOTH_FLAG_FOLLOW) != 0u;
        const bool directional = (p.sim_flags & GPU_CLOTH_FLAG_DIRECTIONAL) != 0u;
        const bool woven = (p.sim_flags & GPU_CLOTH_FLAG_WOVEN) != 0u && ctx->weave_count > 0;
        const bool grounded = (p.has_floor != 0u);
        const uint32_t interval = std::max<uint32_t>(1u, static_cast<uint32_t>(p.search_interval));
        const uint32_t strided_threads = std::max<uint32_t>(64u, ((ctx->vertex_count + 63u) / 64u) * 64u);
        uint32_t rel_cur = static_cast<uint32_t>(p.release_step >= 0.0f ? p.release_step : 0.0f);
        const uint32_t rel_limit = static_cast<uint32_t>(p.release_steps >= 0.0f ? p.release_steps : 0.0f);

        for (uint32_t s0 = 0; s0 < substeps; ++s0) {
            const uint32_t s = s0 + 1u;
            p.substep_index = s;
            MetalDispatchRange r_sub{0u, ctx->vertex_count, s, 0u};
            MetalDispatchRange r_stride{0u, strided_threads, s, 0u};

            // 1. Grip pullFabric or followAnchors
            if (drive_grab) {
                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                [enc setBuffer:ctx->buf_vel offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_grip offset:0 atIndex:3];
                [enc setBuffer:ctx->buf_grip_state offset:0 atIndex:4];
                dispatch_1d(enc, ctx->pso_pull, 1);
            } else if (!has_drive && (s0 == 0u || !grounded || !follow)) {
                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBuffer:ctx->buf_dyn offset:0 atIndex:1];
                [enc setBuffer:ctx->buf_led offset:0 atIndex:2];
                dispatch_1d(enc, ctx->pso_follow_anchors, ctx->vertex_count);
            }

            // 2. Adaptive continuous spatial-hash contact & crossing search
            if (p.self_collision_enabled != 0u && (s0 % interval == 0u)) {
                if (has_drive) {
                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                    [enc setBuffer:ctx->buf_vel offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_dyn offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_led offset:0 atIndex:4];
                    dispatch_1d(enc, ctx->pso_follow_drag, ctx->vertex_count);

                    size_t ng = ctx->edge_groups.size();
                    for (int pass_dir = 0; pass_dir < 2; ++pass_dir) {
                        bool rev = (pass_dir == 1);
                        for (size_t gi = 0; gi < ng; ++gi) {
                            const GpuClothGroup& g = ctx->edge_groups[rev ? (ng - 1 - gi) : gi];
                            if (g.count == 0) continue;
                            MetalDispatchRange rg{g.start, g.count, s, 0u};
                            [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                            [enc setBytes:&rg length:sizeof(MetalDispatchRange) atIndex:1];
                            [enc setBuffer:ctx->buf_pos offset:0 atIndex:2];
                            [enc setBuffer:ctx->buf_edges offset:0 atIndex:3];
                            [enc setBuffer:ctx->buf_led offset:0 atIndex:4];
                            dispatch_1d(enc, ctx->pso_transport, g.count);
                        }
                    }
                }

                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                [enc setBuffer:ctx->buf_vel offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_led offset:0 atIndex:3];
                [enc setBuffer:ctx->buf_moves offset:0 atIndex:4];
                [enc setBuffer:ctx->buf_searched offset:0 atIndex:5];
                dispatch_1d(enc, ctx->pso_predict_moves, ctx->vertex_count);

                [enc setBuffer:ctx->buf_counts offset:0 atIndex:0];
                dispatch_1d(enc, ctx->pso_clear_counts, 1);

                MetalDispatchRange r_clear_tbl{0u, GPU_CLOTH_GRID_TABLE_SIZE, s, 0u};
                [enc setBytes:&r_clear_tbl length:sizeof(MetalDispatchRange) atIndex:0];
                [enc setBuffer:ctx->buf_grid offset:0 atIndex:1];
                dispatch_1d(enc, ctx->pso_clear_hash, GPU_CLOTH_GRID_TABLE_SIZE);

                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                [enc setBuffer:ctx->buf_grid offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_flags offset:0 atIndex:3];
                dispatch_1d(enc, ctx->pso_build_hash, ctx->vertex_count);

                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                [enc setBuffer:ctx->buf_rest_pos offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_moves offset:0 atIndex:3];
                [enc setBuffer:ctx->buf_grid offset:0 atIndex:4];
                [enc setBuffer:ctx->buf_flags offset:0 atIndex:5];
                dispatch_1d(enc, ctx->pso_find_crowded, ctx->vertex_count);

                MetalDispatchRange r_clear_hdr{0u, GPU_CLOTH_GRID_HEADERS, s, 0u};
                [enc setBytes:&r_clear_hdr length:sizeof(MetalDispatchRange) atIndex:0];
                [enc setBuffer:ctx->buf_grid offset:0 atIndex:1];
                dispatch_1d(enc, ctx->pso_clear_hash, GPU_CLOTH_GRID_HEADERS);

                if (ctx->face_count > 0) {
                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                    [enc setBuffer:ctx->buf_faces offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_flags offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_balls offset:0 atIndex:4];
                    [enc setBuffer:ctx->buf_grid offset:0 atIndex:5];
                    dispatch_1d(enc, ctx->pso_grid_faces, ctx->face_count);

                    if (ctx->edge_count > 0) {
                        [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                        [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                        [enc setBuffer:ctx->buf_edges offset:0 atIndex:2];
                        [enc setBuffer:ctx->buf_faces offset:0 atIndex:3];
                        [enc setBuffer:ctx->buf_balls offset:0 atIndex:4];
                        [enc setBuffer:ctx->buf_grid offset:0 atIndex:5];
                        [enc setBuffer:ctx->buf_flags offset:0 atIndex:6];
                        [enc setBuffer:ctx->buf_counts offset:0 atIndex:7];
                        [enc setBuffer:ctx->buf_crossings offset:0 atIndex:8];
                        dispatch_1d(enc, ctx->pso_find_crossings, GPU_CLOTH_SEARCH_LANES * ctx->edge_count);
                    }

                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                    [enc setBuffer:ctx->buf_faces offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_balls offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_moves offset:0 atIndex:4];
                    [enc setBuffer:ctx->buf_grid offset:0 atIndex:5];
                    [enc setBuffer:ctx->buf_flags offset:0 atIndex:6];
                    [enc setBuffer:ctx->buf_counts offset:0 atIndex:7];
                    [enc setBuffer:ctx->buf_contacts offset:0 atIndex:8];
                    dispatch_1d(enc, ctx->pso_find_face_contacts, GPU_CLOTH_SEARCH_LANES * ctx->vertex_count);
                }

                [enc setBytes:&r_clear_hdr length:sizeof(MetalDispatchRange) atIndex:0];
                [enc setBuffer:ctx->buf_grid offset:0 atIndex:1];
                dispatch_1d(enc, ctx->pso_clear_hash, GPU_CLOTH_GRID_HEADERS);

                if (ctx->edge_count > 0) {
                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                    [enc setBuffer:ctx->buf_edges offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_flags offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_balls offset:0 atIndex:4];
                    [enc setBuffer:ctx->buf_grid offset:0 atIndex:5];
                    dispatch_1d(enc, ctx->pso_grid_edges, ctx->edge_count);

                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                    [enc setBuffer:ctx->buf_edges offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_balls offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_moves offset:0 atIndex:4];
                    [enc setBuffer:ctx->buf_grid offset:0 atIndex:5];
                    [enc setBuffer:ctx->buf_flags offset:0 atIndex:6];
                    [enc setBuffer:ctx->buf_counts offset:0 atIndex:7];
                    [enc setBuffer:ctx->buf_contacts offset:0 atIndex:8];
                    dispatch_1d(enc, ctx->pso_find_edge_contacts, GPU_CLOTH_SEARCH_LANES * ctx->edge_count);
                }

                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBuffer:ctx->buf_counts offset:0 atIndex:1];
                dispatch_1d(enc, ctx->pso_limit_counts, 1);
            }

            // 3. Integrate
            [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
            [enc setBytes:&r_sub length:sizeof(MetalDispatchRange) atIndex:1];
            [enc setBuffer:ctx->buf_pos offset:0 atIndex:2];
            [enc setBuffer:ctx->buf_prev offset:0 atIndex:3];
            [enc setBuffer:ctx->buf_vel offset:0 atIndex:4];
            [enc setBuffer:ctx->buf_dyn offset:0 atIndex:5];
            dispatch_1d(enc, ctx->pso_integrate, ctx->vertex_count);

            // 4. Unbuttoned gentle placket opening (releaseButtons)
            if (ctx->pull_count > 0 && rel_cur < rel_limit) {
                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBytes:&r_sub length:sizeof(MetalDispatchRange) atIndex:1];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_vel offset:0 atIndex:3];
                [enc setBuffer:ctx->buf_pulls offset:0 atIndex:4];
                dispatch_1d(enc, ctx->pso_release_buttons, ctx->pull_count);
                rel_cur += 1u;
            }

            // 5. Membrane (3x3 orthotropic weave OR alternating directional stretch) + bend + holdFabric + limitStretch
            bool reverse = directional && ((s0 & 1u) != 0u);
            if (woven) {
                encode_weave_sweep(enc, ctx, p, s, false, true);
            } else {
                encode_stretch_sweep(enc, ctx, p, s, reverse, false);
            }

            for (const GpuClothGroup& g : ctx->hinge_groups) {
                if (g.count == 0) continue;
                MetalDispatchRange rg{g.start, g.count, s, 0u};
                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBytes:&rg length:sizeof(MetalDispatchRange) atIndex:1];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_hinges offset:0 atIndex:3];
                dispatch_1d(enc, ctx->pso_bend, g.count);
            }

            if (woven) {
                encode_weave_sweep(enc, ctx, p, s, true, false);
            } else {
                encode_stretch_sweep(enc, ctx, p, s, !reverse, false);
            }

            if (drive_grab || woven) {
                if (drive_grab) encode_hold_fabric(enc, ctx, p);
                if (woven) {
                    encode_weave_sweep(enc, ctx, p, s, false, false);
                } else {
                    encode_stretch_sweep(enc, ctx, p, s, false, false);
                }

                if (drive_grab) encode_hold_fabric(enc, ctx, p);
                if (woven) {
                    encode_weave_sweep(enc, ctx, p, s, true, false);
                } else {
                    encode_stretch_sweep(enc, ctx, p, s, true, false);
                }
            }

            if (drive_grab && !woven) {
                encode_hold_fabric(enc, ctx, p);
                encode_stretch_sweep(enc, ctx, p, s, false, true);
            }

            // 6. Button closures
            if (ctx->closure_count > 0) {
                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                [enc setBuffer:ctx->buf_closures offset:0 atIndex:2];
                dispatch_1d(enc, ctx->pso_buttons, ctx->closure_count);
            }

            // 7. Body tangent-plane + stool + board + floor + leash/backstop/slide
            [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
            [enc setBytes:&r_sub length:sizeof(MetalDispatchRange) atIndex:1];
            [enc setBuffer:ctx->buf_pos offset:0 atIndex:2];
            [enc setBuffer:ctx->buf_prev offset:0 atIndex:3];
            [enc setBuffer:ctx->buf_dyn offset:0 atIndex:4];
            [enc setBuffer:ctx->buf_planes offset:0 atIndex:5];
            [enc setBuffer:ctx->buf_flags offset:0 atIndex:6];
            dispatch_1d(enc, ctx->pso_constrain, ctx->vertex_count);

            // 8. Continuous self-collision: measureStart + followTogether + boundMoves + Volino untangle + 8-pass pushApart + sweepDrag
            if (p.self_collision_enabled != 0u) {
                [enc setBytes:&r_stride length:sizeof(MetalDispatchRange) atIndex:0];
                [enc setBuffer:ctx->buf_counts offset:0 atIndex:1];
                [enc setBuffer:ctx->buf_contacts offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_prev offset:0 atIndex:3];
                [enc setBuffer:ctx->buf_sep_start offset:0 atIndex:4];
                [enc setBuffer:ctx->buf_gap_start offset:0 atIndex:5];
                dispatch_1d(enc, ctx->pso_measure_start, strided_threads);

                uint32_t together_iters = grounded ? (s0 == 0u ? kTogetherFirst : kTogetherRepeat) : kSleevePasses;
                for (uint32_t k = 0; follow && k < together_iters; ++k) {
                    [enc setBytes:&r_stride length:sizeof(MetalDispatchRange) atIndex:0];
                    [enc setBuffer:ctx->buf_counts offset:0 atIndex:1];
                    [enc setBuffer:ctx->buf_contacts offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_prev offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_sep_start offset:0 atIndex:4];
                    [enc setBuffer:ctx->buf_led offset:0 atIndex:5];
                    [enc setBuffer:ctx->buf_sum offset:0 atIndex:6];
                    dispatch_1d(enc, ctx->pso_follow_together, strided_threads);

                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBytes:&r_sub length:sizeof(MetalDispatchRange) atIndex:1];
                    [enc setBuffer:ctx->buf_prev offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_led offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_sum offset:0 atIndex:4];
                    dispatch_1d(enc, ctx->pso_apply_together, ctx->vertex_count);
                }

                [enc setBytes:&r_stride length:sizeof(MetalDispatchRange) atIndex:0];
                [enc setBuffer:ctx->buf_counts offset:0 atIndex:1];
                [enc setBuffer:ctx->buf_contacts offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_sep_start offset:0 atIndex:3];
                [enc setBuffer:ctx->buf_led offset:0 atIndex:4];
                [enc setBuffer:ctx->buf_touching offset:0 atIndex:5];
                [enc setBuffer:ctx->buf_bound offset:0 atIndex:6];
                dispatch_1d(enc, ctx->pso_bound_moves, strided_threads);

                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBytes:&r_stride length:sizeof(MetalDispatchRange) atIndex:1];
                [enc setBuffer:ctx->buf_counts offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_crossings offset:0 atIndex:3];
                [enc setBuffer:ctx->buf_edges offset:0 atIndex:4];
                [enc setBuffer:ctx->buf_faces offset:0 atIndex:5];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:6];
                [enc setBuffer:ctx->buf_sum offset:0 atIndex:7];
                dispatch_1d(enc, ctx->pso_untangle, strided_threads);

                for (uint32_t k = 0; k < kPushPasses; ++k) {
                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBytes:&r_stride length:sizeof(MetalDispatchRange) atIndex:1];
                    [enc setBuffer:ctx->buf_counts offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_contacts offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_pos offset:0 atIndex:4];
                    [enc setBuffer:ctx->buf_rest_pos offset:0 atIndex:5];
                    [enc setBuffer:ctx->buf_led offset:0 atIndex:6];
                    [enc setBuffer:ctx->buf_gap_start offset:0 atIndex:7];
                    [enc setBuffer:ctx->buf_touching offset:0 atIndex:8];
                    [enc setBuffer:ctx->buf_sum offset:0 atIndex:9];
                    dispatch_1d(enc, ctx->pso_self_coll, strided_threads);

                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBytes:&r_sub length:sizeof(MetalDispatchRange) atIndex:1];
                    [enc setBuffer:ctx->buf_pos offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_prev offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_searched offset:0 atIndex:4];
                    [enc setBuffer:ctx->buf_moves offset:0 atIndex:5];
                    [enc setBuffer:ctx->buf_led offset:0 atIndex:6];
                    [enc setBuffer:ctx->buf_bound offset:0 atIndex:7];
                    [enc setBuffer:ctx->buf_sum offset:0 atIndex:8];
                    dispatch_1d(enc, ctx->pso_apply_pushes, ctx->vertex_count);
                }

                if (has_drive) {
                    [enc setBytes:&r_stride length:sizeof(MetalDispatchRange) atIndex:0];
                    [enc setBuffer:ctx->buf_counts offset:0 atIndex:1];
                    [enc setBuffer:ctx->buf_contacts offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_pos offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_prev offset:0 atIndex:4];
                    [enc setBuffer:ctx->buf_dyn offset:0 atIndex:5];
                    [enc setBuffer:ctx->buf_sep_start offset:0 atIndex:6];
                    [enc setBuffer:ctx->buf_gap_start offset:0 atIndex:7];
                    [enc setBuffer:ctx->buf_sum offset:0 atIndex:8];
                    dispatch_1d(enc, ctx->pso_sweep_drag, strided_threads);

                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                    [enc setBuffer:ctx->buf_prev offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_dyn offset:0 atIndex:3];
                    [enc setBuffer:ctx->buf_sum offset:0 atIndex:4];
                    dispatch_1d(enc, ctx->pso_limit_drag, ctx->vertex_count);
                }
            }

            // 9. Update velocity + inelastic contact damping + internal edge damping
            [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
            [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
            [enc setBuffer:ctx->buf_prev offset:0 atIndex:2];
            [enc setBuffer:ctx->buf_vel offset:0 atIndex:3];
            dispatch_1d(enc, ctx->pso_update_vel, ctx->vertex_count);

            if (p.self_collision_enabled != 0u) {
                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBytes:&r_stride length:sizeof(MetalDispatchRange) atIndex:1];
                [enc setBuffer:ctx->buf_counts offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_contacts offset:0 atIndex:3];
                [enc setBuffer:ctx->buf_touching offset:0 atIndex:4];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:5];
                [enc setBuffer:ctx->buf_vel offset:0 atIndex:6];
                [enc setBuffer:ctx->buf_rest_pos offset:0 atIndex:7];
                [enc setBuffer:ctx->buf_sum offset:0 atIndex:8];
                dispatch_1d(enc, ctx->pso_damp_contacts, strided_threads);

                [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                [enc setBuffer:ctx->buf_pos offset:0 atIndex:1];
                [enc setBuffer:ctx->buf_vel offset:0 atIndex:2];
                [enc setBuffer:ctx->buf_flags offset:0 atIndex:3];
                [enc setBuffer:ctx->buf_bound offset:0 atIndex:4];
                [enc setBuffer:ctx->buf_sum offset:0 atIndex:5];
                dispatch_1d(enc, ctx->pso_apply_damping, ctx->vertex_count);
            }

            if (p.internal_damping > 0.0f) {
                for (const GpuClothGroup& g : ctx->edge_groups) {
                    if (g.count == 0) continue;
                    MetalDispatchRange rg{g.start, g.count, s, 0u};
                    [enc setBytes:&p length:sizeof(GpuClothParams) atIndex:0];
                    [enc setBytes:&rg length:sizeof(MetalDispatchRange) atIndex:1];
                    [enc setBuffer:ctx->buf_vel offset:0 atIndex:2];
                    [enc setBuffer:ctx->buf_edges offset:0 atIndex:3];
                    dispatch_1d(enc, ctx->pso_damp_internal, g.count);
                }
            }
        }

        [enc endEncoding];
        [cmd commit];
        [cmd waitUntilCompleted];

        if (cmd.status != MTLCommandBufferStatusCompleted) {
            return 0;
        }

        const float* pos_ptr = static_cast<const float*>(ctx->buf_pos.contents);
        for (uint32_t i = 0; i < ctx->vertex_count; ++i) {
            out_positions_xyz[i * 3 + 0] = pos_ptr[i * 4 + 0];
            out_positions_xyz[i * 3 + 1] = pos_ptr[i * 4 + 1];
            out_positions_xyz[i * 3 + 2] = pos_ptr[i * 4 + 2];
        }
        if (out_velocities_xyz) {
            const float* vel_ptr = static_cast<const float*>(ctx->buf_vel.contents);
            for (uint32_t i = 0; i < ctx->vertex_count; ++i) {
                out_velocities_xyz[i * 3 + 0] = vel_ptr[i * 4 + 0];
                out_velocities_xyz[i * 3 + 1] = vel_ptr[i * 4 + 1];
                out_velocities_xyz[i * 3 + 2] = vel_ptr[i * 4 + 2];
            }
        }
        if (out_touched) {
            const uint32_t* flags_ptr = static_cast<const uint32_t*>(ctx->buf_flags.contents);
            for (uint32_t i = 0; i < ctx->vertex_count; ++i) {
                out_touched[i] = ((flags_ptr[i] & 6u) != 0u) ? 1u : 0u;
            }
        }
        return 1;
    }
}

} // extern "C"
