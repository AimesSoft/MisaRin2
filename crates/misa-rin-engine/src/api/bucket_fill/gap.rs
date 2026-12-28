//! 用局部通道宽度做分水岭。窄通道沿原掩码向两侧归属，
//! 不需要指定哪一边是画布外侧，也不会把整圈色块向内收缩。

use std::collections::VecDeque;

const PEAK: u8 = 0;
const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const UP: u8 = 3;
const DOWN: u8 = 4;
const BORDER: u8 = 5;
const FILLED: u8 = 8;

pub(super) fn connected(mask: &mut [u8], width: usize, height: usize, seed: usize, gap: usize) {
    if mask.iter().all(|&v| v != 0) {
        return;
    }
    let mut parent = partition(mask, width, height, gap, false);
    visit(mask, width, &mut parent, [seed]);
    for (out, dir) in mask.iter_mut().zip(parent) {
        *out = u8::from(dir & FILLED != 0);
    }
}

/// The caller supplies all exits from the lasso, not a seed per colour island.
/// A watershed is built just once, even for thousands of enclosed cells.
pub(super) fn enclosed(
    mask: &mut [u8],
    width: usize,
    height: usize,
    gap: usize,
    exits: impl IntoIterator<Item = usize>,
) {
    let mut parent = if gap == 0 {
        vec![PEAK; mask.len()]
    } else {
        partition(mask, width, height, gap, true)
    };
    visit(mask, width, &mut parent, exits);
    for (out, dir) in mask.iter_mut().zip(parent) {
        *out = u8::from(*out != 0 && dir & FILLED == 0);
    }
}

