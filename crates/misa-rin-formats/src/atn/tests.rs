use super::*;
use crate::actions::{ActionStepKind, LayerTargetRef};

// --- 手工构造 Photoshop v16 .atn 二进制流辅助工具 ---

struct AtnBuilder {
    buf: Vec<u8>,
}

impl AtnBuilder {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn push_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn push_bool(&mut self, v: bool) {
        self.buf.push(if v { 1 } else { 0 });
    }

    fn push_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn push_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn push_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn push_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn push_f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    fn push_4(&mut self, tag: &[u8; 4]) {
        self.buf.extend_from_slice(tag);
    }

    fn push_unicode(&mut self, s: &str) {
        let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
        self.push_u32(units.len() as u32);
        for u in units {
            self.push_u16(u);
        }
    }

    fn push_len_ascii(&mut self, s: &str) {
        let bytes = s.as_bytes();
        self.push_u32(bytes.len() as u32);
        self.buf.extend_from_slice(bytes);
    }

    fn push_string_id(&mut self, id: &str) {
        let bytes = id.as_bytes();
        if bytes.len() == 4 {
            self.push_u32(0);
            self.buf.extend_from_slice(bytes);
        } else {
            self.push_u32(bytes.len() as u32);
            self.buf.extend_from_slice(bytes);
        }
    }

    fn push_item_header(
        &mut self,
        expanded: bool,
        enabled: bool,
        with_dialog: bool,
        id_type: &[u8; 4],
        event_id: &str,
        display_name: &str,
        has_desc: bool,
    ) {
        self.push_bool(expanded);
        self.push_bool(enabled);
        self.push_bool(with_dialog);
        self.push_u8(0); // dialog_options
        self.push_4(id_type);
        if id_type == b"long" {
            assert_eq!(event_id.len(), 4);
            self.buf.extend_from_slice(event_id.as_bytes());
        } else {
            self.push_len_ascii(event_id);
        }
        self.push_len_ascii(display_name);
        self.push_i32(if has_desc { -1 } else { 0 });
    }

    fn finish(self) -> Vec<u8> {
        self.buf
    }
}

