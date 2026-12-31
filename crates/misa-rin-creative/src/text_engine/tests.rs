use super::font_db::shared_system_font_db;
use super::raster::apply_synthetic_bold_alpha;
use super::*;

#[cfg(not(target_family = "wasm"))]
#[test]
fn batch_registration_keeps_system_faces_private_and_in_order() {
    let shared = shared_system_font_db();
    let mut batch = TextEngine::new_with_system_fonts();
    batch.add_font_batch([]);
    assert!(Arc::ptr_eq(&batch.db, &shared));
    let system_faces = shared.faces().count();
    let mut individual = TextEngine::new_with_system_fonts();
    let mut fonts = vec![Vec::new()];
    // Use small installed fonts when available. Include malformed data
    // between valid files to exercise continuation after a parse error.
    for face in shared.faces() {
        if let Some(Some(data)) = shared.with_face_data(face.id, |bytes, _| {
            (bytes.len() < 2_000_000).then(|| bytes.to_vec())
        }) {
            fonts.push(data);
            fonts.push(vec![0, 1, 2]);
            if fonts.len() >= 5 {
                break;
            }
        }
    }
    let have_font = fonts.len() > 1;
    for bytes in &fonts {
        individual.add_font_bytes(bytes.clone());
    }
    batch.add_font_batch(fonts);
    assert_eq!(shared.faces().count(), system_faces);
    if have_font {
        assert!(batch.db.faces().count() > system_faces);
    }
    assert_eq!(batch.available_families(), individual.available_families());
    assert_eq!(batch.preferred_cjk_ids, individual.preferred_cjk_ids);
    assert_eq!(batch.preferred_latin_ids, individual.preferred_latin_ids);
    assert_eq!(batch.all_face_ids, individual.all_face_ids);
    let mut expected: Vec<_> = batch.db.faces().collect();
    expected
        .sort_by_key(|f| f.style != fontdb::Style::Normal || f.weight != fontdb::Weight::NORMAL);
    let ids: Vec<_> = expected.iter().map(|f| f.id).collect();
    assert_eq!(batch.all_face_ids, ids);
}

fn count_nonzero_alpha(bmp: &RenderedTextBitmap) -> usize {
    bmp.pixels.chunks_exact(4).filter(|px| px[3] > 0).count()
}

fn sum_alpha(bmp: &RenderedTextBitmap) -> u64 {
    bmp.pixels.chunks_exact(4).map(|px| px[3] as u64).sum()
}

#[test]
fn test_horizontal_text_with_stroke_and_cjk() {
    let mut engine = TextEngine::new_with_system_fonts();
    let data = CanvasTextData {
        text: "你好世界\nHello Manga!".to_string(),
        origin_x: 20.0,
        origin_y: 30.0,
        font_size: 32.0,
        color: [20, 20, 20, 255],
        line_height: 1.3,
        letter_spacing: 2.0,
        align: CanvasTextAlign::Center,
        orientation: CanvasTextOrientation::Horizontal,
        antialias: true,
        stroke_enabled: true,
        stroke_width: 3.0,
        stroke_color: [255, 255, 255, 255],
        ..Default::default()
    };

    let bmp = engine
        .rasterize(&data)
        .expect("horizontal rasterize failed");
    assert!(bmp.width > 40 && bmp.height > 40);
    assert_eq!(bmp.pixels.len(), (bmp.width * bmp.height * 4) as usize);
    let filled = count_nonzero_alpha(&bmp);
    assert!(
        filled > 200,
        "expected substantial painted pixels, got {filled}"
    );

    // 检查同时存在白色描边像素与深色正文像素
    let has_stroke_white = bmp
        .pixels
        .chunks_exact(4)
        .any(|p| p[3] > 200 && p[0] > 230 && p[1] > 230 && p[2] > 230);
    let has_fill_dark = bmp
        .pixels
        .chunks_exact(4)
        .any(|p| p[3] > 200 && p[0] < 60 && p[1] < 60 && p[2] < 60);
    assert!(has_stroke_white, "expected visible white stroke pixels");
    assert!(has_fill_dark, "expected visible dark fill pixels");
}

