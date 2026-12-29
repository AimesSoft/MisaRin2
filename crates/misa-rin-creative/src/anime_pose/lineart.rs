//! 线稿先按三角形的屏幕包围盒分块。每个块读入滤镜所需的邻域，
//! 只写回自身的像素，轮廓在块边界和画布边界都沿用全图坐标。
use super::{AnimePoseAsset, AnimePoseRenderParams, PrimDrawData, TransformedVert};
use crate::scene3d_shadow::Scene3dShadowMap;
use crate::stylized_shading::{InkMask, LineBand, LineFilter, StylizedLineSample};
use glam::{Mat3, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

const TILE_W: usize = 128;
const TILE_H: usize = 32;

struct Triangle {
    primitive: usize,
    indices: [u32; 3],
    x: [f32; 3],
    y: [f32; 3],
    inv_area: f32,
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Triangle {
    #[inline]
    fn vertices<'a>(&self, prims: &'a [PrimDrawData]) -> [&'a TransformedVert; 3] {
        let verts = &prims[self.primitive].verts;
        self.indices.map(|i| &verts[i as usize])
    }

    // 用相同的整图坐标算重心，避免分块接缝与再次打光出现浮点差异。
    #[inline]
    fn weights(&self, px: usize, py: usize) -> [f32; 3] {
        let [sx0, sx1, sx2] = self.x;
        let [sy0, sy1, sy2] = self.y;
        let fx = px as f32 + 0.5;
        let fy = py as f32 + 0.5;
        let w0 = ((sx1 - fx) * (sy2 - fy) - (sx2 - fx) * (sy1 - fy)) * self.inv_area;
        let w1 = ((sx2 - fx) * (sy0 - fy) - (sx0 - fx) * (sy2 - fy)) * self.inv_area;
        [w0, w1, 1. - w0 - w1]
    }
}

#[inline]
fn perspective([v0, v1, v2]: [&TransformedVert; 3], [w0, w1, w2]: [f32; 3]) -> [f32; 3] {
    let pw0 = w0 * v0.inv_w;
    let pw1 = w1 * v1.inv_w;
    let pw2 = w2 * v2.inv_w;
    let inv_pw = 1. / (pw0 + pw1 + pw2).max(1e-8);
    [pw0 * inv_pw, pw1 * inv_pw, pw2 * inv_pw]
}

#[inline]
fn normal_at([v0, v1, v2]: [&TransformedVert; 3], [b0, b1, b2]: [f32; 3]) -> Vec3 {
    (v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2).normalize_or_zero()
}

struct Lighting<'a> {
    light: Vec3,
    shadow: Option<&'a Scene3dShadowMap>,
    filter: &'a LineFilter,
}

impl Lighting<'_> {
    #[inline]
    fn shade(
        &self,
        [v0, v1, v2]: [&TransformedVert; 3],
        [b0, b1, b2]: [f32; 3],
        normal: Vec3,
    ) -> [f32; 3] {
        let pos = v0.world_pos * b0 + v1.world_pos * b1 + v2.world_pos * b2;
        let vis = self.shadow.map_or(1., |sm| {
            sm.sample_visibility_pcf_bilinear(pos, normal, self.light, 1.25)
        });
        self.filter.surface_shade(normal.dot(self.light), vis)
    }
}

struct Tiles {
    columns: usize,
    bins: Vec<Vec<u32>>,
    triangles: Vec<Triangle>,
}

impl Tiles {
    fn build(
        asset: &AnimePoseAsset,
        prims: &[PrimDrawData],
        width: usize,
        height: usize,
        border: usize,
    ) -> Self {
        let columns = width.div_ceil(TILE_W);
        let mut bins = vec![Vec::new(); columns * height.div_ceil(TILE_H)];
        let mut triangles = Vec::new();
        for (primitive, prim) in prims.iter().enumerate() {
            for &indices in asset.primitives[primitive].indices.as_chunks::<3>().0 {
                let [a, b, c] = indices.map(|i| &prim.verts[i as usize]);
                if a.view_pos.z >= -0.02 || b.view_pos.z >= -0.02 || c.view_pos.z >= -0.02 {
                    continue;
                }
                let x = [a, b, c].map(|v| (v.ndc_xy.x * 0.5 + 0.5) * width as f32);
                let y = [a, b, c].map(|v| (0.5 - v.ndc_xy.y * 0.5) * height as f32);
                let area = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0]);
                if area >= -1e-4 {
                    continue;
                }
                let left = x[0].min(x[1]).min(x[2]).floor() as usize;
                let top = y[0].min(y[1]).min(y[2]).floor() as usize;
                let right = (x[0].max(x[1]).max(x[2]).ceil() as i32).min(width as i32 - 1);
                let bottom = (y[0].max(y[1]).max(y[2]).ceil() as i32).min(height as i32 - 1);
                if right < 0 || bottom < 0 || left > right as usize || top > bottom as usize {
                    continue;
                }
                let (right, bottom) = (right as usize, bottom as usize);
                let id = triangles.len() as u32;
                triangles.push(Triangle {
                    primitive,
                    indices,
                    x,
                    y,
                    inv_area: 1. / area,
                    left,
                    top,
                    right,
                    bottom,
                });
                let x0 = left.saturating_sub(border) / TILE_W;
                let x1 = (right + border).min(width - 1) / TILE_W;
                let y0 = top.saturating_sub(border) / TILE_H;
                let y1 = (bottom + border).min(height - 1) / TILE_H;
                for row in y0..=y1 {
                    for bin in &mut bins[row * columns + x0..=row * columns + x1] {
                        bin.push(id);
                    }
                }
            }
        }
        Self {
            columns,
            bins,
            triangles,
        }
    }
}

