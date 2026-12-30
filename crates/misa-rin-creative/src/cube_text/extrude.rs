use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{HashMap, VecDeque};

use super::contour::{clean_loop, create_outline_shapes, layout_text_shapes};
use super::font::FontJson;
use super::math::*;
use super::{
    CubeTextFontAsset, CubeTextMaterials, CubeTextObject, CubeTextOptions, CubeTextScene,
    CubeTextSceneMaterial,
};

struct MeshBuilder {
    positions: Vec<f32>,
    normals: Vec<f32>,
    uvs: Vec<f32>,
    indices: Vec<u32>,
    material_indices: Vec<i32>,
}

impl MeshBuilder {
    fn new() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
            material_indices: Vec::new(),
        }
    }
}


pub(super) fn build_scene(
    fonts: Vec<CubeTextFontAsset>,
    global_font_id: String,
    texts: Vec<CubeTextObject>,
) -> Result<CubeTextScene, String> {
    if fonts.is_empty() {
        return Err("缺少字体数据".to_string());
    }

    let mut parsed_fonts: HashMap<String, FontJson> = HashMap::new();
    for font in fonts {
        if font.id.trim().is_empty() || font.json.trim().is_empty() {
            continue;
        }
        let parsed = serde_json::from_str::<FontJson>(&font.json)
            .map_err(|error| format!("字体 {} 解析失败: {error}", font.id))?;
        parsed_fonts.insert(font.id, parsed);
    }
    if parsed_fonts.is_empty() {
        return Err("没有可用的字体 JSON".to_string());
    }

    let mut mesh = MeshBuilder::new();
    let mut materials = Vec::new();
    let mut warnings = Vec::new();

    for (index, text) in texts.iter().enumerate() {
        if text.content.is_empty() {
            continue;
        }
        let font_id = if text.font_id.trim().is_empty() {
            global_font_id.as_str()
        } else {
            text.font_id.as_str()
        };
        let font = parsed_fonts
            .get(font_id)
            .or_else(|| parsed_fonts.get(global_font_id.as_str()))
            .or_else(|| parsed_fonts.values().next())
            .ok_or_else(|| "没有可用字体".to_string())?;

        let material_base = materials.len() as i32;
        append_text_materials(index, &text.opts.materials, &mut materials);
        build_text_mesh(
            font,
            text,
            material_base,
            &mut materials,
            &mut mesh,
            &mut warnings,
            font_id,
        );
    }

    let bounds = compute_bounds3(&mesh.positions);
    Ok(CubeTextScene {
        positions: mesh.positions,
        normals: mesh.normals,
        uvs: mesh.uvs,
        indices: mesh.indices,
        material_indices: mesh.material_indices,
        materials,
        bounds_min: vec![
            bounds.min.x as f32,
            bounds.min.y as f32,
            bounds.min.z as f32,
        ],
        bounds_max: vec![
            bounds.max.x as f32,
            bounds.max.y as f32,
            bounds.max.z as f32,
        ],
        warnings,
    })
}


fn append_text_materials(
    text_index: usize,
    source: &CubeTextMaterials,
    materials: &mut Vec<CubeTextSceneMaterial>,
) {
    let items = [
        ("right", &source.right),
        ("left", &source.left),
        ("up", &source.up),
        ("down", &source.down),
        ("front", &source.front),
        ("back", &source.back),
        ("outline", &source.outline),
    ];
    for (slot, option) in items {
        materials.push(CubeTextSceneMaterial {
            name: format!("text{}_{}", text_index + 1, slot),
            slot: slot.to_string(),
            option: option.clone(),
        });
    }
}