#[test]
fn test_vertical_manga_text_and_hard_edge_no_antialias() {
    let mut engine = TextEngine::new_with_system_fonts();
    let data = CanvasTextData {
        text: "「漫画竖排测试。」\n第二列AB".to_string(),
        font_size: 28.0,
        color: [0, 0, 0, 255],
        line_height: 1.25,
        letter_spacing: 1.0,
        orientation: CanvasTextOrientation::Vertical,
        antialias: false,
        stroke_enabled: true,
        stroke_width: 2.0,
        stroke_color: [255, 0, 0, 255],
        ..Default::default()
    };

    let bmp = engine.rasterize(&data).expect("vertical rasterize failed");
    assert!(
        bmp.height > bmp.width,
        "vertical manga text should be taller than wide"
    );
    assert!(count_nonzero_alpha(&bmp) > 150);

    // 关闭抗锯齿时，所有像素 Alpha 必须为二值 0 或 255
    for px in bmp.pixels.chunks_exact(4) {
        assert!(
            px[3] == 0 || px[3] == 255,
            "non-antialiased text must produce binary alpha, got {}",
            px[3]
        );
    }
}

#[test]
fn test_font_size_max_and_bold_italic_underline_strikethrough() {
    assert_eq!(TEXT_FONT_SIZE_MAX, 1000.0);
    let big = CanvasTextData {
        font_size: 800.0,
        ..Default::default()
    };
    assert_eq!(big.clamped_font_size(), 800.0);

    let mut engine = TextEngine::new_with_system_fonts();
    let base = CanvasTextData {
        text: "Hello 世界".to_string(),
        font_size: 36.0,
        color: [0, 0, 0, 255],
        ..Default::default()
    };
    let base_bmp = engine.rasterize(&base).unwrap();
    let base_alpha = sum_alpha(&base_bmp);

    // 粗体应增加墨量
    let bold_data = CanvasTextData {
        bold: true,
        ..base.clone()
    };
    let bold_bmp = engine.rasterize(&bold_data).unwrap();
    assert!(
        sum_alpha(&bold_bmp) > base_alpha,
        "bold text should have more inked alpha than regular"
    );

    // 下划线 + 删除线应增加墨量，且描边应包住装饰线
    let deco_data = CanvasTextData {
        underline: true,
        strikethrough: true,
        stroke_enabled: true,
        stroke_width: 2.0,
        stroke_color: [255, 0, 0, 255],
        ..base.clone()
    };
    let deco_bmp = engine.rasterize(&deco_data).unwrap();
    assert!(sum_alpha(&deco_bmp) > base_alpha);
    let has_red_stroke = deco_bmp
        .pixels
        .chunks_exact(4)
        .any(|p| p[3] > 200 && p[0] > 220 && p[1] < 40 && p[2] < 40);
    assert!(has_red_stroke);

    // 合成斜体方向校验：对竖杆字符 'I'，上半部质心 X 必须大于下半部质心 X（向右前倾 '/'）
    let synth_italic_test = CanvasTextData {
        text: "I".to_string(),
        font_size: 80.0,
        font_family: "NonExistentFamilyFallback".to_string(),
        italic: true,
        ..Default::default()
    };
    let italic_bmp = engine.rasterize(&synth_italic_test).unwrap();
    let mid_y = italic_bmp.height / 2;
    let mut top_wx = 0.0_f64;
    let mut top_w = 0.0_f64;
    let mut bot_wx = 0.0_f64;
    let mut bot_w = 0.0_f64;
    for y in 0..italic_bmp.height {
        for x in 0..italic_bmp.width {
            let a = italic_bmp.pixels[((y * italic_bmp.width + x) * 4 + 3) as usize] as f64;
            if a > 0.0 {
                if y < mid_y {
                    top_wx += x as f64 * a;
                    top_w += a;
                } else {
                    bot_wx += x as f64 * a;
                    bot_w += a;
                }
            }
        }
    }
    assert!(top_w > 0.0 && bot_w > 0.0);
    let top_cx = top_wx / top_w;
    let bot_cx = bot_wx / bot_w;
    assert!(
        top_cx > bot_cx + 1.0,
        "italic glyph top ({top_cx:.2}) should lean right of bottom ({bot_cx:.2})"
    );

    // 竖排下划线 + 删除线也应正常增加墨量
    let vert_base = CanvasTextData {
        text: "竖排装饰".to_string(),
        font_size: 32.0,
        orientation: CanvasTextOrientation::Vertical,
        ..Default::default()
    };
    let vert_deco = CanvasTextData {
        underline: true,
        strikethrough: true,
        ..vert_base.clone()
    };
    assert!(
        sum_alpha(&engine.rasterize(&vert_deco).unwrap())
            > sum_alpha(&engine.rasterize(&vert_base).unwrap())
    );
}