#[derive(Default)]
struct Scratch {
    samples: Vec<StylizedLineSample>,
    depths: Vec<f32>,
    mask: InkMask,
}

// 仅在同一机位连续调光时保留。每个采样点只记下可见三角形和墨量，
// 不保留深度、法线、阴影图或整幅超采样颜色。空块不占用采样存储。
#[derive(Clone, Copy)]
struct Hit {
    triangle: u32,
    ink: f32,
}

struct InkTile {
    left: usize,
    width: usize,
    hits: Vec<Hit>,
}

pub(super) struct Relight {
    prims: Vec<PrimDrawData>,
    triangles: Vec<Triangle>,
    bands: Vec<Vec<InkTile>>,
    filter: LineFilter,
    scale: usize,
    row_len: usize,
}

impl Relight {
    pub(super) fn draw(&self, asset: &AnimePoseAsset, light: Vec3, out: &mut [u8]) {
        let shadow = super::build_pose_shadow_map(asset, &self.prims, light);
        let lighting = Lighting {
            light,
            shadow: shadow.as_ref(),
            filter: &self.filter,
        };
        let draw = |(row, dst): (usize, &mut [u8])| {
            // dst 保留上一帧未叠加参考图和骨骼的底图，无需重写空块。
            for tile in &self.bands[row] {
                for (y, line) in dst.chunks_exact_mut(self.row_len).enumerate() {
                    let start = tile.left / self.scale * 4;
                    let run = &mut line[start..start + tile.width / self.scale * 4];
                    LineFilter::resolve_run(0, y * self.scale, self.scale, run, |x, y| {
                        let hit = tile.hits[y * tile.width + x];
                        let covered = hit.triangle != u32::MAX;
                        let shade = if covered && hit.ink < 1.0 {
                            let tri = &self.triangles[hit.triangle as usize];
                            let verts = tri.vertices(&self.prims);
                            let b =
                                perspective(verts, tri.weights(tile.left + x, row * TILE_H + y));
                            lighting.shade(verts, b, normal_at(verts, b))
                        } else {
                            [0.; 3]
                        };
                        self.filter.color(covered, shade, hit.ink)
                    });
                }
            }
        };
        let len = TILE_H / self.scale * self.row_len;
        #[cfg(not(target_family = "wasm"))]
        out.par_chunks_mut(len).enumerate().for_each(draw);
        #[cfg(target_family = "wasm")]
        out.chunks_mut(len).enumerate().for_each(draw);
    }
}

struct Frame<'a> {
    prims: &'a [PrimDrawData],
    rotation: Mat3,
    lighting: Lighting<'a>,
    params: &'a AnimePoseRenderParams,
    width: usize,
    height: usize,
    scale: usize,
    tiles: Tiles,
}

