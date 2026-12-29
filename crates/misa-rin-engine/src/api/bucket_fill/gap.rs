//! Predict the missing ink, then partition the original paper. Virtual seams
//! redirect connectivity to one side without erasing pixels or painting lines.
mod predict;
use std::collections::VecDeque;

const PEAK: u8 = 0;
const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const UP: u8 = 3;
const DOWN: u8 = 4;
const SEAM: u8 = 5;
const FILLED: u8 = 8;

pub(super) fn connected(mask: &mut [u8], width: usize, height: usize, seed: usize, gap: usize) {
    if mask.iter().all(|&v| v != 0) {
        return;
    }
    let mut parent = partition(mask, width, height, gap, true);
    visit(mask, width, &mut parent, [seed], |_| {});
    for (out, dir) in mask.iter_mut().zip(parent) {
        *out = u8::from(dir & FILLED != 0);
    }
}

/// The caller supplies all exits from the lasso, not a seed per colour island.
/// A single map covers every cell, including nested ones.
pub(super) fn enclosed(
    mask: &mut [u8],
    width: usize,
    height: usize,
    gap: usize,
    exits: impl IntoIterator<Item = usize>,
) {
    let mut parent = open_partition(mask, width, height, gap);
    visit(mask, width, &mut parent, exits, |_| {});
    for (out, dir) in mask.iter_mut().zip(parent) {
        *out = u8::from(*out != 0 && dir & FILLED == 0);
    }
}

pub(super) fn open_partition(mask: &[u8], width: usize, height: usize, gap: usize) -> Vec<u8> {
    partition(mask, width, height, gap, false)
}