#[test]
fn test_word_wrap_horizontal_and_auto_column_wrap_vertical() {
    let mut engine = TextEngine::new_with_system_fonts();

    // 横排词级换行：拉丁单词不应被腰斩
    let h_data = CanvasTextData {
        text: "Hello world manga".to_string(),
        font_size: 24.0,
        max_width: Some(120.0),
        box_height: Some(200.0),
        ..Default::default()
    };
    let h_geom = engine.layout_geometry(&h_data);
    assert!(
        h_geom.lines.len() >= 2,
        "expected word wrap into multiple lines, got {}",
        h_geom.lines.len()
    );
    assert!(h_geom.box_width >= 120.0);
    assert!(h_geom.box_height >= 200.0);
    // 第一行不应在 "world" 中间截断（应在 "Hello " 之后断行）
    let first_slice = &h_data.text[h_geom.lines[0].byte_start..h_geom.lines[0].byte_end];
    assert!(
        first_slice.trim_end() == "Hello" || first_slice.trim_end() == "Hello world",
        "unexpected word wrap boundary: {first_slice:?}"
    );

    // 竖排区域高度自动换列：超出 box_height 时换到左侧下一列
    let v_data = CanvasTextData {
        text: "甲乙丙丁戊己庚辛".to_string(),
        font_size: 30.0,
        line_height: 1.2,
        orientation: CanvasTextOrientation::Vertical,
        box_height: Some(100.0),
        max_width: Some(200.0),
        ..Default::default()
    };
    let v_geom = engine.layout_geometry(&v_data);
    assert!(
        v_geom.lines.len() >= 2,
        "expected vertical auto column wrap, got {} cols",
        v_geom.lines.len()
    );
    assert!(v_geom.box_width >= 200.0);
    assert!(v_geom.box_height >= 100.0);
    // 第 0 列在最右侧，第 1 列在其左侧
    assert!(
        v_geom.lines[0].rect[0] > v_geom.lines[1].rect[0],
        "col 0 (x={}) should be to the right of col 1 (x={})",
        v_geom.lines[0].rect[0],
        v_geom.lines[1].rect[0]
    );
}

#[test]
fn test_rotation_rendering_and_zero_rotation_compat() {
    let mut engine = TextEngine::new_with_system_fonts();
    let data_zero = CanvasTextData {
        text: "ROTATE TEST".to_string(),
        origin_x: 100.0,
        origin_y: 80.0,
        font_size: 36.0,
        color: [10, 20, 30, 255],
        rotation_deg: 0.0,
        ..Default::default()
    };
    let (bmp0, geom0) = engine.rasterize_with_geometry(&data_zero).unwrap();
    assert!(bmp0.width > bmp0.height);

    // 旋转 90° 后，宽高应近似互换
    let data_90 = CanvasTextData {
        rotation_deg: 90.0,
        ..data_zero.clone()
    };
    let (bmp90, geom90) = engine.rasterize_with_geometry(&data_90).unwrap();
    assert!(
        bmp90.height > bmp90.width,
        "90-deg rotated horizontal text should become taller ({}x{})",
        bmp90.width,
        bmp90.height
    );
    assert!(count_nonzero_alpha(&bmp90) > 100);

    // 旋转 + 非抗锯齿仍保持二值 Alpha
    let data_45_hard = CanvasTextData {
        rotation_deg: 45.0,
        antialias: false,
        ..data_zero.clone()
    };
    let bmp45 = engine.rasterize(&data_45_hard).unwrap();
    for px in bmp45.pixels.chunks_exact(4) {
        assert!(px[3] == 0 || px[3] == 255);
    }

    // local_to_canvas <-> canvas_to_local 往返精度
    let pt = geom90.local_to_canvas(12.5, 18.25);
    let back = geom90.canvas_to_local(pt[0], pt[1]);
    assert!((back[0] - 12.5).abs() < 1e-3 && (back[1] - 18.25).abs() < 1e-3);

    // 旋转控点距离顶部中点严格等于 rotate_offset_canvas
    let handles = geom90.handles_canvas(28.0);
    assert_eq!(handles.len(), 9);
    let north = handles
        .iter()
        .find(|h| h.kind == TextHandleKind::North)
        .unwrap()
        .pos;
    let rot = handles
        .iter()
        .find(|h| h.kind == TextHandleKind::Rotate)
        .unwrap()
        .pos;
    let dist = ((rot[0] - north[0]).powi(2) + (rot[1] - north[1]).powi(2)).sqrt();
    assert!(
        (dist - 28.0).abs() < 1e-3,
        "rotate handle distance was {dist}"
    );
    assert_eq!(geom0.box_corners_canvas().len(), 4);
}

