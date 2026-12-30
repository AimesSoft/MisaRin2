use super::codec::SCENE_3D_CHUNK_TAG;
use super::io::{BigEndianWriter, write_maybe_zlib, write_opt_maybe_zlib, write_opt_string};
use super::*;

#[test]
fn rin_alpha_lock_binary_and_serde_backward_compat() {
    let mut doc = ProjectDocument::new_project(CanvasSettings::default(), "AlphaLock Test");
    doc.layers[1].alpha_lock = true;

    let encoded = encode(&doc).expect("encode .rin with alpha_lock");
    let decoded = decode(&encoded, None).expect("decode .rin with alpha_lock");
    assert!(!decoded.layers[0].alpha_lock);
    assert!(decoded.layers[1].alpha_lock);

    let summary = decode_summary(&encoded, "/tmp/a.rin", None).expect("decode_summary");
    assert_eq!(summary.name, "AlphaLock Test");

    // JSON 缺省 alpha_lock 时反序列化向后兼容
    let legacy_json = r#"{
        "id": "l1",
        "name": "Layer 1",
        "visible": true,
        "opacity": 1.0,
        "locked": false,
        "clipping_mask": false,
        "blend_mode": "Normal",
        "fill_color": null,
        "bitmap": null,
        "bitmap_width": null,
        "bitmap_height": null,
        "bitmap_left": null,
        "bitmap_top": null,
        "text": null
    }"#;
    let parsed: CanvasLayerData = serde_json::from_str(legacy_json).expect("legacy json");
    assert!(!parsed.alpha_lock);
    assert!(parsed.scene_3d.is_none());
    assert!(parsed.transform_source.is_none());
}

#[test]
fn rin_transform_sources_are_optional_and_independent_per_layer() {
    let mut doc = ProjectDocument::new_project(CanvasSettings::default(), "Ink");
    let legacy = encode(&doc).unwrap();
    assert!(!legacy.windows(4).any(|tag| tag == b"XFRM"));
    doc.layers[0].transform_source = Some(vec![3; 1024]);
    doc.layers[1].transform_source = Some(vec![7, 12, 13]);
    let mut bytes = encode(&doc).unwrap();
    assert_eq!(&bytes[..legacy.len()], legacy);
    assert_eq!(decode(&bytes, None).unwrap(), doc);
    assert_eq!(decode_summary(&bytes, "ink.rin", None).unwrap().name, "Ink");
    // Unknown record versions and unknown tags skip exactly one layer.
    let start = legacy.len();
    bytes[start + 9] = 99;
    doc.layers[0].transform_source = None;
    assert_eq!(decode(&bytes, None).unwrap(), doc);
    bytes[start..start + 4].copy_from_slice(b"NEW1");
    assert_eq!(decode(&bytes, None).unwrap(), doc);
    bytes[start..start + 4].copy_from_slice(b"XFRM");
    bytes[start + 9] = 1;
    bytes[start + 14..start + 18].copy_from_slice(&8u32.to_be_bytes());
    assert!(decode(&bytes, None).is_err());
}

#[test]
fn rin_pure_2d_document_omits_sc3d_chunk() {
    let doc = ProjectDocument::new_project(CanvasSettings::default(), "Pure 2D");
    let encoded = encode(&doc).expect("encode pure 2D .rin");
    assert!(
        !encoded.windows(4).any(|w| w == b"SC3D"),
        "纯 2D 文档不应写出 SC3D 扩展块"
    );
    let decoded = decode(&encoded, None).expect("decode pure 2D .rin");
    assert_eq!(decoded, doc);

    let summary = decode_summary(&encoded, "/tmp/pure2d.rin", None).expect("decode_summary");
    assert_eq!(summary.name, "Pure 2D");
}

