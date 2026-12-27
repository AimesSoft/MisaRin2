//! 沿填充区的数字轮廓估计内侧像素覆盖率。只对台阶插值，
//! 不向外膨胀，也不从颜色或透明度缓冲区取样。

// 单点查询限长，避免长直边重复扫描整条轮廓。
const REACH: usize = 32;

pub(super) fn coverage(mask: &[u8], width: usize, height: usize, index: usize, level: u8) -> u8 {
    if level == 0 {
        return 255;
    }
    let (x, y) = (index % width, index / width);
    if x == 0 || x + 1 == width || y == 0 || y + 1 == height {
        return 255;
    }

    // 每个轴上，只有一侧接触外部才构成可平滑的边。孤点、细线
    // 两侧同时暴露时不对它们的宽度做减法。
    let nx = (mask[index + 1] == 0) as isize - (mask[index - 1] == 0) as isize;
    let ny = (mask[index + width] == 0) as isize - (mask[index - width] == 0) as isize;
    if nx == 0 && ny == 0 {
        return 255;
    }

    let w = width as isize;
    let (right, bottom) = (width - 1 - x, height - 1 - y);
    let mut best = None;
    if nx != 0 {
        let room = if nx > 0 { right } else { x };
        best = ramp(mask, index, [nx, nx], w, [y, bottom], room);
    }
    if ny != 0 {
        let room = if ny > 0 { bottom } else { y };
        best = best.max(ramp(mask, index, [ny * w, ny * w], 1, [x, right], room));
    }
    if nx != 0 && ny != 0 {
        // 接近 45° 时，连续多个外角落在同一条斜线上。取最长
        // 的连贯边段，避免把每个角都当成独立的 1 px 台阶。
        let (back_x, ahead_x) = if nx > 0 { (x, right) } else { (right, x) };
        let (back_y, ahead_y) = if ny > 0 { (bottom, y) } else { (y, bottom) };
        let step = nx - ny * w;
        if mask[index.wrapping_add_signed(step)] != 0 || mask[index.wrapping_add_signed(-step)] != 0
        {
            let limits = [back_x.min(back_y) - 1, ahead_x.min(ahead_y) - 1];
            let diagonal = ramp(mask, index, [nx, ny * w], step, limits, 0);
            // 长直斜线或被画布裁切的斜线，每个台阶保留一半。
            best = best.max(Some(diagonal.unwrap_or((1, 127))));
        }
    }
    let Some((_, area)) = best else { return 255 };
    match level {
        1 => area.midpoint(255),
        2 => area,
        // 增大过渡宽度，保持 50% 交点的位置。
        _ => {
            let extra = u16::from(level.min(9) - 2);
            let scale = 7 + extra;
            ((u16::from(area) * 14 + 255 * extra + scale) / (2 * scale)) as u8
        }
    }
}

/// 沿切线向两侧找第一个增宽或收窄一格的位置，返回边长与覆盖率。
/// 轴向边有一个外侧邻格，斜边有两个。
fn ramp(
    mask: &[u8],
    index: usize,
    [n1, n2]: [isize; 2],
    step: isize,
    [back, ahead]: [usize; 2],
    outward_room: usize,
) -> Option<(usize, u8)> {
    let end = |stride: isize, limit: usize| {
        let mut i = index;
        for d in 1..=limit.min(REACH) {
            i = i.wrapping_add_signed(stride);
            let inside = |offset| mask[i.wrapping_add_signed(offset)] != 0;
            let outer = inside(n1) || inside(n2);
            if mask[i] == 0 {
                return (!outer && (inside(-n1) || inside(-n2))).then_some((d, false));
            }
            if outer {
                // 超过一格的垂直转折是硬拐角。
                return (outward_room < 2 || !inside(2 * n1)).then_some((d, true));
            }
        }
        None
    };
    let (left, l_wide) = end(-step, back)?;
    let (right, r_wide) = end(step, ahead)?;
    let span = left + right - 1;
    if span > REACH {
        return None;
    }
    let (weight, total) = if l_wide != r_wide {
        // 一端宽、一端窄，n 个像素依次覆盖 n/(n+1) 到 1/(n+1)。
        (if l_wide { right } else { left }, span + 1)
    } else {
        // 圆弧顶端或凹口，分成两个对称的半段。
        let half = (span.div_ceil(2) + 1).max(3);
        let d = left.min(right);
        (if l_wide { half - d } else { d }, half)
    };
    let line = ((total - weight) * 255 + total / 2) / total;
    Some((span, (255 - line) as u8))
}

