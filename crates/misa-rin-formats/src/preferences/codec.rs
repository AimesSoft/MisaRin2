use crate::brush_library::BrushShape;

use super::app::{
    clamp_autosave_threshold_mb, clamp_finite, decode_history_limit, decode_new_canvas_dimension,
    round_bucket_pattern_size, round_bucket_plaid_angle_deg, round_bucket_plaid_tile_size,
    sanitize_bucket_plaid_preset_id,
};
use super::*;

impl AppPreferences {
    /// 编码为当前版本的 `.rinconfig`（保留 v1–v59 历史字段偏移，v60 追加格纹参数与变长预设 ID）。
    pub fn encode(&self) -> Vec<u8> {
        let mut p = self.clone();
        p.sanitize();

        let history = p.history_limit;
        let stroke_width = encode_pen_stroke_width(p.pen_stroke_width);
        let spray_width = p.spray_stroke_width.round().clamp(1.0, 5000.0) as u16;
        let eraser_width = p.eraser_stroke_width.round().clamp(1.0, 5000.0) as u16;
        // Small diameters use half-pixel steps on the size track.
        let [grab_lo, grab_hi] = ((p.grab_stroke_width * 2.0) as u16).to_le_bytes();
        let liquify_width = p.liquify_stroke_width.round().clamp(8.0, 500.0) as u16;
        let smudge_width = p.smudge_stroke_width.round().clamp(8.0, 500.0) as u16;

        let floating_color = encode_panel_extent(p.floating_color_panel_height);
        let sai2_color = encode_panel_extent(p.sai2_color_panel_height);
        let spray_slider =
            encode_optional_slider_range(p.spray_stroke_slider_range, PenStrokeSliderRange::Huge);
        let eraser_slider = encode_optional_slider_range(
            p.eraser_stroke_slider_range,
            PenStrokeSliderRange::Medium,
        );

        let primary = p.primary_color;
        let new_bg = p.new_canvas_background_color;
        let bucket_pattern_size_tenths = (p.bucket_pattern_size * 10.0).round().clamp(
            BUCKET_PATTERN_MIN_SIZE * 10.0,
            BUCKET_PATTERN_MAX_SIZE * 10.0,
        ) as u16;
        let spray_tone_spacing_tenths = (p.spray_screentone_spacing * 10.0).round().clamp(
            SPRAY_SCREENTONE_MIN_SPACING * 10.0,
            SPRAY_SCREENTONE_MAX_SPACING * 10.0,
        ) as u16;
        let scatter_width = p.scatter_stroke_width.round().clamp(1.0, 5000.0) as u16;
        let scatter_slider =
            encode_optional_slider_range(p.scatter_stroke_slider_range, PenStrokeSliderRange::Huge);
        let [scatter_angle_lo, scatter_angle_hi] = p.scatter_angle.to_le_bytes();
        let plaid_tile_tenths = (p.bucket_plaid_tile_size * 10.0).round().clamp(
            BUCKET_PLAID_PREF_MIN_TILE_SIZE * 10.0,
            BUCKET_PLAID_PREF_MAX_TILE_SIZE * 10.0,
        ) as u16;
        let plaid_angle_tenths = (p.bucket_plaid_angle_deg * 10.0).round().clamp(
            BUCKET_PLAID_PREF_MIN_ANGLE_DEG * 10.0,
            BUCKET_PLAID_PREF_MAX_ANGLE_DEG * 10.0,
        ) as i16;
        let [plaid_angle_lo, plaid_angle_hi] = plaid_angle_tenths.to_le_bytes();
        let plaid_preset_id_bytes = p.bucket_plaid_preset_id.as_bytes();
        let [plaid_id_len_lo, plaid_id_len_hi] =
            (plaid_preset_id_bytes.len().min(BUCKET_PLAID_PRESET_ID_MAX_BYTES) as u16)
                .to_le_bytes();

        let mut out = vec![
            PREFERENCES_VERSION,                  // 0
            u8::from(p.bucket_sample_all_layers), // 1
            u8::from(p.bucket_contiguous),        // 2
            (history & 0xff) as u8,               // 3
            (history >> 8) as u8,                 // 4
            p.theme_mode as u8,                   // 5
            (stroke_width & 0xff) as u8,          // 6
            (stroke_width >> 8) as u8,            // 7
            u8::from(p.simulate_pen_pressure),    // 8
            p.pen_pressure_profile as u8,         // 9
            p.pen_antialias_level.min(9),         // 10
            u8::from(p.stylus_pressure_enabled),  // 11
            encode_stylus_factor(
                p.stylus_pressure_curve,
                STYLUS_CURVE_LOWER_BOUND,
                STYLUS_CURVE_UPPER_BOUND,
            ), // 12
            u8::from(p.auto_sharp_peak_enabled),  // 13
            p.pen_stroke_slider_range as u8,      // 14
            encode_ratio_byte(p.stroke_stabilizer_strength), // 15
            p.brush_shape as u8,                  // 16
            u8::from(p.layer_adjust_crop_outside), // 17
            encode_color_line_color(p.color_line_color), // 18
            u8::from(p.bucket_swallow_color_line), // 19
            p.bucket_tolerance,                   // 20
            p.magic_wand_tolerance,               // 21
            u8::from(p.brush_tools_eraser_mode),  // 22
            p.bucket_antialias_level.min(9),      // 23
            u8::from(p.show_fps_overlay),         // 24
            p.workspace_layout as u8,             // 25
            (floating_color & 0xff) as u8,        // 26
            (floating_color >> 8) as u8,          // 27
            (sai2_color & 0xff) as u8,            // 28
            (sai2_color >> 8) as u8,              // 29
            encode_ratio_byte(p.sai2_tool_panel_split), // 30
            encode_ratio_byte(p.sai2_layer_panel_width_split), // 31
            spray_slider,                         // 32
            eraser_slider,                        // 33
            u8::from(p.shape_tool_fill_enabled),  // 34
            (spray_width & 0xff) as u8,           // 35
            (spray_width >> 8) as u8,             // 36
            p.spray_mode as u8,                   // 37
            u8::from(p.pixel_grid_visible),       // 38
            (primary & 0xff) as u8,               // 39
            ((primary >> 8) & 0xff) as u8,        // 40
            ((primary >> 16) & 0xff) as u8,       // 41
            ((primary >> 24) & 0xff) as u8,       // 42
            0,                                    // 43 reserved
            LocaleOverride::encode(p.locale_override), // 44
            u8::from(p.hollow_stroke_enabled),    // 45
            encode_ratio_byte(p.hollow_stroke_ratio), // 46
            u8::from(p.hollow_stroke_erase_occluded_parts), // 47
            p.bucket_swallow_color_line_mode as u8, // 48
            p.bucket_fill_gap.min(64),            // 49
            u8::from(p.brush_random_rotation_enabled), // 50
            encode_ratio_byte(p.streamline_strength), // 51
            p.canvas_backend as u8,               // 52
            (p.new_canvas_width & 0xff) as u8,    // 53
            (p.new_canvas_width >> 8) as u8,      // 54
            (p.new_canvas_height & 0xff) as u8,   // 55
            (p.new_canvas_height >> 8) as u8,     // 56
            (new_bg & 0xff) as u8,                // 57
            ((new_bg >> 8) & 0xff) as u8,         // 58
            ((new_bg >> 16) & 0xff) as u8,        // 59
            ((new_bg >> 24) & 0xff) as u8,        // 60
            (p.auto_save_cleanup_threshold_mb & 0xff) as u8, // 61
            (p.auto_save_cleanup_threshold_mb >> 8) as u8, // 62
            (eraser_width & 0xff) as u8,          // 63
            (eraser_width >> 8) as u8,            // 64
            u8::from(p.touch_drawing_enabled),    // 65
            (liquify_width & 0xff) as u8,         // 66
            (liquify_width >> 8) as u8,           // 67
            encode_ratio_byte(p.liquify_strength), // 68
            encode_ratio_byte(p.liquify_softness), // 69
            encode_ratio_byte(p.liquify_mix),     // 70
            (smudge_width & 0xff) as u8,          // 71
            (smudge_width >> 8) as u8,            // 72
            encode_ratio_byte(p.smudge_strength), // 73
            encode_ratio_byte(p.smudge_softness), // 74
            u8::from(p.block_ui_touch_while_drawing), // 75
            u8::from(p.selection_pen_pressure_enabled), // 76
            u8::from(p.brush_cursor_follows_pressure), // 77
            u8::from(p.eyedropper_ignore_layer_effects), // 78
            u8::from(p.lasso_mask_enabled),       // 79
            0,                               // 80 (reserved; formerly eraser_erase_to_intersection)
            p.enclose.target as u8,          // 81
            p.enclose.tolerance,             // 82
            p.enclose.gap,                   // 83
            p.enclose.expand as u8,          // 84 (signed)
            p.enclose.antialias,             // 85
            u8::from(p.enclose.all_layers),  // 86
            u8::from(p.enclose.canvas_edge), // 87
            p.enclose.mode as u8,            // 88
            u8::from(p.enclose.ignore_exterior), // 89
            p.bucket_texture as u8,          // 90
            (bucket_pattern_size_tenths & 0xff) as u8, // 91
            (bucket_pattern_size_tenths >> 8) as u8, // 92
            p.bucket_pattern_density,        // 93
            p.shape_tool_origin as u8,       // 94
            p.liquify_options.mode as u8,    // 95
            u8::from(p.liquify_options.size_pressure), // 96
            u8::from(p.liquify_options.strength_pressure), // 97
            grab_lo,                         // 98
            grab_hi,                         // 99
            p.spray_texture as u8,           // 100
            p.spray_flow,                    // 101
            p.spray_hardness,                // 102
            (spray_tone_spacing_tenths & 0xff) as u8, // 103
            (spray_tone_spacing_tenths >> 8) as u8, // 104
            p.spray_screentone_angle,        // 105
            p.spray_screentone_softness,     // 106
            (scatter_width & 0xff) as u8,    // 107
            (scatter_width >> 8) as u8,      // 108
            scatter_slider,                  // 109
            p.scatter_texture as u8,         // 110
            p.scatter_particle_size,         // 111
            p.scatter_density,               // 112
            p.scatter_size_jitter,           // 113
            p.scatter_rotation_jitter,       // 114
            scatter_angle_lo,                // 115
            scatter_angle_hi,                // 116
            p.scatter_opacity_jitter,        // 117
            p.scatter_hue_jitter,            // 118
            p.scatter_lightness_jitter,      // 119
            p.scatter_aspect_ratio,          // 120
            (plaid_tile_tenths & 0xff) as u8, // 121
            (plaid_tile_tenths >> 8) as u8,  // 122
            plaid_angle_lo,                  // 123
            plaid_angle_hi,                  // 124
            p.bucket_plaid_color_mode as u8, // 125
            u8::from(p.bucket_plaid_twill),  // 126
            u8::from(p.bucket_plaid_drag_scale), // 127
            plaid_id_len_lo,                 // 128
            plaid_id_len_hi,                 // 129
        ];
        out.extend_from_slice(
            &plaid_preset_id_bytes[..plaid_preset_id_bytes.len().min(BUCKET_PLAID_PRESET_ID_MAX_BYTES)],
        );
        debug_assert_eq!(
            out.len(),
            PREFERENCES_V60_MIN_BYTE_LEN
                + plaid_preset_id_bytes.len().min(BUCKET_PLAID_PRESET_ID_MAX_BYTES)
        );
        out
    }