#[test]
fn parses_comprehensive_v16_atn_actions() {
    let mut b = AtnBuilder::new();
    // Set header: version 16, name "Studio Pack", expanded = true, 2 actions
    b.push_u32(16);
    b.push_unicode("Studio Pack");
    b.push_bool(true);
    b.push_u32(2);

    // === Action 1: "Portrait Polish" (F3 + Cmd + Shift, Red, 6 items) ===
    b.push_u16(3); // F3
    b.push_bool(true); // Shift
    b.push_bool(true); // Cmd
    b.push_u16(1); // Red
    b.push_unicode("Portrait Polish");
    b.push_bool(true); // expanded
    b.push_u32(6); // 6 items

    // Item 1: Make Layer (Mk  ) with nested Usng descriptor (Nm   = "Glow")
    b.push_item_header(false, true, false, b"long", "Mk  ", "Make", true);
    b.push_unicode("");
    b.push_string_id("Mk  ");
    b.push_u32(2); // null + Usng
    // key: null -> obj [Clss Lyr ]
    b.push_string_id("null");
    b.push_4(b"obj ");
    b.push_u32(1);
    b.push_4(b"Clss");
    b.push_unicode("");
    b.push_string_id("Lyr ");
    // key: Usng -> Objc Lyr  { Nm   = "Glow" }
    b.push_string_id("Usng");
    b.push_4(b"Objc");
    b.push_unicode("Layer");
    b.push_string_id("Lyr ");
    b.push_u32(1);
    b.push_string_id("Nm  ");
    b.push_4(b"TEXT");
    b.push_unicode("Glow");

    // Item 2: Gaussian Blur (GsnB) with UntF #Pxl 8.5, with_dialog = true
    b.push_item_header(false, true, true, b"long", "GsnB", "Gaussian Blur", true);
    b.push_unicode("Gaussian Blur");
    b.push_string_id("GsnB");
    b.push_u32(1);
    b.push_string_id("Rds ");
    b.push_4(b"UntF");
    b.push_4(b"#Pxl");
    b.push_f64(8.5);

    // Item 3: Hue/Saturation (HStr) with nested VlLs Adjs -> Objc { H   , Strt, Lght }
    b.push_item_header(false, true, false, b"long", "HStr", "Hue/Saturation", true);
    b.push_unicode("Hue/Saturation");
    b.push_string_id("HStr");
    b.push_u32(2);
    b.push_string_id("Clrz");
    b.push_4(b"bool");
    b.push_bool(false);
    b.push_string_id("Adjs");
    b.push_4(b"VlLs");
    b.push_u32(1);
    b.push_4(b"Objc");
    b.push_unicode("Hue/Saturation Adjustment");
    b.push_string_id("Hst2");
    b.push_u32(3);
    b.push_string_id("H   ");
    b.push_4(b"long");
    b.push_i32(-15);
    b.push_string_id("Strt");
    b.push_4(b"long");
    b.push_i32(22);
    b.push_string_id("Lght");
    b.push_4(b"long");
    b.push_i32(5);

    // Item 4: Select Layer Backward (Slct) with Enmr Ordn Bckw
    b.push_item_header(false, true, false, b"long", "Slct", "Select", true);
    b.push_unicode("");
    b.push_string_id("Slct");
    b.push_u32(1);
    b.push_string_id("null");
    b.push_4(b"obj ");
    b.push_u32(1);
    b.push_4(b"Enmr");
    b.push_unicode("");
    b.push_string_id("Lyr ");
    b.push_string_id("Ordn");
    b.push_string_id("Bckw");

    // Item 5: Stop (Stop) with Msge + Cntn = true
    b.push_item_header(true, true, false, b"long", "Stop", "Stop", true);
    b.push_unicode("Stop");
    b.push_string_id("Stop");
    b.push_u32(2);
    b.push_string_id("Msge");
    b.push_4(b"TEXT");
    b.push_unicode("请先框选需要柔化的主体区域");
    b.push_string_id("Cntn");
    b.push_4(b"bool");
    b.push_bool(true);

    // Item 6: Unknown PS Event ("Crvs") with mixed descriptor types (comp, doub, alis, enum)
    b.push_item_header(false, true, false, b"long", "Crvs", "Curves", true);
    b.push_unicode("Curves");
    b.push_string_id("Crvs");
    b.push_u32(4);
    b.push_string_id("Prst");
    b.push_4(b"enum");
    b.push_string_id("CrvP");
    b.push_string_id("Cstm");
    b.push_string_id("Seed");
    b.push_4(b"comp");
    b.push_i64(9876543210);
    b.push_string_id("Gmma");
    b.push_4(b"doub");
    b.push_f64(1.25);
    b.push_string_id("Blob");
    b.push_4(b"alis");
    b.push_u32(4);
    b.push_4(b"DATA");

    // === Action 2: "Layer & Canvas Utils" (no shortcut, Blue, 5 items) ===
    b.push_u16(0);
    b.push_bool(false);
    b.push_bool(false);
    b.push_u16(5); // Blue
    b.push_unicode("Layer & Canvas Utils");
    b.push_bool(false);
    b.push_u32(5);

    // Item 1: Select Layer by name ("Lineart")
    b.push_item_header(false, true, false, b"TEXT", "select", "Select Layer", true);
    b.push_unicode("");
    b.push_string_id("Slct");
    b.push_u32(1);
    b.push_string_id("null");
    b.push_4(b"obj ");
    b.push_u32(1);
    b.push_4(b"name");
    b.push_unicode("");
    b.push_string_id("Lyr ");
    b.push_unicode("Lineart");

    // Item 2: Set Layer Opacity to 40% (setd)
    b.push_item_header(false, true, false, b"long", "setd", "Set", true);
    b.push_unicode("");
    b.push_string_id("setd");
    b.push_u32(2);
    b.push_string_id("null");
    b.push_4(b"obj ");
    b.push_u32(1);
    b.push_4(b"Enmr");
    b.push_unicode("");
    b.push_string_id("Lyr ");
    b.push_string_id("Ordn");
    b.push_string_id("Trgt");
    b.push_string_id("T   ");
    b.push_4(b"Objc");
    b.push_unicode("Layer");
    b.push_string_id("Lyr ");
    b.push_u32(1);
    b.push_string_id("Opct");
    b.push_4(b"UntF");
    b.push_4(b"#Prc");
    b.push_f64(40.0);

    // Item 3: Set Blend Mode to Multiply (setd)
    b.push_item_header(false, true, false, b"long", "setd", "Set", true);
    b.push_unicode("");
    b.push_string_id("setd");
    b.push_u32(2);
    b.push_string_id("null");
    b.push_4(b"obj ");
    b.push_u32(1);
    b.push_4(b"Enmr");
    b.push_unicode("");
    b.push_string_id("Lyr ");
    b.push_string_id("Ordn");
    b.push_string_id("Trgt");
    b.push_string_id("T   ");
    b.push_4(b"Objc");
    b.push_unicode("Layer");
    b.push_string_id("Lyr ");
    b.push_u32(1);
    b.push_string_id("Md  ");
    b.push_4(b"enum");
    b.push_string_id("BlnM");
    b.push_string_id("Mltp");

    // Item 4: Image Size (ImgS) 2048 x 1024 Bicubic
    b.push_item_header(false, true, false, b"long", "ImgS", "Image Size", true);
    b.push_unicode("");
    b.push_string_id("ImgS");
    b.push_u32(3);
    b.push_string_id("Wdth");
    b.push_4(b"UntF");
    b.push_4(b"#Pxl");
    b.push_f64(2048.0);
    b.push_string_id("Hght");
    b.push_4(b"UntF");
    b.push_4(b"#Pxl");
    b.push_f64(1024.0);
    b.push_string_id("Intr");
    b.push_4(b"enum");
    b.push_string_id("Intp");
    b.push_string_id("Bcbc");

    // Item 5: Inverse Selection (Invs, no descriptor)
    b.push_item_header(false, true, false, b"long", "Invs", "Inverse", false);

    let bytes = b.finish();
    let set = parse_atn_bytes(&bytes).expect("parse v16 atn");

    assert_eq!(set.name, "Studio Pack");
    assert!(set.expanded);
    assert_eq!(set.actions.len(), 2);

    // Verify Action 1
    let a1 = &set.actions[0];
    assert_eq!(a1.name, "Portrait Polish");
    assert_eq!(a1.color, ActionLabelColor::Red);
    assert_eq!(a1.shortcut, "Cmd+Shift+F3");
    assert!(a1.expanded);
    assert_eq!(a1.steps.len(), 6);

    // Step 1: Make Layer
    match &a1.steps[0].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.add_layer");
            assert_eq!(params["name"], "Glow");
        }
        other => panic!("expected add_layer, got {other:?}"),
    }

    // Step 2: Gaussian Blur
    assert!(a1.steps[1].modal_control);
    assert!(a1.steps[1].has_dialog);
    match &a1.steps[1].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.apply_filter_direct");
            assert_eq!(params["kind"], "GaussianBlur");
            assert_eq!(params["p1"], 8.5);
        }
        other => panic!("expected GaussianBlur, got {other:?}"),
    }

    // Step 3: Hue/Saturation
    match &a1.steps[2].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.apply_filter_direct");
            assert_eq!(params["kind"], "HueSaturation");
            assert_eq!(params["p1"], -15.0);
            assert_eq!(params["p2"], 22.0);
            assert_eq!(params["p3"], 5.0);
        }
        other => panic!("expected HueSaturation, got {other:?}"),
    }

    // Step 4: Select Layer Backward
    match &a1.steps[3].kind {
        ActionStepKind::Command {
            target,
            params,
            layer_target,
        } => {
            assert_eq!(target, "misarin.select_relative_layer");
            assert_eq!(params["direction"], "backward");
            assert_eq!(*layer_target, Some(LayerTargetRef::Backward));
        }
        other => panic!("expected select_relative_layer, got {other:?}"),
    }

    // Step 5: Stop
    assert!(a1.steps[4].expanded);
    match &a1.steps[4].kind {
        ActionStepKind::Stop {
            message,
            allow_continue,
        } => {
            assert_eq!(message, "请先框选需要柔化的主体区域");
            assert!(*allow_continue);
        }
        other => panic!("expected Stop, got {other:?}"),
    }

    // Step 6: Unknown event Crvs -> UnsupportedImported & disabled
    assert!(!a1.steps[5].enabled);
    assert!(a1.steps[5].detail_lines.len() >= 4);
    match &a1.steps[5].kind {
        ActionStepKind::UnsupportedImported {
            ps_event,
            ps_name,
            raw_params,
        } => {
            assert_eq!(ps_event, "Crvs");
            assert_eq!(ps_name, "Curves");
            assert_eq!(raw_params["Seed"], 9876543210i64);
            assert_eq!(raw_params["Gmma"], 1.25);
        }
        other => panic!("expected UnsupportedImported, got {other:?}"),
    }

    // Verify Action 2
    let a2 = &set.actions[1];
    assert_eq!(a2.color, ActionLabelColor::Blue);
    assert_eq!(a2.shortcut, "");
    assert_eq!(a2.steps.len(), 5);

    match &a2.steps[0].kind {
        ActionStepKind::Command {
            target,
            params,
            layer_target,
        } => {
            assert_eq!(target, "misarin.select_layer_by_name");
            assert_eq!(params["name"], "Lineart");
            assert_eq!(
                *layer_target,
                Some(LayerTargetRef::ByName("Lineart".to_string()))
            );
        }
        other => panic!("expected select_layer_by_name, got {other:?}"),
    }
    match &a2.steps[1].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.set_layer_opacity");
            assert!((params["opacity"].as_f64().unwrap() - 0.4).abs() < 1e-6);
        }
        other => panic!("expected set_layer_opacity, got {other:?}"),
    }
    match &a2.steps[2].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.set_layer_blend_mode");
            assert_eq!(params["mode"], "Multiply");
        }
        other => panic!("expected set_layer_blend_mode, got {other:?}"),
    }
    match &a2.steps[3].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.resize_image");
            assert_eq!(params["width"], 2048);
            assert_eq!(params["height"], 1024);
            assert_eq!(params["resample"], "Lanczos");
        }
        other => panic!("expected resize_image, got {other:?}"),
    }
    match &a2.steps[4].kind {
        ActionStepKind::Command { target, .. } => {
            assert_eq!(target, "misarin.invert_selection");
        }
        other => panic!("expected invert_selection, got {other:?}"),
    }
}

