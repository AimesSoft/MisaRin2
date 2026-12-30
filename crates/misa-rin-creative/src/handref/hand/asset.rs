use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};
use serde_json::Value;

use crate::handref::types::HAND_JOINT_COUNT;
use super::rig::{HandRefError, RestRig, joint_index};

// ───────────────────────────── Skinned Hand Asset & GLB Loading ─────────────────────────────

/// Skinned hand geometry in rest pose (right-hand space).
#[derive(Debug, Clone)]
pub struct SkinnedHandMesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Optional per-vertex sRGB colors (used by Planar style).
    pub colors: Option<Vec<[f32; 3]>>,
    pub skin_joints: Vec<[u16; 4]>,
    pub skin_weights: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    /// Optional boniness morph target positions (Realistic style).
    pub morph_positions: Option<Vec<Vec3>>,
    /// Optional boniness morph target normals (Realistic style).
    pub morph_normals: Option<Vec<Vec3>>,
}

/// Loaded hand asset containing right-hand skinned mesh and canonical rest rig.
#[derive(Debug, Clone)]
pub struct HandAsset {
    pub mesh: SkinnedHandMesh,
    pub rig: RestRig,
}

pub const DEFAULT_SUBDIVISION_LEVELS: usize = 2;
const WELD_PRECISION: f64 = 1e5;
pub(super) const INFLUENCES: usize = 4;

impl HandAsset {
    /// Load `hand-right.glb` from bytes with default Loop subdivision level (2).
    pub fn from_glb_bytes(bytes: &[u8]) -> Result<Self, HandRefError> {
        Self::from_glb_bytes_with_subdivision(bytes, DEFAULT_SUBDIVISION_LEVELS)
    }

    /// Load `hand-right.glb` from bytes with a custom Loop subdivision level (0, 1, 2, ...).
    pub fn from_glb_bytes_with_subdivision(
        bytes: &[u8],
        levels: usize,
    ) -> Result<Self, HandRefError> {
        let (gltf, bin) = parse_glb_chunks(bytes)?;

        let skins = gltf
            .get("skins")
            .and_then(|v| v.as_array())
            .ok_or_else(|| HandRefError::MissingData("skins".into()))?;
        let skin = skins
            .first()
            .ok_or_else(|| HandRefError::MissingData("skins[0]".into()))?;
        let skin_joint_nodes = skin
            .get("joints")
            .and_then(|v| v.as_array())
            .ok_or_else(|| HandRefError::MissingData("skins[0].joints".into()))?;
        if skin_joint_nodes.len() != HAND_JOINT_COUNT {
            return Err(HandRefError::SkeletonMismatch(format!(
                "expected {} joints, found {}",
                HAND_JOINT_COUNT,
                skin_joint_nodes.len()
            )));
        }

        let nodes = gltf
            .get("nodes")
            .and_then(|v| v.as_array())
            .ok_or_else(|| HandRefError::MissingData("nodes".into()))?;

        let ibm_accessor = skin
            .get("inverseBindMatrices")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| HandRefError::MissingData("inverseBindMatrices".into()))?
            as usize;
        let asset_ibms = read_accessor_mat4(&gltf, bin, ibm_accessor)?;
        if asset_ibms.len() != HAND_JOINT_COUNT {
            return Err(HandRefError::SkeletonMismatch(format!(
                "expected {} inverse bind matrices, found {}",
                HAND_JOINT_COUNT,
                asset_ibms.len()
            )));
        }

        let mut to_joint = vec![0usize; skin_joint_nodes.len()];
        let mut by_joint = [usize::MAX; HAND_JOINT_COUNT];
        let mut asset_positions = Vec::with_capacity(HAND_JOINT_COUNT);
        let mut asset_quats = Vec::with_capacity(HAND_JOINT_COUNT);

