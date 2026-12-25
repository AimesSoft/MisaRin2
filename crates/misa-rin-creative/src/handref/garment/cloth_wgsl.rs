//! 第 6 端 WebGPU（WGSL Compute Shader）1:1 布料求解器源码与 `"MRCL"` v2 二进制协议打包层。
//!
//! Web 端 `viewport_3d.web.js` 检测 `navigator.gpu` 可用时，加载同构的 `CLOTH_WGSL_SOURCE`
//! 与打包好的 `"MRCL"` v2 二进制上传包在浏览器 WebGPU Compute 管线中完整执行：
//! - 机织正交各向异性 3×3 耦合三角形单元 `cloth_solve_weave`
//! - 沿边交替拉伸 `cloth_solve_stretch`、`cloth_hold_fabric` 与高张力保护
//! - 离散薄壳弯曲与屈服折痕 `cloth_solve_bend`
//! - 纽扣竖槽闭合 `cloth_solve_buttons` 与解扣正弦拨开 `cloth_release_buttons`
//! - 连续点-面/边-边空间哈希自碰撞、多层协同跟随 `cloth_follow_together`、安全行程上限 `cloth_bound_moves`、
//!   Volino `cloth_untangle`、8-pass 定点累加 `cloth_solve_self_collision` (`pushApart`) 与接触阻尼 `cloth_damp_contacts`。
//! 每个计算入口静态引用的存储缓冲严格 `<= 8` 个，满足浏览器默认 `maxStorageBuffersPerShaderStage = 8` 上限。

use crate::handref::garment::solver_gpu::{
    GpuClothButtonPull, GpuClothClosure, GpuClothEdge, GpuClothGroup, GpuClothHinge,
    GpuClothParams, GpuClothWeaveElement,
};

/// WebGPU 布料网格二进制协议魔数（`"MRCL"`）。
pub const GPU_CLOTH_BLOB_MAGIC: [u8; 4] = *b"MRCL";
/// 协议版本号（v2：含 256B `GpuClothParams`、三角形面、机织单元与解扣拨开对）。
pub const GPU_CLOTH_BLOB_VERSION: u32 = 2;
/// 固定头部字节数（64 字节 = 4 × 16B）。
pub const GPU_CLOTH_BLOB_HEADER_BYTES: usize = 64;

/// 完整 1:1 WebGPU WGSL 布料物理 Compute Shader 源码（与原生 Metal/D3D11/GL4.3/GLES3.1 逐内核同构）。
pub const CLOTH_WGSL_SOURCE: &str = r#"
const NO_VERTEX: u32 = 0xFFFFFFFFu;
const FREE_BOUND: u32 = 0xFFFFFFFFu;
const EDGE_EDGE: u32 = 0x80000000u;
const GRID_TABLE: u32 = 16384u;
const GRID_HEADERS: u32 = 32768u;
const SEARCH_LANES: u32 = 4u;

const CROWDED: u32 = 1u;
const TANGLED: u32 = 2u;
const TOUCHED: u32 = 4u;

const TAU: f32 = 6.283185307179586;
const PI: f32 = 3.141592653589793;
const GRIP_PRESSURE: f32 = 3000.0;
const PARALLEL_SIN: f32 = 0.05;
const FOLDED_RATIO: f32 = 0.85;
const FIXED_POS: f32 = 1e8;
const FIXED_SPEED: f32 = 1e5;
const SHARE_GAP: f32 = 0.9;
const DRIFT_RATIO: f32 = 0.2;
const GRAZING_SIN: f32 = 0.2;
const SUBSTEP_REF: f32 = 0.0016666667;

struct ClothParams {
  gravity: vec3f,
  h: f32,

  drag: f32,
  tension: f32,
  compression: f32,
  bend_scale: f32,

  crease: f32,
  thickness: f32,
  friction: f32,
  floor_y: f32,

  internal_damping: f32,
  self_distance: f32,
  recovery: f32,
  grip_travel_limit: f32,

  stool_z: f32,
  stool_radius: f32,
  stool_round: f32,
  stool_from: f32,

  stool_to: f32,
  board_x: f32,
  board_y: f32,
  board_z: f32,

  board_round: f32,
  shank_length: f32,
  density: f32,
  release_force: f32,

  vertex_count: u32,
  edge_count: u32,
  hinge_count: u32,
  closure_count: u32,

  edge_group_count: u32,
  hinge_group_count: u32,
  collar_start: u32,
  substeps: u32,

  cell_size: f32,
  grid_table_size: u32,
  self_collision_enabled: u32,
  has_floor: u32,

  release_step: f32,
  release_steps: f32,
  stretch_iters: u32,
  substep_index: u32,

  grip_goal: vec3f,
  grip_count: u32,

  slack: f32,
  untangle: f32,
  longest_edge: f32,
  travel: f32,

  search_interval: f32,
  vertex_cell: f32,
  face_cell: f32,
  edge_cell: f32,

  placket_gap: f32,
  compressed_gap: f32,
  face_count: u32,
  pull_count: u32,

  weave_count: u32,
  contact_capacity: u32,
  crossing_capacity: u32,
  sim_flags: u32,
};

struct DispatchRange {
  start: u32,
  count: u32,
  substep: u32,
  flags: u32,
};

struct ClothEdge {
  v0: u32,
  v1: u32,
  opp0: u32,
  opp1: u32,
  rest_len: f32,
  inv_mass0: f32,
  inv_mass1: f32,
  stiffness: f32,
};

struct ClothHinge {
  e0: u32,
  e1: u32,
  w0: u32,
  w1: u32,
  compliance_ratio: f32,
  yield_mult: f32,
  rest_angle: f32,
  pad0: f32,
};

struct ClothWeaveElement {
  v0: u32,
  v1: u32,
  v2: u32,
  lambda_u: f32,
  du0: f32,
  du1: f32,
  du2: f32,
  lambda_v: f32,
  dv0: f32,
  dv1: f32,
  dv2: f32,
  lambda_s: f32,
  alpha: vec4f,
};

struct ClothClosure {
  button_v: u32,
  eye_v: u32,
  left_v: u32,
  right_v: u32,
  down_v: u32,
  up_v: u32,
  slot_half: f32,
  slot_radius: f32,
};

struct ClothPlane {
  normal: vec3f,
  offset: f32,
  sweep: vec3f,
  active: f32,
};

struct ClothVertexDyn {
  anchor: vec3f,
  backstop: f32,
  anchor_normal: vec3f,
  leash: f32,
  carried: vec3f,
  pad0: f32,
  slide: vec3f,
  pad1: f32,
  push: vec3f,
  pad2: f32,
};

struct ClothGripItem {
  vertex_idx: u32,
  weight: f32,
  pad0: u32,
  pad1: u32,
};

struct ClothMove {
  led: vec4f,
  own: vec4f,
};

struct Gap {
  normal: vec3f,
  distance: f32,
  weight: vec4f,
  valid: bool,
};

struct Hit {
  normal: vec3f,
  s: f32,
  weight: vec3f,
  valid: bool,
};

@group(0) @binding(0) var<uniform> params: ClothParams;
@group(0) @binding(1) var<uniform> range: DispatchRange;
@group(0) @binding(2) var<storage, read_write> pos: array<vec4f>;
@group(0) @binding(3) var<storage, read_write> prev_pos: array<vec4f>;
@group(0) @binding(4) var<storage, read_write> vel: array<vec4f>;
@group(0) @binding(5) var<storage, read> rest_pos: array<vec4f>;
@group(0) @binding(6) var<storage, read> faces: array<vec4u>;
@group(0) @binding(7) var<storage, read> edges: array<ClothEdge>;
@group(0) @binding(8) var<storage, read> hinges: array<ClothHinge>;
@group(0) @binding(9) var<storage, read_write> weave_elems: array<ClothWeaveElement>;
@group(0) @binding(10) var<storage, read> closures: array<ClothClosure>;
@group(0) @binding(11) var<storage, read> button_pulls: array<vec4u>;
@group(0) @binding(12) var<storage, read> dyn: array<ClothVertexDyn>;
@group(0) @binding(13) var<storage, read> planes: array<ClothPlane>;
@group(0) @binding(14) var<storage, read> grip_items: array<ClothGripItem>;
@group(0) @binding(15) var<storage, read_write> grip_state: array<vec4f>;
@group(0) @binding(16) var<storage, read_write> led: array<vec4f>;
@group(0) @binding(17) var<storage, read_write> moves: array<ClothMove>;
@group(0) @binding(18) var<storage, read_write> searched: array<vec4f>;
@group(0) @binding(19) var<storage, read_write> grid: array<atomic<u32>>;
@group(0) @binding(20) var<storage, read_write> balls: array<vec4f>;
@group(0) @binding(21) var<storage, read_write> flags: array<atomic<u32>>;
@group(0) @binding(22) var<storage, read_write> contacts: array<vec4u>;
@group(0) @binding(23) var<storage, read_write> crossings: array<vec2u>;
@group(0) @binding(24) var<storage, read_write> counts: array<atomic<u32>>;
@group(0) @binding(25) var<storage, read_write> sep_start: array<f32>;
@group(0) @binding(26) var<storage, read_write> gap_start: array<vec4f>;
@group(0) @binding(27) var<storage, read_write> touching: array<vec4f>;
@group(0) @binding(28) var<storage, read_write> sum: array<atomic<i32>>;
@group(0) @binding(29) var<storage, read_write> bound: array<atomic<u32>>;