#[test]
fn maps_canvas_rotate_flip_transform_and_setd_color_selection() {
    let mut b = AtnBuilder::new();
    b.push_u32(16);
    b.push_unicode("Geometry & Color");
    b.push_bool(true);
    b.push_u32(1);

    b.push_u16(0);
    b.push_bool(false);
    b.push_bool(false);
    b.push_u16(4); // Green
    b.push_unicode("All Ops");
    b.push_bool(false);
    b.push_u32(6);

    // 1. Rotate 90 CCW (-90 deg)
    b.push_item_header(false, true, false, b"long", "Rtte", "Rotate Canvas", true);
    b.push_unicode("");
    b.push_string_id("Rtte");
    b.push_u32(1);
    b.push_string_id("Angl");
    b.push_4(b"UntF");
    b.push_4(b"#Ang");
    b.push_f64(-90.0);

    // 2. Flip Vertical
    b.push_item_header(false, true, false, b"long", "Flip", "Flip Canvas", true);
    b.push_unicode("");
    b.push_string_id("Flip");
    b.push_u32(1);
    b.push_string_id("Axis");
    b.push_4(b"enum");
    b.push_string_id("Ornt");
    b.push_string_id("Vrtc");

    // 3. Transform (Trnf) with Ofst, Wdth 150%, Hght 80%, Angl 30
    b.push_item_header(false, true, false, b"long", "Trnf", "Transform", true);
    b.push_unicode("");
    b.push_string_id("Trnf");
    b.push_u32(4);
    b.push_string_id("Ofst");
    b.push_4(b"Objc");
    b.push_unicode("Offset");
    b.push_string_id("Ofst");
    b.push_u32(2);
    b.push_string_id("Hrzn");
    b.push_4(b"UntF");
    b.push_4(b"#Pxl");
    b.push_f64(12.0);
    b.push_string_id("Vrtc");
    b.push_4(b"UntF");
    b.push_4(b"#Pxl");
    b.push_f64(-8.0);
    b.push_string_id("Wdth");
    b.push_4(b"UntF");
    b.push_4(b"#Prc");
    b.push_f64(150.0);
    b.push_string_id("Hght");
    b.push_4(b"UntF");
    b.push_4(b"#Prc");
    b.push_f64(80.0);
    b.push_string_id("Angl");
    b.push_4(b"UntF");
    b.push_4(b"#Ang");
    b.push_f64(30.0);

    // 4. Set Selection None (Deselect)
    b.push_item_header(false, true, false, b"long", "setd", "Set Selection", true);
    b.push_unicode("");
    b.push_string_id("setd");
    b.push_u32(2);
    b.push_string_id("null");
    b.push_4(b"obj ");
    b.push_u32(1);
    b.push_4(b"prop");
    b.push_unicode("");
    b.push_string_id("Chnl");
    b.push_string_id("fsel");
    b.push_string_id("T   ");
    b.push_4(b"enum");
    b.push_string_id("Ordn");
    b.push_string_id("None");

    // 5. Set Foreground Color (#102030)
    b.push_item_header(
        false,
        true,
        false,
        b"long",
        "setd",
        "Set Foreground Color",
        true,
    );
    b.push_unicode("");
    b.push_string_id("setd");
    b.push_u32(2);
    b.push_string_id("null");
    b.push_4(b"obj ");
    b.push_u32(1);
    b.push_4(b"prop");
    b.push_unicode("");
    b.push_string_id("Clr ");
    b.push_string_id("FrgC");
    b.push_string_id("T   ");
    b.push_4(b"Objc");
    b.push_unicode("RGB Color");
    b.push_string_id("RGBC");
    b.push_u32(3);
    b.push_string_id("Rd  ");
    b.push_4(b"doub");
    b.push_f64(16.0);
    b.push_string_id("Grn ");
    b.push_4(b"doub");
    b.push_f64(32.0);
    b.push_string_id("Bl  ");
    b.push_4(b"doub");
    b.push_f64(48.0);

    // 6. Canvas Size (TopLeft, 800x600)
    b.push_item_header(false, true, false, b"long", "CnvS", "Canvas Size", true);
    b.push_unicode("");
    b.push_string_id("CnvS");
    b.push_u32(4);
    b.push_string_id("Wdth");
    b.push_4(b"UntF");
    b.push_4(b"#Pxl");
    b.push_f64(800.0);
    b.push_string_id("Hght");
    b.push_4(b"UntF");
    b.push_4(b"#Pxl");
    b.push_f64(600.0);
    b.push_string_id("Hrzn");
    b.push_4(b"enum");
    b.push_string_id("HrzL");
    b.push_string_id("Left");
    b.push_string_id("Vrtc");
    b.push_4(b"enum");
    b.push_string_id("VrtL");
    b.push_string_id("Top ");

    let set = parse_atn_bytes(&b.finish()).expect("parse geometry atn");
    let steps = &set.actions[0].steps;
    assert_eq!(steps.len(), 6);

    assert!(matches!(
        &steps[0].kind,
        ActionStepKind::Command { target, .. } if target == "misarin.rotate_canvas_90_ccw"
    ));
    assert!(matches!(
        &steps[1].kind,
        ActionStepKind::Command { target, .. } if target == "misarin.flip_canvas_vertical"
    ));
    match &steps[2].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.apply_free_transform_direct");
            assert_eq!(params["translate_x"], 12.0);
            assert_eq!(params["translate_y"], -8.0);
            assert_eq!(params["scale_x"], 1.5);
            assert_eq!(params["scale_y"], 0.8);
            assert_eq!(params["rotation_deg"], 30.0);
        }
        other => panic!("expected free transform, got {other:?}"),
    }
    assert!(matches!(
        &steps[3].kind,
        ActionStepKind::Command { target, .. } if target == "misarin.deselect"
    ));
    match &steps[4].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.set_primary_color_argb");
            assert_eq!(params["argb"], 0xFF10_2030u32 as i64);
            assert_eq!(params["hex"], "#102030");
        }
        other => panic!("expected set_primary_color_argb, got {other:?}"),
    }
    match &steps[5].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.resize_canvas");
            assert_eq!(params["width"], 800);
            assert_eq!(params["height"], 600);
            assert_eq!(params["anchor"], "TopLeft");
        }
        other => panic!("expected resize_canvas, got {other:?}"),
    }
}