#[test]
fn rin_scene_3d_roundtrip_with_alck_and_unknown_tlv() {
    let mut doc = ProjectDocument::new_project(CanvasSettings::default(), "Scene3D Project");
    doc.preview_bytes = Some(vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3,
    ]);
    // 在背景层之上开启 alpha_lock，确保 ALCK 与 SC3D 共存
    doc.layers[1].alpha_lock = true;

    // 1) 插件引用模式 3D 图层（embedded_glb = None，多自绘子层含全透明与彩色像素）
    let transparent_rgba = vec![0u8; 8 * 8 * 4];
    let mut colored_rgba = vec![0u8; 16 * 16 * 4];
    for (i, px) in colored_rgba.chunks_exact_mut(4).enumerate() {
        px[0] = ((i * 7) % 256) as u8;
        px[1] = ((i * 13) % 256) as u8;
        px[2] = ((i * 29) % 256) as u8;
        px[3] = if i % 3 == 0 { 0 } else { 220 };
    }
    let mut plugin_3d_layer = CanvasLayerData::new("layer_3d_plugin", "3D 头模（插件）");
    plugin_3d_layer.alpha_lock = true;
    plugin_3d_layer.scene_3d = Some(CanvasScene3dData {
        asset_id: "anime_head_v1".into(),
        plugin_id: Some("com.aimessoft.head3d".into()),
        asset_rel_path: Some("models/anime_head_v1.glb".into()),
        asset_sha256: Some(
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
        ),
        asset_display_name: "日系标准头模".into(),
        embedded_glb: None,
        embedded_meta_json: None,
        yaw_deg: -22.5,
        pitch_deg: 11.25,
        roll_deg: 3.5,
        fov_deg: 38.0,
        distance: 2.75,
        pan_x: -0.15,
        pan_y: 0.25,
        model_scale: 1.12,
        shading_mode: 2,
        light_preset: 1,
        light_azimuth_deg: 45.0,
        light_elevation_deg: 32.5,
        show_outline: true,
        outline_width: 1.75,
        show_base_texture: true,
        show_shading: true,
        view_morph_enabled: true,
        view_morph_strength: 0.65,
        guide_mode: 3,
        guide_opacity: 0.72,
        guide_above_paint: true,
        symmetry_x: true,
        active_paint_layer_id: "paint_lineart".into(),
        paint_layers: vec![
            CanvasScene3dPaintLayer {
                id: "paint_base".into(),
                name: "底色透明层".into(),
                visible: true,
                opacity: 0.85,
                locked: true,
                base_locked: true,
                width: 8,
                height: 8,
                rgba: transparent_rgba,
            },
            CanvasScene3dPaintLayer {
                id: "paint_lineart".into(),
                name: "五官草稿".into(),
                visible: false,
                opacity: 1.0,
                locked: false,
                base_locked: false,
                width: 16,
                height: 16,
                rgba: colored_rgba,
            },
        ],
        params_json: Some(r#"{"face_mixer":{"chibi":0.5}}"#.into()),
        attachments_json: Some(r#"{"show_parent_figure_head":false,"nodes":[]}"#.into()),
        embedded_attachments: vec![("att_1".into(), vec![1, 2, 3, 4])],
    });

    // 2) 本地嵌入式 .glb 模式 3D 图层（embedded_glb & embedded_meta_json 非空）
    let fake_glb = [b"glTF".as_slice(), &[2, 0, 0, 0], &[0xAB; 512]].concat();
    let fake_meta = br#"{"schema":1,"unit":"meter","rig":"none"}"#.to_vec();
    let mut embedded_3d_layer = CanvasLayerData::new("layer_3d_local", "本地导入手办");
    embedded_3d_layer.scene_3d = Some(CanvasScene3dData {
        asset_id: "local_figure_01".into(),
        plugin_id: None,
        asset_rel_path: None,
        asset_sha256: Some(
            "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210".into(),
        ),
        asset_display_name: "本地手办.glb".into(),
        embedded_glb: Some(fake_glb),
        embedded_meta_json: Some(fake_meta),
        yaw_deg: 180.0,
        pitch_deg: -15.0,
        roll_deg: 0.0,
        fov_deg: 50.0,
        distance: 4.2,
        pan_x: 0.0,
        pan_y: -0.05,
        model_scale: 0.9,
        shading_mode: 0,
        light_preset: 3,
        light_azimuth_deg: -120.0,
        light_elevation_deg: 60.0,
        show_outline: false,
        outline_width: 0.0,
        show_base_texture: false,
        show_shading: false,
        view_morph_enabled: false,
        view_morph_strength: 0.0,
        guide_mode: 1,
        guide_opacity: 0.4,
        guide_above_paint: false,
        symmetry_x: false,
        active_paint_layer_id: "paint_only".into(),
        paint_layers: vec![CanvasScene3dPaintLayer {
            id: "paint_only".into(),
            name: "细节".into(),
            visible: true,
            opacity: 0.95,
            locked: false,
            base_locked: false,
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 64, 255, 255, 255, 0,
            ],
        }],
        params_json: None,
        attachments_json: None,
        embedded_attachments: Vec::new(),
    });

    doc.layers.push(plugin_3d_layer);
    doc.layers.push(embedded_3d_layer);

    let encoded = encode(&doc).expect("encode .rin with SC3D + ALCK");
    assert!(encoded.windows(4).any(|w| w == b"ALCK"));
    assert!(encoded.windows(4).any(|w| w == b"SC3D"));

    let decoded = decode(&encoded, None).expect("decode .rin with SC3D + ALCK");
    assert_eq!(decoded, doc);

    // `decode_summary` 不受 SC3D 扩展块影响
    let summary = decode_summary(&encoded, "/tmp/scene3d.rin", Some(12345))
        .expect("decode_summary with SC3D");
    assert_eq!(summary.id, doc.id);
    assert_eq!(summary.name, "Scene3D Project");
    assert_eq!(summary.preview_bytes, doc.preview_bytes);
    assert_eq!(summary.last_opened_micros, 12345);

    // 尾部追加未知 TLV 扩展块时应能安全跳过并完整还原
    let mut with_unknown = encoded.clone();
    with_unknown.extend_from_slice(b"FUTR");
    with_unknown.extend_from_slice(&5u32.to_be_bytes());
    with_unknown.extend_from_slice(&[1, 2, 3, 4, 5]);
    let decoded_with_unknown =
        decode(&with_unknown, None).expect("decode .rin with trailing unknown TLV");
    assert_eq!(decoded_with_unknown, doc);
}

