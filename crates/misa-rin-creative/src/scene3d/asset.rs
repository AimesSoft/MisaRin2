use std::collections::{HashMap, HashSet};
use std::path::Path;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3};

use crate::anime_pose::{
    DecodedTexture, DualQuat, MorphTargetData, blend_dual_quats, build_procedural_face_sdf,
    is_rigid_mat4,
};
use crate::scene3d_morph::is_supported_scene3d_morph_name;

use super::gltf_io::{
    decode_base64_str, read_buffer_view, read_indices_accessor, read_joints_accessor,
    read_mat4_accessor, read_quat_opt, read_vec2_accessor, read_vec3_accessor, read_vec3_opt,
    read_vec4_norm_accessor,
};
use super::{
    Scene3dCameraPreset, Scene3dError, Scene3dHeadInfo, Scene3dMaterial, Scene3dMeta,
    Scene3dPrimitive, default_scene3d_camera_presets,
};

/// 通用 3D 图层模型资产（兼容任意静态 `.glb` 与带 `vd_*` / `style_*` / `feat_*` 形态键的二次元人头/人偶 `.glb`）
#[derive(Debug, Clone)]
pub struct Scene3dAsset {
    pub(crate) primitives: Vec<Scene3dPrimitive>,
    pub(crate) textures: Vec<DecodedTexture>,
    pub meta: Scene3dMeta,
    /// 原始模型包围盒最小点（已应用节点变换，未归一化）
    pub raw_bounds_min: Vec3,
    /// 原始模型包围盒最大点（已应用节点变换，未归一化）
    pub raw_bounds_max: Vec3,
    /// 自动居中平移中心（原始空间）
    pub normalize_center: Vec3,
    /// 自动归一化缩放因子（将最大边长缩放到统一参考尺度 `1.6`）
    pub normalize_scale: f32,
    /// 是否检测到 `vd_g_*` / `vd_yaw_*` 等视角形变 Morph
    pub has_view_morphs: bool,
    /// 是否检测到 `style_*` 风格预设 Morph Targets
    pub has_style_morphs: bool,
    /// 是否检测到 `feat_*` 五官细节 Morph Targets
    pub has_feature_morphs: bool,
    pub(crate) available_morph_names: HashSet<String>,
    /// 归一化模型空间下各命名骨骼/节点的世界变换（小写键名，供场景图挂点绑定）
    pub(crate) bone_transforms: HashMap<String, Mat4>,
    pub(crate) use_grid_6x7: bool,
    pub head_info: Scene3dHeadInfo,
    /// 可选外置结构比例参考线贴图（UV 空间）
    pub guide_structure_tex: Option<DecodedTexture>,
    /// 可选外置彩色块面分区贴图（UV 空间）
    pub guide_planes_tex: Option<DecodedTexture>,
    /// 可用机位预设列表（默认 5 组，可被 `meta_json` 覆盖）
    pub camera_presets: Vec<Scene3dCameraPreset>,
    pub(crate) face_sdf: Vec<f32>,
    pub(crate) face_sdf_size: u32,
}