fn limited_vec(dv: vec3f, lim: f32) -> vec3f {
  return dv * min(1.0, lim / max(1e-9, length(dv)));
}

fn within_sphere(p: vec3f, center: vec3f, radius: f32) -> vec3f {
  let away = p - center;
  return center + away * min(1.0, radius / max(length(away), 1e-12));
}

fn grip_travel() -> f32 {
  return min(0.5 * params.self_distance, params.travel / max(params.search_interval, 1.0));
}

fn grip_step(center: vec3f) -> vec3f {
  let offset = (params.grip_goal - center) * (1.0 - exp(-100.0 * params.h));
  return limited_vec(offset, min(grip_travel(), params.grip_travel_limit));
}

fn apply_rest(p: vec3f, from_p: vec3f, normal: vec3f, depth: f32, drift: vec3f) -> vec3f {
  let out_p = p + normal * depth;
  let moved = out_p - from_p - drift;
  let sl = moved - normal * dot(moved, normal);
  let dist = length(sl);
  if (dist <= 1e-12) { return out_p; }
  return out_p - sl * min(1.0, params.friction * depth / dist);
}

fn on_board(p: vec3f, prev_p: vec3f, top: f32, drift: vec3f) -> vec3f {
  let r = params.board_round;
  let delta = p - vec3f(0.0, top - params.board_y, params.stool_z);
  let q = abs(delta) - vec3f(params.board_x, params.board_y, params.board_z) + r;
  let outside = max(q, vec3f(0.0));
  let d = length(outside);
  let nearest = max(q.x, max(q.y, q.z));
  let depth = params.thickness + r - d - min(nearest, 0.0);
  if (depth <= 0.0) { return p; }
  var n = vec3f(0.0, 1.0, 0.0);
  if (d > 0.0) { n = outside / d; }
  else if (nearest == q.x) { n = vec3f(1.0, 0.0, 0.0); }
  else if (nearest == q.z) { n = vec3f(0.0, 0.0, 1.0); }
  let sgn = select(vec3f(-1.0), vec3f(1.0), delta >= vec3f(0.0));
  return apply_rest(p, prev_p, n * sgn, depth, drift);
}

fn board_correction(p: vec3f, substep: u32) -> vec3f {
  if (params.board_round > 0.0) {
    let top = mix(params.stool_from, params.stool_to, f32(substep) / max(1.0, f32(params.substeps)));
    if (top > params.floor_y && abs(p.y - top + params.board_y) < params.board_y + params.thickness) {
      return on_board(p, p, top, vec3f(0.0)) - p;
    }
  }
  return vec3f(0.0);
}

fn cell_of(p: vec3f, size: f32) -> vec3i {
  return vec3i(floor(p / max(size, 1e-4)));
}

fn bucket_of(c: vec3i) -> u32 {
  return ((u32(c.x) * 92837111u) ^ (u32(c.y) * 689287499u) ^ (u32(c.z) * 283923481u)) & (GRID_TABLE - 1u);
}

fn neighbor_offset(k: u32) -> vec3i {
  return vec3i(vec3u(k % 3u, (k / 3u) % 3u, k / 9u)) - vec3i(1);
}

fn enroll_item(item: u32, cell: vec3i, radius: f32) {
  let bucket = bucket_of(cell);
  let prev = atomicExchange(&grid[bucket], item + 1u);
  atomicStore(&grid[GRID_HEADERS + item], prev);
  if (radius > 0.0) {
    atomicMax(&grid[GRID_TABLE + bucket], bitcast<u32>(radius));
  }
}

fn first_in(cell: vec3i) -> u32 {
  return atomicLoad(&grid[bucket_of(cell)]);
}

fn next_of(n: u32) -> u32 {
  return atomicLoad(&grid[GRID_HEADERS + n - 1u]);
}

fn in_reach(center: vec3f, cell: vec3i, size: f32, radius: f32) -> bool {
  let d = max(abs(center - (vec3f(cell) + 0.5) * size) - 0.5 * size, vec3f(0.0));
  let reach = radius + bitcast<f32>(atomicLoad(&grid[GRID_TABLE + bucket_of(cell)]));
  return dot(d, d) <= reach * reach;
}

fn near_ball(own: vec4f, ball: vec4f, reach: f32, cell: vec3i, size: f32) -> bool {
  let d = own.xyz - ball.xyz;
  let far = own.w + ball.w + reach;
  return dot(d, d) <= far * far && all(cell_of(ball.xyz, size) == cell);
}

fn is_crowded(v: u32) -> bool {
  return (atomicLoad(&flags[v]) & CROWDED) != 0u;
}

fn is_tangled(v: u32) -> bool {
  return (atomicLoad(&flags[v]) & TANGLED) != 0u;
}

fn apart_move(a: u32, b: u32) -> f32 {
  let p = moves[a].own.xyz;
  let q = moves[b].own.xyz;
  return distance(moves[a].led.xyz, moves[b].led.xyz) + max(distance(p, q), max(length(p), length(q)));
}

fn face_gap(p: vec3f, a: vec3f, b: vec3f, c: vec3f, inside: bool) -> Gap {
  var out: Gap;
  let u = b - a;
  let v = c - a;
  let w = p - a;
  let n = cross(u, v);
  let l = length(n);
  if (l < 1e-9) { return out; }
  out.normal = n / l;
  let beta = dot(cross(w, v), out.normal) / l;
  let gamma = dot(cross(u, w), out.normal) / l;
  out.weight = vec4f(1.0, beta + gamma - 1.0, -beta, -gamma);
  out.distance = dot(w, out.normal);
  out.valid = !inside || (beta >= 0.0 && gamma >= 0.0 && beta + gamma <= 1.0);
  return out;
}

fn edge_gap(a: vec3f, b: vec3f, p: vec3f, q: vec3f, inside: bool) -> Gap {
  var out: Gap;
  let u = b - a;
  let v = q - p;
  let r = a - p;
  let uu = dot(u, u);
  let vv = dot(v, v);
  let uv = dot(u, v);
  let n = cross(u, v);
  let n2 = dot(n, n);
  if (n2 <= PARALLEL_SIN * PARALLEL_SIN * uu * vv) { return out; }
  let s = (uv * dot(v, r) - vv * dot(u, r)) / n2;
  let t = (uu * dot(v, r) - uv * dot(u, r)) / n2;
  out.normal = n / sqrt(n2);
  out.distance = dot(r, out.normal);
  out.weight = vec4f(1.0 - s, s, t - 1.0, -t);
  out.valid = !inside || (s >= 0.0 && s <= 1.0 && t >= 0.0 && t <= 1.0);
  return out;
}

fn measure_gap(ee: bool, a: vec3f, b: vec3f, c: vec3f, d: vec3f, inside: bool) -> Gap {
  if (ee) { return edge_gap(a, b, c, d, inside); }
  return face_gap(a, b, c, d, inside);
}

