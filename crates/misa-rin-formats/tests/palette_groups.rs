use misa_rin_formats::palette::{
    PackPaletteLocalizationTable, PaletteColor, PaletteFormat, PaletteGrouping,
    encode_json_palette_with_groups, encode_json_palette_with_names, export_palette,
    import_palette, parse_palette_library_json, serialize_palette_library_json,
};
use serde_json::{Value, json};

#[test]
fn palette_grouping_roundtrips_mixed_swatch_types_in_order() {
    let raw = json!({
        "name": "角色",
        "colors": [
            "#123456",
            {"hex": "#错", "category": "无效颜色"},
            {"hex": "#80FDEBD6", "category": " 肤色 ", "group": " 蜜桃 ", "tone": " light ", "name": " 受光 "},
            {"hex": "#80FDEBD6", "category": "头发", "group": "蜜桃", "tone": "midtone"},
            {"hex": "#D9A59B", "category": "肤色", "group": "蜜桃", "tone": "shadow", "label": "投影"},
            {"hex": "#CCD3E0", "category": "头发", "group": "银灰", "title": "银丝"},
            {"hex": "#ABCDEF", "group": "冰蓝发", "name": "底色"},
            {"hex": "#112233", "category": "线稿", "name": "线稿 · 暖灰"},
            [11, 22, 33]
        ]
    });
    let data = import_palette(&serde_json::to_vec(&raw).unwrap(), "json", None).unwrap();
    assert_eq!(data.groupings.len(), data.colors.len());
    assert_eq!(
        data.color_names,
        ["", "受光", "", "投影", "银丝", "底色", "线稿 · 暖灰", ""]
    );
    assert_eq!(data.colors[1].to_hex(), "#80FDEBD6");
    assert_eq!(data.colors[1], data.colors[2]);
    assert!(data.groupings[0].is_empty());
    assert_eq!(
        data.groupings[1],
        PaletteGrouping {
            category: "肤色".into(),
            group: "蜜桃".into(),
            tone: "light".into()
        }
    );
    assert_eq!(data.groupings[2].category, "头发");
    assert_eq!(data.groupings[5].group, "冰蓝发");
    assert_eq!(data.groupings[6].category, "线稿");
    assert!(data.groupings[7].is_empty());

    let entries: Vec<_> = data
        .colors
        .iter()
        .enumerate()
        .map(|(i, &c)| (c, data.color_names[i].as_str(), data.groupings[i].clone()))
        .collect();
    let encoded = encode_json_palette_with_groups(&data.name, &entries).unwrap();
    let obj: Value = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(obj["colors"][0], json!({"hex":"#123456"}));
    assert_eq!(obj["colors"][2], raw["colors"][3]);
    assert_eq!(import_palette(&encoded, "json", None).unwrap(), data);
}

#[test]
fn palette_grouping_preserves_plain_json_and_stored_libraries() {
    let color = PaletteColor::from_rgb(1, 2, 3);
    let compact = export_palette(PaletteFormat::Json, "原色", &[color]).unwrap();
    let grouped =
        encode_json_palette_with_groups("原色", &[(color, "", PaletteGrouping::default())])
            .unwrap();
    assert_eq!(grouped, compact);
    assert_eq!(
        serde_json::from_slice::<Value>(&grouped).unwrap()["colors"],
        json!(["#010203"])
    );
    assert!(
        import_palette(&compact, "json", None)
            .unwrap()
            .groupings
            .is_empty()
    );
    let named = encode_json_palette_with_names("原色", &[(color, "深色")]).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&named).unwrap()["colors"],
        json!([{"hex":"#010203","name":"深色"}])
    );

    let plain = json!({"version": 3, "cards": [{
        "id": "custom", "name": "铅笔", "swatches": [{"argb": color.to_argb32(), "name": "深色"}]
    }]});
    let mut library = parse_palette_library_json(&serde_json::to_vec(&plain).unwrap()).unwrap();
    let swatch = &mut library.cards[0].swatches[0];
    assert!(swatch.category.is_empty() && swatch.group.is_empty() && swatch.tone.is_empty());
    swatch.category = "线稿".into();
    swatch.group = "炭黑".into();
    swatch.tone = "shadow".into();
    let saved = serialize_palette_library_json(&library).unwrap();
    assert_eq!(parse_palette_library_json(&saved).unwrap(), library);
}

#[test]
fn palette_group_labels_follow_pack_locale_and_subkey_fallback() {
    let raw = json!({"palettes": {
        "default": {
            "title": {"en": "Colors"},
            "categories": {"头发": {"en": "Hair", "zh-TW": "頭髮"}},
            "groups": {"冰蓝": {"en": "Ice Blue", "ja": "アイスブルー"}},
            "swatches": {"#ABCDEF": {"en": "Highlight"}}
        },
        "eyes": {
            "categories": {"眼珠": {"en": "Iris"}},
            "groups": {"冰蓝": {"en": "Glacier"}},
            "swatches": [{"hex": "#112233", "en": "Deep shadow"}]
        }
    }});
    let table =
        PackPaletteLocalizationTable::from_json_bytes(&serde_json::to_vec(&raw).unwrap()).unwrap();
    assert_eq!(table.localized_title("", "en-US"), Some("Colors"));
    assert_eq!(
        table.localized_category("", "头发", "zh-Hant"),
        Some("頭髮")
    );
    assert_eq!(
        table.localized_category("missing", "头发", "ko"),
        Some("Hair")
    );
    assert_eq!(
        table.localized_group("default", "冰蓝", "ja_JP"),
        Some("アイスブルー")
    );
    assert_eq!(table.localized_category("eyes", "眼珠", "en"), Some("Iris"));
    assert_eq!(table.localized_group("eyes", "冰蓝", "en"), Some("Glacier"));
    assert_eq!(table.localized_group("eyes", "其他", "en"), None);
    assert_eq!(
        table.localized_swatch_name("", 0, "abcdef", "en"),
        Some("Highlight")
    );
    assert_eq!(
        table.localized_swatch_name("eyes", 0, "", "en"),
        Some("Deep shadow")
    );
}