impl Scene3dAsset {
    /// 从 `.glb` 字节与可选 `meta.json` 字节加载通用 3D 资产。
    pub fn from_glb_bytes(glb: &[u8], meta_json: Option<&[u8]>) -> Result<Self, Scene3dError> {
        if glb.len() < 20 {
            return Err(Scene3dError::InvalidGlbHeader);
        }
        let magic = u32::from_le_bytes(glb[0..4].try_into().unwrap());
        let version = u32::from_le_bytes(glb[4..8].try_into().unwrap());
        if magic != 0x4654_6C67 || version != 2 {
            return Err(Scene3dError::InvalidGlbHeader);
        }

        let mut offset = 12usize;
        let mut json_bytes: Option<&[u8]> = None;
        let mut bin_bytes: Option<&[u8]> = None;
        while offset + 8 <= glb.len() {
            let chunk_len =
                u32::from_le_bytes(glb[offset..offset + 4].try_into().unwrap()) as usize;
            let chunk_type = u32::from_le_bytes(glb[offset + 4..offset + 8].try_into().unwrap());
            offset += 8;
            if offset + chunk_len > glb.len() {
                break;
            }
            let slice = &glb[offset..offset + chunk_len];
            match chunk_type {
                0x4E4F_534A => json_bytes = Some(slice),
                0x004E_4942 => bin_bytes = Some(slice),
                _ => {}
            }
            offset += chunk_len;
        }
        let json_slice = json_bytes.ok_or(Scene3dError::MissingGlbChunk)?;
        let bin = bin_bytes.ok_or(Scene3dError::MissingGlbChunk)?;
        let doc: serde_json::Value = serde_json::from_slice(json_slice)
            .map_err(|e| Scene3dError::JsonParse(e.to_string()))?;

        let meta: Scene3dMeta = match meta_json {
            Some(b) => match serde_json::from_slice::<Scene3dMeta>(b) {
                Ok(m) => m,
                Err(err) => {
                    log::warn!(
                        "scene3d: failed to parse meta_json, falling back to default: {err}"
                    );
                    Scene3dMeta::default()
                }
            },
            None => Scene3dMeta::default(),
        };

        let buffer_views = doc
            .get("bufferViews")
            .and_then(|v| v.as_array())
            .ok_or_else(|| Scene3dError::InvalidAccessor("missing bufferViews".into()))?;
        let accessors = doc
            .get("accessors")
            .and_then(|v| v.as_array())
            .ok_or_else(|| Scene3dError::InvalidAccessor("missing accessors".into()))?;

        // 1. 解码所有内嵌贴图
        let mut textures = Vec::new();
        if let Some(img_arr) = doc.get("images").and_then(|v| v.as_array()) {
            for img_val in img_arr {
                if let Some(bv_idx) = img_val.get("bufferView").and_then(|v| v.as_u64()) {
                    let slice = read_buffer_view(bin, buffer_views, bv_idx as usize)?;
                    let dyn_img = image::load_from_memory(slice)
                        .map_err(|e| Scene3dError::TextureDecode(e.to_string()))?;
                    let rgba = dyn_img.to_rgba8();
                    textures.push(DecodedTexture {
                        width: rgba.width(),
                        height: rgba.height(),
                        rgba: rgba.into_raw(),
                    });
                } else {
                    textures.push(DecodedTexture {
                        width: 1,
                        height: 1,
                        rgba: vec![246, 241, 238, 255],
                    });
                }
            }
        }

        let mut tex_to_img = Vec::new();
        if let Some(tex_arr) = doc.get("textures").and_then(|v| v.as_array()) {
            for t in tex_arr {
                tex_to_img.push(t.get("source").and_then(|v| v.as_u64()).map(|v| v as usize));
            }
        }

        // 2. 解析材质（baseColorTexture / baseColorFactor / doubleSided）
        let mut materials = Vec::new();
        if let Some(mat_arr) = doc.get("materials").and_then(|v| v.as_array()) {
            for m in mat_arr {
                let name = m
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let pbr = m.get("pbrMetallicRoughness");
                let base_color_texture = pbr
                    .and_then(|p| p.get("baseColorTexture"))
                    .and_then(|t| t.get("index"))
                    .and_then(|v| v.as_u64())
                    .and_then(|ti| tex_to_img.get(ti as usize).copied().flatten());
                let base_color_factor = pbr
                    .and_then(|p| p.get("baseColorFactor"))
                    .and_then(|v| v.as_array())
                    .and_then(|arr| {
                        if arr.len() >= 4 {
                            Some([
                                arr[0].as_f64()? as f32,
                                arr[1].as_f64()? as f32,
                                arr[2].as_f64()? as f32,
                                arr[3].as_f64()? as f32,
                            ])
                        } else if arr.len() == 3 {
                            Some([
                                arr[0].as_f64()? as f32,
                                arr[1].as_f64()? as f32,
                                arr[2].as_f64()? as f32,
                                1.0,
                            ])
                        } else {
                            None
                        }
                    })
                    .unwrap_or([1.0, 1.0, 1.0, 1.0]);
                let double_sided = m
                    .get("doubleSided")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                materials.push(Scene3dMaterial {
                    name,
                    base_color_factor,
                    base_color_texture,
                    double_sided,
                });
            }
        }

        // 3. 解析节点层级（同时支持 matrix 与 TRS）
        struct ParsedNode {
            name: String,
            parent: Option<usize>,
            local_mat: Mat4,
            mesh: Option<usize>,
            skin: Option<usize>,
        }
        let node_arr = doc
            .get("nodes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut nodes = Vec::with_capacity(node_arr.len());
        for n in &node_arr {
            let name = n
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let local_mat = if let Some(mat_arr) = n.get("matrix").and_then(|v| v.as_array()) {
                if mat_arr.len() == 16 {
                    let mut cols = [0.0f32; 16];
                    for (k, val) in mat_arr.iter().enumerate() {
                        cols[k] = val.as_f64().unwrap_or(if k % 5 == 0 { 1.0 } else { 0.0 }) as f32;
                    }
                    Mat4::from_cols_array(&cols)
                } else {
                    Mat4::IDENTITY
                }
            } else {
                let t = read_vec3_opt(n.get("translation")).unwrap_or(Vec3::ZERO);
                let r = read_quat_opt(n.get("rotation"))
                    .unwrap_or(Quat::IDENTITY)
                    .normalize();
                let s = read_vec3_opt(n.get("scale")).unwrap_or(Vec3::ONE);
                Mat4::from_scale_rotation_translation(s, r, t)
            };
            let mesh = n.get("mesh").and_then(|v| v.as_u64()).map(|v| v as usize);
            let skin = n.get("skin").and_then(|v| v.as_u64()).map(|v| v as usize);
            nodes.push(ParsedNode {
                name,
                parent: None,
                local_mat,
                mesh,
                skin,
            });
        }
        for (pi, n) in node_arr.iter().enumerate() {
            if let Some(children) = n.get("children").and_then(|v| v.as_array()) {
                for c in children {
                    if let Some(ci) = c.as_u64() {
                        if let Some(child) = nodes.get_mut(ci as usize) {
                            child.parent = Some(pi);
                        }
                    }
                }
            }
        }
        let mut node_order = Vec::with_capacity(nodes.len());
        let mut visited = vec![false; nodes.len()];
        fn dfs_node(
            idx: usize,
            nodes: &[ParsedNode],
            visited: &mut [bool],
            order: &mut Vec<usize>,
        ) {
            if visited[idx] {
                return;
            }
            visited[idx] = true;
            if let Some(p) = nodes[idx].parent {
                if p < nodes.len() {
                    dfs_node(p, nodes, visited, order);
                }
            }
            order.push(idx);
        }
        for i in 0..nodes.len() {
            dfs_node(i, &nodes, &mut visited, &mut node_order);
        }
        let mut node_world_mats = vec![Mat4::IDENTITY; nodes.len()];
        for &ni in &node_order {
            node_world_mats[ni] = match nodes[ni].parent {
                Some(p) if p < nodes.len() => node_world_mats[p] * nodes[ni].local_mat,
                _ => nodes[ni].local_mat,
            };
        }

        // 4. 解析 Skins（供带骨骼的 GLB 在静态 rest pose 准确计算位置）
        struct ParsedSkin {
            joints: Vec<usize>,
            inverse_bind_matrices: Vec<Mat4>,
        }
        let mut skins = Vec::new();
        if let Some(skin_arr) = doc.get("skins").and_then(|v| v.as_array()) {
            for s in skin_arr {
                let mut joints = Vec::new();
                if let Some(j_arr) = s.get("joints").and_then(|v| v.as_array()) {
                    for j in j_arr {
                        if let Some(ji) = j.as_u64() {
                            joints.push(ji as usize);
                        }
                    }
                }
                let mut ibms =
                    if let Some(ibm_idx) = s.get("inverseBindMatrices").and_then(|v| v.as_u64()) {
                        read_mat4_accessor(bin, buffer_views, accessors, ibm_idx as usize)?
                    } else {
                        Vec::new()
                    };
                if ibms.len() < joints.len() {
                    ibms.resize(joints.len(), Mat4::IDENTITY);
                }
                skins.push(ParsedSkin {
                    joints,
                    inverse_bind_matrices: ibms,
                });
            }
        }

        // 5. 解析所有 Meshes 原始数据
        struct RawPrimitive {
            is_head: bool,
            texture_index: Option<usize>,
            base_color_factor: [f32; 4],
            double_sided: bool,
            positions: Vec<Vec3>,
            normals: Vec<Vec3>,
            uvs: Vec<Vec2>,
            smooth_normals: Vec<Vec3>,
            outline_masks: Vec<f32>,
            joints: Option<Vec<[u16; 4]>>,
            weights: Option<Vec<[f32; 4]>>,
            indices: Vec<u32>,
            morphs: HashMap<String, MorphTargetData>,
        }

        let mesh_arr = doc
            .get("meshes")
            .and_then(|v| v.as_array())
            .ok_or(Scene3dError::NoMeshFound)?;

        let mut use_grid_6x7 = false;
        let mut has_view_morphs = false;
        let mut has_style_morphs = false;
        let mut has_feature_morphs = false;
        let mut available_morph_names: HashSet<String> = HashSet::new();
        let mut parsed_meshes: Vec<Vec<RawPrimitive>> = Vec::with_capacity(mesh_arr.len());

        for m in mesh_arr {
            let mesh_name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let mesh_target_names: Vec<String> = m
                .get("extras")
                .and_then(|e| e.get("targetNames"))
                .and_then(|t| t.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();

            let mut mesh_prims = Vec::new();
            if let Some(prims) = m.get("primitives").and_then(|v| v.as_array()) {
                for pr in prims {
                    // 仅支持三角形列表（glTF mode 缺省为 4 = TRIANGLES）
                    let mode = pr.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
                    if mode != 4 {
                        continue;
                    }
                    let attrs = pr
                        .get("attributes")
                        .and_then(|v| v.as_object())
                        .ok_or_else(|| {
                            Scene3dError::InvalidAccessor("missing primitive attributes".into())
                        })?;
                    let pos_acc = attrs
                        .get("POSITION")
                        .and_then(|v| v.as_u64())
                        .ok_or_else(|| Scene3dError::InvalidAccessor("missing POSITION".into()))?
                        as usize;
                    let positions = read_vec3_accessor(bin, buffer_views, accessors, pos_acc)?;
                    let vcount = positions.len();
                    if vcount == 0 {
                        continue;
                    }

                    let indices = if let Some(i_acc) = pr.get("indices").and_then(|v| v.as_u64()) {
                        read_indices_accessor(bin, buffer_views, accessors, i_acc as usize)?
                    } else {
                        (0..vcount as u32).collect()
                    };

                    let normals = if let Some(n_acc) = attrs.get("NORMAL").and_then(|v| v.as_u64())
                    {
                        read_vec3_accessor(bin, buffer_views, accessors, n_acc as usize)?
                    } else {
                        compute_vertex_normals(&positions, &indices)
                    };
                    let uvs = if let Some(uv_acc) = attrs.get("TEXCOORD_0").and_then(|v| v.as_u64())
                    {
                        read_vec2_accessor(bin, buffer_views, accessors, uv_acc as usize)?
                    } else {
                        vec![Vec2::ZERO; vcount]
                    };
                    let joints = attrs
                        .get("JOINTS_0")
                        .and_then(|v| v.as_u64())
                        .map(|a| read_joints_accessor(bin, buffer_views, accessors, a as usize))
                        .transpose()?;
                    let weights = attrs
                        .get("WEIGHTS_0")
                        .and_then(|v| v.as_u64())
                        .map(|a| read_vec4_norm_accessor(bin, buffer_views, accessors, a as usize))
                        .transpose()?;

                    let (smooth_normals, outline_masks) = if let Some(c_acc) =
                        attrs.get("COLOR_0").and_then(|v| v.as_u64())
                    {
                        let cols =
                            read_vec4_norm_accessor(bin, buffer_views, accessors, c_acc as usize)?;
                        let mut sn = Vec::with_capacity(vcount);
                        let mut om = Vec::with_capacity(vcount);
                        for (i, c) in cols.into_iter().enumerate() {
                            let n = Vec3::new(c[0] * 2.0 - 1.0, c[1] * 2.0 - 1.0, c[2] * 2.0 - 1.0);
                            sn.push(if n.length_squared() > 1e-6 {
                                n.normalize()
                            } else {
                                normals[i]
                            });
                            om.push(c[3].clamp(0.0, 1.0));
                        }
                        (sn, om)
                    } else {
                        (
                            compute_welded_smooth_normals(&positions, &normals),
                            vec![1.0; vcount],
                        )
                    };

                    let mat = pr
                        .get("material")
                        .and_then(|v| v.as_u64())
                        .and_then(|mi| materials.get(mi as usize))
                        .cloned()
                        .unwrap_or_default();
                    let mat_lower = mat.name.to_ascii_lowercase();
                    let mesh_lower = mesh_name.to_ascii_lowercase();
                    let is_head = mat_lower.contains("head")
                        || mat_lower.contains("face")
                        || mesh_lower.contains("head")
                        || mesh_lower.contains("face");

                    let prim_target_names: Vec<String> = pr
                        .get("extras")
                        .and_then(|e| e.get("targetNames"))
                        .and_then(|t| t.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    let target_names = if !prim_target_names.is_empty() {
                        &prim_target_names
                    } else {
                        &mesh_target_names
                    };

                    let mut morphs = HashMap::new();
                    if let Some(t_arr) = pr.get("targets").and_then(|v| v.as_array()) {
                        for (ti, t_val) in t_arr.iter().enumerate() {
                            let Some(name) = target_names.get(ti) else {
                                continue;
                            };
                            if !is_supported_scene3d_morph_name(name) {
                                continue;
                            }
                            if is_view_morph_name(name) {
                                has_view_morphs = true;
                                if name.starts_with("vd_g_") {
                                    use_grid_6x7 = true;
                                }
                            } else if name.starts_with("style_") {
                                has_style_morphs = true;
                            } else if name.starts_with("feat_") {
                                has_feature_morphs = true;
                            }
                            available_morph_names.insert(name.clone());
                            let m_pos = t_val
                                .get("POSITION")
                                .and_then(|v| v.as_u64())
                                .map(|a| {
                                    read_vec3_accessor(bin, buffer_views, accessors, a as usize)
                                })
                                .transpose()?
                                .unwrap_or_else(|| vec![Vec3::ZERO; vcount]);
                            let m_norm = t_val
                                .get("NORMAL")
                                .and_then(|v| v.as_u64())
                                .map(|a| {
                                    read_vec3_accessor(bin, buffer_views, accessors, a as usize)
                                })
                                .transpose()?
                                .unwrap_or_else(|| vec![Vec3::ZERO; vcount]);
                            morphs.insert(
                                name.clone(),
                                MorphTargetData {
                                    positions: m_pos,
                                    normals: m_norm,
                                },
                            );
                        }
                    }

                    mesh_prims.push(RawPrimitive {
                        is_head,
                        texture_index: mat.base_color_texture,
                        base_color_factor: mat.base_color_factor,
                        double_sided: mat.double_sided,
                        positions,
                        normals,
                        uvs,
                        smooth_normals,
                        outline_masks,
                        joints,
                        weights,
                        indices,
                        morphs,
                    });
                }
            }
            parsed_meshes.push(mesh_prims);
        }

        // 6. 通过场景节点图实例化所有 mesh（应用节点层级 TRS/matrix 或静态 Skin Rest Pose）
        let mut active_mesh_nodes: Vec<(usize, Mat4, Option<usize>)> = Vec::new();
        let scene_roots: Vec<usize> = doc
            .get("scenes")
            .and_then(|v| v.as_array())
            .and_then(|scenes| {
                let idx = doc.get("scene").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                scenes.get(idx).or_else(|| scenes.first())
            })
            .and_then(|sc| sc.get("nodes"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_u64().map(|u| u as usize))
                    .collect()
            })
            .unwrap_or_default();

        if !nodes.is_empty() {
            // 若指定了默认 scene，仅遍历从 scene roots 可达的节点；否则遍历全部节点
            let mut reachable = vec![scene_roots.is_empty(); nodes.len()];
            if !scene_roots.is_empty() {
                let mut stack = scene_roots;
                while let Some(ni) = stack.pop() {
                    if ni >= nodes.len() || reachable[ni] {
                        continue;
                    }
                    reachable[ni] = true;
                    if let Some(children) = node_arr[ni].get("children").and_then(|v| v.as_array())
                    {
                        for c in children {
                            if let Some(ci) = c.as_u64() {
                                stack.push(ci as usize);
                            }
                        }
                    }
                }
            }
            for &ni in &node_order {
                if !reachable[ni] {
                    continue;
                }
                if let Some(mi) = nodes[ni].mesh {
                    if mi < parsed_meshes.len() {
                        active_mesh_nodes.push((mi, node_world_mats[ni], nodes[ni].skin));
                    }
                }
            }
        }
        // 兼容无 nodes 或 nodes 未引用 mesh 的极简 GLB
        if active_mesh_nodes.is_empty() {
            for mi in 0..parsed_meshes.len() {
                active_mesh_nodes.push((mi, Mat4::IDENTITY, None));
            }
        }

        struct WorldPrimitive {
            is_head: bool,
            texture_index: Option<usize>,
            base_color_factor: [f32; 4],
            double_sided: bool,
            positions: Vec<Vec3>,
            normals: Vec<Vec3>,
            uvs: Vec<Vec2>,
            smooth_normals: Vec<Vec3>,
            outline_masks: Vec<f32>,
            indices: Vec<u32>,
            morphs: HashMap<String, MorphTargetData>,
        }

        let mut world_prims: Vec<WorldPrimitive> = Vec::new();
        let mut bbox_min = Vec3::splat(f32::INFINITY);
        let mut bbox_max = Vec3::splat(f32::NEG_INFINITY);

        for (mesh_idx, node_mat, skin_opt) in active_mesh_nodes {
            let Some(prims) = parsed_meshes.get(mesh_idx) else {
                continue;
            };
            // 预计算静态 rest-pose skin 矩阵（若该节点挂有 skin）
            let skin_data = skin_opt.and_then(|si| skins.get(si)).map(|sk| {
                let mut mats = Vec::with_capacity(sk.joints.len());
                let mut use_dqs = !sk.joints.is_empty();
                for (ji, &node_idx) in sk.joints.iter().enumerate() {
                    let wm = node_world_mats
                        .get(node_idx)
                        .copied()
                        .unwrap_or(Mat4::IDENTITY);
                    let sm = wm * sk.inverse_bind_matrices[ji];
                    if use_dqs && !is_rigid_mat4(&sm) {
                        use_dqs = false;
                    }
                    mats.push(sm);
                }
                let dqs = if use_dqs {
                    mats.iter()
                        .copied()
                        .map(DualQuat::from_rigid_mat4)
                        .collect()
                } else {
                    Vec::new()
                };
                (mats, dqs, use_dqs)
            });

            for raw in prims {
                let vcount = raw.positions.len();
                let mut positions = Vec::with_capacity(vcount);
                let mut normals = Vec::with_capacity(vcount);
                let mut smooth_normals = Vec::with_capacity(vcount);
                let mut indices = raw.indices.clone();

                let use_skin = skin_data.is_some()
                    && raw.joints.is_some()
                    && raw.weights.is_some()
                    && !skin_data.as_ref().unwrap().0.is_empty();

                let (linear_mat, normal_mat, flip_winding) = if use_skin {
                    (Mat3::IDENTITY, Mat3::IDENTITY, false)
                } else {
                    let lm = Mat3::from_mat4(node_mat);
                    let det = lm.determinant();
                    let nm = if det.abs() > 1e-8 {
                        lm.inverse().transpose()
                    } else {
                        lm
                    };
                    (lm, nm, det < 0.0)
                };

                if flip_winding {
                    for tri in indices.chunks_exact_mut(3) {
                        tri.swap(1, 2);
                    }
                }

                if use_skin {
                    let (ref skin_mats, ref skin_dqs, use_dqs) = *skin_data.as_ref().unwrap();
                    let joints = raw.joints.as_ref().unwrap();
                    let weights = raw.weights.as_ref().unwrap();
                    for i in 0..vcount {
                        let p = raw.positions[i];
                        let n = raw.normals[i];
                        let sn = raw.smooth_normals[i];
                        let j = joints[i];
                        let bw = weights[i];
                        let (wp, wn, wsn) = if use_dqs {
                            let dq = blend_dual_quats(skin_dqs, j, bw);
                            let (wp, wn) = dq.transform_point_and_normal(p, n);
                            let (_, wsn) = dq.transform_point_and_normal(Vec3::ZERO, sn);
                            (wp, wn, wsn)
                        } else {
                            let sm = sample_skin_mat(skin_mats, j, bw);
                            let sm3 = Mat3::from_mat4(sm);
                            (
                                sm.transform_point3(p),
                                (sm3 * n).normalize_or_zero(),
                                (sm3 * sn).normalize_or_zero(),
                            )
                        };
                        bbox_min = bbox_min.min(wp);
                        bbox_max = bbox_max.max(wp);
                        positions.push(wp);
                        normals.push(wn);
                        smooth_normals.push(wsn);
                    }
                } else {
                    for i in 0..vcount {
                        let wp = node_mat.transform_point3(raw.positions[i]);
                        let wn = (normal_mat * raw.normals[i]).normalize_or_zero();
                        let wsn = (normal_mat * raw.smooth_normals[i]).normalize_or_zero();
                        bbox_min = bbox_min.min(wp);
                        bbox_max = bbox_max.max(wp);
                        positions.push(wp);
                        normals.push(wn);
                        smooth_normals.push(wsn);
                    }
                }

                // 变换 Morph Target 增量到与基础顶点相同的世界空间
                let mut morphs = HashMap::with_capacity(raw.morphs.len());
                for (name, md) in &raw.morphs {
                    let mut mp = Vec::with_capacity(vcount);
                    let mut mn = Vec::with_capacity(vcount);
                    if use_skin {
                        let (ref skin_mats, ref skin_dqs, use_dqs) = *skin_data.as_ref().unwrap();
                        let joints = raw.joints.as_ref().unwrap();
                        let weights = raw.weights.as_ref().unwrap();
                        for i in 0..vcount {
                            let dp = md.positions.get(i).copied().unwrap_or(Vec3::ZERO);
                            let dn = md.normals.get(i).copied().unwrap_or(Vec3::ZERO);
                            if dp.length_squared() <= 1e-12 && dn.length_squared() <= 1e-12 {
                                mp.push(Vec3::ZERO);
                                mn.push(Vec3::ZERO);
                                continue;
                            }
                            let j = joints[i];
                            let bw = weights[i];
                            if use_dqs {
                                let dq = blend_dual_quats(skin_dqs, j, bw);
                                mp.push(dq.real.mul_vec3(dp));
                                mn.push(dq.real.mul_vec3(dn));
                            } else {
                                let sm3 = Mat3::from_mat4(sample_skin_mat(skin_mats, j, bw));
                                mp.push(sm3 * dp);
                                mn.push(sm3 * dn);
                            }
                        }
                    } else {
                        for i in 0..vcount {
                            let dp = md.positions.get(i).copied().unwrap_or(Vec3::ZERO);
                            let dn = md.normals.get(i).copied().unwrap_or(Vec3::ZERO);
                            mp.push(linear_mat * dp);
                            mn.push(normal_mat * dn);
                        }
                    }
                    morphs.insert(
                        name.clone(),
                        MorphTargetData {
                            positions: mp,
                            normals: mn,
                        },
                    );
                }

                world_prims.push(WorldPrimitive {
                    is_head: raw.is_head
                        || ((has_view_morphs || has_style_morphs || has_feature_morphs)
                            && !raw.morphs.is_empty()),
                    texture_index: raw.texture_index,
                    base_color_factor: raw.base_color_factor,
                    double_sided: raw.double_sided,
                    positions,
                    normals,
                    uvs: raw.uvs.clone(),
                    smooth_normals,
                    outline_masks: raw.outline_masks.clone(),
                    indices,
                    morphs,
                });
            }
        }

        if world_prims.is_empty() || !bbox_min.is_finite() || !bbox_max.is_finite() {
            return Err(Scene3dError::NoMeshFound);
        }

        // 7. 计算自动居中包围盒与统一参考尺度归一化参数（目标最大边 = 1.6）
        let normalize_center = (bbox_min + bbox_max) * 0.5;
        let extent = bbox_max - bbox_min;
        let max_dim = extent.x.max(extent.y).max(extent.z).max(1e-4);
        let normalize_scale = 1.6 / max_dim;

        let mut primitives = Vec::with_capacity(world_prims.len());
        for mut wp in world_prims {
            for p in &mut wp.positions {
                *p = (*p - normalize_center) * normalize_scale;
            }
            for md in wp.morphs.values_mut() {
                for dp in &mut md.positions {
                    *dp *= normalize_scale;
                }
            }
            primitives.push(Scene3dPrimitive {
                is_head: wp.is_head,
                texture_index: wp.texture_index,
                base_color_factor: wp.base_color_factor,
                double_sided: wp.double_sided,
                positions: wp.positions,
                normals: wp.normals,
                uvs: wp.uvs,
                smooth_normals: wp.smooth_normals,
                outline_masks: wp.outline_masks,
                indices: wp.indices,
                morphs: wp.morphs,
            });
        }

        // 8. 解析头部参考信息（兼容全身人偶与独立裁剪人头 GLB）
        let target_head_name = meta.head_node_name.as_deref().unwrap_or("head");
        let head_node_idx = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case(target_head_name));
        let any_head_prim = primitives.iter().any(|p| p.is_head);
        let has_head = head_node_idx.is_some()
            || has_view_morphs
            || any_head_prim
            || meta.head_radius.is_some();

        let head_info = if has_head {
            let all_head_prims = !primitives.is_empty() && primitives.iter().all(|p| p.is_head);
            let use_skeleton_head_bone = head_node_idx.is_some_and(|hi| {
                nodes[hi].mesh.is_none() && (!all_head_prims || meta.head_radius.is_some())
            });
            let (raw_center, forward, right, up, raw_radius) = if use_skeleton_head_bone {
                let hi = head_node_idx.unwrap();
                let hm = node_world_mats[hi];
                let local_off =
                    Vec3::from_array(meta.head_local_offset_gltf.unwrap_or([0.0, 0.1117, 0.0154]));
                let hm3 = Mat3::from_mat4(hm);
                let c = hm.transform_point3(local_off);
                let f = hm3.col(2).normalize_or_zero();
                let r = hm3.col(0).normalize_or_zero();
                let u = hm3.col(1).normalize_or_zero();
                let rad = meta.head_radius.unwrap_or(0.1369);
                (
                    c,
                    if f.length_squared() > 0.1 { f } else { Vec3::Z },
                    if r.length_squared() > 0.1 { r } else { Vec3::X },
                    if u.length_squared() > 0.1 { u } else { Vec3::Y },
                    rad,
                )
            } else {
                // 独立人头 GLB（即便网格节点名为 "Head"）或无骨骼节点：按实际包围盒估算头部中心与半径
                let local_off = meta
                    .head_local_offset_gltf
                    .map(Vec3::from_array)
                    .unwrap_or(Vec3::ZERO);
                let c = if local_off.length_squared() > 1e-6 && max_dim < 0.6 {
                    normalize_center + local_off * 0.15
                } else {
                    normalize_center
                };
                let rad = meta.head_radius.unwrap_or(max_dim * 0.45);
                (c, Vec3::Z, Vec3::X, Vec3::Y, rad)
            };
            Scene3dHeadInfo {
                has_head: true,
                center: (raw_center - normalize_center) * normalize_scale,
                radius: (raw_radius * normalize_scale).max(0.05),
                forward,
                right,
                up,
                face_guide_norm_ys: meta
                    .face_guide_norm_ys
                    .unwrap_or([-0.0377, -0.2471, -0.4649, -0.6718]),
            }
        } else {
            Scene3dHeadInfo::default()
        };

        // 9. 从 meta_json 内嵌 base64 可选加载参考线贴图
        let guide_structure_tex = if let Some(b64) = meta.guide_structure_png_base64.as_deref() {
            let bytes = decode_base64_str(b64)
                .map_err(|e| Scene3dError::TextureDecode(format!("guide_structure base64: {e}")))?;
            Some(decode_png_to_texture(&bytes)?)
        } else {
            None
        };
        let guide_planes_tex = if let Some(b64) = meta.guide_planes_png_base64.as_deref() {
            let bytes = decode_base64_str(b64)
                .map_err(|e| Scene3dError::TextureDecode(format!("guide_planes base64: {e}")))?;
            Some(decode_png_to_texture(&bytes)?)
        } else {
            None
        };

        let camera_presets = if !meta.camera_presets.is_empty() {
            meta.camera_presets.clone()
        } else {
            default_scene3d_camera_presets()
        };

        let face_sdf_size = 256u32;
        let face_sdf = build_procedural_face_sdf(face_sdf_size);

        // 记录归一化模型空间中各命名骨骼/节点的世界刚体位姿（保留旋转与归一化平移，缩放归一化为 1）
        let mut bone_transforms = HashMap::new();
        for (ni, n) in nodes.iter().enumerate() {
            if n.name.is_empty() {
                continue;
            }
            let wm = node_world_mats[ni];
            let (_, rot, trans) = wm.to_scale_rotation_translation();
            let norm_t = (trans - normalize_center) * normalize_scale;
            let norm_mat =
                Mat4::from_scale_rotation_translation(Vec3::ONE, rot.normalize(), norm_t);
            bone_transforms.insert(n.name.to_ascii_lowercase(), norm_mat);
        }

        Ok(Self {
            primitives,
            textures,
            meta,
            raw_bounds_min: bbox_min,
            raw_bounds_max: bbox_max,
            normalize_center,
            normalize_scale,
            has_view_morphs,
            has_style_morphs,
            has_feature_morphs,
            available_morph_names,
            bone_transforms,
            use_grid_6x7,
            head_info,
            guide_structure_tex,
            guide_planes_tex,
            camera_presets,
            face_sdf,
            face_sdf_size,
        })
    }

    /// 挂载外置 PNG 字节作为作画参考线贴图（结构比例线 / 彩色块面分区）。
    pub fn with_guide_textures_bytes(
        mut self,
        structure_png: Option<&[u8]>,
        planes_png: Option<&[u8]>,
    ) -> Result<Self, Scene3dError> {
        if let Some(bytes) = structure_png {
            self.guide_structure_tex = Some(decode_png_to_texture(bytes)?);
        }
        if let Some(bytes) = planes_png {
            self.guide_planes_tex = Some(decode_png_to_texture(bytes)?);
        }
        Ok(self)
    }

    /// 直接设置已解码的参考线贴图。
    pub fn set_guide_textures(
        &mut self,
        structure: Option<DecodedTexture>,
        planes: Option<DecodedTexture>,
    ) {
        self.guide_structure_tex = structure;
        self.guide_planes_tex = planes;
    }

    /// 按 `meta.guide_structure_path` / `meta.guide_planes_path` 从指定目录加载参考线 PNG。
    pub fn load_guide_textures_from_dir(&mut self, base_dir: &Path) -> Result<(), Scene3dError> {
        if let Some(rel) = self.meta.guide_structure_path.as_deref() {
            let path = base_dir.join(rel);
            let bytes = std::fs::read(&path)
                .map_err(|e| Scene3dError::Io(format!("{}: {e}", path.display())))?;
            self.guide_structure_tex = Some(decode_png_to_texture(&bytes)?);
        }
        if let Some(rel) = self.meta.guide_planes_path.as_deref() {
            let path = base_dir.join(rel);
            let bytes = std::fs::read(&path)
                .map_err(|e| Scene3dError::Io(format!("{}: {e}", path.display())))?;
            self.guide_planes_tex = Some(decode_png_to_texture(&bytes)?);
        }
        Ok(())
    }

    pub fn vertex_count(&self) -> usize {
        self.primitives.iter().map(|p| p.positions.len()).sum()
    }

    pub fn triangle_count(&self) -> usize {
        self.primitives.iter().map(|p| p.indices.len() / 3).sum()
    }

    pub fn primitive_count(&self) -> usize {
        self.primitives.len()
    }

    /// 按骨骼/节点名（忽略大小写）查询其在归一化模型空间中的位姿矩阵
    pub fn bone_transform(&self, bone_name: &str) -> Option<Mat4> {
        self.bone_transforms
            .get(&bone_name.trim().to_ascii_lowercase())
            .copied()
    }

    /// 将原始 glTF 世界空间中的骨骼矩阵按当前资产的 `(normalize_center, normalize_scale)`
    /// 转换为归一化空间刚体位姿矩阵（平移归一化，缩放保持 `1.0`，与 `from_glb_bytes` 契约一致）。
    pub(crate) fn set_posed_bone_transform(&mut self, bone_name: &str, world_mat: Mat4) {
        let trimmed = bone_name.trim();
        if trimmed.is_empty() {
            return;
        }
        let (_, rot, trans) = world_mat.to_scale_rotation_translation();
        let norm_t = (trans - self.normalize_center) * self.normalize_scale;
        let norm_mat = Mat4::from_scale_rotation_translation(Vec3::ONE, rot.normalize(), norm_t);
        self.bone_transforms
            .insert(trimmed.to_ascii_lowercase(), norm_mat);
    }

    /// 返回资产中已解析到的全部 Morph Target 名称列表（已排序）
    pub fn morph_target_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.available_morph_names.iter().cloned().collect();
        names.sort();
        names
    }
}