fn segment_distance(a: vec3f, b: vec3f, p: vec3f, q: vec3f) -> f32 {
  let u = b - a;
  let v = q - p;
  let r = a - p;
  let uu = dot(u, u);
  let vv = dot(v, v);
  let uv = dot(u, v);
  let ur = dot(u, r);
  let vr = dot(v, r);
  let n2 = uu * vv - uv * uv;
  var s = 0.0;
  if (n2 > 1e-6 * uu * vv) { s = clamp((uv * vr - ur * vv) / n2, 0.0, 1.0); }
  var t = select(0.0, (uv * s + vr) / max(vv, 1e-18), vv > 1e-18);
  if (t < 0.0 || t > 1.0) {
    t = clamp(t, 0.0, 1.0);
    s = select(0.0, clamp((uv * t - ur) / max(uu, 1e-18), 0.0, 1.0), uu > 1e-18);
  }
  return length(r + u * s - v * t);
}

fn point_segment_distance(p: vec3f, a: vec3f, b: vec3f) -> f32 {
  let u = b - a;
  let uu = dot(u, u);
  let t = select(0.0, clamp(dot(p - a, u) / max(uu, 1e-18), 0.0, 1.0), uu > 1e-18);
  return length(p - a - u * t);
}

fn triangle_distance(p: vec3f, a: vec3f, b: vec3f, c: vec3f) -> f32 {
  let g = face_gap(p, a, b, c, true);
  if (g.valid) { return abs(g.distance); }
  return min(point_segment_distance(p, a, b), min(point_segment_distance(p, b, c), point_segment_distance(p, c, a)));
}

fn separation_dist(ee: bool, a: vec3f, b: vec3f, c: vec3f, d: vec3f) -> f32 {
  if (ee) { return segment_distance(a, b, c, d); }
  return triangle_distance(a, b, c, d);
}

fn spread_dist(ee: bool, a: vec3f, b: vec3f, c: vec3f, d: vec3f) -> f32 {
  let first = max(distance(a, c), distance(a, d));
  return max(first, select(distance(a, b), max(distance(b, c), distance(b, d)), ee));
}

fn pierce_tri(a: vec3f, b: vec3f, p: vec3f, q: vec3f, r: vec3f) -> Hit {
  var out: Hit;
  let u = q - p;
  let v = r - p;
  let n = cross(u, v);
  let l = length(n);
  if (l < 1e-9) { return out; }
  out.normal = n / l;
  let da = dot(out.normal, a - p);
  let db = dot(out.normal, b - p);
  if (da * db >= 0.0) { return out; }
  out.s = da / (da - db);
  let w = mix(a, b, out.s) - p;
  let kq = dot(cross(w, v), out.normal) / l;
  let kr = dot(cross(u, w), out.normal) / l;
  out.weight = vec3f(1.0 - kq - kr, kq, kr);
  out.valid = kq >= 0.0 && kr >= 0.0 && kq + kr <= 1.0;
  return out;
}

fn accumulate_sum(v: u32, by: vec3f, unit: f32) {
  let q = vec3i(round(by * unit));
  atomicAdd(&sum[v * 4u], q.x);
  atomicAdd(&sum[v * 4u + 1u], q.y);
  atomicAdd(&sum[v * 4u + 2u], q.z);
  atomicAdd(&sum[v * 4u + 3u], 1);
}

fn collect_sum(v: u32, unit: f32) -> vec3f {
  if (atomicLoad(&sum[v * 4u + 3u]) == 0) { return vec3f(0.0); }
  let q = vec3i(
    atomicExchange(&sum[v * 4u], 0),
    atomicExchange(&sum[v * 4u + 1u], 0),
    atomicExchange(&sum[v * 4u + 2u], 0)
  );
  let n = atomicExchange(&sum[v * 4u + 3u], 0);
  return vec3f(q) / (unit * f32(max(n, 1)));
}

@compute @workgroup_size(64)
fn cloth_init_frame(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  atomicStore(&flags[i], select(0u, TOUCHED, planes[i].active > 0.5));
  atomicStore(&bound[i], FREE_BOUND);
  atomicStore(&sum[i * 4u + 0u], 0);
  atomicStore(&sum[i * 4u + 1u], 0);
  atomicStore(&sum[i * 4u + 2u], 0);
  atomicStore(&sum[i * 4u + 3u], 0);
}

@compute @workgroup_size(1)
fn cloth_pull_fabric(@builtin(global_invocation_id) id: vec3u) {
  if (id.x != 0u || params.grip_count == 0u) { return; }
  var center = vec3f(0.0);
  var motion = vec3f(0.0);
  for (var i = 0u; i < params.grip_count; i++) {
    let v = grip_items[i].vertex_idx;
    let w = grip_items[i].weight;
    if (v < params.vertex_count) {
      center += pos[v].xyz * w;
      motion += vel[v].xyz * w;
    }
  }
  let delta = grip_step(center);
  let lim = GRIP_PRESSURE * params.friction * params.h / max(params.density, 1e-4);
  let dv = limited_vec(delta / max(params.h, 1e-6) - motion, lim);
  grip_state[0] = vec4f(dv, lim);
  for (var i = 0u; i < params.grip_count; i++) {
    let v = grip_items[i].vertex_idx;
    let w = grip_items[i].weight;
    if (v < params.vertex_count && pos[v].w > 0.0 && w > 0.0) {
      vel[v] = vec4f(vel[v].xyz + dv, 0.0);
    }
  }
}

@compute @workgroup_size(1)
fn cloth_hold_fabric(@builtin(global_invocation_id) id: vec3u) {
  if (id.x != 0u || params.grip_count == 0u) { return; }
  var start_p = vec3f(0.0);
  var now_p = vec3f(0.0);
  for (var i = 0u; i < params.grip_count; i++) {
    let v = grip_items[i].vertex_idx;
    let w = grip_items[i].weight;
    if (v < params.vertex_count) {
      start_p += prev_pos[v].xyz * w;
      now_p += pos[v].xyz * w;
    }
  }
  let applied = grip_state[0];
  let dv = (start_p + grip_step(start_p) - now_p) / max(params.h, 1e-6);
  let total = limited_vec(applied.xyz + dv, applied.w);
  let corr = (total - applied.xyz) * params.h;
  grip_state[0] = vec4f(total, applied.w);
  for (var i = 0u; i < params.grip_count; i++) {
    let v = grip_items[i].vertex_idx;
    let w = grip_items[i].weight;
    if (v < params.vertex_count && pos[v].w > 0.0 && w > 0.0) {
      pos[v] = vec4f(pos[v].xyz + corr, pos[v].w);
    }
  }
}

@compute @workgroup_size(64)
fn cloth_follow_anchors(@builtin(global_invocation_id) id: vec3u) {
  if (id.x < params.vertex_count) {
    led[id.x] = vec4f(dyn[id.x].carried, 0.0);
  }
}

@compute @workgroup_size(64)
fn cloth_follow_drag(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let base = dyn[i].carried;
  let disp = within_sphere(vel[i].xyz * params.h, base, grip_travel());
  led[i] = vec4f(select(base, disp, pos[i].w > 0.0), 0.0);
}

@compute @workgroup_size(64)
fn cloth_transport(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let e = edges[range.start + id.x];
  let wsum = e.inv_mass0 + e.inv_mass1;
  if (wsum <= 1e-12) { return; }
  let edge_v = pos[e.v0].xyz - pos[e.v1].xyz;
  let next_v = edge_v + led[e.v0].xyz - led[e.v1].xyz;
  let l = length(next_v);
  let extra = l - max(length(edge_v), e.rest_len);
  if (extra <= 0.0 || l <= 1e-12) { return; }
  let corr = next_v * (extra / (l * wsum));
  if (e.inv_mass0 > 0.0) { led[e.v0] = vec4f(led[e.v0].xyz - corr * e.inv_mass0, led[e.v0].w); }
  if (e.inv_mass1 > 0.0) { led[e.v1] = vec4f(led[e.v1].xyz + corr * e.inv_mass1, led[e.v1].w); }
}

@compute @workgroup_size(64)
fn cloth_predict_moves(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let together = led[i].xyz * params.search_interval;
  let own = vel[i].xyz * params.h * params.search_interval - together;
  let sc = min(1.0, params.travel / max(length(own), 1e-12));
  moves[i] = ClothMove(vec4f(together, 0.0), vec4f(own * sc, 0.0));
  searched[i] = pos[i];
}

@compute @workgroup_size(1)
fn cloth_clear_counts() {
  atomicStore(&counts[0], 0u);
  atomicStore(&counts[1], 0u);
}