        for (skin_idx, node_val) in skin_joint_nodes.iter().enumerate() {
            let node_idx = node_val
                .as_u64()
                .ok_or_else(|| HandRefError::InvalidGlb("non-integer joint node index".into()))?
                as usize;
            let node = nodes
                .get(node_idx)
                .ok_or_else(|| HandRefError::InvalidGlb("joint node index out of range".into()))?;
            let name = node
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| HandRefError::SkeletonMismatch("joint node missing name".into()))?;
            let canonical = joint_index(name).ok_or_else(|| {
                HandRefError::SkeletonMismatch(format!("unknown hand joint '{name}'"))
            })?;
            to_joint[skin_idx] = canonical;
            by_joint[canonical] = skin_idx;

            let (pos, quat) = read_node_pos_quat(node);
            asset_positions.push(pos);
            asset_quats.push(quat);
        }
        if by_joint.iter().any(|&i| i == usize::MAX) {
            return Err(HandRefError::SkeletonMismatch(
                "missing one or more canonical WebXR hand joints".into(),
            ));
        }

        let mut rest_pos = [Vec3::ZERO; HAND_JOINT_COUNT];
        let mut rest_quat = [Quat::IDENTITY; HAND_JOINT_COUNT];
        let mut rest_ibm = [Mat4::IDENTITY; HAND_JOINT_COUNT];
        for j in 0..HAND_JOINT_COUNT {
            let src = by_joint[j];
            rest_pos[j] = asset_positions[src];
            rest_quat[j] = asset_quats[src];
            rest_ibm[j] = asset_ibms[src];
        }
        let rig = RestRig::from_rest(rest_pos, rest_quat, rest_ibm);

        // Read primary mesh primitive
        let meshes = gltf
            .get("meshes")
            .and_then(|v| v.as_array())
            .ok_or_else(|| HandRefError::MissingData("meshes".into()))?;
        let prim = meshes
            .first()
            .and_then(|m| m.get("primitives"))
            .and_then(|p| p.as_array())
            .and_then(|p| p.first())
            .ok_or_else(|| HandRefError::MissingData("meshes[0].primitives[0]".into()))?;
        let attrs = prim
            .get("attributes")
            .ok_or_else(|| HandRefError::MissingData("primitive.attributes".into()))?;

        let pos_acc = attrs
            .get("POSITION")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| HandRefError::MissingData("POSITION".into()))?
            as usize;
        let joints_acc = attrs
            .get("JOINTS_0")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| HandRefError::MissingData("JOINTS_0".into()))?
            as usize;
        let weights_acc = attrs
            .get("WEIGHTS_0")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| HandRefError::MissingData("WEIGHTS_0".into()))?
            as usize;
        let idx_acc =
            prim.get("indices")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| HandRefError::MissingData("indices".into()))? as usize;

        let raw_positions = read_accessor_vec3(&gltf, bin, pos_acc)?;
        let raw_joints = read_accessor_joints4(&gltf, bin, joints_acc)?;
        let raw_weights = read_accessor_weights4(&gltf, bin, weights_acc)?;
        let raw_indices = read_accessor_indices(&gltf, bin, idx_acc)?;

        let mesh = build_smooth_geometry(
            &raw_positions,
            &raw_joints,
            &raw_weights,
            &raw_indices,
            &to_joint,
            levels,
        );

        Ok(Self { mesh, rig })
    }
}

fn read_node_pos_quat(node: &Value) -> (Vec3, Quat) {
    if let Some(mat_arr) = node.get("matrix").and_then(|v| v.as_array()) {
        if mat_arr.len() == 16 {
            let mut m = [0.0f32; 16];
            for (i, v) in mat_arr.iter().enumerate() {
                m[i] = v.as_f64().unwrap_or(0.0) as f32;
            }
            let (_, rot, trans) = Mat4::from_cols_array(&m).to_scale_rotation_translation();
            return (trans, rot.normalize());
        }
    }
    let pos = node
        .get("translation")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() == 3)
        .map(|a| {
            Vec3::new(
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
            )
        })
        .unwrap_or(Vec3::ZERO);
    let quat = node
        .get("rotation")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() == 4)
        .map(|a| {
            Quat::from_xyzw(
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
                a[3].as_f64().unwrap_or(1.0) as f32,
            )
            .normalize()
        })
        .unwrap_or(Quat::IDENTITY);
    (pos, quat)
}