fn build_text_mesh(
    font: &FontJson,
    text: &CubeTextObject,
    material_base: i32,
    materials: &mut [CubeTextSceneMaterial],
    mesh: &mut MeshBuilder,
    warnings: &mut Vec<String>,
    font_id: &str,
) {
    let size = text.opts.size.max(0.1) as f64;
    let depth = text.opts.depth.max(0.01) as f64;
    let spacing_width = text.opts.spacing_width as f64;
    let letter_spacing = text.opts.letter_spacing as f64;
    let outline_ratio = text.opts.outline_width.max(0.0) as f64;

    let shapes = layout_text_shapes(
        font,
        &text.content,
        size,
        spacing_width,
        letter_spacing,
        warnings,
        font_id,
    );
    if shapes.is_empty() {
        return;
    }

    let main_bounds = shapes_bounds(&shapes);
    apply_cube_material_repeat_scales(material_base, materials, main_bounds, depth);
    let main_center = bounds_center(main_bounds);
    let transform = TextTransform::from_options(&text.opts);
    extrude_shapes(
        &shapes,
        depth,
        main_center,
        &transform,
        material_base,
        false,
        mesh,
    );

    if outline_ratio > 0.0 {
        let height = (main_bounds.max.y - main_bounds.min.y).abs().max(size);
        let outline_width = outline_ratio * (height / 10.0);
        let outline_shapes = create_outline_shapes(&shapes, outline_width);
        if !outline_shapes.is_empty() {
            let outline_bounds = shapes_bounds(&outline_shapes);
            let outline_center = bounds_center(outline_bounds);
            extrude_shapes(
                &outline_shapes,
                depth + outline_width * 2.0,
                outline_center,
                &transform,
                material_base,
                true,
                mesh,
            );
        }
    }
}


fn extrude_shapes(
    shapes: &[Shape2D],
    depth: f64,
    center: P2,
    transform: &TextTransform,
    material_base: i32,
    outline: bool,
    mesh: &mut MeshBuilder,
) {
    let bounds = shapes_bounds(shapes);
    let z_front = depth / 2.0;
    let z_back = -depth / 2.0;
    for shape in shapes {
        let triangles = triangulate_shape(shape);
        for tri in triangles {
            let p0 = local_p3(tri[0], center, z_front);
            let p1 = local_p3(tri[1], center, z_front);
            let p2 = local_p3(tri[2], center, z_front);
            add_triangle(
                mesh,
                [p0, p1, p2],
                material_base + if outline { 6 } else { 4 },
                transform,
                bounds,
                depth,
            );
            let b0 = local_p3(tri[2], center, z_back);
            let b1 = local_p3(tri[1], center, z_back);
            let b2 = local_p3(tri[0], center, z_back);
            add_triangle(
                mesh,
                [b0, b1, b2],
                material_base + if outline { 6 } else { 5 },
                transform,
                bounds,
                depth,
            );
        }

        add_side_loop(
            &shape.outer,
            center,
            z_front,
            z_back,
            true,
            transform,
            material_base,
            outline,
            bounds,
            depth,
            mesh,
        );
        for hole in &shape.holes {
            add_side_loop(
                hole,
                center,
                z_front,
                z_back,
                false,
                transform,
                material_base,
                outline,
                bounds,
                depth,
                mesh,
            );
        }
    }
}

fn triangulate_shape(shape: &Shape2D) -> Vec<[P2; 3]> {
    let mut vertices = Vec::<Point2<f64>>::new();
    let mut edges = Vec::<[usize; 2]>::new();
    append_loop_for_triangulation(&shape.outer, &mut vertices, &mut edges);
    for hole in &shape.holes {
        append_loop_for_triangulation(hole, &mut vertices, &mut edges);
    }
    if vertices.len() < 3 {
        return Vec::new();
    }

    let triangulation = match ConstrainedDelaunayTriangulation::<Point2<f64>>::try_bulk_load_cdt(
        vertices,
        edges,
        |_| {},
    ) {
        Ok(value) => value,
        Err(_) => return triangulate_simple_polygon(&shape.outer),
    };

    let inside_faces = classify_cdt_inside_faces(&triangulation);
    let mut result = Vec::new();
    for face in triangulation.inner_faces() {
        if !inside_faces
            .get(face.fix().index())
            .copied()
            .unwrap_or(false)
        {
            continue;
        }
        let verts = face.vertices();
        let tri = [
            p2_from_point(verts[0].position()),
            p2_from_point(verts[1].position()),
            p2_from_point(verts[2].position()),
        ];
        if polygon_area(&tri) < 0.0 {
            result.push([tri[0], tri[2], tri[1]]);
        } else {
            result.push(tri);
        }
    }
    result
}