@compute @workgroup_size(64)
fn cloth_clear_hash(@builtin(global_invocation_id) id: vec3u) {
  if (id.x < range.count) {
    atomicStore(&grid[id.x], 0u);
  }
}

@compute @workgroup_size(64)
fn cloth_build_hash(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  atomicAnd(&flags[i], TOUCHED);
  enroll_item(i, cell_of(pos[i].xyz, params.vertex_cell), 0.0);
}

@compute @workgroup_size(64)
fn cloth_find_crowded(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  if (rest_pos[i].w <= 0.0 || i >= params.collar_start) {
    atomicOr(&flags[i], CROWDED);
    return;
  }
  let p = pos[i].xyz;
  let home = cell_of(p, params.vertex_cell);
  let half2 = params.longest_edge * params.longest_edge * 0.5;
  for (var k = 0u; k < 27u; k++) {
    for (var n = first_in(home + neighbor_offset(k)); n != 0u; n = next_of(n)) {
      let j = n - 1u;
      let d = p - pos[j].xyz;
      let d2 = dot(d, d);
      let r = (rest_pos[i].xyz - rest_pos[j].xyz) * max(rest_pos[i].w, rest_pos[j].w);
      if (j < params.collar_start && d2 >= FOLDED_RATIO * FOLDED_RATIO * dot(r, r)) { continue; }
      let reach = params.self_distance + params.slack + apart_move(i, j);
      if (d2 <= reach * reach + half2) {
        atomicOr(&flags[i], CROWDED);
        return;
      }
    }
  }
}

@compute @workgroup_size(64)
fn cloth_grid_faces(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.face_count) { return; }
  let f = faces[id.x].xyz;
  if (is_crowded(f.x) || is_crowded(f.y) || is_crowded(f.z)) {
    let a = pos[f.x].xyz;
    let b = pos[f.y].xyz;
    let c = pos[f.z].xyz;
    let center = (a + b + c) / 3.0;
    let rad = max(distance(a, center), max(distance(b, center), distance(c, center)));
    balls[id.x] = vec4f(center, rad);
    enroll_item(id.x, cell_of(center, params.face_cell), rad);
  }
}

@compute @workgroup_size(64)
fn cloth_find_crossings(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x / SEARCH_LANES;
  if (i >= params.edge_count) { return; }
  let e = edges[i];
  if (!is_crowded(e.v0) && !is_crowded(e.v1)) { return; }
  let pa = pos[e.v0].xyz;
  let pb = pos[e.v1].xyz;
  let own = vec4f((pa + pb) * 0.5, distance(pa, pb) * 0.5);
  let home = cell_of(own.xyz, params.face_cell);
  for (var k = id.x % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
    let cell = home + neighbor_offset(k);
    if (!in_reach(own.xyz, cell, params.face_cell, own.w)) { continue; }
    for (var n = first_in(cell); n != 0u; n = next_of(n)) {
      let item = n - 1u;
      if (!near_ball(own, balls[item], 0.0, cell, params.face_cell)) { continue; }
      let f = faces[item].xyz;
      if (any(f == vec3u(e.v0)) || any(f == vec3u(e.v1)) ||
          !pierce_tri(pa, pb, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz).valid) {
        continue;
      }
      let at = atomicAdd(&counts[1], 1u);
      if (at < params.crossing_capacity) { crossings[at] = vec2u(i, item); }
      atomicOr(&flags[f.x], TANGLED);
      atomicOr(&flags[f.y], TANGLED);
      atomicOr(&flags[f.z], TANGLED);
      atomicOr(&flags[e.v0], TANGLED);
      atomicOr(&flags[e.v1], TANGLED);
    }
  }
}

@compute @workgroup_size(64)
fn cloth_find_face_contacts(@builtin(global_invocation_id) id: vec3u) {
  let p = id.x / SEARCH_LANES;
  if (p >= params.vertex_count || !is_crowded(p)) { return; }
  let own = vec4f(pos[p].xyz, 0.0);
  let widest = params.self_distance + params.slack + 2.0 * params.travel;
  let home = cell_of(own.xyz, params.face_cell);
  for (var k = id.x % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
    let cell = home + neighbor_offset(k);
    if (!in_reach(own.xyz, cell, params.face_cell, widest)) { continue; }
    for (var n = first_in(cell); n != 0u; n = next_of(n)) {
      let item = n - 1u;
      if (!near_ball(own, balls[item], widest, cell, params.face_cell)) { continue; }
      let f = faces[item].xyz;
      if (any(f == vec3u(p))) { continue; }
      let reach = params.self_distance + params.slack + max(apart_move(p, f.x), max(apart_move(p, f.y), apart_move(p, f.z)));
      if (triangle_distance(own.xyz, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz) <= reach) {
        if (!(is_tangled(p) && is_tangled(f.x) && is_tangled(f.y) && is_tangled(f.z))) {
          let at = atomicAdd(&counts[0], 1u);
          if (at < params.contact_capacity) { contacts[at] = vec4u(p, f); }
        }
      }
    }
  }
}

@compute @workgroup_size(64)
fn cloth_grid_edges(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.edge_count) { return; }
  let e = edges[id.x];
  if (is_crowded(e.v0) || is_crowded(e.v1)) {
    let a = pos[e.v0].xyz;
    let b = pos[e.v1].xyz;
    let ball = vec4f((a + b) * 0.5, distance(a, b) * 0.5);
    balls[id.x] = ball;
    enroll_item(id.x, cell_of(ball.xyz, params.edge_cell), ball.w);
  }
}

@compute @workgroup_size(64)
fn cloth_find_edge_contacts(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x / SEARCH_LANES;
  if (i >= params.edge_count) { return; }
  let e = edges[i];
  if (!is_crowded(e.v0) && !is_crowded(e.v1)) { return; }
  let own = balls[i];
  let widest = params.self_distance + params.slack + 2.0 * params.travel;
  let home = cell_of(own.xyz, params.edge_cell);
  for (var k = id.x % SEARCH_LANES; k < 27u; k += SEARCH_LANES) {
    let cell = home + neighbor_offset(k);
    if (!in_reach(own.xyz, cell, params.edge_cell, own.w + widest)) { continue; }
    for (var n = first_in(cell); n != 0u; n = next_of(n)) {
      let item = n - 1u;
      if (item <= i || !near_ball(own, balls[item], widest, cell, params.edge_cell)) { continue; }
      let f = edges[item];
      if (f.v0 == e.v0 || f.v1 == e.v0 || f.v0 == e.v1 || f.v1 == e.v1) { continue; }
      let reach = params.self_distance + params.slack +
                  max(max(apart_move(e.v0, f.v0), apart_move(e.v0, f.v1)),
                      max(apart_move(e.v1, f.v0), apart_move(e.v1, f.v1)));
      if (segment_distance(pos[e.v0].xyz, pos[e.v1].xyz, pos[f.v0].xyz, pos[f.v1].xyz) <= reach) {
        if (!(is_tangled(e.v0) && is_tangled(e.v1) && is_tangled(f.v0) && is_tangled(f.v1))) {
          let at = atomicAdd(&counts[0], 1u);
          if (at < params.contact_capacity) {
            contacts[at] = vec4u(e.v0 | EDGE_EDGE, e.v1, f.v0, f.v1);
          }
        }
      }
    }
  }
}

@compute @workgroup_size(1)
fn cloth_limit_counts() {
  let c = min(atomicLoad(&counts[0]), params.contact_capacity);
  let p = min(atomicLoad(&counts[1]), params.crossing_capacity);
  atomicStore(&counts[0], c);
  atomicStore(&counts[1], p);
}

@compute @workgroup_size(64)
fn cloth_integrate(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let at = pos[i];
  prev_pos[i] = at;
  if (at.w <= 0.0) {
    let left = f32(params.substeps - range.substep);
    pos[i] = vec4f(dyn[i].anchor - dyn[i].carried * left, 0.0);
    return;
  }
  let v = (vel[i].xyz + (params.gravity + dyn[i].push) * params.h) * params.drag;
  vel[i] = vec4f(v, 0.0);
  pos[i] = vec4f(at.xyz + v * params.h, at.w);
}