fn parse_glb_chunks(bytes: &[u8]) -> Result<(Value, &[u8]), HandRefError> {
    if bytes.len() < 20 {
        return Err(HandRefError::InvalidGlb(
            "file smaller than GLB header".into(),
        ));
    }
    if &bytes[0..4] != b"glTF" {
        return Err(HandRefError::InvalidGlb("bad GLB magic".into()));
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != 2 {
        return Err(HandRefError::InvalidGlb(format!(
            "unsupported glTF version {version}"
        )));
    }
    let total_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if total_len > bytes.len() {
        return Err(HandRefError::InvalidGlb("truncated GLB payload".into()));
    }

    let mut cursor = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: Option<&[u8]> = None;
    while cursor + 8 <= total_len {
        let chunk_len = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        let chunk_type = u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap());
        cursor += 8;
        if cursor + chunk_len > total_len {
            return Err(HandRefError::InvalidGlb("chunk exceeds GLB length".into()));
        }
        match chunk_type {
            0x4E4F_534A => json_slice = Some(&bytes[cursor..cursor + chunk_len]),
            0x004E_4942 => bin_slice = Some(&bytes[cursor..cursor + chunk_len]),
            _ => {}
        }
        cursor += chunk_len;
    }

    let json_bytes =
        json_slice.ok_or_else(|| HandRefError::InvalidGlb("missing JSON chunk".into()))?;
    let bin = bin_slice.ok_or_else(|| HandRefError::InvalidGlb("missing BIN chunk".into()))?;
    let gltf: Value = serde_json::from_slice(json_bytes)
        .map_err(|e| HandRefError::InvalidGlb(format!("JSON parse error: {e}")))?;
    Ok((gltf, bin))
}

struct AccessorSlice<'a> {
    data: &'a [u8],
    count: usize,
    stride: usize,
    component_type: u32,
}

fn accessor_slice<'a>(
    gltf: &Value,
    bin: &'a [u8],
    accessor_index: usize,
    components_per_elem: usize,
) -> Result<AccessorSlice<'a>, HandRefError> {
    let accessor = gltf
        .get("accessors")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(accessor_index))
        .ok_or_else(|| HandRefError::InvalidGlb(format!("missing accessor {accessor_index}")))?;
    let bv_index = accessor
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| HandRefError::InvalidGlb("accessor missing bufferView".into()))?
        as usize;
    let bv = gltf
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(bv_index))
        .ok_or_else(|| HandRefError::InvalidGlb(format!("missing bufferView {bv_index}")))?;
    let component_type = accessor
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| HandRefError::InvalidGlb("accessor missing componentType".into()))?
        as u32;
    let count = accessor
        .get("count")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| HandRefError::InvalidGlb("accessor missing count".into()))?
        as usize;
    let comp_bytes = match component_type {
        5120 | 5121 => 1usize,
        5122 | 5123 => 2usize,
        5125 | 5126 => 4usize,
        other => {
            return Err(HandRefError::InvalidGlb(format!(
                "unsupported componentType {other}"
            )));
        }
    };
    let elem_bytes = comp_bytes * components_per_elem;
    let bv_offset = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_offset = accessor
        .get("byteOffset")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|s| s as usize)
        .unwrap_or(elem_bytes);
    let start = bv_offset + acc_offset;
    let needed = if count == 0 {
        0
    } else {
        (count - 1) * stride + elem_bytes
    };
    if start + needed > bin.len() {
        return Err(HandRefError::InvalidGlb(
            "accessor range exceeds BIN buffer".into(),
        ));
    }
    Ok(AccessorSlice {
        data: &bin[start..start + needed],
        count,
        stride,
        component_type,
    })
}

fn read_f32(b: &[u8]) -> f32 {
    f32::from_le_bytes(b[0..4].try_into().unwrap())
}

