use std::collections::HashMap;

use glam::{Mat4, Quat, Vec2, Vec3};

use super::asset::AnimePoseAsset;
use super::lighting::build_procedural_face_sdf;
use super::lower_body;
use super::presets::AnimeBodyMorphSpec;
use super::rig::{BodySurface, add_extended_bust, is_body_morph};
use super::{
    AnimeModelMeta, AnimePoseError, AnimePrimitive, DecodedTexture, FootSoleSample,
    MorphTargetData, SkeletonNode,
};

impl AnimePoseAsset {
    pub fn from_glb_bytes(glb: &[u8], meta_json: Option<&[u8]>) -> Result<Self, AnimePoseError> {
        if glb.len() < 20 {
            return Err(AnimePoseError::InvalidGlbHeader);
        }
        let magic = u32::from_le_bytes(glb[0..4].try_into().unwrap());
        let version = u32::from_le_bytes(glb[4..8].try_into().unwrap());
        if magic != 0x4654_6C67 || version != 2 {
            return Err(AnimePoseError::InvalidGlbHeader);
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
                0x4E4F_534A => json_bytes = Some(slice), // JSON
                0x004E_4942 => bin_bytes = Some(slice),  // BIN
                _ => {}
            }
            offset += chunk_len;
        }
        let json_slice = json_bytes.ok_or(AnimePoseError::MissingGlbChunk)?;
        let bin = bin_bytes.ok_or(AnimePoseError::MissingGlbChunk)?;
        let doc: serde_json::Value = serde_json::from_slice(json_slice)
            .map_err(|e| AnimePoseError::JsonParse(e.to_string()))?;

        let mut meta = meta_json
            .and_then(|b| serde_json::from_slice::<AnimeModelMeta>(b).ok())
            .unwrap_or_default();

        // 1. 解码所有内嵌 PNG 贴图
        let buffer_views = doc
            .get("bufferViews")
            .and_then(|v| v.as_array())
            .ok_or_else(|| AnimePoseError::InvalidAccessor("missing bufferViews".into()))?;
        let accessors = doc
            .get("accessors")
            .and_then(|v| v.as_array())
            .ok_or_else(|| AnimePoseError::InvalidAccessor("missing accessors".into()))?;

        let mut images = Vec::new();
        if let Some(img_arr) = doc.get("images").and_then(|v| v.as_array()) {
            for img_val in img_arr {
                if let Some(bv_idx) = img_val.get("bufferView").and_then(|v| v.as_u64()) {
                    let slice = read_buffer_view(bin, buffer_views, bv_idx as usize)?;
                    let dyn_img = image::load_from_memory(slice)
                        .map_err(|e| AnimePoseError::TextureDecode(e.to_string()))?;
                    let rgba = dyn_img.to_rgba8();
                    images.push(DecodedTexture {
                        width: rgba.width(),
                        height: rgba.height(),
                        rgba: rgba.into_raw(),
                    });
                } else {
                    images.push(DecodedTexture {
                        width: 1,
                        height: 1,
                        rgba: vec![246, 241, 238, 255],
                    });
                }
            }
        }

        // texture -> image index 映射
        let mut tex_to_img = Vec::new();
        if let Some(tex_arr) = doc.get("textures").and_then(|v| v.as_array()) {
            for t in tex_arr {
                tex_to_img.push(t.get("source").and_then(|v| v.as_u64()).map(|v| v as usize));
            }
        }
        // material -> (name, image_index)
        let mut materials_info: Vec<(String, Option<usize>)> = Vec::new();
        if let Some(mat_arr) = doc.get("materials").and_then(|v| v.as_array()) {
            for m in mat_arr {
                let name = m
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let img_idx = m
                    .get("pbrMetallicRoughness")
                    .and_then(|p| p.get("baseColorTexture"))
                    .and_then(|t| t.get("index"))
                    .and_then(|v| v.as_u64())
                    .and_then(|ti| tex_to_img.get(ti as usize).copied().flatten());
                materials_info.push((name, img_idx));
            }
        }