@compute @workgroup_size(64)
fn cloth_release_buttons(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.pull_count) { return; }
  let pair = button_pulls[id.x];
  let eye = pos[pair.x];
  let btn = pos[pair.y];
  let axis = (eye.xyz - pos[pair.z].xyz) - (btn.xyz - pos[pair.w].xyz);
  let phase = (params.release_step + f32(range.substep) - 0.5) / max(params.release_steps, 1.0);
  let dir = axis / max(length(axis), 1e-9);
  let speed = dot(vel[pair.x].xyz - vel[pair.y].xyz, dir);
  let force = dir * params.release_force * sin(PI * phase) * clamp(1.0 - speed / 0.65, 0.0, 1.0);
  let disp = force * params.h * params.h;
  if (eye.w > 0.0) { pos[pair.x] = vec4f(eye.xyz + disp * eye.w, eye.w); }
  if (btn.w > 0.0) { pos[pair.y] = vec4f(btn.xyz - disp * btn.w, btn.w); }
}

@compute @workgroup_size(64)
fn cloth_solve_weave(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let k = range.start + id.x;
  let e = weave_elems[k];
  let prev = select(vec3f(e.lambda_u, e.lambda_v, e.lambda_s), vec3f(0.0), range.flags != 0u);
  let a = pos[e.v0];
  let b = pos[e.v1];
  let c = pos[e.v2];
  let w = vec3f(a.w, b.w, c.w);
  let edu = vec3f(e.du0, e.du1, e.du2);
  let edv = vec3f(e.dv0, e.dv1, e.dv2);
  let u = (b.xyz - a.xyz) * edu.y + (c.xyz - a.xyz) * edu.z;
  let v = (b.xyz - a.xyz) * edv.y + (c.xyz - a.xyz) * edv.z;
  let l = max(vec2f(length(u), length(v)), vec2f(1e-7));
  let s = dot(u, v);

  let uu = dot(edu * w, edu);
  let vv = dot(edv * w, edv);
  let uv = dot(edu * w, edv);
  let uv_entry = uv * s / (l.x * l.y);
  let us = uu * s / l.x + uv * l.x;
  let vs = vv * s / l.y + uv * l.y;
  let ss = uu * l.y * l.y + vv * l.x * l.x + 2.0 * uv * s;

  let h_ratio = SUBSTEP_REF / max(params.h, 1e-6);
  let alpha = e.alpha * (h_ratio * h_ratio);

  let gp = vec3f(
    uu * prev.x + uv_entry * prev.y + us * prev.z,
    uv_entry * prev.x + vv * prev.y + vs * prev.z,
    us * prev.x + vs * prev.y + ss * prev.z
  );
  let rhs = vec3f(vec2f(1.0) - l, -s) + gp;
  let coupling = vec2f(us, vs);
  let z = ss + alpha.z;
  if (z <= 1e-12) { return; }
  let diag = vec2f(uu, vv) - coupling * coupling / z;
  let off = uv_entry - us * vs / z;
  let f = rhs.xy - coupling * (rhs.z / z);
  let trial = f / max(diag + select(alpha.ww, alpha.xy, f < vec2f(0.0)), vec2f(1e-12));
  let tens = (f - off * trial.yx) < vec2f(0.0);
  let d = diag + select(alpha.ww, alpha.xy, tens);
  let det2 = d.x * d.y - off * off;
  if (abs(det2) <= 1e-20) { return; }
  let yarn = (f * d.yx - off * f.yx) / det2;
  let total = vec3f(yarn, (rhs.z - dot(coupling, yarn)) / z);
  weave_elems[k].lambda_u = total.x;
  weave_elems[k].lambda_v = total.y;
  weave_elems[k].lambda_s = total.z;
  let dlam = total - prev;
  let du_v = u * (dlam.x / l.x) + v * dlam.z;
  let dv_v = v * (dlam.y / l.y) + u * dlam.z;
  if (a.w > 0.0) { pos[e.v0] = vec4f(a.xyz + (du_v * edu.x + dv_v * edv.x) * a.w, a.w); }
  if (b.w > 0.0) { pos[e.v1] = vec4f(b.xyz + (du_v * edu.y + dv_v * edv.y) * b.w, b.w); }
  if (c.w > 0.0) { pos[e.v2] = vec4f(c.xyz + (du_v * edu.z + dv_v * edv.z) * c.w, c.w); }
}

@compute @workgroup_size(64)
fn cloth_solve_stretch(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let e = edges[range.start + id.x];
  let p0 = pos[e.v0];
  let p1 = pos[e.v1];
  let d = p0.xyz - p1.xyz;
  let l = length(d);
  let limit_only = range.flags != 0u;
  let rest = select(e.rest_len, e.rest_len + 2.0 * params.grip_travel_limit, limit_only);
  if (l < 1e-9 || (limit_only && l <= rest)) { return; }
  let comp = select(max(params.compression / max(e.stiffness, 1e-4), params.tension), params.tension, l > e.rest_len);
  let denom = l * (e.inv_mass0 + e.inv_mass1 + comp);
  if (denom <= 1e-12) { return; }
  let s = d * ((rest - l) / denom);
  if (e.inv_mass0 > 0.0) { pos[e.v0] = vec4f(p0.xyz + s * e.inv_mass0, p0.w); }
  if (e.inv_mass1 > 0.0) { pos[e.v1] = vec4f(p1.xyz - s * e.inv_mass1, p1.w); }
}

@compute @workgroup_size(64)
fn cloth_solve_bend(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let h = hinges[range.start + id.x];
  let a = pos[h.e0];
  let b = pos[h.e1];
  let p = pos[h.w0];
  let r = pos[h.w1];
  let e = b.xyz - a.xyz;
  let l = length(e);
  let n0 = cross(p.xyz - a.xyz, p.xyz - b.xyz);
  let n1 = cross(r.xyz - b.xyz, r.xyz - a.xyz);
  let l0 = length(n0);
  let l1 = length(n1);
  if (l0 < 1e-12 || l1 < 1e-12 || l < 1e-9) { return; }
  let u0 = n0 / l0;
  let u1 = n1 / l1;
  let axis = e / l;
  let turned = atan2(dot(cross(u1, u0), axis), clamp(dot(u0, u1), -1.0, 1.0)) - h.rest_angle;
  let cf = abs(h.rest_angle) > TAU * 0.25 && h.e0 < params.collar_start && h.e1 < params.collar_start && h.w0 < params.collar_start && h.w1 < params.collar_start;
  let angle = select(turned - TAU * round(turned / TAU), turned, cf);
  let g2 = u0 * (l / l0);
  let g3 = u1 * (l / l1);
  let g0 = u0 * (dot(p.xyz - b.xyz, axis) / l0) + u1 * (dot(r.xyz - b.xyz, axis) / l1);
  let g1 = u0 * (-dot(p.xyz - a.xyz, axis) / l0) + u1 * (-dot(r.xyz - a.xyz, axis) / l1);
  let y = max(1.0, abs(angle) / max(params.crease * h.yield_mult, 1e-5));
  let denom = a.w * dot(g0, g0) + b.w * dot(g1, g1) + p.w * dot(g2, g2) + r.w * dot(g3, g3) + h.compliance_ratio * params.bend_scale * y * y;
  if (denom <= 1e-12) { return; }
  let s = -angle / denom;
  if (a.w > 0.0) { pos[h.e0] = vec4f(a.xyz + g0 * (a.w * s), a.w); }
  if (b.w > 0.0) { pos[h.e1] = vec4f(b.xyz + g1 * (b.w * s), b.w); }
  if (p.w > 0.0) { pos[h.w0] = vec4f(p.xyz + g2 * (p.w * s), p.w); }
  if (r.w > 0.0) { pos[h.w1] = vec4f(r.xyz + g3 * (r.w * s), r.w); }
}

@compute @workgroup_size(64)
fn cloth_solve_buttons(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.closure_count) { return; }
  let f = closures[id.x];
  let btn = pos[f.button_v];
  let eye = pos[f.eye_v];
  let av = pos[f.up_v].xyz - pos[f.down_v].xyz;
  let al = length(av);
  if (al < 1e-9) { return; }
  let along = av / al;
  let nv = cross(pos[f.right_v].xyz - pos[f.left_v].xyz, along);
  let nl = length(nv);
  if (nl < 1e-9) { return; }
  let normal = nv / nl;
  let delta = btn.xyz - eye.xyz;
  let height = dot(delta, normal);
  let oa = clamp(dot(delta, along), -f.slot_half, f.slot_half);
  let rad = delta - height * normal - oa * along;
  let pull = rad * max(0.0, 1.0 - f.slot_radius / max(length(rad), 1e-9)) + normal * min(0.0, height + params.shank_length);
  let denom = btn.w + eye.w + params.tension;
  if (denom <= 1e-12) { return; }
  let corr = pull / denom;
  if (btn.w > 0.0) { pos[f.button_v] = vec4f(btn.xyz - corr * btn.w, btn.w); }
  if (eye.w > 0.0) { pos[f.eye_v] = vec4f(eye.xyz + corr * eye.w, eye.w); }
}

