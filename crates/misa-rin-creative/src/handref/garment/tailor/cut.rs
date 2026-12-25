//! 1:1 port of `src/garment/cut.ts`.
//!
//! Represents the 2D cut-pattern sheet (`Cut`, `CutOutline`, `Mark`, `Quilting`, `CutSheet`)
//! in physical meters and packs all panels & trims via `lay_out` shelf packing (`SHEET_WIDTH = 2.0, GAP = 0.02`).

/// Gap between cut pieces and sheet borders (meters, `cut.ts:49`).
pub const CUT_GAP: f32 = 0.02;

/// Minimum layout sheet width (meters, `cut.ts:51`).
pub const SHEET_WIDTH: f32 = 2.0;

/// 2D cut-pattern mapping (`Cut` in `cut.ts:5-12`).
///
/// Seam vertices on the 3D cloth mesh appear once per incident 2D panel here,
/// while `index` has a 1:1 triangle correspondence with the 3D cloth mesh `index`.
#[derive(Debug, Clone)]
pub struct Cut {
    /// Cut vertex -> 3D cloth vertex index.
    pub vertex: Vec<u32>,
    /// Triangle indices into `uv` / `vertex` (`len % 3 == 0`).
    pub index: Vec<u32>,
    /// 2D pattern coordinates in meters.
    pub uv: Vec<[f32; 2]>,
}

/// Segment run along a closed `CutOutline` (`CutOutline['runs'][number]` in `cut.ts:18`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutRun {
    pub start: usize,
    pub segments: usize,
    pub stitched: bool,
    pub lapped: bool,
    pub fold: bool,
    pub dart: bool,
}

/// Surface seam / topstitch mark drawn inside a panel (`Mark` in `cut.ts:28`).
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub points: Vec<[f32; 2]>,
    pub groove: bool,
    pub stitched: bool,
}

/// Punched belt holes on a strap outline (`CutOutline['holes']` in `cut.ts:22`).
#[derive(Debug, Clone, PartialEq)]
pub struct CutHoles {
    pub radius: f32,
    pub centers: Vec<[f32; 2]>,
}

/// Closed 2D panel outline and interior marks (`CutOutline` in `cut.ts:15-25`).
#[derive(Debug, Clone, PartialEq)]
pub struct CutOutline {
    pub points: Vec<[f32; 2]>,
    pub runs: Vec<CutRun>,
    pub quilt: Option<f32>,
    pub holes: Option<CutHoles>,
    pub marks: Vec<Mark>,
}

/// Down-jacket horizontal quilting spacing & puff loft (`Quilting` in `cut.ts:35`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quilting {
    pub spacing: f32,
    pub puff: f32,
}

/// Packed cut-pattern sheet (`CutSheet` in `cut.ts:41-46`).
#[derive(Debug, Clone, PartialEq)]
pub struct CutSheet {
    pub size: [f32; 2],
    pub outlines: Vec<CutOutline>,
    pub quilting: Option<Quilting>,
}

/// Mutable view of a single panel or trim piece passed into `lay_out`.
pub struct LayoutPiece<'a> {
    pub uv: &'a mut [[f32; 2]],
    pub outline: &'a mut CutOutline,
}

/// 1:1 `layOut` (`cut.ts:57-88`): shelf-packs pieces sorted by height descending,
/// translating each piece's `uv`, `outline.points`, `holes.centers`, `marks`, and `quilt` in place.
/// Leaves `(0, 0)` in the blank margin so UV-less parts (buttons/shanks) sample untouched white cloth.
pub fn lay_out(pieces: &mut [LayoutPiece<'_>], quilting: Option<Quilting>) -> CutSheet {
    struct BoxInfo {
        idx: usize,
        min_u: f32,
        min_v: f32,
        width: f32,
        height: f32,
    }

    let mut boxes: Vec<BoxInfo> = pieces
        .iter()
        .enumerate()
        .map(|(idx, piece)| {
            let mut min_u = f32::INFINITY;
            let mut min_v = f32::INFINITY;
            let mut max_u = f32::NEG_INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for &[u, v] in piece.uv.iter() {
                min_u = min_u.min(u);
                min_v = min_v.min(v);
                max_u = max_u.max(u);
                max_v = max_v.max(v);
            }
            if !min_u.is_finite() {
                min_u = 0.0;
                min_v = 0.0;
                max_u = 0.0;
                max_v = 0.0;
            }
            BoxInfo {
                idx,
                min_u,
                min_v,
                width: max_u - min_u,
                height: max_v - min_v,
            }
        })
        .collect();

    // Stable sort by height descending (matching JS Array.prototype.sort((a, b) => b.height - a.height)).
    boxes.sort_by(|a, b| b.height.total_cmp(&a.height));

    let mut x = CUT_GAP;
    let mut y = CUT_GAP;
    let mut row = 0.0f32;
    let mut right = 0.0f32;

    for info in &boxes {
        if x > CUT_GAP && x + info.width + CUT_GAP > SHEET_WIDTH {
            x = CUT_GAP;
            y += row + CUT_GAP;
            row = 0.0;
        }
        let du = x - info.min_u;
        let dv = y - info.min_v;
        let piece = &mut pieces[info.idx];
        for p in piece.uv.iter_mut() {
            p[0] += du;
            p[1] += dv;
        }
        for p in piece.outline.points.iter_mut() {
            p[0] += du;
            p[1] += dv;
        }
        if let Some(ref mut holes) = piece.outline.holes {
            for p in holes.centers.iter_mut() {
                p[0] += du;
                p[1] += dv;
            }
        }
        for mark in piece.outline.marks.iter_mut() {
            for p in mark.points.iter_mut() {
                p[0] += du;
                p[1] += dv;
            }
        }
        if let Some(ref mut q) = piece.outline.quilt {
            *q += dv;
        }
        x += info.width + CUT_GAP;
        right = right.max(x);
        row = row.max(info.height);
    }

    let outlines = pieces.iter().map(|p| p.outline.clone()).collect();
    CutSheet {
        size: [right.max(CUT_GAP * 2.0), y + row + CUT_GAP],
        outlines,
        quilting,
    }
}
