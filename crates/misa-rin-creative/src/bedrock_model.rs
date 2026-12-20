//! Minecraft Bedrock 1.12+ 3D 几何解析与 42 组骨骼动画系统（含 Molang 表达式求值）。
//!
//! 1:1 移植自原 Flutter 项目：
//! - `lib/minecraft/bedrock_model.dart`
//! - `lib/minecraft/bedrock_animation.dart`
//!
//! 完整支持：
//! - Bedrock 1.12+ `minecraft:geometry`（bones、parent、pivot、rotation、mirror、cubes、inflate、Box UV 与 Per-Face UV + uv_rotation）；
//! - `dfsteve_armor.animation.json` 全部 42 组动画（28 个静态姿势 + 14 个循环/动态骨骼动画）；
//! - 关键帧线性插值、Catmull-Rom 样条插值（`lerp_mode: "catmullrom"`）、`pre`/`post` 关键帧；
//! - 完整 Molang 表达式解析与求值（`math.sin` / `math.cos` 角度制、`query.life_time` / `query.anim_time` / `query.target_x_rotation` / `variable.swim_amount` / `this` 等）。

use glam::{DMat4, DVec2, DVec3};
use serde_json::Value;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::fs;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BedrockModelError {
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON 解析失败: {0}")]
    Json(#[from] serde_json::Error),
    #[error("无效的 Bedrock 几何数据: {0}")]
    InvalidGeometry(String),
    #[error("无效的 Bedrock 动画数据: {0}")]
    InvalidAnimation(String),
}

// ============================================================================
// 1. Bedrock 3D 几何数据结构与解析
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct BedrockUvFace {
    pub uv: DVec2,
    pub uv_size: DVec2,
    pub uv_rotation: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BedrockCubeUv {
    Box {
        offset: DVec2,
        mirror: bool,
    },
    PerFace {
        faces: HashMap<String, BedrockUvFace>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct BedrockCube {
    pub origin: DVec3,
    pub size: DVec3,
    pub inflate: f64,
    pub pivot: Option<DVec3>,
    pub rotation: Option<DVec3>,
    pub uv: BedrockCubeUv,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BedrockBone {
    pub name: String,
    pub parent: Option<String>,
    pub pivot: DVec3,
    pub rotation: Option<DVec3>,
    pub mirror: bool,
    pub cubes: Vec<BedrockCube>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BedrockGeometryModel {
    pub identifier: String,
    pub texture_width: u32,
    pub texture_height: u32,
    pub bones: Vec<BedrockBone>,
}

impl BedrockGeometryModel {
    pub fn from_file(
        path: impl AsRef<Path>,
        preferred_identifier: Option<&str>,
    ) -> Result<Self, BedrockModelError> {
        let text = fs::read_to_string(path)?;
        Self::from_json_str(&text, preferred_identifier)
    }

    pub fn from_json_str(
        json_text: &str,
        preferred_identifier: Option<&str>,
    ) -> Result<Self, BedrockModelError> {
        let root: Value = serde_json::from_str(json_text)?;
        Self::from_json_value(&root, preferred_identifier)
    }

    pub fn from_json_value(
        root: &Value,
        preferred_identifier: Option<&str>,
    ) -> Result<Self, BedrockModelError> {
        let geometries = root
            .get("minecraft:geometry")
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                BedrockModelError::InvalidGeometry("缺少 minecraft:geometry 数组".into())
            })?;
        if geometries.is_empty() {
            return Err(BedrockModelError::InvalidGeometry(
                "minecraft:geometry 数组为空".into(),
            ));
        }

        let mut selected = &geometries[0];
        if let Some(pref) = preferred_identifier.filter(|s| !s.is_empty()) {
            for geo in geometries {
                let id = geo
                    .get("description")
                    .and_then(|d| d.get("identifier"))
                    .and_then(|v| v.as_str());
                if id == Some(pref) {
                    selected = geo;
                    break;
                }
            }
        }

        let desc = selected.get("description");
        let identifier = desc
            .and_then(|d| d.get("identifier"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("geometry.unknown")
            .to_string();
        let texture_width = desc
            .and_then(|d| d.get("texture_width"))
            .and_then(|v| v.as_u64())
            .unwrap_or(16) as u32;
        let texture_height = desc
            .and_then(|d| d.get("texture_height"))
            .and_then(|v| v.as_u64())
            .unwrap_or(16) as u32;

        let mut bones = Vec::new();
        if let Some(bones_arr) = selected.get("bones").and_then(|v| v.as_array()) {
            for bone_val in bones_arr {
                let Some(bone_obj) = bone_val.as_object() else {
                    continue;
                };
                let Some(name) = bone_obj
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let parent = bone_obj
                    .get("parent")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                let pivot = parse_bedrock_pivot(bone_obj.get("pivot"));
                let rotation = parse_bedrock_rotation_nullable(bone_obj.get("rotation"));
                let mirror = bone_obj
                    .get("mirror")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);

                let mut cubes = Vec::new();
                if let Some(cubes_arr) = bone_obj.get("cubes").and_then(|v| v.as_array()) {
                    for cube_val in cubes_arr {
                        let Some(cube_obj) = cube_val.as_object() else {
                            continue;
                        };
                        let origin = parse_vec3(cube_obj.get("origin"));
                        let size = parse_vec3(cube_obj.get("size"));
                        let inflate = cube_obj
                            .get("inflate")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0);
                        let cube_pivot = parse_bedrock_pivot_nullable(cube_obj.get("pivot"));
                        let cube_rotation =
                            parse_bedrock_rotation_nullable(cube_obj.get("rotation"));
                        let cube_mirror = cube_obj
                            .get("mirror")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(mirror);
                        let uv = parse_cube_uv(cube_obj.get("uv"), cube_mirror);
                        cubes.push(BedrockCube {
                            origin,
                            size,
                            inflate,
                            pivot: cube_pivot,
                            rotation: cube_rotation,
                            uv,
                        });
                    }
                }

                bones.push(BedrockBone {
                    name: name.to_string(),
                    parent,
                    pivot,
                    rotation,
                    mirror,
                    cubes,
                });
            }
        }

        Ok(Self {
            identifier,
            texture_width,
            texture_height,
            bones,
        })
    }
}

/// 三角面片（模型空间坐标、贴图像素 UV 与单位法线）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BedrockMeshTriangle {
    pub p0: DVec3,
    pub p1: DVec3,
    pub p2: DVec3,
    pub uv0: DVec2,
    pub uv1: DVec2,
    pub uv2: DVec2,
    pub normal: DVec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BedrockMesh {
    pub triangles: Vec<BedrockMeshTriangle>,
    pub bounds_min: DVec3,
    pub bounds_max: DVec3,
}

impl BedrockMesh {
    #[inline]
    pub fn center(&self) -> DVec3 {
        (self.bounds_min + self.bounds_max) * 0.5
    }

    #[inline]
    pub fn size(&self) -> DVec3 {
        self.bounds_max - self.bounds_min
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BedrockModelMesh {
    pub model: BedrockGeometryModel,
    pub mesh: BedrockMesh,
    pub center: DVec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BedrockBonePose {
    pub rotation: Option<DVec3>,
    pub position: Option<DVec3>,
}

/// 构建居中后的默认姿态 3D 网格。
pub fn build_bedrock_model_mesh(model: BedrockGeometryModel) -> BedrockModelMesh {
    let (triangles, bounds) = build_bedrock_mesh_triangles(&model, &HashMap::new());
    let Some((bmin, bmax)) = bounds else {
        return BedrockModelMesh {
            model,
            mesh: BedrockMesh {
                triangles: Vec::new(),
                bounds_min: DVec3::ZERO,
                bounds_max: DVec3::ZERO,
            },
            center: DVec3::ZERO,
        };
    };
    let center = (bmin + bmax) * 0.5;
    let centered: Vec<BedrockMeshTriangle> = triangles
        .into_iter()
        .map(|tri| BedrockMeshTriangle {
            p0: tri.p0 - center,
            p1: tri.p1 - center,
            p2: tri.p2 - center,
            uv0: tri.uv0,
            uv1: tri.uv1,
            uv2: tri.uv2,
            normal: tri.normal,
        })
        .collect();
    BedrockModelMesh {
        model,
        mesh: BedrockMesh {
            triangles: centered,
            bounds_min: bmin - center,
            bounds_max: bmax - center,
        },
        center,
    }
}

/// 根据骨骼姿态表重建当前动画帧的 3D 网格。
pub fn build_bedrock_mesh_for_pose(
    model: &BedrockGeometryModel,
    center: DVec3,
    pose: &HashMap<String, BedrockBonePose>,
) -> BedrockMesh {
    let (triangles, bounds) = build_bedrock_mesh_triangles(model, pose);
    let Some((bmin, bmax)) = bounds else {
        return BedrockMesh {
            triangles: Vec::new(),
            bounds_min: DVec3::ZERO,
            bounds_max: DVec3::ZERO,
        };
    };
    let centered = triangles
        .into_iter()
        .map(|tri| BedrockMeshTriangle {
            p0: tri.p0 - center,
            p1: tri.p1 - center,
            p2: tri.p2 - center,
            uv0: tri.uv0,
            uv1: tri.uv1,
            uv2: tri.uv2,
            normal: tri.normal,
        })
        .collect();
    BedrockMesh {
        triangles: centered,
        bounds_min: bmin - center,
        bounds_max: bmax - center,
    }
}

fn build_bedrock_mesh_triangles(
    model: &BedrockGeometryModel,
    pose: &HashMap<String, BedrockBonePose>,
) -> (Vec<BedrockMeshTriangle>, Option<(DVec3, DVec3)>) {
    let bones_by_name: HashMap<&str, &BedrockBone> =
        model.bones.iter().map(|b| (b.name.as_str(), b)).collect();
    let mut bone_world_transforms: HashMap<String, DMat4> = HashMap::new();

    fn compute_bone_transform(
        bone: &BedrockBone,
        bones_by_name: &HashMap<&str, &BedrockBone>,
        pose: &HashMap<String, BedrockBonePose>,
        cache: &mut HashMap<String, DMat4>,
    ) -> DMat4 {
        if let Some(&cached) = cache.get(&bone.name) {
            return cached;
        }
        let parent_transform = match bone.parent.as_deref().and_then(|p| bones_by_name.get(p)) {
            Some(parent_bone) => compute_bone_transform(parent_bone, bones_by_name, pose, cache),
            None => DMat4::IDENTITY,
        };
        let bone_pose = pose.get(&bone.name);
        let base_rot = bone.rotation.unwrap_or(DVec3::ZERO);
        let delta_rot = bone_pose.and_then(|p| p.rotation).unwrap_or(DVec3::ZERO);
        let rot = base_rot + delta_rot;
        let pos = bone_pose.and_then(|p| p.position).unwrap_or(DVec3::ZERO);

        let mut local = DMat4::IDENTITY;
        if pos != DVec3::ZERO {
            local *= DMat4::from_translation(pos);
        }
        local *= DMat4::from_translation(bone.pivot);
        if rot != DVec3::ZERO {
            local *= DMat4::from_rotation_z(deg_to_rad(rot.z));
            local *= DMat4::from_rotation_y(deg_to_rad(rot.y));
            local *= DMat4::from_rotation_x(deg_to_rad(rot.x));
        }
        local *= DMat4::from_translation(-bone.pivot);

        let world = parent_transform * local;
        cache.insert(bone.name.clone(), world);
        world
    }

    let mut triangles = Vec::new();
    let mut bounds: Option<(DVec3, DVec3)> = None;

    let mut include_point = |p: DVec3| match &mut bounds {
        None => bounds = Some((p, p)),
        Some((bmin, bmax)) => {
            *bmin = bmin.min(p);
            *bmax = bmax.max(p);
        }
    };

    const FACE_ORDER: [&str; 6] = ["east", "west", "up", "down", "south", "north"];

    for bone in &model.bones {
        let bone_world =
            compute_bone_transform(bone, &bones_by_name, pose, &mut bone_world_transforms);
        for cube in &bone.cubes {
            let cube_local = cube_local_transform(cube);
            let world = bone_world * cube_local;

            let from_x = -(cube.origin.x + cube.size.x);
            let to_x = -cube.origin.x;
            let from_y = cube.origin.y;
            let to_y = cube.origin.y + cube.size.y;
            let from_z = cube.origin.z;
            let to_z = cube.origin.z + cube.size.z;

            let mut face_vertices = [
                // East
                DVec3::new(to_x, to_y, to_z),
                DVec3::new(to_x, to_y, from_z),
                DVec3::new(to_x, from_y, to_z),
                DVec3::new(to_x, from_y, from_z),
                // West
                DVec3::new(from_x, to_y, from_z),
                DVec3::new(from_x, to_y, to_z),
                DVec3::new(from_x, from_y, from_z),
                DVec3::new(from_x, from_y, to_z),
                // Up
                DVec3::new(from_x, to_y, from_z),
                DVec3::new(to_x, to_y, from_z),
                DVec3::new(from_x, to_y, to_z),
                DVec3::new(to_x, to_y, to_z),
                // Down
                DVec3::new(from_x, from_y, to_z),
                DVec3::new(to_x, from_y, to_z),
                DVec3::new(from_x, from_y, from_z),
                DVec3::new(to_x, from_y, from_z),
                // South
                DVec3::new(from_x, to_y, to_z),
                DVec3::new(to_x, to_y, to_z),
                DVec3::new(from_x, from_y, to_z),
                DVec3::new(to_x, from_y, to_z),
                // North
                DVec3::new(to_x, to_y, from_z),
                DVec3::new(from_x, to_y, from_z),
                DVec3::new(to_x, from_y, from_z),
                DVec3::new(from_x, from_y, from_z),
            ];

            if cube.inflate != 0.0 {
                inflate_face_vertices(
                    &mut face_vertices,
                    cube.inflate,
                    DVec3::new(from_x, from_y, from_z),
                    DVec3::new(to_x, to_y, to_z),
                );
            }

            let uv_by_face = build_uv_for_cube(cube);
            let is_box_uv = matches!(cube.uv, BedrockCubeUv::Box { .. });

            for (face_idx, &face_name) in FACE_ORDER.iter().enumerate() {
                let Some(uvs) = uv_by_face.get(face_name) else {
                    continue;
                };
                let face_uvs = if is_box_uv && face_name == "north" {
                    [uvs[1], uvs[0], uvs[3], uvs[2]]
                } else {
                    *uvs
                };
                let base = face_idx * 4;
                let v0 = world.transform_point3(face_vertices[base]);
                let v1 = world.transform_point3(face_vertices[base + 1]);
                let v2 = world.transform_point3(face_vertices[base + 2]);
                let v3 = world.transform_point3(face_vertices[base + 3]);

                // Tri 1: 0, 2, 1
                let n1 = (v2 - v0).cross(v1 - v0);
                if n1.length_squared() > 0.0 {
                    triangles.push(BedrockMeshTriangle {
                        p0: v0,
                        p1: v2,
                        p2: v1,
                        uv0: face_uvs[0],
                        uv1: face_uvs[2],
                        uv2: face_uvs[1],
                        normal: n1.normalize(),
                    });
                    include_point(v0);
                    include_point(v2);
                    include_point(v1);
                }

                // Tri 2: 2, 3, 1
                let n2 = (v3 - v2).cross(v1 - v2);
                if n2.length_squared() > 0.0 {
                    triangles.push(BedrockMeshTriangle {
                        p0: v2,
                        p1: v3,
                        p2: v1,
                        uv0: face_uvs[2],
                        uv1: face_uvs[3],
                        uv2: face_uvs[1],
                        normal: n2.normalize(),
                    });
                    include_point(v2);
                    include_point(v3);
                    include_point(v1);
                }
            }
        }
    }

    (triangles, bounds)
}

#[inline]
fn deg_to_rad(degrees: f64) -> f64 {
    degrees * (PI / 180.0)
}

fn parse_vec3(val: Option<&Value>) -> DVec3 {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return DVec3::ZERO;
    };
    if arr.len() < 3 {
        return DVec3::ZERO;
    }
    DVec3::new(
        arr[0].as_f64().unwrap_or(0.0),
        arr[1].as_f64().unwrap_or(0.0),
        arr[2].as_f64().unwrap_or(0.0),
    )
}

fn parse_vec2(val: Option<&Value>) -> DVec2 {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return DVec2::ZERO;
    };
    if arr.len() < 2 {
        return DVec2::ZERO;
    }
    DVec2::new(
        arr[0].as_f64().unwrap_or(0.0),
        arr[1].as_f64().unwrap_or(0.0),
    )
}

fn parse_bedrock_pivot(val: Option<&Value>) -> DVec3 {
    let mut v = parse_vec3(val);
    v.x = -v.x;
    v
}

fn parse_bedrock_pivot_nullable(val: Option<&Value>) -> Option<DVec3> {
    let v = parse_bedrock_pivot(Some(val?));
    if v == DVec3::ZERO { None } else { Some(v) }
}

fn parse_bedrock_rotation_nullable(val: Option<&Value>) -> Option<DVec3> {
    let mut v = parse_vec3(Some(val?));
    if v == DVec3::ZERO {
        return None;
    }
    v.x = -v.x;
    v.y = -v.y;
    Some(v)
}

fn parse_cube_uv(val: Option<&Value>, mirror: bool) -> BedrockCubeUv {
    match val {
        Some(Value::Array(arr)) if arr.len() >= 2 => BedrockCubeUv::Box {
            offset: DVec2::new(
                arr[0].as_f64().unwrap_or(0.0),
                arr[1].as_f64().unwrap_or(0.0),
            ),
            mirror,
        },
        Some(Value::Object(map)) => {
            let mut faces = HashMap::new();
            for (face_name, face_val) in map {
                let Some(fobj) = face_val.as_object() else {
                    continue;
                };
                let uv = parse_vec2(fobj.get("uv"));
                let uv_size = parse_vec2(fobj.get("uv_size"));
                let uv_rotation = fobj
                    .get("uv_rotation")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32;
                if uv == DVec2::ZERO && uv_size == DVec2::ZERO {
                    continue;
                }
                faces.insert(
                    face_name.clone(),
                    BedrockUvFace {
                        uv,
                        uv_size,
                        uv_rotation,
                    },
                );
            }
            BedrockCubeUv::PerFace { faces }
        }
        _ => BedrockCubeUv::Box {
            offset: DVec2::ZERO,
            mirror,
        },
    }
}

#[derive(Clone, Copy)]
struct UvRect {
    face: &'static str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl UvRect {
    fn mirrored(self) -> Self {
        Self {
            face: self.face,
            x: self.x + self.w,
            y: self.y,
            w: -self.w,
            h: self.h,
        }
    }
}

fn build_uv_for_cube(cube: &BedrockCube) -> HashMap<&'static str, [DVec2; 4]> {
    let mut result = HashMap::new();
    match &cube.uv {
        BedrockCubeUv::Box { offset, mirror } => {
            let dx = cube.size.x.abs();
            let dy = cube.size.y.abs();
            let dz = cube.size.z.abs();
            let u = offset.x;
            let v = offset.y;

            let mut rects = [
                UvRect {
                    face: "east",
                    x: 0.0,
                    y: dz,
                    w: dz,
                    h: dy,
                },
                UvRect {
                    face: "west",
                    x: dz + dx,
                    y: dz,
                    w: dz,
                    h: dy,
                },
                UvRect {
                    face: "up",
                    x: dz + dx,
                    y: dz,
                    w: -dx,
                    h: -dz,
                },
                UvRect {
                    face: "down",
                    x: dz + dx * 2.0,
                    y: 0.0,
                    w: -dx,
                    h: dz,
                },
                UvRect {
                    face: "south",
                    x: dz * 2.0 + dx,
                    y: dz,
                    w: dx,
                    h: dy,
                },
                UvRect {
                    face: "north",
                    x: dz,
                    y: dz,
                    w: dx,
                    h: dy,
                },
            ];
            if *mirror {
                for r in &mut rects {
                    *r = r.mirrored();
                }
                rects.swap(0, 1);
                // 保持 face 标签对应到交换后的槽位（与原 Dart 一致：east <-> west UV 互换）
                rects[0].face = "east";
                rects[1].face = "west";
            }
            for r in rects {
                let u0 = u + r.x;
                let v0 = v + r.y;
                let u1 = u + r.x + r.w;
                let v1 = v + r.y + r.h;
                result.insert(
                    r.face,
                    [
                        DVec2::new(u0, v0),
                        DVec2::new(u1, v0),
                        DVec2::new(u0, v1),
                        DVec2::new(u1, v1),
                    ],
                );
            }
        }
        BedrockCubeUv::PerFace { faces } => {
            for &face_name in &["east", "west", "up", "down", "south", "north"] {
                let Some(uv_face) = faces.get(face_name) else {
                    continue;
                };
                let u0 = uv_face.uv.x;
                let v0 = uv_face.uv.y;
                let u1 = u0 + uv_face.uv_size.x;
                let v1 = v0 + uv_face.uv_size.y;
                let mut corners = [
                    DVec2::new(u0, v0),
                    DVec2::new(u1, v0),
                    DVec2::new(u0, v1),
                    DVec2::new(u1, v1),
                ];
                let rotation = ((uv_face.uv_rotation % 360) + 360) % 360;
                let mut times = ((rotation as f64 / 90.0).round() as i32).rem_euclid(4);
                while times > 0 {
                    let a = corners[0];
                    corners = [corners[2], a, corners[3], corners[1]];
                    times -= 1;
                }
                result.insert(face_name, corners);
            }
        }
    }
    result
}

fn cube_local_transform(cube: &BedrockCube) -> DMat4 {
    let (Some(pivot), Some(rot)) = (cube.pivot, cube.rotation) else {
        return DMat4::IDENTITY;
    };
    DMat4::from_translation(pivot)
        * DMat4::from_rotation_z(deg_to_rad(rot.z))
        * DMat4::from_rotation_y(deg_to_rad(rot.y))
        * DMat4::from_rotation_x(deg_to_rad(rot.x))
        * DMat4::from_translation(-pivot)
}

fn inflate_face_vertices(vertices: &mut [DVec3], inflate: f64, from: DVec3, to: DVec3) {
    let center = (from + to) * 0.5;
    for p in vertices.iter_mut() {
        let dir = *p - center;
        let sign = |v: f64| {
            if v > 0.0 {
                1.0
            } else if v < 0.0 {
                -1.0
            } else {
                0.0
            }
        };
        let unit = DVec3::new(sign(dir.x), sign(dir.y), sign(dir.z));
        *p += unit * inflate;
    }
}

// ============================================================================
// 2. Bedrock 骨骼动画与 Molang 表达式引擎
// ============================================================================

/// Molang 表达式求值上下文。
#[derive(Debug, Clone)]
pub struct BedrockMolangContext {
    pub life_time_seconds: f64,
    pub anim_time_seconds: f64,
    pub target_x_rotation_degrees: f64,
    pub swim_amount: f64,
    pub custom_vars: HashMap<String, f64>,
}

impl Default for BedrockMolangContext {
    fn default() -> Self {
        Self {
            life_time_seconds: 0.0,
            anim_time_seconds: 0.0,
            target_x_rotation_degrees: 0.0,
            swim_amount: 1.0,
            custom_vars: HashMap::new(),
        }
    }
}

impl BedrockMolangContext {
    pub fn resolve_variable(&self, name: &str) -> f64 {
        match name {
            "query.life_time" | "q.life_time" => self.life_time_seconds,
            "query.anim_time" | "q.anim_time" => self.anim_time_seconds,
            "query.target_x_rotation" | "q.target_x_rotation" => self.target_x_rotation_degrees,
            "variable.swim_amount" | "v.swim_amount" => self.swim_amount,
            "math.pi" | "pi" => PI,
            other => self.custom_vars.get(other).copied().unwrap_or(0.0),
        }
    }
}

/// 关键帧插值模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyframeLerpMode {
    #[default]
    Linear,
    CatmullRom,
}

#[derive(Debug, Clone)]
struct KeyframeVec3 {
    time: f64,
    pre: Option<MolangVec3Expr>,
    post: MolangVec3Expr,
    lerp_mode: KeyframeLerpMode,
}

#[derive(Debug, Clone)]
pub struct BedrockAnimatedVec3 {
    constant: Option<MolangVec3Expr>,
    keyframes: Option<Vec<KeyframeVec3>>,
}

impl BedrockAnimatedVec3 {
    pub fn is_dynamic(&self) -> bool {
        if let Some(c) = &self.constant {
            return c.is_dynamic();
        }
        let Some(kfs) = &self.keyframes else {
            return false;
        };
        if kfs.is_empty() {
            return false;
        }
        if kfs.len() > 1 {
            return true;
        }
        kfs[0].post.is_dynamic() || kfs[0].pre.as_ref().map(|p| p.is_dynamic()).unwrap_or(false)
    }

    pub fn try_parse(raw: Option<&Value>) -> Option<Self> {
        let raw = raw?;
        if let Some(constant) = MolangVec3Expr::try_parse(raw) {
            return Some(Self {
                constant: Some(constant),
                keyframes: None,
            });
        }
        let map = raw.as_object()?;
        let mut keyframes = Vec::new();
        for (k, v) in map {
            let Ok(time) = k.trim().parse::<f64>() else {
                continue;
            };
            let (pre, post, lerp_mode) = if let Some(kf_obj) = v.as_object() {
                let lm = match kf_obj.get("lerp_mode").and_then(|m| m.as_str()) {
                    Some(s) if s.eq_ignore_ascii_case("catmullrom") => KeyframeLerpMode::CatmullRom,
                    _ => KeyframeLerpMode::Linear,
                };
                let parsed_post = kf_obj.get("post").and_then(MolangVec3Expr::try_parse);
                let parsed_pre = kf_obj.get("pre").and_then(MolangVec3Expr::try_parse);
                let Some(main_val) = parsed_post.or_else(|| parsed_pre.clone()) else {
                    continue;
                };
                (parsed_pre, main_val, lm)
            } else {
                let Some(expr) = MolangVec3Expr::try_parse(v) else {
                    continue;
                };
                (None, expr, KeyframeLerpMode::Linear)
            };
            keyframes.push(KeyframeVec3 {
                time,
                pre,
                post,
                lerp_mode,
            });
        }
        if keyframes.is_empty() {
            return None;
        }
        keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
        Some(Self {
            constant: None,
            keyframes: Some(keyframes),
        })
    }

    pub fn sample(
        &self,
        time_seconds: f64,
        context: &BedrockMolangContext,
        this_value: DVec3,
    ) -> DVec3 {
        if let Some(c) = &self.constant {
            return c.evaluate(context, this_value);
        }
        let Some(kfs) = &self.keyframes else {
            return DVec3::ZERO;
        };
        if kfs.is_empty() {
            return DVec3::ZERO;
        }
        if kfs.len() == 1 {
            return kfs[0].post.evaluate(context, this_value);
        }

        let mut prev_idx = 0usize;
        let mut next_idx = kfs.len() - 1;
        for (i, frame) in kfs.iter().enumerate() {
            if frame.time <= time_seconds {
                prev_idx = i;
            }
            if frame.time >= time_seconds {
                next_idx = i;
                break;
            }
        }
        let prev = &kfs[prev_idx];
        let next = &kfs[next_idx];
        if prev_idx == next_idx || (next.time - prev.time).abs() < 1e-12 {
            return prev.post.evaluate(context, this_value);
        }

        let t = ((time_seconds - prev.time) / (next.time - prev.time)).clamp(0.0, 1.0);
        let a = prev.post.evaluate(context, this_value);
        let b = next
            .pre
            .as_ref()
            .unwrap_or(&next.post)
            .evaluate(context, this_value);

        if prev.lerp_mode == KeyframeLerpMode::CatmullRom
            || next.lerp_mode == KeyframeLerpMode::CatmullRom
        {
            let p0 = if prev_idx > 0 {
                kfs[prev_idx - 1].post.evaluate(context, this_value)
            } else {
                a
            };
            let p3 = if next_idx + 1 < kfs.len() {
                kfs[next_idx + 1].post.evaluate(context, this_value)
            } else {
                b
            };
            catmull_rom_vec3(p0, a, b, p3, t)
        } else {
            a.lerp(b, t)
        }
    }
}

fn catmull_rom_vec3(p0: DVec3, p1: DVec3, p2: DVec3, p3: DVec3, t: f64) -> DVec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

#[derive(Debug, Clone)]
pub struct BedrockBoneAnimation {
    pub rotation: Option<BedrockAnimatedVec3>,
    pub position: Option<BedrockAnimatedVec3>,
}

impl BedrockBoneAnimation {
    pub fn try_parse(raw: &serde_json::Map<String, Value>) -> Option<Self> {
        let rotation = BedrockAnimatedVec3::try_parse(raw.get("rotation"));
        let position = BedrockAnimatedVec3::try_parse(raw.get("position"));
        if rotation.is_none() && position.is_none() {
            return None;
        }
        Some(Self { rotation, position })
    }
}

#[derive(Debug, Clone)]
pub struct BedrockAnimation {
    pub name: String,
    pub loop_enabled: bool,
    pub length_seconds: f64,
    pub bones: HashMap<String, BedrockBoneAnimation>,
}

impl BedrockAnimation {
    pub fn try_parse(name: String, raw: &serde_json::Map<String, Value>) -> Option<Self> {
        let length_seconds = raw
            .get("animation_length")
            .and_then(|v| {
                v.as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            })
            .unwrap_or(0.0);
        let loop_enabled = match raw.get("loop") {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
            _ => false,
        };

        let mut bones = HashMap::new();
        if let Some(bones_obj) = raw.get("bones").and_then(|v| v.as_object()) {
            for (bone_name, bone_val) in bones_obj {
                let Some(bone_map) = bone_val.as_object() else {
                    continue;
                };
                if let Some(anim) = BedrockBoneAnimation::try_parse(bone_map) {
                    bones.insert(bone_name.clone(), anim);
                }
            }
        }

        Some(Self {
            name,
            loop_enabled,
            length_seconds,
            bones,
        })
    }

    /// 是否为动态动画（有正时长且包含多关键帧或随时间变化的 Molang 表达式）；
    /// 返回 `false` 时即为静态姿势。
    pub fn is_dynamic(&self) -> bool {
        if self.length_seconds <= 0.0 {
            return false;
        }
        self.bones.values().any(|bone| {
            bone.rotation
                .as_ref()
                .map(|r| r.is_dynamic())
                .unwrap_or(false)
                || bone
                    .position
                    .as_ref()
                    .map(|p| p.is_dynamic())
                    .unwrap_or(false)
        })
    }

    /// 在给定时间采样所有骨骼姿态（支持大小写不敏感骨骼名匹配，例如 `leftArm` vs `leftarm`）。
    pub fn sample_pose(
        &self,
        model: &BedrockGeometryModel,
        time_seconds: f64,
        life_time_seconds: Option<f64>,
        target_x_rotation_degrees: f64,
        swim_amount: f64,
    ) -> HashMap<String, BedrockBonePose> {
        let animation_time = self.normalize_time(time_seconds);
        let context = BedrockMolangContext {
            life_time_seconds: life_time_seconds.unwrap_or(time_seconds),
            anim_time_seconds: animation_time,
            target_x_rotation_degrees,
            swim_amount,
            custom_vars: HashMap::new(),
        };

        let bones_by_name: HashMap<&str, &BedrockBone> =
            model.bones.iter().map(|b| (b.name.as_str(), b)).collect();
        let bone_names_lower: HashMap<String, &str> = model
            .bones
            .iter()
            .map(|b| (b.name.to_lowercase(), b.name.as_str()))
            .collect();

        let mut pose = HashMap::new();
        for (bone_name, bone_anim) in &self.bones {
            let resolved_name: String = if bones_by_name.contains_key(bone_name.as_str()) {
                bone_name.clone()
            } else {
                bone_names_lower
                    .get(&bone_name.to_lowercase())
                    .map(|s| (*s).to_string())
                    .unwrap_or_else(|| bone_name.clone())
            };
            let base = bones_by_name.get(resolved_name.as_str());
            let base_rot_bedrock = bone_rotation_to_bedrock(base.and_then(|b| b.rotation));

            let rot_delta_bedrock = bone_anim
                .rotation
                .as_ref()
                .map(|r| r.sample(animation_time, &context, base_rot_bedrock))
                .unwrap_or(DVec3::ZERO);
            let pos_delta_bedrock = bone_anim
                .position
                .as_ref()
                .map(|p| p.sample(animation_time, &context, DVec3::ZERO))
                .unwrap_or(DVec3::ZERO);

            let rotation = bedrock_rotation_to_local(rot_delta_bedrock);
            let position = bedrock_position_to_local(pos_delta_bedrock);
            if rotation != DVec3::ZERO || position != DVec3::ZERO {
                pose.insert(
                    resolved_name,
                    BedrockBonePose {
                        rotation: Some(rotation),
                        position: Some(position),
                    },
                );
            }
        }
        pose
    }

    fn normalize_time(&self, time_seconds: f64) -> f64 {
        if self.length_seconds <= 0.0 || !time_seconds.is_finite() {
            return 0.0;
        }
        if self.loop_enabled {
            let wrapped = time_seconds.rem_euclid(self.length_seconds);
            if wrapped.is_nan() { 0.0 } else { wrapped }
        } else {
            time_seconds.clamp(0.0, self.length_seconds)
        }
    }
}

/// Bedrock 动画库容器。
#[derive(Debug, Clone)]
pub struct BedrockAnimationLibrary {
    pub animations: HashMap<String, BedrockAnimation>,
}

impl BedrockAnimationLibrary {
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, BedrockModelError> {
        let text = fs::read_to_string(path)?;
        Self::from_json_str(&text)
    }

    pub fn from_json_str(json_text: &str) -> Result<Self, BedrockModelError> {
        let root: Value = serde_json::from_str(json_text)?;
        let anims_obj = root
            .get("animations")
            .and_then(|v| v.as_object())
            .ok_or_else(|| BedrockModelError::InvalidAnimation("缺少 animations 对象".into()))?;
        let mut animations = HashMap::new();
        for (name, val) in anims_obj {
            let Some(map) = val.as_object() else {
                continue;
            };
            if let Some(anim) = BedrockAnimation::try_parse(name.clone(), map) {
                animations.insert(anim.name.clone(), anim);
            }
        }
        Ok(Self { animations })
    }

    /// 返回所有静态姿势名称列表（按名称排序）。
    pub fn static_pose_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .animations
            .values()
            .filter(|a| !a.is_dynamic())
            .map(|a| a.name.as_str())
            .collect();
        names.sort_unstable();
        names
    }

    /// 返回所有动态动画名称列表（按名称排序）。
    pub fn dynamic_animation_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .animations
            .values()
            .filter(|a| a.is_dynamic())
            .map(|a| a.name.as_str())
            .collect();
        names.sort_unstable();
        names
    }
}

// ============================================================================
// 3. Molang 表达式解析器与求值器
// ============================================================================

#[derive(Debug, Clone)]
struct MolangVec3Expr {
    x: MolangExpr,
    y: MolangExpr,
    z: MolangExpr,
}

impl MolangVec3Expr {
    fn is_dynamic(&self) -> bool {
        self.x.is_dynamic() || self.y.is_dynamic() || self.z.is_dynamic()
    }

    fn try_parse(raw: &Value) -> Option<Self> {
        if let Some(map) = raw.as_object() {
            if let Some(post) = map.get("post").and_then(Self::try_parse) {
                return Some(post);
            }
            if let Some(pre) = map.get("pre").and_then(Self::try_parse) {
                return Some(pre);
            }
            return None;
        }
        let arr = raw.as_array()?;
        if arr.len() < 3 {
            return None;
        }
        Some(Self {
            x: MolangExpr::compile(&arr[0]),
            y: MolangExpr::compile(&arr[1]),
            z: MolangExpr::compile(&arr[2]),
        })
    }

    fn evaluate(&self, ctx: &BedrockMolangContext, this_value: DVec3) -> DVec3 {
        DVec3::new(
            self.x.evaluate(ctx, this_value.x),
            self.y.evaluate(ctx, this_value.y),
            self.z.evaluate(ctx, this_value.z),
        )
    }
}

/// 可独立求值的 Molang 标量表达式 AST。
#[derive(Debug, Clone)]
pub enum MolangExpr {
    Number(f64),
    Variable(String),
    Unary {
        op: char,
        expr: Box<MolangExpr>,
    },
    Binary {
        op: char,
        left: Box<MolangExpr>,
        right: Box<MolangExpr>,
    },
    Call {
        name: String,
        args: Vec<MolangExpr>,
    },
}

impl MolangExpr {
    pub fn parse_str(source: &str) -> Self {
        let trimmed = source.trim();
        if trimmed.is_empty() {
            return Self::Number(0.0);
        }
        MolangParser::new(trimmed).parse()
    }

    pub fn compile(val: &Value) -> Self {
        match val {
            Value::Number(n) => Self::Number(n.as_f64().unwrap_or(0.0)),
            Value::String(s) => Self::parse_str(s),
            _ => Self::Number(0.0),
        }
    }

    pub fn is_dynamic(&self) -> bool {
        match self {
            Self::Number(_) => false,
            Self::Variable(name) => name != "this" && name != "math.pi" && name != "pi",
            Self::Unary { expr, .. } => expr.is_dynamic(),
            Self::Binary { left, right, .. } => left.is_dynamic() || right.is_dynamic(),
            Self::Call { args, .. } => args.iter().any(|a| a.is_dynamic()),
        }
    }

    pub fn evaluate(&self, ctx: &BedrockMolangContext, this_value: f64) -> f64 {
        match self {
            Self::Number(v) => *v,
            Self::Variable(name) => {
                if name == "this" {
                    this_value
                } else {
                    ctx.resolve_variable(name)
                }
            }
            Self::Unary { op, expr } => {
                let v = expr.evaluate(ctx, this_value);
                if *op == '-' { -v } else { v }
            }
            Self::Binary { op, left, right } => {
                let a = left.evaluate(ctx, this_value);
                let b = right.evaluate(ctx, this_value);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => {
                        if b == 0.0 {
                            0.0
                        } else {
                            a / b
                        }
                    }
                    _ => 0.0,
                }
            }
            Self::Call { name, args } => {
                let vals: Vec<f64> = args.iter().map(|a| a.evaluate(ctx, this_value)).collect();
                let a0 = vals.first().copied().unwrap_or(0.0);
                match name.as_str() {
                    "math.sin" => (a0 * PI / 180.0).sin(),
                    "math.cos" => (a0 * PI / 180.0).cos(),
                    "math.abs" => a0.abs(),
                    "math.sqrt" => a0.max(0.0).sqrt(),
                    "math.floor" => a0.floor(),
                    "math.ceil" => a0.ceil(),
                    "math.round" => a0.round(),
                    "math.min" => {
                        if vals.len() < 2 {
                            a0
                        } else {
                            a0.min(vals[1])
                        }
                    }
                    "math.max" => {
                        if vals.len() < 2 {
                            a0
                        } else {
                            a0.max(vals[1])
                        }
                    }
                    "math.pow" => {
                        if vals.len() < 2 {
                            a0
                        } else {
                            a0.powf(vals[1])
                        }
                    }
                    "math.mod" => {
                        if vals.len() < 2 || vals[1] == 0.0 {
                            0.0
                        } else {
                            a0 % vals[1]
                        }
                    }
                    "math.clamp" => {
                        if vals.len() < 3 {
                            a0
                        } else {
                            a0.clamp(vals[1], vals[2])
                        }
                    }
                    "math.lerp" => {
                        if vals.len() < 3 {
                            a0
                        } else {
                            a0 + (vals[1] - a0) * vals[2]
                        }
                    }
                    _ => 0.0,
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum MolangToken {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Comma,
    LParen,
    RParen,
    Unknown,
    Eof,
}

struct MolangLexer<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> MolangLexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn next_token(&mut self) -> MolangToken {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() {
                self.pos += 1;
                continue;
            }
            if b.is_ascii_digit() || b == b'.' {
                let start = self.pos;
                let mut has_dot = false;
                while self.pos < self.bytes.len() {
                    let c = self.bytes[self.pos];
                    if c.is_ascii_digit() {
                        self.pos += 1;
                    } else if c == b'.' && !has_dot {
                        has_dot = true;
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let lex = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap_or("0");
                return MolangToken::Number(lex.parse::<f64>().unwrap_or(0.0));
            }
            if b.is_ascii_alphabetic() || b == b'_' {
                let start = self.pos;
                while self.pos < self.bytes.len() {
                    let c = self.bytes[self.pos];
                    if c.is_ascii_alphanumeric() || c == b'_' || c == b'.' {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let lex = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap_or("");
                return MolangToken::Ident(lex.to_string());
            }
            self.pos += 1;
            return match b {
                b'+' => MolangToken::Plus,
                b'-' => MolangToken::Minus,
                b'*' => MolangToken::Star,
                b'/' => MolangToken::Slash,
                b',' => MolangToken::Comma,
                b'(' => MolangToken::LParen,
                b')' => MolangToken::RParen,
                _ => MolangToken::Unknown,
            };
        }
        MolangToken::Eof
    }
}

struct MolangParser<'a> {
    lexer: MolangLexer<'a>,
    current: MolangToken,
}

impl<'a> MolangParser<'a> {
    fn new(src: &'a str) -> Self {
        let mut lexer = MolangLexer::new(src);
        let current = lexer.next_token();
        Self { lexer, current }
    }

    fn advance(&mut self) {
        self.current = self.lexer.next_token();
    }

    fn parse(&mut self) -> MolangExpr {
        self.parse_expression()
    }

    fn parse_expression(&mut self) -> MolangExpr {
        let mut expr = self.parse_term();
        while matches!(self.current, MolangToken::Plus | MolangToken::Minus) {
            let op = if self.current == MolangToken::Plus {
                '+'
            } else {
                '-'
            };
            self.advance();
            let right = self.parse_term();
            expr = MolangExpr::Binary {
                op,
                left: Box::new(expr),
                right: Box::new(right),
            };
        }
        expr
    }

    fn parse_term(&mut self) -> MolangExpr {
        let mut expr = self.parse_unary();
        while matches!(self.current, MolangToken::Star | MolangToken::Slash) {
            let op = if self.current == MolangToken::Star {
                '*'
            } else {
                '/'
            };
            self.advance();
            let right = self.parse_unary();
            expr = MolangExpr::Binary {
                op,
                left: Box::new(expr),
                right: Box::new(right),
            };
        }
        expr
    }

    fn parse_unary(&mut self) -> MolangExpr {
        if matches!(self.current, MolangToken::Plus | MolangToken::Minus) {
            let op = if self.current == MolangToken::Plus {
                '+'
            } else {
                '-'
            };
            self.advance();
            let expr = self.parse_unary();
            return MolangExpr::Unary {
                op,
                expr: Box::new(expr),
            };
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> MolangExpr {
        match self.current.clone() {
            MolangToken::Number(v) => {
                self.advance();
                MolangExpr::Number(v)
            }
            MolangToken::Ident(name) => {
                self.advance();
                if self.current == MolangToken::LParen {
                    self.advance();
                    let mut args = Vec::new();
                    if self.current != MolangToken::RParen {
                        loop {
                            args.push(self.parse_expression());
                            if self.current == MolangToken::Comma {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    if self.current == MolangToken::RParen {
                        self.advance();
                    }
                    MolangExpr::Call { name, args }
                } else {
                    MolangExpr::Variable(name)
                }
            }
            MolangToken::LParen => {
                self.advance();
                let expr = self.parse_expression();
                if self.current == MolangToken::RParen {
                    self.advance();
                }
                expr
            }
            _ => {
                self.advance();
                MolangExpr::Number(0.0)
            }
        }
    }
}

#[inline]
fn bone_rotation_to_bedrock(local_rotation: Option<DVec3>) -> DVec3 {
    match local_rotation {
        None => DVec3::ZERO,
        Some(r) => DVec3::new(-r.x, -r.y, r.z),
    }
}

#[inline]
fn bedrock_rotation_to_local(bedrock_rot: DVec3) -> DVec3 {
    DVec3::new(-bedrock_rot.x, -bedrock_rot.y, bedrock_rot.z)
}

#[inline]
fn bedrock_position_to_local(bedrock_pos: DVec3) -> DVec3 {
    DVec3::new(-bedrock_pos.x, bedrock_pos.y, bedrock_pos.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn assets_bedrock_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bedrock_models")
    }

    #[test]
    fn test_load_all_3_real_bedrock_models() {
        let dir = assets_bedrock_dir();
        let steve = BedrockGeometryModel::from_file(dir.join("armor_steve.json"), None).unwrap();
        assert_eq!(steve.identifier, "geometry.armor_steve");
        assert_eq!(steve.texture_width, 64);
        assert_eq!(steve.texture_height, 64);
        assert_eq!(steve.bones.len(), 10);
        let steve_mesh = build_bedrock_model_mesh(steve);
        // 6 visible body parts * 2 cubes * 6 faces * 2 tris = 144 triangles
        assert_eq!(steve_mesh.mesh.triangles.len(), 144);

        let alex = BedrockGeometryModel::from_file(dir.join("armor_alex.json"), None).unwrap();
        assert_eq!(alex.identifier, "geometry.armor_alex");
        let alex_mesh = build_bedrock_model_mesh(alex);
        assert_eq!(alex_mesh.mesh.triangles.len(), 144);

        let cube = BedrockGeometryModel::from_file(dir.join("cube.json"), None).unwrap();
        assert_eq!(cube.identifier, "geometry.misa_rin_cube");
        let cube_mesh = build_bedrock_model_mesh(cube);
        assert_eq!(cube_mesh.mesh.triangles.len(), 12);
    }

    #[test]
    fn test_load_42_animations_28_static_14_dynamic_and_sample_poses() {
        let dir = assets_bedrock_dir();
        let steve = BedrockGeometryModel::from_file(dir.join("armor_steve.json"), None).unwrap();
        let base_mesh = build_bedrock_model_mesh(steve);
        let lib =
            BedrockAnimationLibrary::from_file(dir.join("dfsteve_armor.animation.json")).unwrap();

        assert_eq!(lib.animations.len(), 42);
        let static_poses = lib.static_pose_names();
        let dynamic_anims = lib.dynamic_animation_names();
        assert_eq!(
            static_poses.len(),
            28,
            "expected 28 static poses, got {}: {:?}",
            static_poses.len(),
            static_poses
        );
        assert_eq!(
            dynamic_anims.len(),
            14,
            "expected 14 dynamic animations, got {}: {:?}",
            dynamic_anims.len(),
            dynamic_anims
        );

        // 对全部 42 个动画执行骨骼采样与网格重建验证
        for anim in lib.animations.values() {
            let pose0 = anim.sample_pose(&base_mesh.model, 0.0, Some(0.0), 0.0, 1.0);
            let mesh0 = build_bedrock_mesh_for_pose(&base_mesh.model, base_mesh.center, &pose0);
            assert_eq!(mesh0.triangles.len(), 144);

            if anim.is_dynamic() {
                let pose_mid = anim.sample_pose(
                    &base_mesh.model,
                    anim.length_seconds * 0.5,
                    Some(anim.length_seconds * 0.5),
                    15.0,
                    1.0,
                );
                let mesh_mid =
                    build_bedrock_mesh_for_pose(&base_mesh.model, base_mesh.center, &pose_mid);
                assert_eq!(mesh_mid.triangles.len(), 144);
            }
        }
    }

    #[test]
    fn test_molang_expression_evaluation() {
        let ctx = BedrockMolangContext {
            life_time_seconds: 1.5,
            anim_time_seconds: 0.5,
            target_x_rotation_degrees: 30.0,
            swim_amount: 0.75,
            custom_vars: HashMap::new(),
        };
        let expr = MolangExpr::parse_str("math.sin(query.anim_time * 180.0) * 10.0 + math.cos(0)");
        let val = expr.evaluate(&ctx, 0.0);
        // sin(90 deg) * 10 + cos(0 deg) = 11.0
        assert!((val - 11.0).abs() < 1e-6, "got {val}");
    }
}