        // 2. 解析节点与骨骼层级
        let mut nodes = Vec::new();
        let node_arr = doc
            .get("nodes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        for n in &node_arr {
            let name = n
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let t = read_vec3_opt(n.get("translation")).unwrap_or(Vec3::ZERO);
            let r = read_quat_opt(n.get("rotation")).unwrap_or(Quat::IDENTITY);
            let s = read_vec3_opt(n.get("scale")).unwrap_or(Vec3::ONE);
            nodes.push(SkeletonNode {
                name,
                parent: None,
                rest_translation: t,
                rest_rotation: r,
                rest_scale: s,
                neutral_rotation: r,
                neutral_parent_world_quat: Quat::IDENTITY,
                neutral_parent_world_quat_inv: Quat::IDENTITY,
                neutral_world_quat: Quat::IDENTITY,
                neutral_world_pos: Vec3::ZERO,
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
        // 拓扑排序（父在子前）
        let mut node_order = Vec::with_capacity(nodes.len());
        let mut visited = vec![false; nodes.len()];
        fn dfs_node(
            idx: usize,
            nodes: &[SkeletonNode],
            visited: &mut [bool],
            order: &mut Vec<usize>,
        ) {
            if visited[idx] {
                return;
            }
            if let Some(p) = nodes[idx].parent {
                dfs_node(p, nodes, visited, order);
            }
            visited[idx] = true;
            order.push(idx);
        }
        for i in 0..nodes.len() {
            dfs_node(i, &nodes, &mut visited, &mut node_order);
        }

        // 计算解剖学中立站姿（I-Pose：将 A-Pose 双臂归零至垂直下垂，子节点 lowerArm/hand 随大臂同步进入中立系）
        // 这样后续所有子骨骼（尤其是 lowerArm 肘关节）均在真正垂直下垂的中立解剖坐标系下施加局部铰链旋转，
        // 彻底消除 57.92° A-Pose 导致的“曲肘变拧麻花”问题。
        let rest_arm_rad = meta.rest_arm_abduction_deg.to_radians();
        let mut neutral_world_quats = vec![Quat::IDENTITY; nodes.len()];
        let mut neutral_world_mats = vec![Mat4::IDENTITY; nodes.len()];
        for &ni in &node_order {
            let parent_q = nodes[ni]
                .parent
                .map(|p| neutral_world_quats[p])
                .unwrap_or(Quat::IDENTITY);
            let parent_q_inv = parent_q.conjugate();
            let mut neutral_local = nodes[ni].rest_rotation;
            if rest_arm_rad.abs() > 1e-4 {
                if nodes[ni].name == "upperArmL" {
                    let bring_down = Quat::from_rotation_z(-rest_arm_rad);
                    let dl = parent_q_inv * bring_down * parent_q;
                    neutral_local = (dl * nodes[ni].rest_rotation).normalize();
                } else if nodes[ni].name == "upperArmR" {
                    let bring_down = Quat::from_rotation_z(rest_arm_rad);
                    let dl = parent_q_inv * bring_down * parent_q;
                    neutral_local = (dl * nodes[ni].rest_rotation).normalize();
                }
            }
            let nwq = (parent_q * neutral_local).normalize();
            let local_mat = Mat4::from_scale_rotation_translation(
                nodes[ni].rest_scale,
                neutral_local,
                nodes[ni].rest_translation,
            );
            let nwm = match nodes[ni].parent {
                Some(p) => neutral_world_mats[p] * local_mat,
                None => local_mat,
            };
            nodes[ni].neutral_rotation = neutral_local;
            nodes[ni].neutral_parent_world_quat = parent_q;
            nodes[ni].neutral_parent_world_quat_inv = parent_q_inv;
            nodes[ni].neutral_world_quat = nwq;
            nodes[ni].neutral_world_pos = nwm.w_axis.truncate();
            neutral_world_quats[ni] = nwq;
            neutral_world_mats[ni] = nwm;
        }

        // 3. 解析 Skin
        let mut skin_joints = Vec::new();
        let mut inverse_bind_matrices = Vec::new();
        if let Some(skin0) = doc
            .get("skins")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
        {
            if let Some(j_arr) = skin0.get("joints").and_then(|v| v.as_array()) {
                for j in j_arr {
                    if let Some(ji) = j.as_u64() {
                        skin_joints.push(ji as usize);
                    }
                }
            }
            if let Some(ibm_idx) = skin0.get("inverseBindMatrices").and_then(|v| v.as_u64()) {
                inverse_bind_matrices =
                    read_mat4_accessor(bin, buffer_views, accessors, ibm_idx as usize)?;
            }
        }
        if inverse_bind_matrices.len() < skin_joints.len() {
            inverse_bind_matrices.resize(skin_joints.len(), Mat4::IDENTITY);
        }

        let head_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("head"));
        let hips_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("hips"));
        let chest_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("chest"));
        let chest_rest_world_quat = chest_node_index
            .map(|ci| neutral_world_quats[ci])
            .unwrap_or(Quat::IDENTITY);
        let upper_arm_l_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("upperArmL"));
        let upper_arm_r_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("upperArmR"));
        let lower_arm_l_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("lowerArmL"));
        let lower_arm_r_node_index = nodes
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case("lowerArmR"));

        // 4. 解析所有 Mesh Primitives + Morph Targets
        let mut primitives = Vec::new();
        let mut use_grid_6x7 = false;
        let mesh_arr = doc
            .get("meshes")
            .and_then(|v| v.as_array())
            .ok_or(AnimePoseError::NoMeshFound)?;

        for m in mesh_arr {
            let target_names: Vec<String> = m
                .get("extras")
                .and_then(|e| e.get("targetNames"))
                .and_then(|t| t.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();

            let Some(prims) = m.get("primitives").and_then(|v| v.as_array()) else {
                continue;
            };
            for pr in prims {
                let attrs = pr
                    .get("attributes")
                    .and_then(|v| v.as_object())
                    .ok_or_else(|| {
                        AnimePoseError::InvalidAccessor("missing primitive attributes".into())
                    })?;
                let pos_acc = attrs
                    .get("POSITION")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| AnimePoseError::InvalidAccessor("missing POSITION".into()))?
                    as usize;
                let positions = read_vec3_accessor(bin, buffer_views, accessors, pos_acc)?;
                let vcount = positions.len();
                let normals = if let Some(n_acc) = attrs.get("NORMAL").and_then(|v| v.as_u64()) {
                    read_vec3_accessor(bin, buffer_views, accessors, n_acc as usize)?
                } else {
                    vec![Vec3::Z; vcount]
                };
                let uvs = if let Some(uv_acc) = attrs.get("TEXCOORD_0").and_then(|v| v.as_u64()) {
                    read_vec2_accessor(bin, buffer_views, accessors, uv_acc as usize)?
                } else {
                    vec![Vec2::ZERO; vcount]
                };
                let joints = if let Some(j_acc) = attrs.get("JOINTS_0").and_then(|v| v.as_u64()) {
                    read_joints_accessor(bin, buffer_views, accessors, j_acc as usize)?
                } else {
                    vec![[0, 0, 0, 0]; vcount]
                };
                let weights = if let Some(w_acc) = attrs.get("WEIGHTS_0").and_then(|v| v.as_u64()) {
                    read_vec4_norm_accessor(bin, buffer_views, accessors, w_acc as usize)?
                } else {
                    vec![[1.0, 0.0, 0.0, 0.0]; vcount]
                };
                let (smooth_normals, outline_masks) =
                    if let Some(c_acc) = attrs.get("COLOR_0").and_then(|v| v.as_u64()) {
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
                        (normals.clone(), vec![1.0; vcount])
                    };

                let indices = if let Some(i_acc) = pr.get("indices").and_then(|v| v.as_u64()) {
                    read_indices_accessor(bin, buffer_views, accessors, i_acc as usize)?
                } else {
                    (0..vcount as u32).collect()
                };

                let mat_idx = pr
                    .get("material")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize);
                let (mat_name, texture_index) = mat_idx
                    .and_then(|mi| materials_info.get(mi).cloned())
                    .unwrap_or_default();
                let is_head = mat_name.to_ascii_lowercase().contains("head")
                    || mat_name.to_ascii_lowercase().contains("face");

                let mut morphs = HashMap::new();
                if let Some(t_arr) = pr.get("targets").and_then(|v| v.as_array()) {
                    for (ti, t_val) in t_arr.iter().enumerate() {
                        let Some(name) = target_names.get(ti) else {
                            continue;
                        };
                        if name.starts_with("vd_g_") {
                            use_grid_6x7 = true;
                        }
                        if !(name.starts_with("vd_g_")
                            || name.starts_with("vd_yaw_")
                            || name.starts_with("vd_pitch_")
                            || name.starts_with("vd_diag_")
                            || name.starts_with("vd_eye_far_")
                            || name.starts_with("vd_mouth_shift_")
                            || is_body_morph(name))
                        {
                            continue;
                        }
                        let m_pos = t_val
                            .get("POSITION")
                            .and_then(|v| v.as_u64())
                            .map(|a| read_vec3_accessor(bin, buffer_views, accessors, a as usize))
                            .transpose()?
                            .unwrap_or_else(|| vec![Vec3::ZERO; vcount]);
                        let m_norm = t_val
                            .get("NORMAL")
                            .and_then(|v| v.as_u64())
                            .map(|a| read_vec3_accessor(bin, buffer_views, accessors, a as usize))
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

                primitives.push(AnimePrimitive {
                    body_surface: BodySurface::default(),
                    is_head,
                    texture_index,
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

        if primitives.is_empty() {
            return Err(AnimePoseError::NoMeshFound);
        }

        lower_body::add_morphs(
            &mut primitives,
            &nodes,
            &skin_joints,
            &mut meta.body_morph_specs,
        );
        // 仅修正插件自带骨架的踝部过渡，保留其他 GLB 的原始绑定和体型键。
        if doc["skins"][0]["name"].as_str() == Some("AnimeRig") {
            lower_body::smooth_ankle_weights(&mut primitives, &nodes, &skin_joints);
        }
        for prim in primitives.iter_mut().filter(|p| !p.is_head) {
            prim.body_surface = BodySurface::new(&prim.positions, &prim.indices, &prim.morphs);
            // 扩展键完全落在 large 覆盖区内，沿用原有法线平滑权重，旧档位的打光保持不变。
            add_extended_bust(prim);
        }

        // 汇总通用体型 Morph 规格：先采纳 meta.json 中声明的非专用扩展项，再自动发现 GLB 里未声明的自定义 body_* / morph_body_* 键
        let mut all_loaded_morphs: Vec<String> = Vec::new();
        for prim in &primitives {
            for k in prim.morphs.keys() {
                if !all_loaded_morphs.contains(k) {
                    all_loaded_morphs.push(k.clone());
                }
            }
        }
        all_loaded_morphs.sort();

        let mut discovered_body_morphs: Vec<AnimeBodyMorphSpec> = Vec::new();
        let mut claimed_morph_keys: Vec<String> = Vec::new();
        for spec in &meta.body_morph_specs {
            if let Some(ref nk) = spec.negative_morph {
                claimed_morph_keys.push(nk.clone());
            }
            if let Some(ref pk) = spec.positive_morph {
                claimed_morph_keys.push(pk.clone());
            }
            if spec.category != "bust" {
                discovered_body_morphs.push(spec.clone());
            }
        }
        for key in &all_loaded_morphs {
            let is_body_key = is_body_morph(key);
            let is_builtin_bust = key.starts_with("body_bust_");
            if is_body_key && !is_builtin_bust && !claimed_morph_keys.contains(key) {
                let pretty = key
                    .trim_start_matches("morph_body_")
                    .trim_start_matches("body_")
                    .replace('_', " ");
                discovered_body_morphs.push(AnimeBodyMorphSpec {
                    id: key.clone(),
                    label_zh: pretty.clone(),
                    label_en: pretty,
                    category: "custom".to_string(),
                    min: 0.0,
                    max: 1.0,
                    default_value: 0.0,
                    negative_morph: None,
                    positive_morph: Some(key.clone()),
                });
            }
        }

        let face_sdf_size = 256u32;
        let face_sdf = build_procedural_face_sdf(face_sdf_size);

        // 预提取左右脚底极值蒙皮采样点（按 8×16 XZ 网格每格保留最低 Y 顶点，覆盖脚跟、足弓、前掌与脚尖边缘）
        let foot_sole_samples = extract_foot_sole_samples(&primitives, &skin_joints, &nodes);

        Ok(Self {
            primitives,
            textures: images,
            nodes,
            node_order,
            skin_joints,
            inverse_bind_matrices,
            head_node_index,
            hips_node_index,
            chest_node_index,
            chest_rest_world_quat,
            upper_arm_l_node_index,
            upper_arm_r_node_index,
            lower_arm_l_node_index,
            lower_arm_r_node_index,
            use_grid_6x7,
            discovered_body_morphs,
            foot_sole_samples,
            meta,
            face_sdf,
            face_sdf_size,
        })
    }

}

fn extract_foot_sole_samples(
    primitives: &[AnimePrimitive],
    skin_joints: &[usize],
    nodes: &[SkeletonNode],
) -> Vec<FootSoleSample> {
    let mut foot_l_skin: Option<u16> = None;
    let mut foot_r_skin: Option<u16> = None;
    for (si, &ni) in skin_joints.iter().enumerate() {
        if let Some(node) = nodes.get(ni) {
            if node.name.eq_ignore_ascii_case("footL") {
                foot_l_skin = Some(si as u16);
            } else if node.name.eq_ignore_ascii_case("footR") {
                foot_r_skin = Some(si as u16);
            }
        }
    }
    if foot_l_skin.is_none() && foot_r_skin.is_none() {
        return Vec::new();
    }

    // 按左右脚各划分 6×12 XZ 网格，每个格子保留静止 Y 最低的脚部顶点
    let mut bins: HashMap<(u8, i32, i32), FootSoleSample> = HashMap::new();
    for prim in primitives {
        if prim.is_head {
            continue;
        }
        for i in 0..prim.positions.len() {
            let js = prim.joints[i];
            let ws = prim.weights[i];
            let mut side = 0u8;
            let mut w_foot = 0.0f32;
            for k in 0..4 {
                if Some(js[k]) == foot_l_skin && ws[k] > w_foot {
                    w_foot = ws[k];
                    side = 1;
                } else if Some(js[k]) == foot_r_skin && ws[k] > w_foot {
                    w_foot = ws[k];
                    side = 2;
                }
            }
            if side == 0 || w_foot < 0.20 {
                continue;
            }
            let p = prim.positions[i];
            let bx = (p.x * 80.0).floor() as i32;
            let bz = (p.z * 60.0).floor() as i32;
            let key = (side, bx, bz);
            let replace = match bins.get(&key) {
                Some(prev) => p.y < prev.rest_pos.y,
                None => true,
            };
            if replace {
                bins.insert(
                    key,
                    FootSoleSample {
                        rest_pos: p,
                        joints: js,
                        weights: ws,
                    },
                );
            }
        }
    }
    let mut samples: Vec<FootSoleSample> = bins.into_values().collect();
    samples.sort_by(|a, b| a.rest_pos.y.total_cmp(&b.rest_pos.y));
    if samples.len() > 160 {
        samples.truncate(160);
    }
    samples
}


// --- GLB 二进制访问器解析辅助 ---

fn read_buffer_view<'a>(
    bin: &'a [u8],
    bvs: &[serde_json::Value],
    bv_idx: usize,
) -> Result<&'a [u8], AnimePoseError> {
    let bv = bvs.get(bv_idx).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("bufferView {bv_idx} out of range"))
    })?;
    let offset = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let len = bv
        .get("byteLength")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            AnimePoseError::InvalidAccessor(format!("bufferView {bv_idx} missing byteLength"))
        })? as usize;
    bin.get(offset..offset + len)
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("bufferView {bv_idx} slice OOB")))
}

