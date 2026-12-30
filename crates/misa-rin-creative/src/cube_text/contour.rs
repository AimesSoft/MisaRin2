use clipper2_rust::{
    ClipType, EndType, FillRule, JoinType, Path64, Paths64, Point64, PolyTree64,
    area as clipper_area, boolean_op_64, boolean_op_tree_64, inflate_paths_64, trim_collinear_64,
};

use super::font::FontJson;
use super::math::*;

const PLACEHOLDER_WIDTH_RATIO: f64 = 0.6;
const PLACEHOLDER_HEIGHT_RATIO: f64 = 0.8;
const CURVE_SEGMENTS: usize = 12;
const CLIPPER_SCALE: f64 = 1000.0;

pub(super) fn layout_text_shapes(
    font: &FontJson,
    text: &str,
    size: f64,
    spacing_width: f64,
    letter_spacing: f64,
    warnings: &mut Vec<String>,
    font_id: &str,
) -> Vec<Shape2D> {
    let mut shapes = Vec::new();
    let mut offset_x = 0.0;
    let spacing = size * 0.12;
    let scale = size / font.resolution.unwrap_or(1000.0).max(1.0);

    for ch in text.chars() {
        if ch == ' ' {
            offset_x += size * spacing_width + letter_spacing * spacing;
            continue;
        }

        let key = ch.to_string();
        let glyph = font.glyphs.get(&key);
        let mut glyph_shapes = match glyph.and_then(|g| g.o.as_deref()) {
            Some(outline) if !outline.trim().is_empty() => {
                shapes_from_glyph_outline(outline, scale, offset_x)
            }
            _ => Vec::new(),
        };

        let char_width = if glyph_shapes.is_empty() {
            warnings.push(format!(
                "字体 {} 不支持字符 \"{}\"，已使用方块占位符。",
                font.family_name.as_deref().unwrap_or(font_id),
                ch
            ));
            glyph_shapes = placeholder_shapes(offset_x, size);
            size * PLACEHOLDER_WIDTH_RATIO
        } else {
            glyph
                .and_then(|g| match (g.x_min, g.x_max) {
                    (Some(min), Some(max)) if max > min => Some((max - min) * scale),
                    _ => None,
                })
                .or_else(|| {
                    let bounds = shapes_bounds(&glyph_shapes);
                    let width = bounds.max.x - bounds.min.x;
                    (width > EPSILON).then_some(width)
                })
                .or_else(|| glyph.and_then(|g| g.ha).map(|ha| ha * scale))
                .unwrap_or(size)
        };

        shapes.append(&mut glyph_shapes);
        offset_x += char_width + letter_spacing * spacing;
    }
    shapes
}

fn shapes_from_glyph_outline(outline: &str, scale: f64, offset_x: f64) -> Vec<Shape2D> {
    let contours = parse_glyph_contours(outline, scale, offset_x);
    let normalized = contours_to_shapes_with_clipper(&contours);
    if normalized.is_empty() {
        contours_to_shapes(contours)
    } else {
        normalized
    }
}

fn contours_to_shapes_with_clipper(contours: &[Vec<P2>]) -> Vec<Shape2D> {
    let mut subject_paths: Paths64 = Vec::new();
    for contour in contours {
        let cleaned = clean_loop(contour);
        if cleaned.len() < 3 || polygon_area(&cleaned).abs() <= EPSILON {
            continue;
        }
        let path = trim_collinear_64(&loop_to_path64(&cleaned), false);
        if path.len() >= 3 && clipper_area(&path).abs() > 0.0 {
            subject_paths.push(path);
        }
    }
    if subject_paths.is_empty() {
        return Vec::new();
    }

    let mut tree = PolyTree64::new();
    boolean_op_tree_64(
        ClipType::Union,
        FillRule::NonZero,
        &subject_paths,
        &Paths64::new(),
        &mut tree,
    );
    let nonzero_shapes = polytree_to_shapes(&tree);
    if !nonzero_shapes.is_empty() {
        return nonzero_shapes;
    }

    // Fallback for fonts with mixed contour winding.
    boolean_op_tree_64(
        ClipType::Union,
        FillRule::EvenOdd,
        &subject_paths,
        &Paths64::new(),
        &mut tree,
    );
    polytree_to_shapes(&tree)
}

