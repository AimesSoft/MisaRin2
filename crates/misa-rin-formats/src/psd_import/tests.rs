use super::decode::decode_planes_to_rgba;
use super::*;
use crate::psd_adjustments::PreparedAdjustment;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::io::Write;

fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data).unwrap();
    enc.finish().unwrap()
}

fn build_flat_psd(
    is_psb: bool,
    width: u32,
    height: u32,
    depth: u16,
    color_mode: u16,
    channels: u16,
    color_mode_data: &[u8],
    image_compression: u16,
    image_payload: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"8BPS");
    out.extend_from_slice(&(if is_psb { 2u16 } else { 1u16 }).to_be_bytes());
    out.extend_from_slice(&[0u8; 6]);
    out.extend_from_slice(&channels.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&depth.to_be_bytes());
    out.extend_from_slice(&color_mode.to_be_bytes());
    // Color Mode Data
    out.extend_from_slice(&(color_mode_data.len() as u32).to_be_bytes());
    out.extend_from_slice(color_mode_data);
    // Image Resources (empty)
    out.extend_from_slice(&0u32.to_be_bytes());
    // Layer and Mask Info (empty, 4B for PSD / 8B for PSB)
    if is_psb {
        out.extend_from_slice(&0u64.to_be_bytes());
    } else {
        out.extend_from_slice(&0u32.to_be_bytes());
    }
    // Image Data Section
    out.extend_from_slice(&image_compression.to_be_bytes());
    out.extend_from_slice(image_payload);
    out
}

#[test]
fn flat_0layer_psd_and_psb_zip_and_zip_prediction() {
    // 2x1 RGB 8-bit: pixel0=(10,20,30), pixel1=(100,120,140)
    // ZIP without prediction (compression=2): planar R, G, B
    let raw_planes = vec![10u8, 100, 20, 120, 30, 140];
    let zip_payload = zlib_compress(&raw_planes);
    let psd_bytes = build_flat_psd(false, 2, 1, 8, 3, 3, &[], 2, &zip_payload);
    let doc = import_psd(psd_bytes).expect("ZIP flat PSD should import");
    assert_eq!(doc.layers.len(), 1);
    assert_eq!(doc.layers[0].name, "Background");
    assert_eq!(
        doc.layers[0].bitmap,
        vec![10, 20, 30, 255, 100, 120, 140, 255]
    );

    // ZIP with prediction (compression=3) on PSB v2: delta encoded per row
    let delta_planes = vec![10u8, 90, 20, 100, 30, 110];
    let zip_pred_payload = zlib_compress(&delta_planes);
    let psb_bytes = build_flat_psd(true, 2, 1, 8, 3, 3, &[], 3, &zip_pred_payload);
    let doc2 = import_psd(psb_bytes).expect("ZIP+Pred flat PSB should import");
    assert_eq!(doc2.layers.len(), 1);
    assert_eq!(
        doc2.layers[0].bitmap,
        vec![10, 20, 30, 255, 100, 120, 140, 255]
    );
}

#[test]
fn bitmap_1bit_indexed_cmyk_and_lab_colormodes() {
    // 1. 1-bit Bitmap: 2x1 -> 0b0100_0000 => pixel0=0 (white 255), pixel1=1 (black 0)
    let bmp = build_flat_psd(false, 2, 1, 1, 0, 1, &[], 0, &[0b0100_0000]);
    let doc_bmp = import_psd(bmp).expect("1-bit bitmap should import");
    assert_eq!(
        doc_bmp.layers[0].bitmap,
        vec![255, 255, 255, 255, 0, 0, 0, 255]
    );

    // 2. Indexed 8-bit with 768B LUT
    let mut lut = vec![0u8; 768];
    lut[1] = 200; // R[1]
    lut[256 + 1] = 100; // G[1]
    lut[512 + 1] = 50; // B[1]
    let idx_psd = build_flat_psd(false, 1, 1, 8, 2, 1, &lut, 0, &[1]);
    let doc_idx = import_psd(idx_psd).expect("indexed PSD should import");
    assert_eq!(doc_idx.layers[0].bitmap, vec![200, 100, 50, 255]);

    // 3. CMYK 8-bit (inverted): C=0% (255), M=100% (0), Y=100% (0), K=0% (255) => pure Red (255,0,0)
    let cmyk_psd = build_flat_psd(false, 1, 1, 8, 4, 4, &[], 0, &[255, 0, 0, 255]);
    let doc_cmyk = import_psd(cmyk_psd).expect("CMYK PSD should import");
    assert_eq!(doc_cmyk.layers[0].bitmap, vec![255, 0, 0, 255]);

    // 4. Lab 8-bit: L=255 (100), a=128 (0), b=128 (0) => D50 white -> sRGB white (255,255,255)
    let lab_psd = build_flat_psd(false, 1, 1, 8, 9, 3, &[], 0, &[255, 128, 128]);
    let doc_lab = import_psd(lab_psd).expect("Lab PSD should import");
    assert_eq!(doc_lab.layers[0].bitmap, vec![255, 255, 255, 255]);
}