fn accessor_slice<'a>(
    bin: &'a [u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<(&'a [u8], usize, u64, usize), AnimePoseError> {
    let acc = accs.get(acc_idx).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} out of range"))
    })?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing bufferView"))
        })? as usize;
    let count = acc.get("count").and_then(|v| v.as_u64()).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing count"))
    })? as usize;
    let comp_type = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing componentType"))
        })?;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let bv = &bvs[bv_idx];
    let stride = bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let slice = read_buffer_view(bin, bvs, bv_idx)?;
    let sub = slice
        .get(acc_off..)
        .ok_or_else(|| AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} offset OOB")))?;
    Ok((sub, count, comp_type, stride))
}

fn read_vec2_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<Vec2>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    if comp != 5126 {
        return Err(AnimePoseError::InvalidAccessor(format!(
            "expected f32 VEC2, got {comp}"
        )));
    }
    let step = if stride > 0 { stride } else { 8 };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * step;
        let x = f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
        let y = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap());
        out.push(Vec2::new(x, y));
    }
    Ok(out)
}

fn read_vec3_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<Vec3>, AnimePoseError> {
    let acc = accs.get(acc_idx).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} out of range"))
    })?;
    let count = acc.get("count").and_then(|v| v.as_u64()).ok_or_else(|| {
        AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing count"))
    })? as usize;
    let comp = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| {
            AnimePoseError::InvalidAccessor(format!("accessor {acc_idx} missing componentType"))
        })?;
    if comp != 5126 {
        return Err(AnimePoseError::InvalidAccessor(format!(
            "expected f32 VEC3, got {comp}"
        )));
    }

    // glTF 2.0: 缺少 bufferView 时基础数组全零（常见于稀疏 Morph Target 访问器）
    let mut out = if acc.get("bufferView").and_then(|v| v.as_u64()).is_some() {
        let (data, _, _, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
        let step = if stride > 0 { stride } else { 12 };
        let mut base = Vec::with_capacity(count);
        for i in 0..count {
            let o = i * step;
            if o + 12 > data.len() {
                return Err(AnimePoseError::InvalidAccessor(format!(
                    "accessor {acc_idx} VEC3 element {i} OOB"
                )));
            }
            let x = f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
            let y = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap());
            let z = f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap());
            base.push(Vec3::new(x, y, z));
        }
        base
    } else {
        vec![Vec3::ZERO; count]
    };

    // glTF 2.0 Sparse Accessor 覆盖层
    if let Some(sparse) = acc.get("sparse") {
        let s_count = sparse.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        if s_count > 0 {
            let idx_obj = sparse.get("indices").ok_or_else(|| {
                AnimePoseError::InvalidAccessor(format!(
                    "sparse accessor {acc_idx} missing indices"
                ))
            })?;
            let val_obj = sparse.get("values").ok_or_else(|| {
                AnimePoseError::InvalidAccessor(format!("sparse accessor {acc_idx} missing values"))
            })?;
            let idx_bv = idx_obj
                .get("bufferView")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!(
                        "sparse indices {acc_idx} missing bufferView"
                    ))
                })? as usize;
            let idx_off = idx_obj
                .get("byteOffset")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            let idx_comp = idx_obj
                .get("componentType")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!(
                        "sparse indices {acc_idx} missing componentType"
                    ))
                })?;
            let val_bv = val_obj
                .get("bufferView")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!(
                        "sparse values {acc_idx} missing bufferView"
                    ))
                })? as usize;
            let val_off = val_obj
                .get("byteOffset")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;

            let idx_slice = read_buffer_view(bin, bvs, idx_bv)?
                .get(idx_off..)
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!("sparse indices {acc_idx} offset OOB"))
                })?;
            let val_slice = read_buffer_view(bin, bvs, val_bv)?
                .get(val_off..)
                .ok_or_else(|| {
                    AnimePoseError::InvalidAccessor(format!("sparse values {acc_idx} offset OOB"))
                })?;

            for k in 0..s_count {
                let target_i = match idx_comp {
                    5121 => {
                        if k >= idx_slice.len() {
                            return Err(AnimePoseError::InvalidAccessor(format!(
                                "sparse u8 index {k} OOB"
                            )));
                        }
                        idx_slice[k] as usize
                    }
                    5123 => {
                        let o = k * 2;
                        if o + 2 > idx_slice.len() {
                            return Err(AnimePoseError::InvalidAccessor(format!(
                                "sparse u16 index {k} OOB"
                            )));
                        }
                        u16::from_le_bytes(idx_slice[o..o + 2].try_into().unwrap()) as usize
                    }
                    5125 => {
                        let o = k * 4;
                        if o + 4 > idx_slice.len() {
                            return Err(AnimePoseError::InvalidAccessor(format!(
                                "sparse u32 index {k} OOB"
                            )));
                        }
                        u32::from_le_bytes(idx_slice[o..o + 4].try_into().unwrap()) as usize
                    }
                    other => {
                        return Err(AnimePoseError::InvalidAccessor(format!(
                            "unsupported sparse index componentType {other}"
                        )));
                    }
                };
                let vo = k * 12;
                if vo + 12 > val_slice.len() {
                    return Err(AnimePoseError::InvalidAccessor(format!(
                        "sparse VEC3 value {k} OOB"
                    )));
                }
                let x = f32::from_le_bytes(val_slice[vo..vo + 4].try_into().unwrap());
                let y = f32::from_le_bytes(val_slice[vo + 4..vo + 8].try_into().unwrap());
                let z = f32::from_le_bytes(val_slice[vo + 8..vo + 12].try_into().unwrap());
                if let Some(slot) = out.get_mut(target_i) {
                    *slot = Vec3::new(x, y, z);
                }
            }
        }
    }

    Ok(out)
}