#[test]
fn maps_remaining_filters_layer_ops_and_descriptor_types() {
    let mut b = AtnBuilder::new();
    b.push_u32(16);
    b.push_unicode("Extended Coverage");
    b.push_bool(true);
    b.push_u32(1);

    b.push_u16(12); // F12
    b.push_bool(false);
    b.push_bool(true); // Cmd
    b.push_u16(6); // Purple
    b.push_unicode("Extended Ops");
    b.push_bool(false);
    b.push_u32(10);

    // 1. BrgC (Brightness +15, Contrast +30)
    b.push_item_header(
        false,
        true,
        false,
        b"long",
        "BrgC",
        "Brightness/Contrast",
        true,
    );
    b.push_unicode("");
    b.push_string_id("BrgC");
    b.push_u32(2);
    b.push_string_id("Brgh");
    b.push_4(b"long");
    b.push_i32(15);
    b.push_string_id("Cntr");
    b.push_4(b"long");
    b.push_i32(30);

    // 2. USM  (Unsharp Mask: Amnt 80%, Rds 2.0, Thsh 4)
    b.push_item_header(false, true, false, b"long", "USM ", "Unsharp Mask", true);
    b.push_unicode("");
    b.push_string_id("USM ");
    b.push_u32(3);
    b.push_string_id("Amnt");
    b.push_4(b"UntF");
    b.push_4(b"#Prc");
    b.push_f64(80.0);
    b.push_string_id("Rds ");
    b.push_4(b"UntF");
    b.push_4(b"#Pxl");
    b.push_f64(2.0);
    b.push_string_id("Thsh");
    b.push_4(b"long");
    b.push_i32(4);

    // 3. AdNs (Add Noise: 12%, monochromatic = true)
    b.push_item_header(false, true, false, b"long", "AdNs", "Add Noise", true);
    b.push_unicode("");
    b.push_string_id("AdNs");
    b.push_u32(2);
    b.push_string_id("Ns  ");
    b.push_4(b"UntF");
    b.push_4(b"#Prc");
    b.push_f64(12.0);
    b.push_string_id("Mnch");
    b.push_4(b"bool");
    b.push_bool(true);

    // 4. Dstt (Desaturate -> BlackAndWhite)
    b.push_item_header(false, true, false, b"long", "Dstt", "Desaturate", false);

    // 5. Invr (Invert)
    b.push_item_header(false, true, false, b"long", "Invr", "Invert", false);

    // 6. Dplc (Duplicate Layer)
    b.push_item_header(false, true, false, b"long", "Dplc", "Duplicate", true);
    b.push_unicode("");
    b.push_string_id("Dplc");
    b.push_u32(1);
    b.push_string_id("Nm  ");
    b.push_4(b"TEXT");
    b.push_unicode("Layer Copy");

    // 7. Dlt  (Delete Active Layer)
    b.push_item_header(false, true, false, b"long", "Dlt ", "Delete", false);

    // 8. Mrg2 (Merge Down)
    b.push_item_header(false, true, false, b"long", "Mrg2", "Merge Layers", false);

    // 9. FltI (Flatten Image)
    b.push_item_header(false, true, false, b"long", "FltI", "Flatten Image", false);

    // 10. Unknown event exercising GlbO, type, GlbC, tdta, Pth , rele, Idnt, indx
    b.push_item_header(false, true, false, b"long", "PlgS", "Custom Plugin", true);
    b.push_unicode("Plugin");
    b.push_string_id("PlgS");
    b.push_u32(6);
    b.push_string_id("Glb1");
    b.push_4(b"GlbO");
    b.push_unicode("");
    b.push_string_id("Sub ");
    b.push_u32(0);
    b.push_string_id("Typ1");
    b.push_4(b"type");
    b.push_unicode("MyClass");
    b.push_string_id("Cls1");
    b.push_string_id("Typ2");
    b.push_4(b"GlbC");
    b.push_unicode("GlobalClass");
    b.push_string_id("Cls2");
    b.push_string_id("Raw1");
    b.push_4(b"tdta");
    b.push_u32(3);
    b.push_u8(1);
    b.push_u8(2);
    b.push_u8(3);
    b.push_string_id("Fil1");
    b.push_4(b"Pth ");
    b.push_u32(4);
    b.push_4(b"PATH");
    b.push_string_id("Refs");
    b.push_4(b"obj ");
    b.push_u32(3);
    b.push_4(b"rele");
    b.push_unicode("");
    b.push_string_id("Lyr ");
    b.push_i32(-2);
    b.push_4(b"Idnt");
    b.push_unicode("");
    b.push_string_id("Lyr ");
    b.push_u32(42);
    b.push_4(b"indx");
    b.push_unicode("");
    b.push_string_id("Lyr ");
    b.push_u32(3);

    let set = parse_atn_bytes(&b.finish()).expect("parse extended atn");
    let a = &set.actions[0];
    assert_eq!(a.color, ActionLabelColor::Purple);
    assert_eq!(a.shortcut, "Cmd+F12");
    assert_eq!(a.steps.len(), 10);

    match &a.steps[0].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.apply_filter_direct");
            assert_eq!(params["kind"], "BrightnessContrast");
            assert_eq!(params["p1"], 15.0);
            assert_eq!(params["p2"], 30.0);
        }
        other => panic!("unexpected: {other:?}"),
    }
    match &a.steps[1].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.apply_filter_direct");
            assert_eq!(params["kind"], "Sharpen");
            assert_eq!(params["p1"], 80.0);
            assert_eq!(params["p2"], 2.0);
            assert_eq!(params["int_param"], 4);
        }
        other => panic!("unexpected: {other:?}"),
    }
    match &a.steps[2].kind {
        ActionStepKind::Command { target, params, .. } => {
            assert_eq!(target, "misarin.apply_filter_direct");
            assert_eq!(params["kind"], "Noise");
            assert_eq!(params["p1"], 12.0);
            assert_eq!(params["monochromatic"], true);
        }
        other => panic!("unexpected: {other:?}"),
    }
    assert!(matches!(
        &a.steps[3].kind,
        ActionStepKind::Command { target, params, .. }
            if target == "misarin.apply_filter_direct" && params["kind"] == "BlackAndWhite"
    ));
    assert!(matches!(
        &a.steps[4].kind,
        ActionStepKind::Command { target, params, .. }
            if target == "misarin.apply_filter_direct" && params["kind"] == "Invert"
    ));
    assert!(matches!(
        &a.steps[5].kind,
        ActionStepKind::Command { target, params, .. }
            if target == "misarin.duplicate_layer" && params["name"] == "Layer Copy"
    ));
    assert!(matches!(
        &a.steps[6].kind,
        ActionStepKind::Command { target, layer_target: Some(LayerTargetRef::Active), .. }
            if target == "misarin.delete_layer"
    ));
    assert!(matches!(
        &a.steps[7].kind,
        ActionStepKind::Command { target, .. } if target == "misarin.merge_layer_down"
    ));
    assert!(matches!(
        &a.steps[8].kind,
        ActionStepKind::Command { target, .. } if target == "misarin.flatten_layers"
    ));
    assert!(!a.steps[9].enabled);
    assert!(matches!(
        &a.steps[9].kind,
        ActionStepKind::UnsupportedImported { ps_event, .. } if ps_event == "PlgS"
    ));
}

#[test]
fn rejects_corrupted_or_unsupported_atn_gracefully() {
    assert!(parse_atn_bytes(b"").is_err());
    assert!(parse_atn_bytes(b"8BPS\x00\x01\x00\x00\x00\x00").is_err());

    // Unsupported version 99
    let mut bad_ver = Vec::new();
    bad_ver.extend_from_slice(&99u32.to_be_bytes());
    bad_ver.extend_from_slice(&[0u8; 16]);
    assert!(matches!(
        parse_atn_bytes(&bad_ver),
        Err(FormatError::Unsupported(_))
    ));
}