@compute @workgroup_size(64)
fn cloth_constrain(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let at = pos[i];
  if (at.w <= 0.0) { return; }
  let left = f32(params.substeps - range.substep);
  var anchor = dyn[i].anchor;
  if (params.has_floor != 0u) { anchor -= dyn[i].carried * left; }
  var p = at.xyz;
  let away = p - anchor;
  let far = length(away);
  if (dyn[i].leash > 0.0 && far > dyn[i].leash) { p = anchor + away * (dyn[i].leash / far); }
  if (dyn[i].backstop < 10.0) {
    let along = dot(p - anchor, dyn[i].anchor_normal);
    if (along < -dyn[i].backstop) { p += dyn[i].anchor_normal * (-dyn[i].backstop - along); }
  }
  let sd = dot(p - anchor, dyn[i].slide);
  if (sd < 0.0) { p += dyn[i].slide * (-sd); }
  let t = f32(range.substep) / max(1.0, f32(params.substeps));
  let top = mix(params.stool_from, params.stool_to, t);
  var hit = false;
  if (top > params.floor_y) {
    let drift = vec3f(0.0, (params.stool_to - params.stool_from) / max(1.0, f32(params.substeps)), 0.0);
    let hb = params.board_round > 0.0;
    if (hb) {
      let np = on_board(p, prev_pos[i].xyz, top, drift);
      if (any(np != p)) { hit = true; }
      p = np;
    }
    let ctop = select(top, top - 2.0 * params.board_y, hb);
    let r = select(params.stool_round, 0.0, hb);
    let axis = vec2f(p.x, p.z - params.stool_z);
    let d = length(axis);
    let out2 = axis / max(d, 1e-9);
    let q = vec2f(d - params.stool_radius + r, p.y - ctop + r);
    let corner = length(max(q, vec2f(0.0)));
    let depth = params.thickness - (corner + min(max(q.x, q.y), 0.0) - r);
    if (depth > 0.0) {
      let n2 = select(select(vec2f(0.0, 1.0), vec2f(1.0, 0.0), q.x > q.y), max(q, vec2f(0.0)) / corner, corner > 0.0);
      p = apply_rest(p, prev_pos[i].xyz, vec3f(out2.x * n2.x, n2.y, out2.y * n2.x), depth, drift);
      hit = true;
    }
  }
  if (params.has_floor != 0u) {
    let sunk = params.floor_y + params.thickness - p.y;
    if (sunk > 0.0) {
      p = apply_rest(p, prev_pos[i].xyz, vec3f(0.0, 1.0, 0.0), sunk, vec3f(0.0));
      hit = true;
    }
  }
  let pl = planes[i];
  if (pl.active > 0.5) {
    let depth = params.thickness - (dot(pl.normal, p) + pl.offset + (1.0 - t) * dot(pl.normal, pl.sweep));
    if (depth > 0.0) {
      p = apply_rest(p, prev_pos[i].xyz, pl.normal, depth, pl.sweep / max(1.0, f32(params.substeps)));
      hit = true;
    }
  }
  if (hit) { atomicOr(&flags[i], TOUCHED); }
  pos[i] = vec4f(p, at.w);
}

@compute @workgroup_size(64)
fn cloth_measure_start(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let a = prev_pos[v.x].xyz;
    let b = prev_pos[v.y].xyz;
    let p = prev_pos[v.z].xyz;
    let q = prev_pos[v.w].xyz;
    sep_start[c] = separation_dist(ee, a, b, p, q);
    let g = measure_gap(ee, a, b, p, q, false);
    gap_start[c] = vec4f(g.normal, g.distance);
  }
}

@compute @workgroup_size(64)
fn cloth_follow_together(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let apart = spread_dist(ee, led[v.x].xyz, led[v.y].xyz, led[v.z].xyz, led[v.w].xyz);
    let room = sep_start[c] * DRIFT_RATIO;
    if (apart <= room) { continue; }
    let pinned = vec4f(
      select(0.0, 1.0, prev_pos[v.x].w == 0.0),
      select(0.0, 1.0, prev_pos[v.y].w == 0.0),
      select(0.0, 1.0, prev_pos[v.z].w == 0.0),
      select(0.0, 1.0, prev_pos[v.w].w == 0.0)
    );
    let fixed = dot(pinned, vec4f(1.0));
    let share = select(vec4f(0.25), pinned / max(fixed, 1.0), fixed > 0.0);
    let together = led[v.x].xyz * share.x + led[v.y].xyz * share.y + led[v.z].xyz * share.z + led[v.w].xyz * share.w;
    let ratio = 1.0 - room / apart;
    if (pinned.x == 0.0) { accumulate_sum(v.x, (together - led[v.x].xyz) * ratio, FIXED_POS); }
    if (pinned.y == 0.0) { accumulate_sum(v.y, (together - led[v.y].xyz) * ratio, FIXED_POS); }
    if (pinned.z == 0.0) { accumulate_sum(v.z, (together - led[v.z].xyz) * ratio, FIXED_POS); }
    if (pinned.w == 0.0) { accumulate_sum(v.w, (together - led[v.w].xyz) * ratio, FIXED_POS); }
  }
}

@compute @workgroup_size(64)
fn cloth_apply_together(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  var movement = led[i].xyz + collect_sum(i, FIXED_POS);
  movement += board_correction(prev_pos[i].xyz + movement, range.substep);
  led[i] = vec4f(movement.x, max(movement.y, params.floor_y - prev_pos[i].y), movement.z, 0.0);
}

@compute @workgroup_size(64)
fn cloth_bound_moves(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    touching[c] = vec4f(0.0);
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let drift = spread_dist(ee, led[v.x].xyz, led[v.y].xyz, led[v.z].xyz, led[v.w].xyz);
    let room = u32(max(sep_start[c] - drift, 0.0) * SHARE_GAP * 0.5 * FIXED_POS);
    atomicMin(&bound[v.x], room);
    atomicMin(&bound[v.y], room);
    atomicMin(&bound[v.z], room);
    atomicMin(&bound[v.w], room);
  }
}

@compute @workgroup_size(64)
fn cloth_untangle(@builtin(global_invocation_id) id: vec3u) {
  let total_p = atomicLoad(&counts[1]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_p; c += stride) {
    let pair = crossings[c];
    let e = edges[pair.x];
    let f = faces[pair.y].xyz;
    let a = pos[e.v0];
    let b = pos[e.v1];
    let hit = pierce_tri(a.xyz, b.xyz, pos[f.x].xyz, pos[f.y].xyz, pos[f.z].xyz);
    if (!hit.valid) { continue; }
    let n = hit.normal;
    let along = normalize(b.xyz - a.xyz);
    let en = dot(along, n);
    let steep = select(en, select(GRAZING_SIN, -GRAZING_SIN, en < 0.0), abs(en) < GRAZING_SIN);
    var g = vec3f(0.0);
    let opps = vec2u(e.opp0, e.opp1);
    for (var side = 0u; side < 2u; side++) {
      let o = opps[side];
      if (o == NO_VERTEX) { continue; }
      let m = cross(along, pos[o].xyz - a.xyz);
      var r = cross(m, n);
      let l = length(r);
      if (l < 1e-9) { continue; }
      r *= select(1.0, -1.0, dot(r, cross(m, along)) < 0.0) / l;
      g += r - n * (2.0 * dot(along, r) / steep);
    }
    let l = length(g);
    let wf = vec3f(pos[f.x].w, pos[f.y].w, pos[f.z].w);
    let total = a.w * (1.0 - hit.s) * (1.0 - hit.s) + b.w * hit.s * hit.s + dot(wf, hit.weight * hit.weight);
    if (l < 1e-9 || total <= 0.0) { continue; }
    let by = g * (params.untangle / (l * total));
    accumulate_sum(e.v0, by * (a.w * (1.0 - hit.s)), FIXED_POS);
    accumulate_sum(e.v1, by * (b.w * hit.s), FIXED_POS);
    accumulate_sum(f.x, -by * (wf.x * hit.weight.x), FIXED_POS);
    accumulate_sum(f.y, -by * (wf.y * hit.weight.y), FIXED_POS);
    accumulate_sum(f.z, -by * (wf.z * hit.weight.z), FIXED_POS);
  }
}

