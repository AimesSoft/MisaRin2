use super::*;

#[test]
fn wash_across_strip_boundaries_matches_one_full_pass() {
    const W: u32 = 277;
    const H: u32 = 491;
    let style = Style {
        color: 0xff872f6d,
        shape: 0,
        aa: 3,
        pixel: false,
        erase: false,
        wash: true,
        creamy: true,
        opacity: 0.83,
        hfade: 0.64,
        vfade: 0.76,
        blend: 0,
        connect: true,
        spacing: 0.22,
    };
    // Use a slanted stroke on a nonuniform background. A new strip may
    // have a different origin and stride. Its first tip has to blend using
    // the opacity state of all earlier tips, including those outside it.
    let stroke = Stroke::new(
        style,
        (0..=160)
            .map(|i| Tip {
                x: 40. + i as f32 * 0.75,
                y: 32. + i as f32 * 2.5,
                radius: 10. + (i % 7) as f32 * 0.5,
                opacity: 0.1 + (i % 13) as f32 / 16.,
                flow: 0.6,
                ratio: 0.8,
                angle: 0.4,
                softness: 0.9,
            })
            .collect(),
        vec![],
        None,
    );
    let m = Affine2D::translation(18., 16.).mul(Affine2D::rotation(-0.125));
    let mut full = (0..(W * H))
        .map(|i| 0x91203040 + (i % 121))
        .collect::<Vec<u32>>();
    let mut strips = full.clone();
    let tips = stroke
        .tips
        .iter()
        .map(|d| d.transform(m, style))
        .collect::<Vec<_>>();
    let mut wash = FlatBrushWashStore::from_pixels(&full, W, H);
    assert!(cpu_brush_draw_dabs_wash_ex(
        full.as_mut_slice(),
        W,
        H,
        &tips,
        style.color,
        style.opacity,
        style.shape,
        style.aa,
        false,
        style.creamy,
        None,
        None,
        false,
        0.,
        0.,
        0.,
        0.,
        0,
        None,
        &BrushRenderExtras::default(),
        &mut wash
    ));
    let mut target = Target {
        pixels: &mut strips,
        w: W as usize,
        h: H as usize,
        rect: (0, 0, W, H),
        page: None,
    };
    stroke.draw(
        &mut target,
        m,
        Rect2D::from_ltwh(0., 0., W as f64, H as f64),
        &gaps::Breaks::default(),
    );
    for (i, (&a, &b)) in full.iter().zip(&strips).enumerate() {
        assert_eq!(a, b, "pixel {},{} differs", i % W as usize, i / W as usize);
    }
}