fn classify_cdt_inside_faces(
    triangulation: &ConstrainedDelaunayTriangulation<Point2<f64>>,
) -> Vec<bool> {
    let mut parity_by_face: Vec<Option<u8>> = vec![None; triangulation.num_all_faces()];
    let mut queue: VecDeque<_> = VecDeque::new();

    // Seed from convex hull. Crossing a constraint edge toggles in/out parity.
    for edge in triangulation.undirected_edges() {
        if !edge.is_part_of_convex_hull() {
            continue;
        }
        let directed = edge.as_directed();
        let left = directed.face();
        let right = directed.rev().face();
        let inner = match (left.as_inner(), right.as_inner()) {
            (Some(face), None) => Some(face),
            (None, Some(face)) => Some(face),
            _ => None,
        };
        let Some(inner_face) = inner else {
            continue;
        };
        let fixed_inner = inner_face.fix();
        let idx = fixed_inner.index();
        let seed = if edge.is_constraint_edge() { 1 } else { 0 };
        if parity_by_face[idx].is_none() {
            parity_by_face[idx] = Some(seed);
            queue.push_back(fixed_inner);
        }
    }

    while let Some(face_handle) = queue.pop_front() {
        let face_idx = face_handle.index();
        let Some(face_parity) = parity_by_face[face_idx] else {
            continue;
        };
        let inner_face = triangulation.face(face_handle);
        for edge in inner_face.adjacent_edges() {
            let neighbor = edge.rev().face();
            let Some(neighbor_inner) = neighbor.as_inner() else {
                continue;
            };
            let fixed_neighbor = neighbor_inner.fix();
            let neighbor_idx = fixed_neighbor.index();
            let next_parity = if edge.as_undirected().is_constraint_edge() {
                face_parity ^ 1
            } else {
                face_parity
            };
            match parity_by_face[neighbor_idx] {
                None => {
                    parity_by_face[neighbor_idx] = Some(next_parity);
                    queue.push_back(fixed_neighbor);
                }
                Some(existing) if existing == next_parity => {}
                Some(_) => {}
            }
        }
    }

    parity_by_face
        .into_iter()
        .map(|value| matches!(value, Some(1)))
        .collect()
}

fn append_loop_for_triangulation(
    points: &[P2],
    vertices: &mut Vec<Point2<f64>>,
    edges: &mut Vec<[usize; 2]>,
) {
    let start = vertices.len();
    for point in points {
        vertices.push(Point2::new(point.x, point.y));
    }
    let len = points.len();
    if len >= 2 {
        for i in 0..len {
            edges.push([start + i, start + ((i + 1) % len)]);
        }
    }
}