fn read_accessor_vec3(gltf: &Value, bin: &[u8], idx: usize) -> Result<Vec<Vec3>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 3)?;
    if s.component_type != 5126 {
        return Err(HandRefError::InvalidGlb("POSITION must be FLOAT".into()));
    }
    let mut out = Vec::with_capacity(s.count);
    for i in 0..s.count {
        let o = i * s.stride;
        out.push(Vec3::new(
            read_f32(&s.data[o..o + 4]),
            read_f32(&s.data[o + 4..o + 8]),
            read_f32(&s.data[o + 8..o + 12]),
        ));
    }
    Ok(out)
}

fn read_accessor_joints4(
    gltf: &Value,
    bin: &[u8],
    idx: usize,
) -> Result<Vec<[u16; 4]>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 4)?;
    let mut out = Vec::with_capacity(s.count);
    match s.component_type {
        5121 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    s.data[o] as u16,
                    s.data[o + 1] as u16,
                    s.data[o + 2] as u16,
                    s.data[o + 3] as u16,
                ]);
            }
        }
        5123 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    u16::from_le_bytes(s.data[o..o + 2].try_into().unwrap()),
                    u16::from_le_bytes(s.data[o + 2..o + 4].try_into().unwrap()),
                    u16::from_le_bytes(s.data[o + 4..o + 6].try_into().unwrap()),
                    u16::from_le_bytes(s.data[o + 6..o + 8].try_into().unwrap()),
                ]);
            }
        }
        other => {
            return Err(HandRefError::InvalidGlb(format!(
                "unsupported JOINTS_0 componentType {other}"
            )));
        }
    }
    Ok(out)
}

fn read_accessor_weights4(
    gltf: &Value,
    bin: &[u8],
    idx: usize,
) -> Result<Vec<[f32; 4]>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 4)?;
    let mut out = Vec::with_capacity(s.count);
    match s.component_type {
        5126 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    read_f32(&s.data[o..o + 4]),
                    read_f32(&s.data[o + 4..o + 8]),
                    read_f32(&s.data[o + 8..o + 12]),
                    read_f32(&s.data[o + 12..o + 16]),
                ]);
            }
        }
        5121 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    s.data[o] as f32 / 255.0,
                    s.data[o + 1] as f32 / 255.0,
                    s.data[o + 2] as f32 / 255.0,
                    s.data[o + 3] as f32 / 255.0,
                ]);
            }
        }
        5123 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    u16::from_le_bytes(s.data[o..o + 2].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(s.data[o + 2..o + 4].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(s.data[o + 4..o + 6].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(s.data[o + 6..o + 8].try_into().unwrap()) as f32 / 65535.0,
                ]);
            }
        }
        other => {
            return Err(HandRefError::InvalidGlb(format!(
                "unsupported WEIGHTS_0 componentType {other}"
            )));
        }
    }
    Ok(out)
}

fn read_accessor_indices(gltf: &Value, bin: &[u8], idx: usize) -> Result<Vec<u32>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 1)?;
    let mut out = Vec::with_capacity(s.count);
    match s.component_type {
        5121 => {
            for i in 0..s.count {
                out.push(s.data[i * s.stride] as u32);
            }
        }
        5123 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push(u16::from_le_bytes(s.data[o..o + 2].try_into().unwrap()) as u32);
            }
        }
        5125 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push(u32::from_le_bytes(s.data[o..o + 4].try_into().unwrap()));
            }
        }
        other => {
            return Err(HandRefError::InvalidGlb(format!(
                "unsupported indices componentType {other}"
            )));
        }
    }
    Ok(out)
}

fn read_accessor_mat4(gltf: &Value, bin: &[u8], idx: usize) -> Result<Vec<Mat4>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 16)?;
    if s.component_type != 5126 {
        return Err(HandRefError::InvalidGlb(
            "MAT4 accessor must be FLOAT".into(),
        ));
    }
    let mut out = Vec::with_capacity(s.count);
    for i in 0..s.count {
        let o = i * s.stride;
        let mut cols = [0.0f32; 16];
        for c in 0..16 {
            cols[c] = read_f32(&s.data[o + c * 4..o + c * 4 + 4]);
        }
        out.push(Mat4::from_cols_array(&cols));
    }
    Ok(out)
}

// ───────────────────────────── Welding & Loop Subdivision ─────────────────────────────