#[test]
fn test_horizontal_geometry_hit_test_caret_selection_preedit_and_cross_line() {
    let mut engine = TextEngine::new_with_system_fonts();
    let data = CanvasTextData {
        text: "Hello\n\nWorld!".to_string(),
        origin_x: 50.0,
        origin_y: 40.0,
        font_size: 28.0,
        rotation_deg: 25.0,
        ..Default::default()
    };
    let geom = engine.layout_geometry(&data);
    assert_eq!(geom.lines.len(), 3);
    assert_eq!(geom.line_bounds_for_offset(0), (0, 5));
    assert_eq!(geom.line_bounds_for_offset(6), (6, 6)); // 空行
    assert_eq!(geom.line_bounds_for_offset(7), (7, 13));

    // 命中测试：点击首字左半格 -> 0，右半格 -> 1（含旋转！）
    let c0 = &geom.lines[0].cells[0];
    let left_pt =
        geom.local_to_canvas(c0.rect[0] + c0.rect[2] * 0.2, c0.rect[1] + c0.rect[3] * 0.5);
    let right_pt =
        geom.local_to_canvas(c0.rect[0] + c0.rect[2] * 0.8, c0.rect[1] + c0.rect[3] * 0.5);
    assert_eq!(geom.hit_test_canvas(left_pt[0], left_pt[1]), 0);
    assert_eq!(geom.hit_test_canvas(right_pt[0], right_pt[1]), 1);

    // 点击行末右侧外部 -> 返回该行 byte_end (5)
    let after_l0 = geom.local_to_canvas(geom.box_width + 40.0, geom.lines[0].rect[1] + 5.0);
    assert_eq!(geom.hit_test_canvas(after_l0[0], after_l0[1]), 5);

    // 跨行移动（经过空行仍保留 preferred_axis）
    let (at_empty, axis) = geom.move_cross_line(3, 1, None);
    assert_eq!(at_empty, 6);
    let (at_line2, _) = geom.move_cross_line(at_empty, 1, Some(axis));
    assert!(at_line2 > 7 && at_line2 <= 13);

    // 跨多行选区 quads（包含空行）
    let quads = geom.selection_quads_canvas(2, 10);
    assert_eq!(quads.len(), 3);

    // IME 预编辑下划线
    let preedit = geom.preedit_underlines_canvas(7, 12);
    assert_eq!(preedit.len(), 1);

    // 空文本几何与光标永不失败
    let empty = CanvasTextData {
        text: String::new(),
        origin_x: 15.0,
        origin_y: 25.0,
        font_size: 32.0,
        max_width: Some(240.0),
        box_height: Some(120.0),
        ..Default::default()
    };
    let empty_geom = engine.layout_geometry(&empty);
    assert_eq!(empty_geom.box_width, 240.0);
    assert_eq!(empty_geom.box_height, 120.0);
    let (p0, p1) = empty_geom.caret_segment_canvas(0);
    assert!((p0[0] - 15.0).abs() < 1e-3);
    assert!(p1[1] - p0[1] >= 30.0);
}