@compute @workgroup_size(64)
fn cloth_solve_self_collision(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let w = vec4f(pos[v.x].w, pos[v.y].w, pos[v.z].w, pos[v.w].w);
    if (led[v.x].w + led[v.y].w + led[v.z].w + led[v.w].w == 4.0 && all(touching[c] == vec4f(0.0))) {
      continue;
    }
    var gap = measure_gap(ee, pos[v.x].xyz, pos[v.y].xyz, pos[v.z].xyz, pos[v.w].xyz, true);
    if (!gap.valid) { continue; }
    let before = gap_start[c];
    if (dot(before.xyz, before.xyz) == 0.0) { continue; }
    if ((dot(gap.normal, before.xyz) < 0.0) != (before.w < 0.0)) {
      gap.normal = -gap.normal;
      gap.distance = -gap.distance;
    }
    let total = dot(w, gap.weight * gap.weight);
    if (total <= 0.0) { continue; }
    let rw = vec4f(rest_pos[v.x].w, rest_pos[v.y].w, rest_pos[v.z].w, rest_pos[v.w].w);
    let mask = select(vec4f(0.0), vec4f(1.0), rw <= vec4f(0.0));
    let overlap = max(dot(abs(gap.weight), mask) - 1.0, 0.0);
    let button = dot(abs(gap.weight), max(-rw, vec4f(0.0)));
    let movable = dot(abs(gap.weight), select(vec4f(0.0), vec4f(1.0), w > vec4f(0.0)));
    var spacing = params.self_distance;
    if (movable < 1.0) {
      let rsep = separation_dist(ee, rest_pos[v.x].xyz, rest_pos[v.y].xyz, rest_pos[v.z].xyz, rest_pos[v.w].xyz);
      spacing = mix(min(params.self_distance, rsep), params.self_distance, movable * movable);
    }
    let free_g = mix(spacing, params.placket_gap + button, overlap);
    let limit_g = mix(spacing, params.compressed_gap + button, overlap);
    let rec = abs(before.w) + params.recovery;
    let elastic = (free_g - gap.distance) * total / (total + params.compression * overlap);
    let depth = min(rec - gap.distance, max(limit_g - gap.distance, elastic));
    if (depth <= 0.0) { continue; }
    touching[c] = gap.weight;
    if (w.x > 0.0) { accumulate_sum(v.x, gap.normal * (w.x * gap.weight.x * depth / total), FIXED_POS); }
    if (w.y > 0.0) { accumulate_sum(v.y, gap.normal * (w.y * gap.weight.y * depth / total), FIXED_POS); }
    if (w.z > 0.0) { accumulate_sum(v.z, gap.normal * (w.z * gap.weight.z * depth / total), FIXED_POS); }
    if (w.w > 0.0) { accumulate_sum(v.w, gap.normal * (w.w * gap.weight.w * depth / total), FIXED_POS); }
  }
}

@compute @workgroup_size(64)
fn cloth_apply_pushes(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let by = collect_sum(i, FIXED_POS);
  let room = atomicLoad(&bound[i]);
  let at = pos[i];
  if (at.w <= 0.0) { return; }
  let interval_u = max(u32(params.search_interval), 1u);
  let share = (f32((range.substep - 1u) % interval_u) + 1.0) / max(params.search_interval, 1.0);
  let start_p = searched[i].xyz + moves[i].led.xyz * share;
  let own = moves[i].own.xyz;
  let cand = at.xyz + by;
  let proposed = cand + board_correction(cand, range.substep);
  let gone = clamp(dot(proposed - start_p, own) / max(dot(own, own), 1e-12), 0.0, share);
  var p = within_sphere(proposed, start_p + own * gone, params.slack * 0.5);
  if (room != FREE_BOUND) {
    p = within_sphere(p, prev_pos[i].xyz + led[i].xyz, f32(room) / FIXED_POS);
  }
  led[i].w = select(0.0, 1.0, all(p == at.xyz));
  pos[i] = vec4f(p, at.w);
}

@compute @workgroup_size(64)
fn cloth_sweep_drag(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let gap = gap_start[c];
    let drift = spread_dist(ee, dyn[v.x].carried, dyn[v.y].carried, dyn[v.z].carried, dyn[v.w].carried);
    let room = max(0.0, sep_start[c] - drift) * SHARE_GAP * 0.5;
    let normal_room = (abs(gap.w) - drift) * SHARE_GAP * 0.5;
    var radial = vec4f(1.0);
    var projected = vec4f(1.0);
    for (var k = 0u; k < 4u; k++) {
      let vi = v[k];
      let disp = pos[vi].xyz - prev_pos[vi].xyz - dyn[vi].carried;
      let tr = length(disp);
      let side = select(-1.0, 1.0, k == 0u || (k == 1u && ee));
      let closing = -side * sign(gap.w) * dot(disp, gap.xyz);
      if (tr > room && tr > 1e-12) { radial[k] = room / tr; }
      if (normal_room > 0.0 && closing > normal_room) { projected[k] = normal_room / closing; }
    }
    let use_n = normal_room > 0.0 && dot(projected, vec4f(1.0)) > dot(radial, vec4f(1.0));
    let safe = select(radial, projected, use_n);
    for (var k = 0u; k < 4u; k++) {
      if (safe[k] < 1.0) {
        atomicMax(&sum[4u * v[k]], i32(ceil((1.0 - safe[k]) * FIXED_POS)));
      }
    }
  }
}

@compute @workgroup_size(64)
fn cloth_limit_drag(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  let undo = atomicExchange(&sum[4u * i], 0);
  if (undo <= 0 || pos[i].w <= 0.0) { return; }
  let base = prev_pos[i].xyz + dyn[i].carried;
  pos[i] = vec4f(mix(pos[i].xyz, base, clamp(f32(undo) / FIXED_POS, 0.0, 1.0)), pos[i].w);
}

@compute @workgroup_size(64)
fn cloth_update_velocity(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  vel[i] = vec4f((pos[i].xyz - prev_pos[i].xyz) / max(params.h, 1e-6), 0.0);
}

@compute @workgroup_size(64)
fn cloth_damp_contacts(@builtin(global_invocation_id) id: vec3u) {
  let total_c = atomicLoad(&counts[0]);
  let stride = max(range.count, 64u);
  for (var c = id.x; c < total_c; c += stride) {
    let k = touching[c];
    if (all(k == vec4f(0.0))) { continue; }
    let raw = contacts[c];
    let ee = (raw.x & EDGE_EDGE) != 0u;
    let v = vec4u(raw.x & ~EDGE_EDGE, raw.yzw);
    let w = vec4f(pos[v.x].w, pos[v.y].w, pos[v.z].w, pos[v.w].w);
    let total = dot(w, k * k);
    if (total <= 0.0) { continue; }
    var relative = vel[v.x].xyz * k.x + vel[v.y].xyz * k.y + vel[v.z].xyz * k.z + vel[v.w].xyz * k.w;
    let rw = vec4f(rest_pos[v.x].w, rest_pos[v.y].w, rest_pos[v.z].w, rest_pos[v.w].w);
    if (dot(abs(k), select(vec4f(0.0), vec4f(1.0), rw <= vec4f(0.0))) > 1.0) {
      let n = measure_gap(ee, pos[v.x].xyz, pos[v.y].xyz, pos[v.z].xyz, pos[v.w].xyz, false).normal;
      let impact = dot(relative, n);
      let sl = relative - n * impact;
      relative = n * impact + sl * min(1.0, params.friction * abs(impact) / max(length(sl), 1e-9));
    }
    if (w.x > 0.0) { accumulate_sum(v.x, -relative * (w.x * k.x / total), FIXED_SPEED); }
    if (w.y > 0.0) { accumulate_sum(v.y, -relative * (w.y * k.y / total), FIXED_SPEED); }
    if (w.z > 0.0) { accumulate_sum(v.z, -relative * (w.z * k.z / total), FIXED_SPEED); }
    if (w.w > 0.0) { accumulate_sum(v.w, -relative * (w.w * k.w / total), FIXED_SPEED); }
  }
}