fn read_vec4_norm_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<[f32; 4]>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5126 => {
            let step = if stride > 0 { stride } else { 16 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    f32::from_le_bytes(data[o..o + 4].try_into().unwrap()),
                    f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap()),
                    f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap()),
                    f32::from_le_bytes(data[o + 12..o + 16].try_into().unwrap()),
                ]);
            }
        }
        5123 => {
            let step = if stride > 0 { stride } else { 8 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    u16::from_le_bytes(data[o..o + 2].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(data[o + 2..o + 4].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(data[o + 4..o + 6].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(data[o + 6..o + 8].try_into().unwrap()) as f32 / 65535.0,
                ]);
            }
        }
        5121 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    data[o] as f32 / 255.0,
                    data[o + 1] as f32 / 255.0,
                    data[o + 2] as f32 / 255.0,
                    data[o + 3] as f32 / 255.0,
                ]);
            }
        }
        _ => {
            return Err(AnimePoseError::InvalidAccessor(format!(
                "unsupported VEC4 componentType {comp}"
            )));
        }
    }
    Ok(out)
}

fn read_joints_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<[u16; 4]>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5121 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    data[o] as u16,
                    data[o + 1] as u16,
                    data[o + 2] as u16,
                    data[o + 3] as u16,
                ]);
            }
        }
        5123 => {
            let step = if stride > 0 { stride } else { 8 };
            for i in 0..count {
                let o = i * step;
                out.push([
                    u16::from_le_bytes(data[o..o + 2].try_into().unwrap()),
                    u16::from_le_bytes(data[o + 2..o + 4].try_into().unwrap()),
                    u16::from_le_bytes(data[o + 4..o + 6].try_into().unwrap()),
                    u16::from_le_bytes(data[o + 6..o + 8].try_into().unwrap()),
                ]);
            }
        }
        _ => {
            return Err(AnimePoseError::InvalidAccessor(format!(
                "unsupported JOINTS_0 componentType {comp}"
            )));
        }
    }
    Ok(out)
}