/// A break in the outer contour can put an entire strand in the exterior.
/// Recover only the parts of that exterior backed by a bounded flat touching
/// real ink. Leave already enclosed regions and predicted dividers intact.
pub(super) fn recover_flats(
    paper: &[u8],
    width: usize,
    parent: &mut [u8],
    mut flat: Vec<u8>,
    exits: &[usize],
) {
    let mut queue = VecDeque::new();
    // A backdrop that reaches a canvas exit is still background, including
    // when the whole page has been painted a colour other than white.
    for &i in exits {
        if flat[i] != 0 && parent[i] & FILLED != 0 {
            flat[i] = 0;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        neighbors(i, width, paper.len(), |j, dir, back| {
            // Both sides can belong to the initial exterior via a detour
            // outside the flat. A predicted seam still separates them here.
            let linked = (parent[i] == FILLED && parent[j] == FILLED)
                || parent[i] == (dir | FILLED)
                || parent[j] == (back | FILLED);
            if flat[j] != 0 && linked {
                flat[j] = 0;
                queue.push_back(j);
            }
        });
    }

    for i in 0..paper.len() {
        if flat[i] != 0 && parent[i] == FILLED && super::has_neighbor(paper, width, i, 0) {
            parent[i] = PEAK;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        neighbors(i, width, paper.len(), |j, _, back| {
            if flat[j] == 0 {
                return;
            }
            // Follow seam ownership in reverse just as visit() does. Never
            // open a path from a seam to the paper on its opposite side.
            if (parent[i] == PEAK && parent[j] == FILLED) || parent[j] == (back | FILLED) {
                parent[j] &= !FILLED;
                queue.push_back(j);
            }
        });
    }
}

fn partition(
    mask: &[u8],
    width: usize,
    height: usize,
    gap: usize,
    extend_to_edge: bool,
) -> Vec<u8> {
    let mut parent = vec![PEAK; mask.len()];
    if gap == 0 || width < 2 || height < 2 {
        return parent;
    }
    let mut seams = Vec::new();
    predict::connect(mask, width, height, gap, extend_to_edge, |i| {
        if parent[i] == PEAK && mask[i] != 0 {
            parent[i] = SEAM;
            seams.push(i);
        }
    });

    // A virtual wall still needs a colour. Give each seam pixel one ordinary
    // neighbour, with a stable tie-break independent of which side is painted
    // first. Propagate inwards across bends with no direct paper neighbour.
    let mut queue = VecDeque::new();
    for &i in &seams {
        neighbors(i, width, mask.len(), |j, dir, _| {
            if parent[i] == SEAM && mask[j] != 0 && parent[j] == PEAK {
                parent[i] = dir;
                queue.push_back(i);
            }
        });
    }
    while let Some(i) = queue.pop_front() {
        neighbors(i, width, mask.len(), |j, _, back| {
            if parent[j] == SEAM {
                parent[j] = back;
                queue.push_back(j);
            }
        });
    }
    for i in seams {
        if parent[i] == SEAM {
            parent[i] = PEAK;
        }
    }
    parent
}

// Keep the visited flag between calls so a dragged stroke never traverses
// an already selected region (or an excluded exterior) twice.
pub(super) fn visit(
    mask: &[u8],
    width: usize,
    parent: &mut [u8],
    seeds: impl IntoIterator<Item = usize>,
    mut hit: impl FnMut(usize),
) {
    let mut queue = VecDeque::new();
    for mut root in seeds {
        if mask[root] == 0 {
            continue;
        }
        // 从接缝沿唯一归属方向找到起点，再反向收集同一片区域。
        loop {
            root = match parent[root] {
                LEFT => root - 1,
                RIGHT => root + 1,
                UP => root - width,
                DOWN => root + width,
                _ => break,
            };
        }
        if parent[root] & FILLED == 0 {
            parent[root] = FILLED;
            queue.push_back(root);
        }
    }
    while let Some(i) = queue.pop_front() {
        hit(i);
        neighbors(i, width, mask.len(), |j, _, back| {
            if parent[j] == back {
                parent[j] |= FILLED;
                queue.push_back(j);
            } else if parent[i] == FILLED && parent[j] == PEAK && mask[j] != 0 {
                parent[j] = FILLED;
                queue.push_back(j);
            }
        });
    }
}

#[inline]
fn neighbors(i: usize, width: usize, len: usize, mut visit: impl FnMut(usize, u8, u8)) {
    let x = i % width;
    if x > 0 {
        visit(i - 1, LEFT, RIGHT);
    }
    if x + 1 < width {
        visit(i + 1, RIGHT, LEFT);
    }
    if i >= width {
        visit(i - width, UP, DOWN);
    }
    if i + width < len {
        visit(i + width, DOWN, UP);
    }
}

#[cfg(test)]
mod tests {
    use super::connected;

    fn region(mask: &[u8], width: usize, seed: usize, gap: usize) -> Vec<u8> {
        let mut out = mask.to_vec();
        connected(&mut out, width, mask.len() / width, seed, gap);
        assert_eq!(out[seed], 1);
        assert!(out.iter().zip(mask).all(|(after, before)| after <= before));
        out
    }

    #[test]
    fn gap_counts_missing_pixels_in_both_directions() {
        const W: usize = 25;
        const MID: usize = W / 2;
        // 水平、竖直、两条对角线及线头到画布边缘的开口。
        for width in 1..=5 {
            for (start, step, a, b, opening) in [
                (MID * W, 1, 0, W * W - 1, MID),
                (MID, W, 0, W * W - 1, MID),
                (0, W + 1, W - 1, W * (W - 1), MID),
                (W - 1, W - 1, 0, W * W - 1, MID),
                (MID, W, 0, W * W - 1, 0),
            ] {
                let mut mask = [1; W * W];
                for i in 0..W {
                    if !(opening..opening + width).contains(&i) {
                        mask[start + i * step] = 0;
                    }
                }
                let left = region(&mask, W, a, width);
                let right = region(&mask, W, b, width);
                assert_eq!(left[b], 0);
                assert_eq!(right[a], 0);
                for i in 0..mask.len() {
                    assert_eq!(
                        left[i] + right[i],
                        mask[i],
                        "width {width}, step {step}, i {i}"
                    );
                }
                if width > 1 {
                    assert_eq!(region(&mask, W, a, width - 1), mask);
                }
            }
        }
    }

    #[test]
    fn narrow_border_and_nested_pockets_remain_separate() {
        const W: usize = 17;
        let mut mask = [1; W * W];
        for lo in [1, 5] {
            let hi = W - 1 - lo;
            for i in lo..=hi {
                mask[lo * W + i] = 0;
                mask[hi * W + i] = 0;
                mask[i * W + lo] = 0;
                mask[i * W + hi] = 0;
            }
            mask[lo * W + W / 2] = 1;
        }
        for gap in [1, 2] {
            let outer = region(&mask, W, 0, gap);
            let middle = region(&mask, W, 3 * W + 3, gap);
            let inner = region(&mask, W, 8 * W + 8, gap);
            for i in 0..mask.len() {
                assert_eq!(outer[i] + middle[i] + inner[i], mask[i]);
            }
        }
    }

    #[test]
    fn filling_from_a_diagonal_tip_restores_the_entire_wedge() {
        const W: usize = 23;
        let mask: Vec<u8> = (0..W * W)
            .map(|i| {
                let (x, y) = (i % W, i / W);
                u8::from(x.abs_diff(y) <= 1 + (x + y) / 6)
            })
            .collect();
        for gap in [1, 2, 8, 64] {
            assert_eq!(region(&mask, W, 0, gap), mask);
            assert_eq!(region(&mask, W, W * W - 1, gap), mask);
        }
    }

    #[test]
    fn tiny_regions_survive_large_settings() {
        let mask = [1, 0, 1, 1, 1, 0, 1];
        for w in [1, mask.len()] {
            assert_eq!(region(&mask, w, 3, 64), [0, 0, 1, 1, 1, 0, 0]);
        }
        let mut mask = [1; 100];
        for i in 3..=6 {
            mask[30 + i] = 0;
            mask[60 + i] = 0;
            mask[10 * i + 3] = 0;
            mask[10 * i + 6] = 0;
        }
        mask[34] = 1;
        let filled = region(&mask, 10, 44, 64);
        assert_eq!(filled[0], 0);
        assert_eq!(filled[55], 1);
    }
}