impl Frame<'_> {
    fn band(
        &self,
        scratch: &mut Scratch,
        row: usize,
        out: &mut [u8],
        mut capture: Option<&mut Vec<InkTile>>,
    ) {
        let filter = self.lighting.filter;
        let row_len = self.width / self.scale * 4;
        let top = row * TILE_H;
        let bottom = (top + TILE_H).min(self.height);
        let margin = filter.border;
        let y0 = top.saturating_sub(margin);
        let y1 = (bottom + margin).min(self.height);
        if !self.params.transparent_bg {
            out.as_chunks_mut::<4>().0.fill(filter.background());
        }
        for col in 0..self.tiles.columns {
            let bin = &self.tiles.bins[row * self.tiles.columns + col];
            if bin.is_empty() {
                continue;
            }
            let left = col * TILE_W;
            let right = (left + TILE_W).min(self.width);
            let x0 = left.saturating_sub(margin);
            let x1 = (right + margin).min(self.width);
            let stride = x1 - x0;
            let count = stride * (y1 - y0);
            scratch.samples.clear();
            scratch.samples.resize(count, StylizedLineSample::default());
            scratch.depths.clear();
            scratch.depths.resize(count, f32::INFINITY);
            let mut covered = false;
            let mut hits = if capture.is_some() {
                vec![
                    Hit {
                        triangle: u32::MAX,
                        ink: 0.
                    };
                    (right - left) * (bottom - top)
                ]
            } else {
                Vec::new()
            };
            for &id in bin {
                let tri = &self.tiles.triangles[id as usize];
                let verts = tri.vertices(self.prims);
                let [v0, v1, v2] = verts;
                for py in tri.top.max(y0)..=tri.bottom.min(y1 - 1) {
                    let start = (py - y0) * stride;
                    for px in tri.left.max(x0)..=tri.right.min(x1 - 1) {
                        let [w0, w1, w2] = tri.weights(px, py);
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }
                        let z = w0 * v0.depth + w1 * v1.depth + w2 * v2.depth;
                        let i = start + (px - x0);
                        if !(-1.0..=1.0).contains(&z) || z >= scratch.depths[i] {
                            continue;
                        }
                        scratch.depths[i] = z;
                        covered = true;
                        let b = perspective(verts, [w0, w1, w2]);
                        let [b0, b1, b2] = b;
                        let view_z =
                            (-(v0.view_pos.z * b0 + v1.view_pos.z * b1 + v2.view_pos.z * b2))
                                .max(1e-3);
                        let normal = normal_at(verts, b);
                        let normal_view = (self.rotation * normal).normalize_or_zero().to_array();
                        // 邻域只参与找线，不需要采样阴影。
                        let shade_srgb = if self.params.line_shade
                            && px >= left
                            && px < right
                            && py >= top
                            && py < bottom
                        {
                            if !hits.is_empty() {
                                hits[(py - top) * (right - left) + px - left].triangle = id;
                            }
                            self.lighting.shade(verts, b, normal)
                        } else {
                            [0.; 3]
                        };
                        scratch.samples[i] = StylizedLineSample {
                            covered: true,
                            view_z,
                            normal_view,
                            part_id: tri.primitive as f32,
                            shade_srgb,
                        };
                    }
                }
            }
            if !covered {
                continue;
            }
            let image = LineBand {
                samples: &scratch.samples,
                x: x0,
                y: y0,
                width: stride,
                height: y1 - y0,
            };
            filter.build_mask(&image, &mut scratch.mask);
            for (y, pixels) in out.chunks_exact_mut(row_len).enumerate() {
                let run = &mut pixels[left / self.scale * 4..right / self.scale * 4];
                let sy = top - y0 + y * self.scale;
                if hits.is_empty() {
                    filter.row(&image, &scratch.mask, left - x0, sy, self.scale, run);
                } else {
                    LineFilter::resolve_run(left - x0, sy, self.scale, run, |x, y| {
                        let sample = &image.samples[y * stride + x];
                        let ink = filter.ink(&image, &scratch.mask, x, y);
                        hits[(y + y0 - top) * (right - left) + x + x0 - left].ink = ink;
                        filter.color(sample.covered, sample.shade_srgb, ink)
                    });
                }
            }
            if let Some(tiles) = capture.as_deref_mut() {
                tiles.push(InkTile {
                    left,
                    width: right - left,
                    hits,
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render(
    asset: &AnimePoseAsset,
    prims: Vec<PrimDrawData>,
    params: &AnimePoseRenderParams,
    w: u32,
    h: u32,
    rotation: Mat3,
    focal_y: f32,
    light: Vec3,
    capture: Option<&mut Option<Relight>>,
) -> Vec<u8> {
    let scale = if w * 2 <= 2560 && h * 2 <= 2560 { 2 } else { 1 };
    let (width, height) = (w as usize * scale, h as usize * scale);
    let filter = LineFilter::new(
        width as u32,
        height as u32,
        scale as f32,
        focal_y,
        params.stylized_params(),
        params.transparent_bg,
    );
    // 屏幕分块和光源深度图互不依赖，都只读取同一份变换后的顶点。
    let bin = || Tiles::build(asset, &prims, width, height, filter.border);
    let shadow = || super::build_pose_shadow_map(asset, &prims, light);
    let (tiles, shadow) = if params.line_shade {
        #[cfg(not(target_family = "wasm"))]
        {
            rayon::join(bin, shadow)
        }
        #[cfg(target_family = "wasm")]
        {
            (bin(), shadow())
        }
    } else {
        (bin(), None)
    };
    let frame = Frame {
        prims: &prims,
        rotation,
        lighting: Lighting {
            light,
            shadow: shadow.as_ref(),
            filter: &filter,
        },
        params,
        width,
        height,
        scale,
        tiles,
    };
    let mut result = vec![0u8; w as usize * h as usize * 4];
    let row_len = w as usize * 4;
    let band_len = TILE_H / scale * row_len;
    let mut bands = Vec::new();
    if capture.is_some() {
        bands.resize_with(height.div_ceil(TILE_H), Vec::new);
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let rows = result.par_chunks_mut(band_len).enumerate();
        if bands.is_empty() {
            rows.for_each_init(Scratch::default, |s, (i, out)| frame.band(s, i, out, None));
        } else {
            rows.zip(&mut bands)
                .for_each_init(Scratch::default, |s, ((i, out), band)| {
                    frame.band(s, i, out, Some(band))
                });
        }
    }
    #[cfg(target_family = "wasm")]
    {
        let mut scratch = Scratch::default();
        for (i, out) in result.chunks_mut(band_len).enumerate() {
            frame.band(&mut scratch, i, out, bands.get_mut(i));
        }
    }
    if let Some(slot) = capture {
        let triangles = frame.tiles.triangles;
        *slot = Some(Relight {
            prims,
            triangles,
            bands,
            filter,
            scale,
            row_len,
        });
    }
    result
}