struct Subdivision {
    index: Vec<u32>,
    count: usize,
    start: Vec<u32>,
    source: Vec<u32>,
    weight: Vec<f32>,
}

struct SubdivEdge {
    a: usize,
    b: usize,
    hard: bool,
    opposite: Vec<usize>,
    vertex: usize,
}

fn build_subdivision(index: &[u32], vertex_count: usize) -> Subdivision {
    let mut edge_map: HashMap<u64, usize> = HashMap::with_capacity(index.len());
    let mut edges: Vec<SubdivEdge> = Vec::with_capacity(index.len());
    let edge_key = |a: usize, b: usize| -> u64 {
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        (lo as u64) * (vertex_count as u64) + (hi as u64)
    };

    for tri in index.chunks_exact(3) {
        let t = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        for k in 0..3 {
            let a = t[k];
            let b = t[(k + 1) % 3];
            let c = t[(k + 2) % 3];
            let key = edge_key(a, b);
            if let Some(&ei) = edge_map.get(&key) {
                edges[ei].opposite.push(c);
                edges[ei].hard = false;
            } else {
                let ei = edges.len();
                edge_map.insert(key, ei);
                edges.push(SubdivEdge {
                    a,
                    b,
                    hard: true,
                    opposite: vec![c],
                    vertex: 0,
                });
            }
        }
    }

    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); vertex_count];
    let mut hard_neighbors: Vec<Vec<usize>> = vec![Vec::new(); vertex_count];
    for e in &edges {
        neighbors[e.a].push(e.b);
        neighbors[e.b].push(e.a);
        if e.hard {
            hard_neighbors[e.a].push(e.b);
            hard_neighbors[e.b].push(e.a);
        }
    }

    let mut start = Vec::with_capacity(vertex_count + edges.len() + 1);
    let mut source = Vec::with_capacity((vertex_count + edges.len()) * 6);
    let mut weight = Vec::with_capacity((vertex_count + edges.len()) * 6);
    start.push(0u32);

    // Original vertices
    for v in 0..vertex_count {
        let line = &hard_neighbors[v];
        if line.len() > 2 {
            source.push(v as u32);
            weight.push(1.0);
        } else if line.len() == 2 {
            source.push(v as u32);
            weight.push(0.75);
            source.push(line[0] as u32);
            weight.push(0.125);
            source.push(line[1] as u32);
            weight.push(0.125);
        } else {
            let ring = &neighbors[v];
            let n = ring.len();
            if n == 0 {
                source.push(v as u32);
                weight.push(1.0);
            } else {
                let beta = if n == 3 {
                    3.0 / 16.0
                } else {
                    3.0 / (8.0 * n as f32)
                };
                source.push(v as u32);
                weight.push(1.0 - n as f32 * beta);
                for &u in ring {
                    source.push(u as u32);
                    weight.push(beta);
                }
            }
        }
        start.push(source.len() as u32);
    }

    // Edge midpoints
    let mut next = vertex_count;
    for e in &mut edges {
        e.vertex = next;
        next += 1;
        if e.hard {
            source.push(e.a as u32);
            weight.push(0.5);
            source.push(e.b as u32);
            weight.push(0.5);
        } else {
            source.push(e.a as u32);
            weight.push(0.375);
            source.push(e.b as u32);
            weight.push(0.375);
            for &c in &e.opposite {
                source.push(c as u32);
                weight.push(0.125);
            }
        }
        start.push(source.len() as u32);
    }

    let mut out_index = Vec::with_capacity(index.len() * 4);
    for tri in index.chunks_exact(3) {
        let a = tri[0] as usize;
        let b = tri[1] as usize;
        let c = tri[2] as usize;
        let ab = edges[edge_map[&edge_key(a, b)]].vertex as u32;
        let bc = edges[edge_map[&edge_key(b, c)]].vertex as u32;
        let ca = edges[edge_map[&edge_key(c, a)]].vertex as u32;
        let (au, bu, cu) = (a as u32, b as u32, c as u32);
        out_index.extend_from_slice(&[au, ab, ca, bu, bc, ab, cu, ca, bc, ab, bc, ca]);
    }

    Subdivision {
        index: out_index,
        count: next,
        start,
        source,
        weight,
    }
}