#[test]
fn truncated_or_corrupt_psd_returns_err_without_panic() {
    for sample in [
        vec![],
        b"8BPS".to_vec(),
        b"8BPS\x00\x01\x00\x00\x00\x00\x00\x00\x00\x03\x00\x00\x00\x01\x00\x00\x00\x01\x00\x08\x00\x03".to_vec(),
        b"8BPS\x00\x01\x00\x00\x00\x00\x00\x00\x00\x03\x00\x00\x00\x01\x00\x00\x00\x01\x00\x08\x00\x03\xFF\xFF\xFF\xFF".to_vec(),
    ] {
        let res = import_psd(sample);
        assert!(res.is_err());
    }
}

#[test]
fn adjustment_layer_core_math_invert_threshold_posterize_levels_curves_hsl() {
    // 1. Invert
    let inv = PreparedAdjustment::prepare(
        &psd::AdjustmentLayerData::Invert,
        psd::ColorMode::Rgb,
        None,
    );
    assert_eq!(inv.apply_rgb(10, 100, 255), (245, 155, 0));

    // 2. Threshold (RGB & CMYK)
    let thrs_rgb = PreparedAdjustment::prepare(
        &psd::AdjustmentLayerData::Threshold { level: 128 },
        psd::ColorMode::Rgb,
        None,
    );
    assert_eq!(thrs_rgb.apply_rgb(200, 200, 200), (255, 255, 255));
    assert_eq!(thrs_rgb.apply_rgb(50, 50, 50), (0, 0, 0));

    let thrs_cmyk = PreparedAdjustment::prepare(
        &psd::AdjustmentLayerData::Threshold { level: 128 },
        psd::ColorMode::Cmyk,
        None,
    );
    assert_eq!(
        thrs_cmyk.apply_cmyk_psd(255, 255, 255, 255),
        (255, 255, 255, 255)
    );
    assert_eq!(thrs_cmyk.apply_cmyk_psd(50, 50, 50, 50), (255, 255, 255, 0));

    // 3. Posterize (levels = 4 -> 0, 85, 170, 255)
    let post = PreparedAdjustment::prepare(
        &psd::AdjustmentLayerData::Posterize { levels: 4 },
        psd::ColorMode::Rgb,
        None,
    );
    assert_eq!(post.apply_rgb(10, 100, 250), (0, 85, 255));

    // 4. Levels (output clamp + midtone gamma)
    let levl_data = psd::AdjustmentLayerData::Levels {
        records: vec![psd::LevelsChannelRecord {
            in_floor: 0,
            in_ceil: 255,
            out_floor: 50,
            out_ceil: 200,
            gamma: 100,
        }],
    };
    let levl = PreparedAdjustment::prepare(&levl_data, psd::ColorMode::Rgb, None);
    assert_eq!(levl.apply_rgb(0, 128, 255), (50, 125, 200));

    // 5. Curves (LUT direct + 2-point invert)
    let curv_data = psd::AdjustmentLayerData::Curves {
        is_map: false,
        channels: vec![psd::CurveChannel {
            channel_index: 0,
            data: psd::CurveChannelData::Points(vec![(0, 255), (255, 0)]),
        }],
    };
    let curv = PreparedAdjustment::prepare(&curv_data, psd::ColorMode::Rgb, None);
    assert_eq!(curv.apply_rgb(0, 100, 255), (255, 155, 0));

    // 6. Hue/Saturation range lightness (positive -> max(r,g,b), negative -> min(r,g,b))
    let hs_data = psd::AdjustmentLayerData::HueSaturation {
        colorize: false,
        colorization: [0, 0, 0],
        master: [0, 0, 0],
        ranges: vec![psd::HueSatRange {
            range: [315, 345, 15, 45],
            hue: 0,
            saturation: 0,
            lightness: 100,
        }],
    };
    let hs = PreparedAdjustment::prepare(&hs_data, psd::ColorMode::Rgb, None);
    assert_eq!(hs.apply_rgb(180, 100, 100), (180, 180, 180));

    // 7. Black & White 6-sector weights
    let bw_data = psd::AdjustmentLayerData::BlackAndWhite {
        reds: 40,
        yellows: 60,
        greens: 40,
        cyans: 60,
        blues: 20,
        magentas: 80,
        use_tint: false,
        tint_color: [225, 211, 179],
    };
    let bw = PreparedAdjustment::prepare(&bw_data, psd::ColorMode::Rgb, None);
    assert_eq!(bw.apply_rgb(255, 0, 0), (102, 102, 102));
}