@compute @workgroup_size(64)
fn cloth_apply_damping(@builtin(global_invocation_id) id: vec3u) {
  let i = id.x;
  if (i >= params.vertex_count) { return; }
  if (atomicLoad(&sum[i * 4u + 3u]) != 0) {
    atomicOr(&flags[i], TOUCHED);
  }
  let dv = collect_sum(i, FIXED_SPEED);
  if (pos[i].w > 0.0) {
    vel[i] = vec4f(vel[i].xyz + dv, 0.0);
  }
  atomicStore(&bound[i], FREE_BOUND);
}

@compute @workgroup_size(64)
fn cloth_damp_internal(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= range.count) { return; }
  let e = edges[range.start + id.x];
  let wsum = e.inv_mass0 + e.inv_mass1;
  if (wsum <= 1e-12) { return; }
  let v0 = vel[e.v0].xyz;
  let v1 = vel[e.v1].xyz;
  let s = (v0 - v1) * (params.internal_damping / wsum);
  if (e.inv_mass0 > 0.0) { vel[e.v0] = vec4f(v0 - s * e.inv_mass0, 0.0); }
  if (e.inv_mass1 > 0.0) { vel[e.v1] = vec4f(v1 + s * e.inv_mass1, 0.0); }
}
"#;

/// `"MRCL"` v2 WebGPU 布料网格二进制包头（用于校验和快速解析）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClothWebGpuHeader {
    pub version: u32,
    pub vertex_count: u32,
    pub edge_count: u32,
    pub edge_group_count: u32,
    pub hinge_count: u32,
    pub hinge_group_count: u32,
    pub closure_count: u32,
    pub face_count: u32,
    pub weave_count: u32,
    pub weave_group_count: u32,
    pub pull_count: u32,
    pub grounded: u32,
}

/// 将完整 1:1 布料网格、机织单元与拓扑打包为 `"MRCL"` v2 二进制流，供 Web 端 `navigator.gpu` 零解析上传。
#[allow(clippy::too_many_arguments)]
pub fn pack_cloth_webgpu_blob(
    params: &GpuClothParams,
    pos_inv_mass: &[[f32; 4]],
    vel_xyz0: &[[f32; 4]],
    rest_pos: &[[f32; 4]],
    faces_xyzw: &[[u32; 4]],
    edges: &[GpuClothEdge],
    edge_groups: &[GpuClothGroup],
    hinges: &[GpuClothHinge],
    hinge_groups: &[GpuClothGroup],
    weave_elements: &[GpuClothWeaveElement],
    weave_groups: &[GpuClothGroup],
    closures: &[GpuClothClosure],
    button_pulls: &[GpuClothButtonPull],
    grounded: bool,
) -> Vec<u8> {
    let total_bytes = GPU_CLOTH_BLOB_HEADER_BYTES
        + std::mem::size_of::<GpuClothParams>()
        + std::mem::size_of_val(pos_inv_mass)
        + std::mem::size_of_val(vel_xyz0)
        + std::mem::size_of_val(rest_pos)
        + std::mem::size_of_val(faces_xyzw)
        + std::mem::size_of_val(edges)
        + std::mem::size_of_val(edge_groups)
        + std::mem::size_of_val(hinges)
        + std::mem::size_of_val(hinge_groups)
        + std::mem::size_of_val(weave_elements)
        + std::mem::size_of_val(weave_groups)
        + std::mem::size_of_val(closures)
        + std::mem::size_of_val(button_pulls);

    let mut out = Vec::with_capacity(total_bytes);
    out.extend_from_slice(&GPU_CLOTH_BLOB_MAGIC);
    out.extend_from_slice(&GPU_CLOTH_BLOB_VERSION.to_le_bytes());
    out.extend_from_slice(&(pos_inv_mass.len() as u32).to_le_bytes());
    out.extend_from_slice(&(edges.len() as u32).to_le_bytes());
    out.extend_from_slice(&(edge_groups.len() as u32).to_le_bytes());
    out.extend_from_slice(&(hinges.len() as u32).to_le_bytes());
    out.extend_from_slice(&(hinge_groups.len() as u32).to_le_bytes());
    out.extend_from_slice(&(closures.len() as u32).to_le_bytes());
    out.extend_from_slice(&(faces_xyzw.len() as u32).to_le_bytes());
    out.extend_from_slice(&(weave_elements.len() as u32).to_le_bytes());
    out.extend_from_slice(&(weave_groups.len() as u32).to_le_bytes());
    out.extend_from_slice(&(button_pulls.len() as u32).to_le_bytes());
    out.extend_from_slice(&(u32::from(grounded)).to_le_bytes());
    out.resize(GPU_CLOTH_BLOB_HEADER_BYTES, 0);

    unsafe {
        let push_raw = |buf: &mut Vec<u8>, ptr: *const u8, len: usize| {
            if len > 0 {
                buf.extend_from_slice(std::slice::from_raw_parts(ptr, len));
            }
        };
        push_raw(
            &mut out,
            (params as *const GpuClothParams).cast::<u8>(),
            std::mem::size_of::<GpuClothParams>(),
        );
        push_raw(
            &mut out,
            pos_inv_mass.as_ptr().cast::<u8>(),
            std::mem::size_of_val(pos_inv_mass),
        );
        push_raw(
            &mut out,
            vel_xyz0.as_ptr().cast::<u8>(),
            std::mem::size_of_val(vel_xyz0),
        );
        push_raw(
            &mut out,
            rest_pos.as_ptr().cast::<u8>(),
            std::mem::size_of_val(rest_pos),
        );
        push_raw(
            &mut out,
            faces_xyzw.as_ptr().cast::<u8>(),
            std::mem::size_of_val(faces_xyzw),
        );
        push_raw(
            &mut out,
            edges.as_ptr().cast::<u8>(),
            std::mem::size_of_val(edges),
        );
        push_raw(
            &mut out,
            edge_groups.as_ptr().cast::<u8>(),
            std::mem::size_of_val(edge_groups),
        );
        push_raw(
            &mut out,
            hinges.as_ptr().cast::<u8>(),
            std::mem::size_of_val(hinges),
        );
        push_raw(
            &mut out,
            hinge_groups.as_ptr().cast::<u8>(),
            std::mem::size_of_val(hinge_groups),
        );
        push_raw(
            &mut out,
            weave_elements.as_ptr().cast::<u8>(),
            std::mem::size_of_val(weave_elements),
        );
        push_raw(
            &mut out,
            weave_groups.as_ptr().cast::<u8>(),
            std::mem::size_of_val(weave_groups),
        );
        push_raw(
            &mut out,
            closures.as_ptr().cast::<u8>(),
            std::mem::size_of_val(closures),
        );
        push_raw(
            &mut out,
            button_pulls.as_ptr().cast::<u8>(),
            std::mem::size_of_val(button_pulls),
        );
    }
    out
}

/// 校验并解析 `"MRCL"` 二进制协议包头。
pub fn parse_cloth_webgpu_header(blob: &[u8]) -> Result<ClothWebGpuHeader, String> {
    if blob.len() < GPU_CLOTH_BLOB_HEADER_BYTES {
        return Err("MRCL 二进制包长度不足".into());
    }
    if blob[0..4] != GPU_CLOTH_BLOB_MAGIC {
        return Err("MRCL 魔数不匹配".into());
    }
    let u32_at = |off: usize| -> u32 {
        u32::from_le_bytes([blob[off], blob[off + 1], blob[off + 2], blob[off + 3]])
    };
    let version = u32_at(4);
    if version != GPU_CLOTH_BLOB_VERSION {
        return Err(format!("不支持的 MRCL 版本: {version}"));
    }
    Ok(ClothWebGpuHeader {
        version,
        vertex_count: u32_at(8),
        edge_count: u32_at(12),
        edge_group_count: u32_at(16),
        hinge_count: u32_at(20),
        hinge_group_count: u32_at(24),
        closure_count: u32_at(28),
        face_count: u32_at(32),
        weave_count: u32_at(36),
        weave_group_count: u32_at(40),
        pull_count: u32_at(44),
        grounded: u32_at(48),
    })
}