#[test]
fn scene_3d_chunk_v1_backward_compat_defaults_show_shading_true() {
    let mut doc = ProjectDocument::new_project(CanvasSettings::default(), "Scene3D V1 Compat");
    let mut layer = CanvasLayerData::new("layer_3d_v1", "旧版3D层");
    layer.scene_3d = Some(CanvasScene3dData {
        asset_id: "anime_head_v1".into(),
        plugin_id: Some("anime-head-3d".into()),
        asset_rel_path: Some("anime_female_head.glb".into()),
        asset_sha256: None,
        asset_display_name: "旧版人头".into(),
        embedded_glb: None,
        embedded_meta_json: None,
        yaw_deg: 15.0,
        pitch_deg: -5.0,
        roll_deg: 0.0,
        fov_deg: 35.0,
        distance: 2.6,
        pan_x: 0.0,
        pan_y: 0.0,
        model_scale: 1.0,
        shading_mode: 0,
        light_preset: 1,
        light_azimuth_deg: 36.0,
        light_elevation_deg: 28.0,
        show_outline: true,
        outline_width: 1.35,
        show_base_texture: false,
        show_shading: true,
        view_morph_enabled: true,
        view_morph_strength: 1.0,
        guide_mode: 1,
        guide_opacity: 0.65,
        guide_above_paint: true,
        symmetry_x: false,
        active_paint_layer_id: "sub_0".into(),
        paint_layers: vec![CanvasScene3dPaintLayer {
            id: "sub_0".into(),
            name: "草稿".into(),
            visible: true,
            opacity: 1.0,
            locked: false,
            base_locked: false,
            width: 2,
            height: 2,
            rgba: vec![0u8; 16],
        }],
        params_json: None,
        attachments_json: None,
        embedded_attachments: Vec::new(),
    });
    doc.layers.push(layer);

    // 先用无 SC3D 的基线文档编码，再手工拼入严格 v1 格式（无 show_shading 字节）的 SC3D 块
    let mut base_doc = doc.clone();
    base_doc.layers.last_mut().unwrap().scene_3d = None;
    let mut encoded_v1 = encode(&base_doc).expect("encode base .rin");

    let s = doc.layers.last().unwrap().scene_3d.as_ref().unwrap();
    let mut payload = BigEndianWriter::new();
    payload.write_u16(1); // sub_version = 1
    payload.write_u32(1); // count = 1
    payload.write_u32((doc.layers.len() - 1) as u32);
    payload.write_string(&s.asset_id).unwrap();
    write_opt_string(&mut payload, s.plugin_id.as_deref()).unwrap();
    write_opt_string(&mut payload, s.asset_rel_path.as_deref()).unwrap();
    write_opt_string(&mut payload, s.asset_sha256.as_deref()).unwrap();
    payload.write_string(&s.asset_display_name).unwrap();
    write_opt_maybe_zlib(&mut payload, s.embedded_glb.as_deref()).unwrap();
    write_opt_maybe_zlib(&mut payload, s.embedded_meta_json.as_deref()).unwrap();
    payload.write_f32(s.yaw_deg);
    payload.write_f32(s.pitch_deg);
    payload.write_f32(s.roll_deg);
    payload.write_f32(s.fov_deg);
    payload.write_f32(s.distance);
    payload.write_f32(s.pan_x);
    payload.write_f32(s.pan_y);
    payload.write_f32(s.model_scale);
    payload.write_u8(s.shading_mode);
    payload.write_u8(s.light_preset);
    payload.write_f32(s.light_azimuth_deg);
    payload.write_f32(s.light_elevation_deg);
    payload.write_bool(s.show_outline);
    payload.write_f32(s.outline_width);
    payload.write_bool(s.show_base_texture);
    // v1 不写 show_shading，直接写 view_morph_enabled
    payload.write_bool(s.view_morph_enabled);
    payload.write_f32(s.view_morph_strength);
    payload.write_u8(s.guide_mode);
    payload.write_f32(s.guide_opacity);
    payload.write_bool(s.guide_above_paint);
    payload.write_bool(s.symmetry_x);
    payload.write_string(&s.active_paint_layer_id).unwrap();
    payload.write_u32(s.paint_layers.len() as u32);
    for pl in &s.paint_layers {
        payload.write_string(&pl.id).unwrap();
        payload.write_string(&pl.name).unwrap();
        payload.write_bool(pl.visible);
        payload.write_f32(pl.opacity);
        payload.write_u32(pl.width);
        payload.write_u32(pl.height);
        write_maybe_zlib(&mut payload, &pl.rgba).unwrap();
    }
    let payload_bytes = payload.into_bytes();
    encoded_v1.extend_from_slice(SCENE_3D_CHUNK_TAG);
    encoded_v1.extend_from_slice(&(payload_bytes.len() as u32).to_be_bytes());
    encoded_v1.extend_from_slice(&payload_bytes);

    let decoded = decode(&encoded_v1, None).expect("decode v1 SC3D .rin");
    let decoded_s3d = decoded
        .layers
        .last()
        .and_then(|l| l.scene_3d.as_ref())
        .expect("decoded v1 scene_3d");
    assert!(
        decoded_s3d.show_shading,
        "v1 SC3D 应默认 show_shading == true"
    );
    assert!(!decoded_s3d.show_base_texture);
    assert_eq!(decoded, doc);
}