    /// 解码 `.rinconfig`（兼容 v1–v60，缺失字段保留默认值）。
    pub fn decode(bytes: &[u8]) -> Self {
        if bytes.is_empty() {
            return Self::default();
        }
        let version = bytes[0];
        let mut prefs = Self::default();

        if version == 0 {
            return prefs;
        }

        if version >= 52 && bytes.len() >= PREFERENCES_V52_BYTE_LEN {
            prefs.enclose = EncloseFillPreferences {
                target: match bytes[81] {
                    1 => EncloseTarget::Transparent,
                    2 => EncloseTarget::White,
                    _ => EncloseTarget::WhiteOrTransparent,
                },
                tolerance: bytes[82],
                gap: bytes[83],
                expand: bytes[84] as i8,
                antialias: bytes[85],
                all_layers: bytes[86] != 0,
                canvas_edge: bytes[87] != 0,
                ..prefs.enclose
            };
            prefs.enclose.sanitize();
        }
        if version >= 53 && bytes.len() >= PREFERENCES_V53_BYTE_LEN {
            if bytes[88] == EncloseMode::Cross as u8 {
                prefs.enclose.mode = EncloseMode::Cross;
            }
            prefs.enclose.ignore_exterior = bytes[89] != 0;
        }
        if version >= 54 && bytes.len() >= PREFERENCES_V54_BYTE_LEN {
            prefs.bucket_texture = BucketTexturePreference::from_u8(bytes[90]);
            let raw_size = u16::from_le_bytes([bytes[91], bytes[92]]);
            prefs.bucket_pattern_size = round_bucket_pattern_size(clamp_finite(
                f64::from(raw_size) / 10.0,
                BUCKET_PATTERN_DEFAULT_SIZE,
                BUCKET_PATTERN_MIN_SIZE,
                BUCKET_PATTERN_MAX_SIZE,
            ));
            prefs.bucket_pattern_density =
                bytes[93].clamp(BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MAX_DENSITY);
        }
        if version >= 55 && bytes.len() >= PREFERENCES_V55_BYTE_LEN {
            prefs.shape_tool_origin = ShapeOriginPreference::from_u8(bytes[94]);
        }
        if version >= 56 && bytes.len() >= PREFERENCES_V56_BYTE_LEN {
            prefs.liquify_options = LiquifyOptions {
                mode: LiquifyMode::from_u8(bytes[95]),
                size_pressure: bytes[96] != 0,
                strength_pressure: bytes[97] != 0,
            };
        }
        if version >= 57 && bytes.len() >= PREFERENCES_V57_BYTE_LEN {
            let half_pixels = u16::from_le_bytes([bytes[98], bytes[99]]);
            prefs.grab_stroke_width =
                round_stroke_width_clamped(f64::from(half_pixels) * 0.5, 8., 500.);
        }
        if version >= 58 && bytes.len() >= PREFERENCES_V58_BYTE_LEN {
            prefs.spray_texture = SprayTexturePreference::from_u8(bytes[100]);
            prefs.spray_flow = bytes[101].clamp(1, 100);
            prefs.spray_hardness = bytes[102].min(100);
            let raw_spacing = u16::from_le_bytes([bytes[103], bytes[104]]);
            prefs.spray_screentone_spacing = round_bucket_pattern_size(clamp_finite(
                f64::from(raw_spacing) / 10.0,
                SPRAY_SCREENTONE_DEFAULT_SPACING,
                SPRAY_SCREENTONE_MIN_SPACING,
                SPRAY_SCREENTONE_MAX_SPACING,
            ));
            prefs.spray_screentone_angle = bytes[105].min(90);
            prefs.spray_screentone_softness = bytes[106].min(100);
            prefs.scatter_stroke_width =
                u16::from_le_bytes([bytes[107], bytes[108]]).clamp(1, 5000) as f64;
            prefs.scatter_stroke_slider_range =
                decode_optional_slider_range(bytes[109], PenStrokeSliderRange::Huge);
            prefs.scatter_texture = ScatterTexturePreference::from_u8(bytes[110]);
            prefs.scatter_particle_size =
                bytes[111].clamp(SCATTER_MIN_PARTICLE_SIZE, SCATTER_MAX_PARTICLE_SIZE);
            prefs.scatter_density = bytes[112].clamp(SCATTER_MIN_DENSITY, SCATTER_MAX_DENSITY);
            prefs.scatter_size_jitter = bytes[113].min(100);
            prefs.scatter_rotation_jitter = bytes[114].min(100);
            prefs.scatter_angle = i16::from_le_bytes([bytes[115], bytes[116]]).clamp(-180, 180);
            prefs.scatter_opacity_jitter = bytes[117].min(100);
            prefs.scatter_hue_jitter = bytes[118].min(100);
            prefs.scatter_lightness_jitter = bytes[119].min(100);
            prefs.scatter_aspect_ratio =
                bytes[120].clamp(SCATTER_MIN_ASPECT_RATIO, SCATTER_MAX_ASPECT_RATIO);
        }
        if version >= 60 && bytes.len() >= PREFERENCES_V60_MIN_BYTE_LEN {
            let raw_plaid_tile = u16::from_le_bytes([bytes[121], bytes[122]]);
            prefs.bucket_plaid_tile_size = round_bucket_plaid_tile_size(clamp_finite(
                f64::from(raw_plaid_tile) / 10.0,
                BUCKET_PLAID_PREF_DEFAULT_TILE_SIZE,
                BUCKET_PLAID_PREF_MIN_TILE_SIZE,
                BUCKET_PLAID_PREF_MAX_TILE_SIZE,
            ));
            let raw_plaid_angle = i16::from_le_bytes([bytes[123], bytes[124]]);
            prefs.bucket_plaid_angle_deg = round_bucket_plaid_angle_deg(clamp_finite(
                f64::from(raw_plaid_angle) / 10.0,
                BUCKET_PLAID_PREF_DEFAULT_ANGLE_DEG,
                BUCKET_PLAID_PREF_MIN_ANGLE_DEG,
                BUCKET_PLAID_PREF_MAX_ANGLE_DEG,
            ));
            prefs.bucket_plaid_color_mode = PlaidColorModePreference::from_u8(bytes[125]);
            prefs.bucket_plaid_twill = bytes[126] != 0;
            prefs.bucket_plaid_drag_scale = bytes[127] != 0;
            let id_len = u16::from_le_bytes([bytes[128], bytes[129]]) as usize;
            if id_len <= BUCKET_PLAID_PRESET_ID_MAX_BYTES
                && bytes.len() >= PREFERENCES_V60_MIN_BYTE_LEN + id_len
            {
                if let Ok(id_str) =
                    std::str::from_utf8(&bytes[PREFERENCES_V60_MIN_BYTE_LEN..PREFERENCES_V60_MIN_BYTE_LEN + id_len])
                {
                    prefs.bucket_plaid_preset_id = sanitize_bucket_plaid_preset_id(id_str);
                }
            }
        }
        // 通用扩展块
        if version >= 15 && bytes.len() >= 20 {
            prefs.color_line_color = decode_color_line_color(bytes[18]);
            prefs.bucket_swallow_color_line = bytes[19] != 0;
        }
        if version >= 33 && bytes.len() >= 49 {
            prefs.bucket_swallow_color_line_mode = BucketSwallowColorLineMode::from_u8(bytes[48]);
        }
        if version >= 34 && bytes.len() >= 50 {
            prefs.bucket_fill_gap = bytes[49].min(64);
        }
        if version >= 35 && bytes.len() >= 51 {
            prefs.brush_random_rotation_enabled = bytes[50] != 0;
        }
        if version >= 38 && bytes.len() >= 52 {
            prefs.streamline_strength = decode_ratio_byte(bytes[51]);
        }
        if version >= 40 && bytes.len() >= 53 {
            prefs.canvas_backend = CanvasBackend::from_u8(bytes[52]);
        }
        if version >= 41 && bytes.len() >= 63 {
            prefs.auto_save_cleanup_threshold_mb =
                clamp_autosave_threshold_mb(u16::from_le_bytes([bytes[61], bytes[62]]));
        }

        // v10+ 基础头（前 14 字节）
        if version >= 10 && bytes.len() >= 14 {
            prefs.bucket_sample_all_layers = bytes[1] != 0;
            prefs.bucket_contiguous = bytes[2] != 0;
            prefs.history_limit =
                decode_history_limit(version, u16::from_le_bytes([bytes[3], bytes[4]]));
            prefs.theme_mode = ThemeMode::from_u8(bytes[5]);
            prefs.pen_stroke_width =
                decode_pen_stroke_width_v10(u16::from_le_bytes([bytes[6], bytes[7]]));
            prefs.simulate_pen_pressure = bytes[8] != 0;
            prefs.pen_pressure_profile = StrokePressureProfile::from_u8(bytes[9]);
            prefs.pen_antialias_level = bytes[10].min(9);
            prefs.stylus_pressure_enabled = bytes[11] != 0;
            prefs.stylus_pressure_curve = decode_stylus_factor(
                bytes[12],
                STYLUS_CURVE_LOWER_BOUND,
                STYLUS_CURVE_UPPER_BOUND,
            );
            prefs.auto_sharp_peak_enabled = bytes[13] != 0;

            if version >= 11 && bytes.len() >= 15 {
                prefs.pen_stroke_slider_range = PenStrokeSliderRange::from_u8(bytes[14]);
            }
            if version >= 12 && bytes.len() >= 16 {
                prefs.stroke_stabilizer_strength = decode_ratio_byte(bytes[15]);
            }
            if version >= 13 && bytes.len() >= 17 {
                prefs.brush_shape = BrushShape::from_u8(bytes[16]);
            }
            if version >= 14 && bytes.len() >= 18 {
                prefs.layer_adjust_crop_outside = bytes[17] != 0;
            }
            if version == 16 && bytes.len() >= 25 {
                prefs.bucket_tolerance = bytes[20];
                prefs.magic_wand_tolerance = bytes[21];
                prefs.brush_tools_eraser_mode = bytes[22] != 0 || bytes[23] != 0 || bytes[24] != 0;
            } else if version >= 17 && bytes.len() >= 23 {
                prefs.bucket_tolerance = bytes[20];
                prefs.magic_wand_tolerance = bytes[21];
                prefs.brush_tools_eraser_mode = bytes[22] != 0;
                if version >= 18 && bytes.len() >= 24 {
                    prefs.bucket_antialias_level = bytes[23].min(9);
                }
                if version >= 19 && bytes.len() >= 25 {
                    prefs.show_fps_overlay = bytes[24] != 0;
                }
                if version >= 20 && bytes.len() >= 26 {
                    prefs.workspace_layout = WorkspaceLayoutPreference::from_u8(bytes[25]);
                    if version >= 21 && bytes.len() >= 32 {
                        prefs.floating_color_panel_height =
                            decode_panel_extent(bytes[26], bytes[27]);
                        prefs.sai2_color_panel_height = decode_panel_extent(bytes[28], bytes[29]);
                        prefs.sai2_tool_panel_split = decode_ratio_byte(bytes[30]);
                        prefs.sai2_layer_panel_width_split = decode_ratio_byte(bytes[31]);
                    }
                    if version >= 28 && bytes.len() >= 35 {
                        prefs.spray_stroke_slider_range =
                            decode_optional_slider_range(bytes[32], PenStrokeSliderRange::Huge);
                        prefs.eraser_stroke_slider_range =
                            decode_optional_slider_range(bytes[33], PenStrokeSliderRange::Medium);
                    }
                    if version >= 23 {
                        if version >= 28 && bytes.len() >= 35 {
                            prefs.shape_tool_fill_enabled = bytes[34] != 0;
                        } else if version < 28 && bytes.len() >= 34 {
                            prefs.shape_tool_fill_enabled = bytes[33] != 0;
                        }
                    }
                    if version >= 24 {
                        if version >= 28 && bytes.len() >= 37 {
                            prefs.spray_stroke_width =
                                u16::from_le_bytes([bytes[35], bytes[36]]).clamp(1, 5000) as f64;
                        } else if version < 28 && bytes.len() >= 36 {
                            prefs.spray_stroke_width =
                                u16::from_le_bytes([bytes[34], bytes[35]]).clamp(1, 5000) as f64;
                        }
                    }
                    if version >= 28 && bytes.len() >= 43 {
                        prefs.spray_mode = SprayMode::from_u8(bytes[37]);
                        prefs.pixel_grid_visible = bytes[38] != 0;
                        prefs.primary_color =
                            u32::from_le_bytes([bytes[39], bytes[40], bytes[41], bytes[42]]);
                        prefs.eraser_stroke_width = if version >= 42 && bytes.len() >= 65 {
                            u16::from_le_bytes([bytes[63], bytes[64]]).clamp(1, 5000) as f64
                        } else {
                            prefs
                                .pen_stroke_width
                                .clamp(ERASER_STROKE_MIN, ERASER_STROKE_MAX)
                        };
                        if version >= 30 && bytes.len() >= 45 {
                            prefs.locale_override = LocaleOverride::from_u8(bytes[44]);
                        }
                        if version >= 32 && bytes.len() >= 48 {
                            prefs.hollow_stroke_enabled = bytes[45] != 0;
                            prefs.hollow_stroke_ratio = decode_ratio_byte(bytes[46]);
                            prefs.hollow_stroke_erase_occluded_parts = bytes[47] != 0;
                        } else if version >= 31 && bytes.len() >= 51 {
                            prefs.hollow_stroke_enabled = bytes[45] != 0;
                            prefs.hollow_stroke_ratio = decode_ratio_byte(bytes[46]);
                        }
                        if version >= 39 && bytes.len() >= 61 {
                            prefs.new_canvas_width = decode_new_canvas_dimension(
                                u16::from_le_bytes([bytes[53], bytes[54]]),
                                DEFAULT_NEW_CANVAS_WIDTH,
                            );
                            prefs.new_canvas_height = decode_new_canvas_dimension(
                                u16::from_le_bytes([bytes[55], bytes[56]]),
                                DEFAULT_NEW_CANVAS_HEIGHT,
                            );
                            prefs.new_canvas_background_color =
                                u32::from_le_bytes([bytes[57], bytes[58], bytes[59], bytes[60]]);
                        }
                        if version >= 43 && bytes.len() >= 66 {
                            prefs.touch_drawing_enabled = bytes[65] != 0;
                        }
                        if version >= 44 && bytes.len() >= 71 {
                            let lw = u16::from_le_bytes([bytes[66], bytes[67]]);
                            prefs.liquify_stroke_width = if lw == 0 {
                                90.0
                            } else {
                                lw.clamp(8, 500) as f64
                            };
                            prefs.liquify_strength = decode_ratio_byte(bytes[68]);
                            prefs.liquify_softness = decode_ratio_byte(bytes[69]);
                            // Old installations stored a 25% wet blend by default.
                            // The geometry brush must start clean on upgrade too.
                            if version >= 56 {
                                prefs.liquify_mix = decode_ratio_byte(bytes[70]);
                            }
                        }
                        if version >= 45 && bytes.len() >= 75 {
                            let sw = u16::from_le_bytes([bytes[71], bytes[72]]);
                            prefs.smudge_stroke_width = if sw == 0 {
                                72.0
                            } else {
                                sw.clamp(8, 500) as f64
                            };
                            prefs.smudge_strength = decode_ratio_byte(bytes[73]);
                            prefs.smudge_softness = decode_ratio_byte(bytes[74]);
                        }
                        if version >= 46 && bytes.len() >= 76 {
                            prefs.block_ui_touch_while_drawing = bytes[75] != 0;
                        }
                        if version >= 47 && bytes.len() >= 77 {
                            prefs.selection_pen_pressure_enabled = bytes[76] != 0;
                        }
                        if version >= 48 && bytes.len() >= 78 {
                            prefs.brush_cursor_follows_pressure = bytes[77] != 0;
                        }
                        if version >= 49 && bytes.len() >= 79 {
                            prefs.eyedropper_ignore_layer_effects = bytes[78] != 0;
                        }
                        if version >= 50 && bytes.len() >= 80 {
                            prefs.lasso_mask_enabled = bytes[79] != 0;
                        }
                        // Byte 80 (v51) is reserved after IntersectEraser became a standalone tool.
                    } else if version >= 25 && bytes.len() >= 37 {
                        prefs.spray_mode = SprayMode::from_u8(bytes[36]);
                        if version >= 26 && bytes.len() >= 38 {
                            prefs.pixel_grid_visible = bytes[37] != 0;
                        }
                        if version >= 27 && bytes.len() >= 42 {
                            prefs.primary_color =
                                u32::from_le_bytes([bytes[38], bytes[39], bytes[40], bytes[41]]);
                            prefs.eraser_stroke_width = prefs
                                .pen_stroke_width
                                .clamp(ERASER_STROKE_MIN, ERASER_STROKE_MAX);
                        }
                    }
                }
            }
            prefs.canvas_backend = CanvasBackend::RustWgpu;
            return prefs;
        }

        // 旧版本 v1–v9 兼容
        if version >= 1 && bytes.len() >= 3 {
            prefs.bucket_sample_all_layers = bytes[1] != 0;
            prefs.bucket_contiguous = bytes[2] != 0;
        }
        if version >= 2 && bytes.len() >= 5 {
            prefs.history_limit =
                decode_history_limit(version, u16::from_le_bytes([bytes[3], bytes[4]]));
        }
        if version >= 3 && bytes.len() >= 6 {
            prefs.theme_mode = ThemeMode::from_u8(bytes[5]);
        }
        if version >= 4 && bytes.len() >= 9 {
            prefs.pen_stroke_width =
                (bytes[6].clamp(1, 60) as f64).clamp(PEN_STROKE_MIN, PEN_STROKE_MAX);
            prefs.simulate_pen_pressure = bytes[7] != 0;
            prefs.pen_pressure_profile = StrokePressureProfile::from_u8(bytes[8]);
        }
        if version == 5 && bytes.len() >= 10 {
            prefs.pen_antialias_level = if bytes[9] != 0 { 2 } else { 0 };
        } else if version >= 6 && bytes.len() >= 10 {
            prefs.pen_antialias_level = bytes[9].min(9);
        }
        if version == 7 && bytes.len() >= 14 {
            prefs.stylus_pressure_enabled = bytes[10] != 0;
            prefs.stylus_pressure_curve = decode_stylus_factor(
                bytes[13],
                STYLUS_CURVE_LOWER_BOUND,
                STYLUS_CURVE_UPPER_BOUND,
            );
        } else if version >= 8 && bytes.len() >= 12 {
            prefs.stylus_pressure_enabled = bytes[10] != 0;
            prefs.stylus_pressure_curve = decode_stylus_factor(
                bytes[11],
                STYLUS_CURVE_LOWER_BOUND,
                STYLUS_CURVE_UPPER_BOUND,
            );
            if version >= 9 && bytes.len() >= 13 {
                prefs.auto_sharp_peak_enabled = bytes[12] != 0;
            }
        }
        prefs.canvas_backend = CanvasBackend::RustWgpu;
        prefs
    }
}