#[cfg(test)]
mod tests {
    use super::coverage;

    fn disk(radius: i32) -> impl Fn(i32, i32, u8) -> u8 {
        let side = 2 * radius + 5;
        let center = side / 2;
        let mask: Vec<_> = (0..side * side)
            .map(|i| {
                let (x, y) = (i % side - center, i / side - center);
                u8::from(x * x + y * y <= radius * radius)
            })
            .collect();
        move |x, y, level| {
            let index = ((y + center) * side + x + center) as usize;
            assert_ne!(mask[index], 0);
            coverage(&mask, side as usize, side as usize, index, level)
        }
    }

    #[test]
    fn round_tip_and_shallow_steps_are_symmetric() {
        let fill = disk(40);
        assert_eq!(fill(0, -40, 2), 85);
        assert_eq!(fill(0, -39, 2), 255);
        for dx in 1..=8 {
            let expected = ((9 - dx) * 255 + 4) / 9;
            for sign in [-1, 1] {
                for y in [-39, 39] {
                    assert_eq!(fill(sign * dx, y, 2), expected as u8);
                    assert_eq!(fill(y, sign * dx, 2), expected as u8);
                }
            }
        }
    }

    #[test]
    fn near_diagonal_arcs_use_the_whole_run() {
        let fill = disk(41);
        let ink = [213, 170, 128, 85, 43, 43, 85, 128, 170, 213];
        for (x, expected) in (24..=33).zip(ink) {
            for sx in [-1, 1] {
                for sy in [-1, 1] {
                    assert_eq!(255 - fill(x * sx, (57 - x) * sy, 2), expected);
                }
            }
        }
    }

    #[test]
    fn levels_control_the_transition() {
        let fill = disk(40);
        let contrast = |level| fill(1, -39, level) - fill(8, -39, level);
        assert_eq!(fill(8, -39, 0), 255);
        assert!(fill(8, -39, 1) > fill(8, -39, 2));
        assert!(contrast(2) > contrast(5));
        assert!(contrast(5) > contrast(9));
    }

    #[test]
    fn straight_sides_square_corners_and_thin_features_stay_solid() {
        for side in [1, 2, 8, 32, 128] {
            for pass in 0..3 {
                let mask: Vec<_> = (0..side * side)
                    .map(|i| {
                        let (x, y) = (i % side, i / side);
                        let square = (2..side - 1).contains(&x) && (2..side - 1).contains(&y);
                        match pass {
                            0 => 91 * u8::from(square),
                            1 => 255 * u8::from(!square),
                            _ => u8::from(x == side / 2),
                        }
                    })
                    .collect();
                for (i, &value) in mask.iter().enumerate() {
                    if value != 0 {
                        assert_eq!(
                            coverage(&mask, side, side, i, 9),
                            255,
                            "{side}, {pass}, {i}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn long_diagonals_keep_half_coverage_at_every_step() {
        let side = 257;
        let mask: Vec<_> = (0..side * side)
            .map(|i| u8::from(i % side + i / side < side))
            .collect();
        for x in 1..side - 1 {
            let index = (side - 1 - x) * side + x;
            assert_eq!(coverage(&mask, side, side, index, 2), 127);
        }
    }
}