fn decode_png_to_texture(bytes: &[u8]) -> Result<DecodedTexture, Scene3dError> {
    let dyn_img =
        image::load_from_memory(bytes).map_err(|e| Scene3dError::TextureDecode(e.to_string()))?;
    let rgba = dyn_img.to_rgba8();
    Ok(DecodedTexture {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

fn is_view_morph_name(name: &str) -> bool {
    name.starts_with("vd_g_")
        || name.starts_with("vd_yaw_")
        || name.starts_with("vd_pitch_")
        || name.starts_with("vd_diag_")
        || name.starts_with("vd_eye_far_")
        || name.starts_with("vd_mouth_shift_")
}

#[inline]
fn sample_skin_mat(skin_mats: &[Mat4], joints: [u16; 4], weights: [f32; 4]) -> Mat4 {
    let mut sum = Mat4::ZERO;
    let mut w_sum = 0.0f32;
    for k in 0..4 {
        let w = weights[k];
        if w <= 1e-6 {
            continue;
        }
        if let Some(&m) = skin_mats.get(joints[k] as usize) {
            sum += m * w;
            w_sum += w;
        }
    }
    if w_sum > 1e-6 { sum } else { Mat4::IDENTITY }
}

fn compute_vertex_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 < positions.len() && i1 < positions.len() && i2 < positions.len() {
            let n = (positions[i1] - positions[i0]).cross(positions[i2] - positions[i0]);
            acc[i0] += n;
            acc[i1] += n;
            acc[i2] += n;
        }
    }
    acc.into_iter()
        .map(|n| n.try_normalize().unwrap_or(Vec3::Z))
        .collect()
}

fn compute_welded_smooth_normals(positions: &[Vec3], normals: &[Vec3]) -> Vec<Vec3> {
    let mut welded: HashMap<[i32; 3], Vec3> = HashMap::with_capacity(positions.len());
    for (p, n) in positions.iter().zip(normals.iter()) {
        let key = [
            (p.x * 10_000.0).round() as i32,
            (p.y * 10_000.0).round() as i32,
            (p.z * 10_000.0).round() as i32,
        ];
        *welded.entry(key).or_insert(Vec3::ZERO) += *n;
    }
    positions
        .iter()
        .zip(normals.iter())
        .map(|(p, n)| {
            let key = [
                (p.x * 10_000.0).round() as i32,
                (p.y * 10_000.0).round() as i32,
                (p.z * 10_000.0).round() as i32,
            ];
            welded
                .get(&key)
                .copied()
                .and_then(|v| v.try_normalize())
                .unwrap_or(*n)
        })
        .collect()
}