fn refine_data(sub: &Subdivision, data: &[f32], dim: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; sub.count * dim];
    for v in 0..sub.count {
        let s0 = sub.start[v] as usize;
        let s1 = sub.start[v + 1] as usize;
        let dst = &mut out[v * dim..(v + 1) * dim];
        for k in s0..s1 {
            let from = sub.source[k] as usize * dim;
            let w = sub.weight[k];
            let src = &data[from..from + dim];
            for d in 0..dim {
                dst[d] += src[d] * w;
            }
        }
    }
    out
}

fn build_smooth_geometry(
    raw_positions: &[Vec3],
    raw_joints: &[[u16; 4]],
    raw_weights: &[[f32; 4]],
    raw_indices: &[u32],
    to_joint: &[usize],
    levels: usize,
) -> SkinnedHandMesh {
    let dim = 3 + HAND_JOINT_COUNT;
    let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(raw_positions.len());
    let mut remap = vec![0u32; raw_positions.len()];
    let mut welded: Vec<f32> = Vec::with_capacity(raw_positions.len() * dim);

    for (v, &p) in raw_positions.iter().enumerate() {
        let key = (
            (p.x as f64 * WELD_PRECISION).round() as i64,
            (p.y as f64 * WELD_PRECISION).round() as i64,
            (p.z as f64 * WELD_PRECISION).round() as i64,
        );
        let id = if let Some(&existing) = weld.get(&key) {
            existing
        } else {
            let new_id = weld.len() as u32;
            weld.insert(key, new_id);
            let base = welded.len();
            welded.resize(base + dim, 0.0);
            welded[base] = p.x;
            welded[base + 1] = p.y;
            welded[base + 2] = p.z;
            for k in 0..INFLUENCES {
                let j_raw = raw_joints[v][k] as usize;
                let w = raw_weights[v][k];
                if j_raw < to_joint.len() && w > 0.0 {
                    welded[base + 3 + to_joint[j_raw]] += w;
                }
            }
            new_id
        };
        remap[v] = id;
    }

    let mut index: Vec<u32> = raw_indices.iter().map(|&i| remap[i as usize]).collect();
    let mut data = welded;
    for _ in 0..levels {
        let sub = build_subdivision(&index, data.len() / dim);
        data = refine_data(&sub, &data, dim);
        index = sub.index;
    }

    let count = data.len() / dim;
    let mut positions = Vec::with_capacity(count);
    let mut skin_joints = Vec::with_capacity(count);
    let mut skin_weights = Vec::with_capacity(count);
    let mut order: [usize; HAND_JOINT_COUNT] = std::array::from_fn(|j| j);

    for v in 0..count {
        let base = v * dim;
        positions.push(Vec3::new(data[base], data[base + 1], data[base + 2]));
        let w = &data[base + 3..base + dim];
        order.sort_by(|&a, &b| w[b].total_cmp(&w[a]));
        let mut js = [0u16; 4];
        let mut ws = [0.0f32; 4];
        let mut sum = 0.0f32;
        for k in 0..INFLUENCES {
            js[k] = order[k] as u16;
            ws[k] = w[order[k]];
            sum += ws[k];
        }
        if sum > 0.0 {
            for wk in &mut ws {
                *wk /= sum;
            }
        } else {
            ws[0] = 1.0;
        }
        skin_joints.push(js);
        skin_weights.push(ws);
    }

    let normals = compute_vertex_normals(&positions, &index);
    SkinnedHandMesh {
        positions,
        normals,
        colors: None,
        skin_joints,
        skin_weights,
        indices: index,
        morph_positions: None,
        morph_normals: None,
    }
}

/// Area-weighted smooth vertex normals (matches Three.js `computeVertexNormals`).
pub fn compute_vertex_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        normals[a] += n;
        normals[b] += n;
        normals[c] += n;
    }
    for n in &mut normals {
        let len = n.length();
        if len > 1e-12 {
            *n /= len;
        } else {
            *n = Vec3::Y;
        }
    }
    normals
}
