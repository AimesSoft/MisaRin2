use super::*;

const RED: u32 = 0xffed4928;

fn art(src: &[&str]) -> LineArt {
    let pixels: Vec<u32> = src
        .iter()
        .flat_map(|row| {
            row.bytes().map(|c| match c {
                b'X' => RED,
                b'W' => 0xffffffff,
                b'x' => 0x80ed4928,
                _ => 0,
            })
        })
        .collect();
    LineArt::analyse(&Arc::new(pixels), src[0].len(), src.len())
}

#[test]
fn a_diagonal_becomes_one_segment_on_clear_and_solid_paper() {
    for (src, paper) in [
        ([".....", "...X.", "..X..", ".X...", "....."], 0),
        (["WWWWW", "WWWXW", "WWXWW", "WXWWW", "WWWWW"], 0xffffffff),
    ] {
        let drawing = art(&src);
        assert_eq!(drawing.segments, vec![InkSegment::new(8, 16, RED)]);
        assert!(drawing.surface.iter().all(|&v| v == paper));
    }
}
#[test]
fn separate_dots_and_the_gap_between_strokes_are_retained() {
    let drawing = art(&["X..XXX..XXXX"]);
    assert_eq!(drawing.segments.len(), 3);
    assert!(drawing
        .segments
        .iter()
        .any(|v| v.start == v.end && v.start == 0));
    assert!(!drawing.segments.iter().any(|s| s.start <= 6 && s.end >= 6));
}
#[test]
fn one_pixel_accents_are_kept_on_top_of_a_longer_path() {
    let art = art(&["WXXXXXXW"]);
    assert_eq!(art.segments.len(), 3);
    assert_eq!(art.segments[0].color, RED);
    assert!(art.segments[1..]
        .iter()
        .all(|v| v.start == v.end && v.color == 0xffffffff));
}
#[test]
fn a_loop_has_shared_vertices_and_no_leaks() {
    let drawing = art(&["..X..", ".X.X.", "X...X", ".X.X.", "..X.."]);
    assert_eq!(drawing.segments.len(), 4);
    let mut counts = [0; 25];
    for path in drawing.segments {
        counts[path.start as usize] += 1;
        counts[path.end as usize] += 1;
    }
    for i in [2, 10, 14, 22] {
        assert_eq!(counts[i], 2);
    }
}

#[test]
fn adjacent_full_diagonals_keep_both_rows_to_the_ends() {
    let w = 130;
    let mut bitmap = vec![0; w * w];
    for i in 1..=128 {
        let start = i * w + i;
        bitmap[start..start + 2].fill(RED);
    }
    let art = LineArt::analyse(&Arc::new(bitmap), w, w);
    assert_eq!(art.segments.len(), 255);
    assert!(art
        .segments
        .iter()
        .all(|s| matches!(s.start.abs_diff(s.end), 1 | 130)));
}

#[test]
fn consuming_the_first_arm_cannot_smooth_away_a_junction_or_corner() {
    let w = 33;
    let mut bitmap = vec![0; w * w];
    let center = 16 * w + 16;
    for i in 2..31 {
        bitmap[16 * w + i] = RED;
        bitmap[i * w + 16] = RED;
    }
    let cross = LineArt::analyse(&Arc::new(bitmap), w, w);
    assert_eq!(cross.segments.len(), 4);
    for segment in cross.segments {
        let end = if segment.start == center as u32 { 0 } else { 1 };
        assert_eq!(segment.endpoints(w)[end], [16.5, 16.5]);
    }

    let elbow = art(&[
        "XXXXXXXX...",
        ".......X...",
        ".......X...",
        ".......X...",
        ".......X...",
        ".......X...",
        ".......X...",
        ".......X...",
    ]);
    assert_eq!(elbow.segments.len(), 2);
    for segment in elbow.segments {
        assert!(segment.endpoints(11).contains(&[7.5, 0.5]));
    }
}
#[test]
fn alpha_ramp_does_not_become_a_path() {
    let drawing = art(&[".xxx.", "xXXXx", ".xxx."]);
    assert!(drawing.segments.is_empty());
    assert!(drawing.soft(7));
}
#[test]
fn strokes_touching_any_edge_can_be_traced() {
    for s in 1..=5 {
        let max = if s <= 3 { 1 << (s * s) } else { 2048 };
        for bits in 0u32..max {
            let src: Vec<_> = (0..s * s)
                .map(|i| if bits & (1 << i) == 0 { 0 } else { RED })
                .collect();
            let a = LineArt::analyse(&Arc::new(src.clone()), s, s);
            for path in a.segments {
                assert_eq!(src[path.start as usize], RED);
                assert_eq!(src[path.end as usize], RED);
            }
        }
    }
}

#[test]
fn only_matching_open_collinear_ends_form_a_protected_break() {
    assert_eq!(art(&["XXX.XXX"]).gaps, vec![[2, 4]]);
    for rows in [
        [".......", "..X.X..", "......."],
        ["...X...", "XXX.XXX", "...X..."],
        [".......", "XXX.WWW", "......."],
        ["..X.X..", "XXX.XXX", "......."],
    ] {
        assert!(art(&rows).gaps.is_empty());
    }
}

#[test]
fn an_eight_bit_palette_keeps_dither_but_detects_continuous_colour_ramps() {
    const W: usize = 256;
    let pixels = |f: fn(usize, usize) -> u32| {
        Arc::new((0..W * 8).map(|i| f(i % W, i / W)).collect::<Vec<_>>())
    };
    let dither = pixels(|x, y| {
        let k = ((x * 71 + 37 * y) % 256) as u32;
        0xff505050 + ((k & 7) << 16) + (((k >> 3) & 7) << 8) + (k >> 6)
    });
    let art = LineArt::analyse(&dither, W, 8);
    assert!(!(0..dither.len()).any(|i| art.soft(i)));
    let gray = pixels(|x, _| 0xff000000 | x as u32 * 0x010101);
    let art = LineArt::analyse(&gray, W, 8);
    assert!((2..W - 2).all(|x| art.soft(4 * W + x)));
}

#[test]
fn a_divider_is_a_path_between_different_fills() {
    let filled = art(&["WWWWWWW", "WWWWWWW", "XXXXXXX", ".......", "......."]);
    assert!(filled.has_dividers);
    assert!(filled.divider(17));
    assert!(!filled.divider(10));
    assert_eq!(filled.segments.len(), 1);
    for image in [
        [".......", ".......", "XXXXXXX", ".......", "......."],
        ["WWWWWWW", "WWWWWWW", "WXXXXXW", "WWWWWWW", "WWWWWWW"],
        ["WWWWWWW", "WWWWWWW", "...X...", ".......", "......."],
    ] {
        assert!(!art(&image).has_dividers);
    }
}