#[test]
fn icc_profile_resource_1039_parses_and_converts_via_moxcms() {
    // 构造一个带 Resource ID 1039 (Adobe RGB / Display P3) 的最小 1x1 0-layer PSD
    let p3 = moxcms::ColorProfile::new_display_p3();
    let icc_bytes = p3.encode().expect("encode Display P3 profile");

    let mut res_block = Vec::new();
    res_block.extend_from_slice(b"8BIM");
    res_block.extend_from_slice(&1039i16.to_be_bytes());
    res_block.extend_from_slice(&[0u8, 0u8]); // empty pascal name padded to 2B
    res_block.extend_from_slice(&(icc_bytes.len() as u32).to_be_bytes());
    res_block.extend_from_slice(&icc_bytes);
    if icc_bytes.len() % 2 == 1 {
        res_block.push(0);
    }

    let mut psd_bytes = Vec::new();
    psd_bytes.extend_from_slice(b"8BPS");
    psd_bytes.extend_from_slice(&1u16.to_be_bytes());
    psd_bytes.extend_from_slice(&[0u8; 6]);
    psd_bytes.extend_from_slice(&3u16.to_be_bytes()); // RGB
    psd_bytes.extend_from_slice(&1u32.to_be_bytes()); // H=1
    psd_bytes.extend_from_slice(&1u32.to_be_bytes()); // W=1
    psd_bytes.extend_from_slice(&8u16.to_be_bytes()); // 8-bit
    psd_bytes.extend_from_slice(&3u16.to_be_bytes()); // RGB mode
    psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // Color Mode Data
    psd_bytes.extend_from_slice(&(res_block.len() as u32).to_be_bytes());
    psd_bytes.extend_from_slice(&res_block);
    psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // Layer & Mask Info
    psd_bytes.extend_from_slice(&0u16.to_be_bytes()); // Raw compression
    psd_bytes.extend_from_slice(&[50u8, 220u8, 60u8]); // P3 vivid green

    let parsed = psd::Psd::from_bytes(&psd_bytes).expect("parse PSD with ICC");
    assert!(parsed.icc_profile().is_some());

    let doc = import_psd(psd_bytes).expect("import PSD with Display P3 ICC");
    assert_eq!(doc.layers.len(), 1);
    // Display P3 (50, 220, 60) 转 sRGB 时，绿色饱和度超出 sRGB，R/G 分量会发生明显色域映射变化
    let px = &doc.layers[0].bitmap;
    assert_eq!(px[3], 255);
    assert_ne!(&px[0..3], &[50, 220, 60]);
}

#[test]
fn decode_planes_to_rgba_guards_out_of_bounds_offsets_without_panic() {
    let r = [10u8, 20, 30, 40];
    let g = [50u8, 60, 70, 80];
    let b = [90u8, 100, 110, 120];
    let a = [255u8, 200, 150, 100];

    // src_offset_x + out_w > src_w and src_offset_y + out_h > src_h must fall back safely.
    let bmp = decode_planes_to_rgba(
        psd::ColorMode::Rgb,
        psd::PsdDepth::Eight,
        &[],
        None,
        [Some(&r), Some(&g), Some(&b), None],
        Some(&a),
        2,
        2,
        1,
        1,
        2,
        2,
    )
    .expect("out-of-bounds offset should safely fall back without panicking");
    // (0,0) samples source (1,1) -> index 3; out-of-bounds pixels stay transparent zero.
    assert_eq!(&bmp[0..4], &[40, 80, 120, 100]);
    assert_eq!(&bmp[4..16], &[0u8; 12]);

    // Overflowing offsets must also never panic.
    let overflow_bmp = decode_planes_to_rgba(
        psd::ColorMode::Rgb,
        psd::PsdDepth::Eight,
        &[],
        None,
        [Some(&r), Some(&g), Some(&b), None],
        Some(&a),
        2,
        2,
        usize::MAX,
        usize::MAX,
        2,
        2,
    )
    .expect("overflowing offset should safely fall back without panicking");
    assert_eq!(overflow_bmp, vec![0u8; 16]);
}