fn parse_glyph_contours(outline: &str, scale: f64, offset_x: f64) -> Vec<Vec<P2>> {
    let tokens: Vec<&str> = outline.split_whitespace().collect();
    let mut index = 0usize;
    let mut contours: Vec<Vec<P2>> = Vec::new();
    let mut current: Vec<P2> = Vec::new();
    let mut cursor = p2_zero();

    while index < tokens.len() {
        let command = tokens[index];
        index += 1;
        match command {
            "m" => {
                finish_contour(&mut current, &mut contours);
                let Some(x) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(y) = parse_number(&tokens, &mut index) else {
                    break;
                };
                cursor = P2 {
                    x: x * scale + offset_x,
                    y: y * scale,
                };
                current.push(cursor);
            }
            "l" => {
                let Some(x) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(y) = parse_number(&tokens, &mut index) else {
                    break;
                };
                cursor = P2 {
                    x: x * scale + offset_x,
                    y: y * scale,
                };
                current.push(cursor);
            }
            "q" => {
                let Some(cpx) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(cpy) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(x) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(y) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let control = P2 {
                    x: cpx * scale + offset_x,
                    y: cpy * scale,
                };
                let to = P2 {
                    x: x * scale + offset_x,
                    y: y * scale,
                };
                for step in 1..=CURVE_SEGMENTS {
                    let t = step as f64 / CURVE_SEGMENTS as f64;
                    current.push(quadratic_point(cursor, control, to, t));
                }
                cursor = to;
            }
            "b" => {
                let Some(cp1x) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(cp1y) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(cp2x) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(cp2y) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(x) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let Some(y) = parse_number(&tokens, &mut index) else {
                    break;
                };
                let c1 = P2 {
                    x: cp1x * scale + offset_x,
                    y: cp1y * scale,
                };
                let c2 = P2 {
                    x: cp2x * scale + offset_x,
                    y: cp2y * scale,
                };
                let to = P2 {
                    x: x * scale + offset_x,
                    y: y * scale,
                };
                for step in 1..=CURVE_SEGMENTS {
                    let t = step as f64 / CURVE_SEGMENTS as f64;
                    current.push(cubic_point(cursor, c1, c2, to, t));
                }
                cursor = to;
            }
            "z" => {
                finish_contour(&mut current, &mut contours);
            }
            _ => {}
        }
    }
    finish_contour(&mut current, &mut contours);
    contours
}

fn parse_number(tokens: &[&str], index: &mut usize) -> Option<f64> {
    let token = *tokens.get(*index)?;
    *index += 1;
    token.parse::<f64>().ok()
}

fn finish_contour(current: &mut Vec<P2>, contours: &mut Vec<Vec<P2>>) {
    let mut cleaned = clean_loop(current);
    if cleaned.len() >= 3 && polygon_area(&cleaned).abs() > EPSILON {
        contours.push(std::mem::take(&mut cleaned));
    }
    current.clear();
}

pub(super) fn clean_loop(points: &[P2]) -> Vec<P2> {
    let mut cleaned = Vec::new();
    for &point in points {
        if cleaned
            .last()
            .map(|last| distance2(*last, point) > EPSILON * EPSILON)
            .unwrap_or(true)
        {
            cleaned.push(point);
        }
    }
    if cleaned.len() > 1 && distance2(cleaned[0], *cleaned.last().unwrap()) <= EPSILON * EPSILON {
        cleaned.pop();
    }
    cleaned
}

fn contours_to_shapes(contours: Vec<Vec<P2>>) -> Vec<Shape2D> {
    if contours.is_empty() {
        return Vec::new();
    }
    let mut infos: Vec<ContourInfo> = contours
        .into_iter()
        .map(|points| ContourInfo {
            area_abs: polygon_area(&points).abs(),
            points,
            parent: None,
            depth: 0,
        })
        .collect();

    for i in 0..infos.len() {
        let probe = contour_probe_point(&infos[i].points);
        let mut parent = None;
        let mut parent_area = f64::MAX;
        for j in 0..infos.len() {
            if i == j || infos[j].area_abs <= infos[i].area_abs {
                continue;
            }
            if point_in_polygon(probe, &infos[j].points) && infos[j].area_abs < parent_area {
                parent = Some(j);
                parent_area = infos[j].area_abs;
            }
        }
        infos[i].parent = parent;
    }

    for i in 0..infos.len() {
        let mut depth = 0;
        let mut parent = infos[i].parent;
        while let Some(parent_index) = parent {
            depth += 1;
            parent = infos[parent_index].parent;
        }
        infos[i].depth = depth;
    }

    let mut shapes = Vec::new();
    for i in 0..infos.len() {
        if infos[i].depth % 2 != 0 {
            continue;
        }
        let mut outer = infos[i].points.clone();
        ensure_orientation(&mut outer, true);
        let mut holes = Vec::new();
        for j in 0..infos.len() {
            if infos[j].parent == Some(i) && infos[j].depth % 2 == 1 {
                let mut hole = infos[j].points.clone();
                ensure_orientation(&mut hole, false);
                holes.push(hole);
            }
        }
        shapes.push(Shape2D { outer, holes });
    }
    shapes
}

struct ContourInfo {
    points: Vec<P2>,
    area_abs: f64,
    parent: Option<usize>,
    depth: usize,
}

fn placeholder_shapes(offset_x: f64, size: f64) -> Vec<Shape2D> {
    let width = size * PLACEHOLDER_WIDTH_RATIO;
    let height = size * PLACEHOLDER_HEIGHT_RATIO;
    vec![Shape2D {
        outer: vec![
            P2 {
                x: offset_x,
                y: 0.0,
            },
            P2 {
                x: offset_x + width,
                y: 0.0,
            },
            P2 {
                x: offset_x + width,
                y: height,
            },
            P2 {
                x: offset_x,
                y: height,
            },
        ],
        holes: Vec::new(),
    }]
}