fn encode_color_line_color(color: u32) -> u8 {
    COLOR_LINE_PRESETS
        .iter()
        .position(|&c| c == color)
        .unwrap_or(0) as u8
}

fn decode_color_line_color(index: u8) -> u32 {
    COLOR_LINE_PRESETS
        .get(index as usize)
        .copied()
        .unwrap_or(DEFAULT_COLOR_LINE_COLOR)
}

fn encode_panel_extent(value: Option<f64>) -> u16 {
    match value {
        Some(v) if v.is_finite() && v > 0.0 => v.clamp(0.0, 65535.0).round() as u16,
        _ => 0,
    }
}

fn decode_panel_extent(low: u8, high: u8) -> Option<f64> {
    let raw = u16::from_le_bytes([low, high]);
    if raw == 0 { None } else { Some(raw as f64) }
}

pub(super) fn encode_ratio_byte(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round().clamp(0.0, 255.0) as u8
}

pub(super) fn decode_ratio_byte(value: u8) -> f64 {
    round_ratio(value as f64 / 255.0)
}

pub(super) fn encode_pen_stroke_width(value: f64) -> u16 {
    let clamped = value.clamp(PEN_STROKE_MIN, PEN_STROKE_MAX);
    if clamped <= PEN_STROKE_MIN {
        return 0;
    }
    if clamped >= PEN_STROKE_MAX {
        return 0xFFFF;
    }
    let num = (clamped / PEN_STROKE_MIN).ln();
    let den = (PEN_STROKE_MAX / PEN_STROKE_MIN).ln();
    let norm = if den == 0.0 { 0.0 } else { num / den };
    (norm * 65535.0).round().clamp(0.0, 65535.0) as u16
}