#[test]
fn test_vertical_geometry_hit_test_caret_selection_and_cross_column() {
    let mut engine = TextEngine::new_with_system_fonts();
    let data = CanvasTextData {
        text: "甲乙丙\n丁戊己".to_string(),
        origin_x: 100.0,
        origin_y: 60.0,
        font_size: 30.0,
        orientation: CanvasTextOrientation::Vertical,
        ..Default::default()
    };
    let geom = engine.layout_geometry(&data);
    assert!(geom.vertical);
    assert_eq!(geom.lines.len(), 2);
    // 第 0 列在最右侧
    assert!(geom.lines[0].rect[0] > geom.lines[1].rect[0]);

    // 竖排上半格 / 下半格命中测试
    let c0 = &geom.lines[0].cells[0]; // '甲' (0..3)
    let top_pt = geom.local_to_canvas(c0.rect[0] + c0.rect[2] * 0.5, c0.rect[1] + c0.rect[3] * 0.2);
    let bot_pt = geom.local_to_canvas(c0.rect[0] + c0.rect[2] * 0.5, c0.rect[1] + c0.rect[3] * 0.8);
    assert_eq!(geom.hit_test_canvas(top_pt[0], top_pt[1]), 0);
    assert_eq!(geom.hit_test_canvas(bot_pt[0], bot_pt[1]), "甲".len());

    // 竖排光标为横线
    let (cp0, cp1) = geom.caret_segment_canvas("甲".len());
    assert!((cp0[1] - cp1[1]).abs() < 1e-3);
    assert!((cp1[0] - cp0[0] - 30.0).abs() < 1e-3);

    // 竖排向左（delta_lines = +1）移动至下一列，保持 Y 位置
    let col0_second = "甲".len(); // 第 0 列第 2 字 '乙' 起点
    let (col1_target, axis_y) = geom.move_cross_line(col0_second, 1, None);
    let col1_expected = "甲乙丙\n丁".len(); // 第 1 列第 2 字 '戊' 起点
    assert_eq!(col1_target, col1_expected);
    let (back_col0, _) = geom.move_cross_line(col1_target, -1, Some(axis_y));
    assert_eq!(back_col0, col0_second);

    // 竖排跨列选区与右侧预编辑下划线
    let quads = geom.selection_quads_canvas(3, "甲乙丙\n丁戊".len());
    assert_eq!(quads.len(), 2);
    let preedit = geom.preedit_underlines_canvas(0, "甲乙".len());
    assert_eq!(preedit.len(), 1);
    // 预编辑线应在列右侧（x == col0.x + col0.w）
    let expected_x = data.origin_x + geom.lines[0].rect[0] + geom.lines[0].rect[2];
    assert!((preedit[0].0[0] - expected_x).abs() < 1e-3);
    assert!(preedit[0].1[1] > preedit[0].0[1]);
}

#[test]
fn test_word_char_and_utf16_navigation_helpers() {
    let s = "Hello 世界! foo_bar\nA😀B";
    // prev/next char
    let p_world = "Hello ".len();
    let after_shi = next_char_offset(s, p_world);
    assert_eq!(&s[p_world..after_shi], "世");
    assert_eq!(prev_char_offset(s, after_shi), p_world);

    // word bounds
    assert_eq!(word_bounds_at(s, 2), (0, 5)); // "Hello"
    assert_eq!(
        word_bounds_at(s, p_world),
        (p_world, p_world + "世界".len())
    );
    let foo_pos = s.find("foo_bar").unwrap();
    assert_eq!(word_bounds_at(s, foo_pos + 3), (foo_pos, foo_pos + 7));

    // prev/next word
    let n1 = next_word_offset("hello world  foo", 0);
    assert_eq!(n1, 5);
    let n2 = next_word_offset("hello world  foo", n1);
    assert_eq!(n2, 11);
    let n3 = next_word_offset("hello world  foo", n2);
    assert_eq!(n3, 16);
    assert_eq!(prev_word_offset("hello world  foo", 16), 13);
    assert_eq!(prev_word_offset("hello world  foo", 13), 6);
    assert_eq!(prev_word_offset("hello world  foo", 6), 0);

    // UTF-8 <-> UTF-16 含 CJK 与 Emoji 代理对
    let mixed = "A你😀B";
    assert_eq!(utf8_offset_to_utf16(mixed, 0), 0);
    assert_eq!(utf8_offset_to_utf16(mixed, 1), 1);
    assert_eq!(utf8_offset_to_utf16(mixed, 4), 2);
    assert_eq!(utf8_offset_to_utf16(mixed, 8), 4);
    assert_eq!(utf8_offset_to_utf16(mixed, 9), 5);

    assert_eq!(utf16_offset_to_utf8(mixed, 0), 0);
    assert_eq!(utf16_offset_to_utf8(mixed, 1), 1);
    assert_eq!(utf16_offset_to_utf8(mixed, 2), 4);
    assert_eq!(utf16_offset_to_utf8(mixed, 3), 4); // 代理对中点安全回退至边界
    assert_eq!(utf16_offset_to_utf8(mixed, 4), 8);
    assert_eq!(utf16_offset_to_utf8(mixed, 5), 9);
    assert_eq!(utf16_offset_to_utf8(mixed, 99), 9);
}