fn partition(mask: &mut [u8], width: usize, height: usize, gap: usize, open: bool) -> Vec<u8> {
    let limit = (gap + 1) as u8;
    if open {
        // The canvas edge can seal a shape, but must not form a narrow
        // channel with a stroke running parallel to it. Continue ink that
        // actually reaches the edge into the clearance calculation.
        let pad = limit.div_ceil(2) as usize;
        let stride = width + 2 * pad;
        let mut extended = vec![0; stride * (height + 2 * pad)];
        for (y, row) in extended.chunks_exact_mut(stride).enumerate() {
            let start = y.saturating_sub(pad).min(height - 1) * width;
            row[..pad].fill(mask[start]);
            row[pad..pad + width].copy_from_slice(&mask[start..start + width]);
            row[pad + width..].fill(mask[start + width - 1]);
        }
        clearance(&mut extended, stride, height + 2 * pad, limit);
        for (row, source) in mask
            .chunks_exact_mut(width)
            .zip(extended.chunks_exact(stride).skip(pad))
        {
            row.copy_from_slice(&source[pad..pad + width]);
        }
    } else {
        clearance(mask, width, height, limit);
    }
    let mut parent = vec![PEAK; mask.len()];
    remove_diagonal_spikes(mask, width, &mut parent);

    // 能放下 gap + 1 像素方块的所有位置都等高。较窄处指向最宽的
    // 邻居，保留局部最大值，从而让小于方块尺寸的独立区域也能填色。
    for (i, &size) in mask.iter().enumerate() {
        if size == 0 || size == limit {
            continue;
        }
        let mut best = size;
        neighbors(i, width, mask.len(), |j, dir, _| {
            if mask[j] > best {
                best = mask[j];
                parent[i] = dir;
            }
        });
    }
    if !open {
        protect_border(mask, width, height, &mut parent);
    }

    // 只将等宽段的入口排队。两头同时向内推进，末端封闭的尖角
    // 则全部归还给唯一的入口。
    let mut queue = VecDeque::new();
    for (i, &dir) in parent.iter().enumerate() {
        if dir == PEAK || dir == BORDER {
            continue;
        }
        let mut edge = false;
        neighbors(i, width, mask.len(), |j, _, _| {
            edge |= mask[j] == mask[i] && parent[j] == PEAK;
        });
        if edge {
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        neighbors(i, width, mask.len(), |j, _, back| {
            if mask[j] == mask[i] && parent[j] == PEAK {
                parent[j] = back;
                queue.push_back(j);
            }
        });
    }

    parent
}

fn visit(mask: &[u8], width: usize, parent: &mut [u8], seeds: impl IntoIterator<Item = usize>) {
    let mut queue = VecDeque::new();
    for mut root in seeds {
        if mask[root] == 0 {
            continue;
        }
        // 从每个起点归属的峰出发，反向收集同一片区域。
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
        neighbors(i, width, mask.len(), |j, _, back| {
            if parent[j] == back {
                parent[j] |= FILLED;
                queue.push_back(j);
            } else if parent[i] == FILLED && matches!(parent[j], PEAK | BORDER) && mask[j] != 0 {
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

/// 斜向细通道会在棋盘上出现一串只对角相接的局部峰值。
/// 这些方块不能向四邻移动一步，以能移动的宽度计，避免切碎尖角。
fn remove_diagonal_spikes(mask: &mut [u8], width: usize, scratch: &mut [u8]) {
    let len = mask.len();
    for (y, row) in mask.chunks_exact(width).enumerate() {
        for (x, &v) in row.iter().enumerate() {
            if v < 2 || (x > 0 && row[x - 1] >= v) || (x + 1 < width && row[x + 1] >= v) {
                continue;
            }
            let i = y * width + x;
            if (i >= width && mask[i - width] >= v) || (i + width < len && mask[i + width] >= v) {
                continue;
            }
            let diagonal = |j| (x > 0 && mask[j - 1] >= v) || (x + 1 < width && mask[j + 1] >= v);
            if (i >= width && diagonal(i - width)) || (i + width < len && diagonal(i + width)) {
                neighbors(i, width, len, |j, _, _| {
                    scratch[i] = scratch[i].max(mask[j])
                });
            }
        }
    }
    for (size, lower) in mask.iter_mut().zip(scratch) {
        if *lower != 0 {
            *size = *lower;
            *lower = 0;
        }
    }
}

/// 线稿距画布仅 1 px 时，紧贴整段画布边缘的狭窄区域仍然是外侧的
/// 独立来源。若沿边能通往宽区，则继续参与正常的通道划分。
fn protect_border(mask: &[u8], width: usize, height: usize, parent: &mut [u8]) {
    if width < 2 || height < 2 {
        return;
    }
    let mut protect = |start: usize, inner: usize, step: usize, len: usize| {
        let mut from = 0;
        let mut narrow = true;
        let mut touches_wall = false;
        for pos in 0..=len {
            let i = start + step * pos;
            if pos < len && mask[i] != 0 {
                narrow &= mask[i] == 1 && matches!(parent[i], PEAK | BORDER);
                touches_wall |= mask[inner + step * pos] == 0;
                continue;
            }
            if narrow && touches_wall && pos - from >= 2 {
                for c in from..pos {
                    parent[start + c * step] = BORDER;
                }
            }
            from = pos + 1;
            narrow = true;
            touches_wall = false;
        }
    };
    protect(0, width, 1, width);
    protect(mask.len() - width, mask.len() - 2 * width, 1, width);
    protect(0, 1, width, height);
    protect(width - 1, width - 2, width, height);
}

/// 两次棋盘距离变换给出每个像素为中心的最大奇数边长方块。
/// 偶数边长的中心位于四个像素之间，取四个距离的最小值。
/// 因此 1 px、2 px 缺口的判定不同，时间开销不随 gap 成倍增长。
fn clearance(mask: &mut [u8], width: usize, height: usize, limit: u8) {
    let cap = limit.div_ceil(2);
    if cap > 1 {
        for y in 1..height - 1 {
            let mut left = mask[y * width];
            for x in 1..width - 1 {
                let i = y * width + x;
                let t = i - width;
                let nearest = mask[t - 1].min(mask[t]).min(mask[t + 1]).min(left);
                left = if mask[i] != 0 {
                    cap.min(nearest + 1)
                } else {
                    0
                };
                mask[i] = left;
            }
        }
        for y in (1..height - 1).rev() {
            let mut right = mask[y * width + width - 1];
            for x in (1..width - 1).rev() {
                let i = y * width + x;
                let b = i + width;
                let nearest = mask[b - 1].min(mask[b]).min(mask[b + 1]).min(right);
                right = mask[i].min(nearest + 1);
                mask[i] = right;
            }
        }
    }
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let d = mask[i];
            if d != 0 {
                let even = x + 1 < width
                    && y + 1 < height
                    && mask[i + 1].min(mask[i + width]).min(mask[i + width + 1]) >= d;
                mask[i] = (2 * d - 1 + u8::from(even)).min(limit);
            }
        }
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