fn read_indices_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<u32>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp {
        5123 => {
            let step = if stride > 0 { stride } else { 2 };
            for i in 0..count {
                let o = i * step;
                out.push(u16::from_le_bytes(data[o..o + 2].try_into().unwrap()) as u32);
            }
        }
        5125 => {
            let step = if stride > 0 { stride } else { 4 };
            for i in 0..count {
                let o = i * step;
                out.push(u32::from_le_bytes(data[o..o + 4].try_into().unwrap()));
            }
        }
        _ => {
            return Err(AnimePoseError::InvalidAccessor(format!(
                "unsupported indices componentType {comp}"
            )));
        }
    }
    Ok(out)
}

fn read_mat4_accessor(
    bin: &[u8],
    bvs: &[serde_json::Value],
    accs: &[serde_json::Value],
    acc_idx: usize,
) -> Result<Vec<Mat4>, AnimePoseError> {
    let (data, count, comp, stride) = accessor_slice(bin, bvs, accs, acc_idx)?;
    if comp != 5126 {
        return Err(AnimePoseError::InvalidAccessor(format!(
            "expected f32 MAT4, got {comp}"
        )));
    }
    let step = if stride > 0 { stride } else { 64 };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * step;
        let mut cols = [0.0f32; 16];
        for k in 0..16 {
            cols[k] = f32::from_le_bytes(data[o + k * 4..o + k * 4 + 4].try_into().unwrap());
        }
        out.push(Mat4::from_cols_array(&cols));
    }
    Ok(out)
}

fn read_vec3_opt(v: Option<&serde_json::Value>) -> Option<Vec3> {
    let a = v?.as_array()?;
    if a.len() < 3 {
        return None;
    }
    Some(Vec3::new(
        a[0].as_f64()? as f32,
        a[1].as_f64()? as f32,
        a[2].as_f64()? as f32,
    ))
}

fn read_quat_opt(v: Option<&serde_json::Value>) -> Option<Quat> {
    let a = v?.as_array()?;
    if a.len() < 4 {
        return None;
    }
    Some(Quat::from_xyzw(
        a[0].as_f64()? as f32,
        a[1].as_f64()? as f32,
        a[2].as_f64()? as f32,
        a[3].as_f64()? as f32,
    ))
}