pub(super) fn create_outline_shapes(shapes: &[Shape2D], outline_width: f64) -> Vec<Shape2D> {
    if outline_width <= EPSILON {
        return Vec::new();
    }

    // Keep this path as close as possible to the reference renderer:
    // per-shape offset -> keep outers -> union -> keep outers.
    let delta = outline_width * CLIPPER_SCALE;
    let mut result = Vec::new();
    for shape in shapes {
        if let Some(paths) = shape_to_paths64(shape) {
            let inflated =
                inflate_paths_64(&paths, delta, JoinType::Miter, EndType::Polygon, 2.0, 0.0);
            if inflated.is_empty() {
                continue;
            }

            let orientation_sign = inflated
                .iter()
                .map(clipper_area)
                .max_by(|a, b| a.abs().total_cmp(&b.abs()))
                .map(|area| if area >= 0.0 { 1.0 } else { -1.0 })
                .unwrap_or(1.0);

            let mut offset_outers = Paths64::new();
            let mut all_cleaned = Paths64::new();
            for path in inflated {
                let trimmed = trim_collinear_64(&path, false);
                if trimmed.len() < 3 {
                    continue;
                }
                let area = clipper_area(&trimmed);
                if area.abs() <= 0.0 {
                    continue;
                }
                if area * orientation_sign > 0.0 {
                    offset_outers.push(trimmed.clone());
                }
                all_cleaned.push(trimmed);
            }

            let subjects = if offset_outers.is_empty() {
                &all_cleaned
            } else {
                &offset_outers
            };
            if subjects.is_empty() {
                continue;
            }

            let union_paths = boolean_op_64(
                ClipType::Union,
                FillRule::NonZero,
                subjects,
                &Paths64::new(),
            );
            for union_path in union_paths {
                let mut outer = clean_loop(&path64_to_shape_loop(&union_path));
                if outer.len() < 3 || polygon_area(&outer).abs() <= EPSILON {
                    continue;
                }
                let area = polygon_area(&outer);
                if area * orientation_sign <= 0.0 {
                    continue;
                }
                ensure_orientation(&mut outer, true);
                result.push(Shape2D {
                    outer,
                    holes: Vec::new(),
                });
            }
        }
    }
    result
}

fn polytree_to_shapes(tree: &PolyTree64) -> Vec<Shape2D> {
    let mut result = Vec::new();
    for &outer_idx in tree.root().children() {
        collect_polytree_shapes(tree, outer_idx, &mut result);
    }
    result
}

fn collect_polytree_shapes(tree: &PolyTree64, outer_idx: usize, out: &mut Vec<Shape2D>) {
    let outer_node = &tree.nodes[outer_idx];
    let mut outer = clean_loop(&path64_to_shape_loop(outer_node.polygon()));
    if outer.len() < 3 || polygon_area(&outer).abs() <= EPSILON {
        return;
    }
    ensure_orientation(&mut outer, true);

    let mut holes = Vec::new();
    for &hole_idx in outer_node.children() {
        let hole_node = &tree.nodes[hole_idx];
        let mut hole = clean_loop(&path64_to_shape_loop(hole_node.polygon()));
        if hole.len() >= 3 && polygon_area(&hole).abs() > EPSILON {
            ensure_orientation(&mut hole, false);
            holes.push(hole);
        }
    }

    out.push(Shape2D { outer, holes });

    for &hole_idx in outer_node.children() {
        for &nested_outer_idx in tree.nodes[hole_idx].children() {
            collect_polytree_shapes(tree, nested_outer_idx, out);
        }
    }
}

fn shape_to_paths64(shape: &Shape2D) -> Option<Paths64> {
    if shape.outer.len() < 3 && shape.holes.is_empty() {
        return None;
    }

    let mut result: Paths64 = Vec::new();

    let mut outer = clean_loop(&shape.outer);
    if outer.len() < 3 {
        return Some(result);
    }
    ensure_orientation(&mut outer, true);
    if polygon_area(&outer).abs() > EPSILON {
        result.push(loop_to_path64(&outer));
    }

    for hole in &shape.holes {
        let mut hole_loop = clean_loop(hole);
        if hole_loop.len() < 3 {
            continue;
        }
        ensure_orientation(&mut hole_loop, false);
        if polygon_area(&hole_loop).abs() <= EPSILON {
            continue;
        }
        result.push(loop_to_path64(&hole_loop));
    }

    Some(result)
}

fn path64_to_shape_loop(path: &Path64) -> Vec<P2> {
    path.iter()
        .map(|p| P2 {
            x: p.x as f64 / CLIPPER_SCALE,
            y: p.y as f64 / CLIPPER_SCALE,
        })
        .collect()
}

fn loop_to_path64(points: &[P2]) -> Path64 {
    points
        .iter()
        .map(|p| Point64 {
            x: (p.x * CLIPPER_SCALE).round() as i64,
            y: (p.y * CLIPPER_SCALE).round() as i64,
        })
        .collect()
}