#[test]
fn test_synthetic_italic_bold_empty_engine_and_wrap_edge_cases() {
    let mut engine = TextEngine::new_with_system_fonts();

    // 1. 直接验证合成斜体路径（在缺失真斜体的 CJK 字符上触发 synth_italic = true，且顶部向右倾斜 '/'）
    let resolved = engine
        .resolve_glyph_face_styled('中', None, false, true)
        .expect("CJK glyph should resolve");
    let (fid, gid, _, is_synth_italic) = resolved;
    let synth_glyph = engine
        .rasterize_glyph(fid, gid, 80.0, true, false, true, true)
        .expect("synth italic glyph");
    assert!(synth_glyph.width > 0 && synth_glyph.height > 0);
    let mid_y = synth_glyph.height / 2;
    let (mut top_wx, mut top_w, mut bot_wx, mut bot_w) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for y in 0..synth_glyph.height {
        for x in 0..synth_glyph.width {
            let a = synth_glyph.alpha[(y * synth_glyph.width + x) as usize] as f64;
            if a > 0.0 {
                if y < mid_y {
                    top_wx += x as f64 * a;
                    top_w += a;
                } else {
                    bot_wx += x as f64 * a;
                    bot_w += a;
                }
            }
        }
    }
    assert!(
        top_wx / top_w > bot_wx / bot_w + 1.0,
        "synthetic italic (synth_flag={is_synth_italic}) must lean right"
    );

    // 2. 直接验证合成粗体 max-union 水平偏置
    let src = vec![0, 255, 0, 0, 255, 0]; // 3x2 竖线
    let (bw, bh, bold_alpha) = apply_synthetic_bold_alpha(&src, 3, 2, 1.4, true);
    assert_eq!((bw, bh), (5, 2));
    assert_eq!(bold_alpha[1], 255);
    assert_eq!(bold_alpha[2], 255);
    assert!(bold_alpha[3] > 80 && bold_alpha[3] < 130); // 0.4 分数边缘平滑

    // 3. 空字体库下 layout_geometry 永不失败
    let mut empty_engine = TextEngine::new_empty();
    let g_empty_h = empty_engine.layout_geometry(&CanvasTextData {
        text: String::new(),
        font_size: 24.0,
        max_width: Some(180.0),
        box_height: Some(90.0),
        ..Default::default()
    });
    assert_eq!(g_empty_h.box_width, 180.0);
    assert_eq!(g_empty_h.box_height, 90.0);
    assert_eq!(g_empty_h.lines.len(), 1);

    let g_empty_v = empty_engine.layout_geometry(&CanvasTextData {
        text: String::new(),
        font_size: 24.0,
        orientation: CanvasTextOrientation::Vertical,
        max_width: Some(150.0),
        box_height: Some(200.0),
        ..Default::default()
    });
    assert!(g_empty_v.vertical);
    assert_eq!(g_empty_v.box_width, 150.0);
    assert_eq!(g_empty_v.box_height, 200.0);

    // 4. 连字符断行、超长单词强制断行、CJK 按字断行
    let hyphen = CanvasTextData {
        text: "auto-wrap".to_string(),
        font_size: 24.0,
        max_width: Some(80.0),
        ..Default::default()
    };
    let gh = engine.layout_geometry(&hyphen);
    assert_eq!(gh.lines.len(), 2);
    assert_eq!(
        &hyphen.text[gh.lines[0].byte_start..gh.lines[0].byte_end],
        "auto-"
    );
    assert_eq!(
        &hyphen.text[gh.lines[1].byte_start..gh.lines[1].byte_end],
        "wrap"
    );

    let long_word = CanvasTextData {
        text: "ABCDEFGHIJKLMN".to_string(),
        font_size: 24.0,
        max_width: Some(75.0),
        ..Default::default()
    };
    let glw = engine.layout_geometry(&long_word);
    assert!(glw.lines.len() >= 3, "super-long word should char-break");

    let cjk_wrap = CanvasTextData {
        text: "你好世界测试".to_string(),
        font_size: 24.0,
        max_width: Some(75.0),
        ..Default::default()
    };
    let gcjk = engine.layout_geometry(&cjk_wrap);
    assert!(gcjk.lines.len() >= 2, "CJK text should wrap by char");

    // 5. CanvasTextData serde 默认字段兼容
    let legacy_json = r#"{
        "text": "abc",
        "origin_x": 0.0,
        "origin_y": 0.0,
        "font_size": 24.0,
        "font_family": "",
        "color": [0, 0, 0, 255],
        "line_height": 1.2,
        "letter_spacing": 0.0,
        "max_width": null,
        "align": "left",
        "orientation": "horizontal",
        "antialias": true,
        "stroke_enabled": false,
        "stroke_width": 2.0,
        "stroke_color": [255, 255, 255, 255]
    }"#;
    let parsed: CanvasTextData = serde_json::from_str(legacy_json).expect("legacy serde");
    assert!(!parsed.bold && !parsed.italic && !parsed.underline && !parsed.strikethrough);
    assert_eq!(parsed.rotation_deg, 0.0);
    assert_eq!(parsed.box_height, None);
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn find_ios_simulator_hvgl_pingfang() -> Option<std::path::PathBuf> {
    let volumes = std::path::Path::new("/Library/Developer/CoreSimulator/Volumes");
    let entries = std::fs::read_dir(volumes).ok()?;
    for entry in entries.flatten() {
        let profiles = entry
            .path()
            .join("Library/Developer/CoreSimulator/Profiles/Runtimes");
        let Ok(runtimes) = std::fs::read_dir(profiles) else {
            continue;
        };
        for rt in runtimes.flatten() {
            let candidate = rt.path().join(
                "Contents/Resources/RuntimeRoot/System/Library/PrivateFrameworks/FontServices.framework/CorePrivate/PingFangUI.ttc",
            );
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[test]
fn apple_ct_matches_swash_orientation_and_baseline() {
    let mut engine = TextEngine::new_with_system_fonts();
    let (fid, _, _) = engine
        .query_family_styled("Helvetica Neue", false, false)
        .or_else(|| engine.query_family_styled("Helvetica", false, false))
        .or_else(|| engine.query_family_styled("Arial", false, false))
        .expect("expected a standard Latin font on Apple platform");
    let cached = engine.load_face_data(fid).expect("load face data");
    assert!(
        cached.has_swash_outlines,
        "standard Latin font should have swash outlines"
    );

    let font_size = 48.0;
    for ch in ['A', 'p', 'b', 'g'] {
        let (_, gid) = engine
            .resolve_glyph_face_styled(ch, Some((fid, false, false)), false, false)
            .map(|(id, g, _, _)| (id, g))
            .expect("resolve glyph");
        let swash_g = engine
            .rasterize_glyph(fid, gid, font_size, true, false, false, true)
            .expect("swash glyph");
        let ct_g = engine
            .apple_ct
            .rasterize_glyph(
                &engine.db,
                fid,
                &cached.data,
                Some(ch),
                gid,
                font_size,
                true,
                false,
                false,
                true,
            )
            .expect("CoreText glyph");

        assert!(ct_g.width > 0 && ct_g.height > 0);
        let swash_nz = swash_g.alpha.iter().filter(|&&a| a > 0).count();
        let ct_nz = ct_g.alpha.iter().filter(|&&a| a > 0).count();
        assert!(ct_nz > swash_nz / 3 && ct_nz < swash_nz * 3);
        assert!(
            (ct_g.advance - swash_g.advance).abs() <= 2.5,
            "advance mismatch for '{ch}': ct={} swash={}",
            ct_g.advance,
            swash_g.advance
        );

        // 检查墨水在相对基线坐标系中的垂直重心，确保无上下翻转或基线错位
        let centroid_y_above_baseline = |g: &super::raster::RasterizedGlyph| -> f64 {
            let mut sum_y = 0.0f64;
            let mut sum_a = 0.0f64;
            for row in 0..g.height as usize {
                let y_above = (g.top as f64) - (row as f64 + 0.5);
                for col in 0..g.width as usize {
                    let a = g.alpha[row * g.width as usize + col] as f64;
                    sum_y += y_above * a;
                    sum_a += a;
                }
            }
            sum_y / sum_a.max(1.0)
        };
        let swash_cy = centroid_y_above_baseline(&swash_g);
        let ct_cy = centroid_y_above_baseline(&ct_g);
        assert!(
            (ct_cy - swash_cy).abs() <= 3.0,
            "vertical centroid mismatch for '{ch}': ct={ct_cy:.2} swash={swash_cy:.2}"
        );
    }

    // 验证合成斜体倾斜方向：顶部重心 X > 底部重心 X（与 swash 一致）
    let (_, gid_i) = engine
        .resolve_glyph_face_styled('I', Some((fid, false, false)), false, false)
        .map(|(id, g, _, _)| (id, g))
        .expect("resolve 'I'");
    let ct_italic = engine
        .apple_ct
        .rasterize_glyph(
            &engine.db,
            fid,
            &cached.data,
            Some('I'),
            gid_i,
            64.0,
            true,
            false,
            true,
            true,
        )
        .expect("CoreText italic 'I'");
    let top_rows = (ct_italic.height as usize / 3).max(1);
    let bot_start = (ct_italic.height as usize * 2 / 3).min(ct_italic.height as usize - 1);
    let mean_x = |rows: std::ops::Range<usize>| -> f64 {
        let mut sx = 0.0;
        let mut sa = 0.0;
        for r in rows {
            for c in 0..ct_italic.width as usize {
                let a = ct_italic.alpha[r * ct_italic.width as usize + c] as f64;
                sx += (c as f64) * a;
                sa += a;
            }
        }
        sx / sa.max(1.0)
    };
    assert!(
        mean_x(0..top_rows) > mean_x(bot_start..ct_italic.height as usize) + 1.5,
        "CoreText italic should slant top to the right"
    );
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[test]
fn apple_hvgl_pingfang_ui_renders_visible_cjk_and_latin() {
    let Some(pf_path) = find_ios_simulator_hvgl_pingfang() else {
        return;
    };

    let mut engine = TextEngine::new_empty();
    engine.add_font_files([pf_path]);
    assert_eq!(engine.system_ui_font_family("zh-Hans"), "PingFang SC");

    let (pf_id, _, _) = engine
        .query_family_styled("PingFang SC", false, false)
        .expect("PingFang SC should exist in PingFangUI.ttc");
    let face = engine.load_face_data(pf_id).expect("load PingFangUI face");
    assert!(
        !face.has_swash_outlines,
        "iOS 18+/26+ PingFangUI.ttc uses hvgl and should lack swash outlines"
    );

    let regular_data = CanvasTextData {
        text: "图层 · 3 正片叠底 65% Brush".to_string(),
        font_family: "PingFang SC".to_string(),
        font_size: 24.0,
        color: [255, 255, 255, 255],
        antialias: true,
        ..Default::default()
    };
    let regular_bmp = engine
        .rasterize(&regular_data)
        .expect("hvgl PingFang SC regular rasterize");
    let regular_nz = count_nonzero_alpha(&regular_bmp);
    assert!(
        regular_nz > 800,
        "expected visible CJK + Latin ink pixels from hvgl PingFangUI.ttc, got {regular_nz}"
    );

    let mut bold_data = regular_data.clone();
    bold_data.bold = true;
    let bold_bmp = engine
        .rasterize(&bold_data)
        .expect("hvgl PingFang SC bold rasterize");
    assert!(
        sum_alpha(&bold_bmp) > sum_alpha(&regular_bmp),
        "bold hvgl PingFang SC should have heavier ink than regular"
    );

    // 验证逐个常用简体字与 ASCII 字符均有可见墨水（防止局部缺字或隐形）
    for sample in ["图", "层", "滤", "笔", "A", "9", "%"] {
        let one = CanvasTextData {
            text: sample.to_string(),
            font_family: "PingFang SC".to_string(),
            font_size: 20.0,
            color: [255, 255, 255, 255],
            antialias: true,
            ..Default::default()
        };
        let bmp = engine.rasterize(&one).expect("single glyph rasterize");
        assert!(
            count_nonzero_alpha(&bmp) > 15,
            "character '{sample}' rendered invisible with hvgl PingFangUI.ttc"
        );
    }
}