fn triangulate_simple_polygon(points: &[P2]) -> Vec<[P2; 3]> {
    let mut polygon = clean_loop(points);
    ensure_orientation(&mut polygon, true);
    let mut indices: Vec<usize> = (0..polygon.len()).collect();
    let mut result = Vec::new();
    let mut guard = 0usize;
    while indices.len() > 3 && guard < polygon.len() * polygon.len() {
        guard += 1;
        let mut clipped = false;
        for i in 0..indices.len() {
            let prev = indices[(i + indices.len() - 1) % indices.len()];
            let curr = indices[i];
            let next = indices[(i + 1) % indices.len()];
            let a = polygon[prev];
            let b = polygon[curr];
            let c = polygon[next];
            if cross(a, b, c) <= EPSILON {
                continue;
            }
            let mut contains = false;
            for &candidate in &indices {
                if candidate == prev || candidate == curr || candidate == next {
                    continue;
                }
                if point_in_triangle(polygon[candidate], a, b, c) {
                    contains = true;
                    break;
                }
            }
            if contains {
                continue;
            }
            result.push([a, b, c]);
            indices.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            break;
        }
    }
    if indices.len() == 3 {
        result.push([
            polygon[indices[0]],
            polygon[indices[1]],
            polygon[indices[2]],
        ]);
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn add_side_loop(
    loop_points: &[P2],
    center: P2,
    z_front: f64,
    z_back: f64,
    outer: bool,
    transform: &TextTransform,
    material_base: i32,
    outline: bool,
    bounds: Bounds2D,
    depth: f64,
    mesh: &mut MeshBuilder,
) {
    if loop_points.len() < 2 {
        return;
    }
    let ccw = polygon_area(loop_points) > 0.0;
    for i in 0..loop_points.len() {
        let a2 = loop_points[i];
        let b2 = loop_points[(i + 1) % loop_points.len()];
        if distance2(a2, b2) <= EPSILON * EPSILON {
            continue;
        }
        let edge = normalize(P2 {
            x: b2.x - a2.x,
            y: b2.y - a2.y,
        });
        let mut normal2 = outward_normal(edge, ccw);
        if !outer {
            normal2.x = -normal2.x;
            normal2.y = -normal2.y;
        }
        let material = if outline {
            material_base + 6
        } else {
            material_base + side_material_slot(normal2)
        };
        let af = local_p3(a2, center, z_front);
        let bf = local_p3(b2, center, z_front);
        let ab = local_p3(a2, center, z_back);
        let bb = local_p3(b2, center, z_back);
        if outer {
            add_triangle(mesh, [af, ab, bb], material, transform, bounds, depth);
            add_triangle(mesh, [af, bb, bf], material, transform, bounds, depth);
        } else {
            add_triangle(mesh, [af, bf, bb], material, transform, bounds, depth);
            add_triangle(mesh, [af, bb, ab], material, transform, bounds, depth);
        }
    }
}

/// Matches reference `createCubeMaterial` in `EaseCation/cube-3d-text`:
/// multiplies each text object's per-face texture repeat by the object's bounding-box
/// aspect ratio (`front`/`back`: `[W/H, 1]`; `up`/`down`/`left`/`right`: `[H/D, 1]`)
/// so pixel-art patterns stay 1:1 square regardless of text length or depth.
fn apply_cube_material_repeat_scales(
    material_base: i32,
    materials: &mut [CubeTextSceneMaterial],
    bounds: Bounds2D,
    depth: f64,
) {
    let base = material_base.max(0) as usize;
    if base + 6 > materials.len() {
        return;
    }
    let total_width = (bounds.max.x - bounds.min.x).abs().max(EPSILON);
    let total_height = (bounds.max.y - bounds.min.y).abs().max(EPSILON);
    let total_depth = depth.abs().max(EPSILON);

    let repeat_front_x = (total_width / total_height) as f32;
    let repeat_side_x = (total_height / total_depth) as f32;

    // Material order matches `append_text_materials`:
    // 0: right, 1: left, 2: up, 3: down, 4: front, 5: back, 6: outline
    let face_scale_x = [
        repeat_side_x,
        repeat_side_x,
        repeat_side_x,
        repeat_side_x,
        repeat_front_x,
        repeat_front_x,
    ];
    for (offset, &scale_x) in face_scale_x.iter().enumerate() {
        let opt = &mut materials[base + offset].option;
        if opt.mode.eq_ignore_ascii_case("image") || opt.mode.eq_ignore_ascii_case("texture") {
            let base_rx = if opt.repeat_x.is_finite() && opt.repeat_x.abs() > 1e-6 {
                opt.repeat_x
            } else if opt.repeat.is_finite() && opt.repeat.abs() > 1e-6 {
                opt.repeat
            } else {
                1.0
            };
            let base_ry = if opt.repeat_y.is_finite() && opt.repeat_y.abs() > 1e-6 {
                opt.repeat_y
            } else if opt.repeat.is_finite() && opt.repeat.abs() > 1e-6 {
                opt.repeat
            } else {
                1.0
            };
            opt.repeat_x = base_rx * scale_x;
            opt.repeat_y = base_ry;
        }
    }
}

fn side_material_slot(normal: P2) -> i32 {
    if normal.x.abs() > 0.8 {
        if normal.x >= 0.0 { 0 } else { 1 }
    } else if normal.y >= 0.0 {
        2
    } else {
        3
    }
}

fn add_triangle(
    mesh: &mut MeshBuilder,
    points: [P3; 3],
    material_index: i32,
    transform: &TextTransform,
    bounds: Bounds2D,
    depth: f64,
) {
    let normal = normalize3(cross3(
        sub3(points[1], points[0]),
        sub3(points[2], points[0]),
    ));
    let base = (mesh.positions.len() / 3) as u32;
    for point in points {
        let transformed = transform.apply(point);
        let transformed_normal = transform.apply_normal(normal);
        let uv = uv_for_point(point, normal, bounds, depth);
        mesh.positions.extend_from_slice(&[
            transformed.x as f32,
            transformed.y as f32,
            transformed.z as f32,
        ]);
        mesh.normals.extend_from_slice(&[
            transformed_normal.x as f32,
            transformed_normal.y as f32,
            transformed_normal.z as f32,
        ]);
        mesh.uvs.extend_from_slice(&[uv.x as f32, uv.y as f32]);
    }
    mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
    mesh.material_indices.push(material_index);
}

fn uv_for_point(point: P3, normal: P3, bounds: Bounds2D, depth: f64) -> P2 {
    let width = (bounds.max.x - bounds.min.x).abs().max(EPSILON);
    let height = (bounds.max.y - bounds.min.y).abs().max(EPSILON);
    if normal.z.abs() >= normal.x.abs() && normal.z.abs() >= normal.y.abs() {
        P2 {
            x: ((point.x + (bounds.max.x + bounds.min.x) / 2.0) - bounds.min.x) / width,
            y: ((point.y + (bounds.max.y + bounds.min.y) / 2.0) - bounds.min.y) / height,
        }
    } else if normal.y.abs() >= normal.x.abs() {
        P2 {
            x: ((point.x + (bounds.max.x + bounds.min.x) / 2.0) - bounds.min.x) / width,
            y: (point.z + depth / 2.0) / depth.max(EPSILON),
        }
    } else {
        P2 {
            x: ((point.y + (bounds.max.y + bounds.min.y) / 2.0) - bounds.min.y) / height,
            y: (point.z + depth / 2.0) / depth.max(EPSILON),
        }
    }
}

fn local_p3(point: P2, center: P2, z: f64) -> P3 {
    P3 {
        x: point.x - center.x,
        y: point.y - center.y,
        z,
    }
}

#[derive(Clone, Copy, Debug)]
struct TextTransform {
    position: P3,
    sx: f64,
    cx: f64,
    sy: f64,
    cy: f64,
    sz: f64,
    cz: f64,
}

impl TextTransform {
    fn from_options(opts: &CubeTextOptions) -> Self {
        let rx = (opts.rot_y as f64).to_radians();
        let ry = (opts.rot_x as f64).to_radians();
        let rz = (opts.rot_z as f64).to_radians();
        Self {
            position: P3 {
                x: opts.x as f64,
                y: opts.y as f64,
                z: opts.z as f64,
            },
            sx: rx.sin(),
            cx: rx.cos(),
            sy: ry.sin(),
            cy: ry.cos(),
            sz: rz.sin(),
            cz: rz.cos(),
        }
    }

    fn apply(&self, point: P3) -> P3 {
        let rotated = self.rotate(point);
        P3 {
            x: rotated.x + self.position.x,
            y: rotated.y + self.position.y,
            z: rotated.z + self.position.z,
        }
    }

    fn apply_normal(&self, normal: P3) -> P3 {
        normalize3(self.rotate(normal))
    }

    fn rotate(&self, point: P3) -> P3 {
        let x1 = point.x;
        let y1 = point.y * self.cx - point.z * self.sx;
        let z1 = point.y * self.sx + point.z * self.cx;

        let x2 = x1 * self.cy + z1 * self.sy;
        let y2 = y1;
        let z2 = -x1 * self.sy + z1 * self.cy;

        P3 {
            x: x2 * self.cz - y2 * self.sz,
            y: x2 * self.sz + y2 * self.cz,
            z: z2,
        }
    }
}