pub(super) fn decode_pen_stroke_width_v10(raw: u16) -> f64 {
    if raw == 0 {
        return PEN_STROKE_MIN;
    }
    if raw == 0xFFFF {
        return PEN_STROKE_MAX;
    }
    let t = raw as f64 / 65535.0;
    let ratio = PEN_STROKE_MAX / PEN_STROKE_MIN;
    round_stroke_width(PEN_STROKE_MIN * ratio.powf(t))
}

fn encode_stylus_factor(value: f64, lower: f64, upper: f64) -> u8 {
    let clamped = value.clamp(lower, upper);
    if upper <= lower {
        return 0;
    }
    let norm = (clamped - lower) / (upper - lower);
    (norm * 255.0).round().clamp(0.0, 255.0) as u8
}

fn decode_stylus_factor(value: u8, lower: f64, upper: f64) -> f64 {
    let t = value as f64 / 255.0;
    let raw = lower + (upper - lower) * t;
    ((raw * 100.0).round() / 100.0).clamp(lower, upper)
}

fn encode_optional_slider_range(value: PenStrokeSliderRange, fallback: PenStrokeSliderRange) -> u8 {
    if value == fallback {
        0
    } else {
        (value as u8) + 1
    }
}

fn decode_optional_slider_range(raw: u8, fallback: PenStrokeSliderRange) -> PenStrokeSliderRange {
    if raw == 0 {
        fallback
    } else {
        PenStrokeSliderRange::from_u8(raw - 1)
    }
}
