//! MediaPipe `hand_landmarker.task` ZIP/GZIP unpacker and two-stage hand detection pipeline
//! (BlazePalm 192x192 SSD detector + 224x224 Hand Landmarks detector).

use std::f32::consts::{FRAC_PI_2, PI};
use std::io::{Cursor, Read};

use super::super::types::HandSide;
use super::tflite::{HandModel, TfliteModel};

const PALM_INPUT_SIZE: usize = 192;
const LANDMARK_INPUT_SIZE: usize = 224;
const MAX_HANDS: usize = 2;
const PALM_MIN_SCORE: f32 = 0.5;
const PALM_NMS_IOU_THRESH: f32 = 0.3;
const LANDMARK_MIN_PRESENCE: f32 = 0.5;

/// Output of the two-stage MediaPipe hand landmark pipeline for one hand.
#[derive(Debug, Clone)]
pub struct DetectedHand {
    /// True anatomical hand side in an unmirrored photo.
    pub side: HandSide,
    /// Hand presence confidence in `[0, 1]`.
    pub score: f32,
    /// Handedness confidence in `[0, 1]` for `side`.
    pub handedness_score: f32,
    /// 21 hand landmarks in image pixel coordinates:
    /// `x` right (px), `y` down (px), `z` relative depth to wrist (px, away from camera is positive).
    pub landmarks_px: [[f32; 3]; 21],
    /// 21 hand landmarks in normalized `[0, 1]` image coordinates `[x / w, y / h]`.
    pub landmarks_2d_norm: [[f32; 2]; 21],
}

/// Unpacked MediaPipe `hand_landmarker.task` two-stage detector (`Send + Sync`).
#[derive(Debug, Clone)]
pub struct HandLandmarkDetector {
    palm_model: HandModel,
    landmark_model: HandModel,
    anchors: Vec<[f32; 2]>,
    lm_idx: usize,
    presence_idx: usize,
    handedness_idx: usize,
}

impl HandLandmarkDetector {
    /// Load from raw `hand_landmarker.task` (ZIP) or `hand_landmarker.task.gzip` bytes.
    pub fn from_task_bytes(task_bytes: &[u8]) -> Result<Self, String> {
        let (palm_bytes, landmark_bytes) = unpack_task_bundle(task_bytes)?;
        let palm_model = TfliteModel::from_bytes(&palm_bytes)
            .map_err(|e| format!("Failed to load hand_detector.tflite: {e}"))?;
        let landmark_model = TfliteModel::from_bytes(&landmark_bytes)
            .map_err(|e| format!("Failed to load hand_landmarks_detector.tflite: {e}"))?;

        let palm_in = palm_model.input_shapes();
        if palm_in.first().copied() != Some(&[1, PALM_INPUT_SIZE, PALM_INPUT_SIZE, 3][..]) {
            return Err(format!("Unexpected palm detector input shape: {palm_in:?}"));
        }
        let lm_in = landmark_model.input_shapes();
        if lm_in.first().copied() != Some(&[1, LANDMARK_INPUT_SIZE, LANDMARK_INPUT_SIZE, 3][..]) {
            return Err(format!(
                "Unexpected landmark detector input shape: {lm_in:?}"
            ));
        }

        // Identify landmark model outputs by name/shape:
        // Identity [1, 63] -> 2D+z landmarks in 224px ROI space
        // Identity_1 [1, 1] -> hand presence score (handflag)
        // Identity_2 [1, 1] -> handedness score
        let out_names = landmark_model.output_names();
        let out_shapes = landmark_model.output_shapes();
        let lm_idx = out_names
            .iter()
            .position(|&n| n == "Identity")
            .or_else(|| out_shapes.iter().position(|&s| s == [1, 63]))
            .ok_or_else(|| "Landmark model missing [1, 63] landmarks output".to_string())?;
        let presence_idx = out_names
            .iter()
            .position(|&n| n == "Identity_1")
            .or_else(|| out_shapes.iter().position(|&s| s == [1, 1]))
            .ok_or_else(|| "Landmark model missing presence score output".to_string())?;
        let handedness_idx = out_names
            .iter()
            .position(|&n| n == "Identity_2")
            .or_else(|| {
                out_shapes
                    .iter()
                    .enumerate()
                    .find(|&(i, s)| i != presence_idx && *s == [1, 1])
                    .map(|(i, _)| i)
            })
            .ok_or_else(|| "Landmark model missing handedness score output".to_string())?;

        Ok(Self {
            palm_model: palm_model.into(),
            landmark_model: landmark_model.into(),
            anchors: generate_blazepalm_anchors(),
            lm_idx,
            presence_idx,
            handedness_idx,
        })
    }

    /// Run two-stage hand detection and 21-point landmark extraction on an RGBA8 image.
    pub fn detect_rgba(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Vec<DetectedHand>, String> {
        if width == 0 || height == 0 {
            return Err("Image dimensions must be non-zero".to_string());
        }
        let expected_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| "Image dimensions overflow".to_string())?;
        if rgba.len() < expected_len {
            return Err(format!(
                "RGBA buffer too small: expected at least {expected_len}, got {}",
                rgba.len()
            ));
        }

        // Stage 1: Letterbox image to 192x192 in [0, 1] and run palm detector.
        let (palm_input, pad_x, pad_y) =
            letterbox_rgba_to_f32(rgba, width, height, PALM_INPUT_SIZE);
        let palm_outs = self.palm_model.invoke(&palm_input)?;

        // Locate [1, 2016, 18] boxes and [1, 2016, 1] scores outputs.
        let (boxes, scores) = if palm_outs.len() >= 2 && palm_outs[0].len() == 2016 * 18 {
            (&palm_outs[0], &palm_outs[1])
        } else if palm_outs.len() >= 2 && palm_outs[1].len() == 2016 * 18 {
            (&palm_outs[1], &palm_outs[0])
        } else {
            return Err(format!(
                "Unexpected palm detector output sizes: {:?}",
                palm_outs.iter().map(|v| v.len()).collect::<Vec<_>>()
            ));
        };

        let detections = decode_and_nms_palms(boxes, scores, &self.anchors, pad_x, pad_y);

        // Stage 2: For each detected palm (up to 2), rotate-crop 224x224 ROI and predict landmarks.
        let img_w = width as f32;
        let img_h = height as f32;
        let mut results = Vec::new();

        for det in detections.into_iter().take(MAX_HANDS) {
            let roi = palm_detection_to_roi(&det, img_w, img_h);
            let lm_input = crop_rotated_roi_rgba(rgba, width, height, &roi, LANDMARK_INPUT_SIZE);
            let lm_outs = self.landmark_model.invoke(&lm_input)?;

            let presence = lm_outs[self.presence_idx][0];
            if presence < LANDMARK_MIN_PRESENCE {
                continue;
            }

            let raw_handedness = lm_outs[self.handedness_idx][0];
            // MediaPipe hand_landmarks_detector.tflite handedness output:
            // In unmirrored coordinates, score >= 0.5 corresponds to anatomical Right hand,
            // and score < 0.5 corresponds to anatomical Left hand.
            let (side, handedness_score) = if raw_handedness >= 0.5 {
                (HandSide::Right, raw_handedness)
            } else {
                (HandSide::Left, 1.0 - raw_handedness)
            };

            let raw_lm = &lm_outs[self.lm_idx];
            if raw_lm.len() < 63 {
                return Err(format!(
                    "Landmark output too short: expected 63, got {}",
                    raw_lm.len()
                ));
            }

            let cos_r = roi.rotation.cos();
            let sin_r = roi.rotation.sin();
            let mut landmarks_px = [[0.0f32; 3]; 21];
            let mut landmarks_2d_norm = [[0.0f32; 2]; 21];

            for i in 0..21 {
                let u = raw_lm[i * 3] / LANDMARK_INPUT_SIZE as f32 - 0.5;
                let v = raw_lm[i * 3 + 1] / LANDMARK_INPUT_SIZE as f32 - 0.5;
                let z_norm = raw_lm[i * 3 + 2] / LANDMARK_INPUT_SIZE as f32;

                let px = roi.cx + (u * cos_r - v * sin_r) * roi.size;
                let py = roi.cy + (u * sin_r + v * cos_r) * roi.size;
                let pz = z_norm * roi.size;

                landmarks_px[i] = [px, py, pz];
                landmarks_2d_norm[i] = [px / img_w, py / img_h];
            }

            results.push(DetectedHand {
                side,
                score: presence,
                handedness_score,
                landmarks_px,
                landmarks_2d_norm,
            });
        }

        // Sort highest confidence first.
        results.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(results)
    }
}

/// Validate a `hand_landmarker.task` (or `.task.gzip`) bundle without running inference.
pub fn validate_task_bundle(task_bytes: &[u8]) -> Result<(), String> {
    let _ = HandLandmarkDetector::from_task_bytes(task_bytes)?;
    Ok(())
}

/// Extract `(hand_detector.tflite, hand_landmarks_detector.tflite)` from a `.task` ZIP or `.task.gzip`.
pub fn unpack_task_bundle(bytes: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    let owned_zip;
    let zip_bytes = if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        owned_zip = gunzip_via_zip(bytes)?;
        owned_zip.as_slice()
    } else {
        bytes
    };

    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| format!("Invalid hand_landmarker.task ZIP archive: {e}"))?;

    let mut palm_bytes = None;
    let mut landmark_bytes = None;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry {i}: {e}"))?;
        let name = entry.name().to_string();
        if name.ends_with("hand_detector.tflite") {
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("Failed reading {name}: {e}"))?;
            palm_bytes = Some(buf);
        } else if name.ends_with("hand_landmarks_detector.tflite") {
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("Failed reading {name}: {e}"))?;
            landmark_bytes = Some(buf);
        }
    }

    match (palm_bytes, landmark_bytes) {
        (Some(p), Some(l)) => Ok((p, l)),
        (None, _) => Err("hand_landmarker.task is missing hand_detector.tflite".to_string()),
        (_, None) => {
            Err("hand_landmarker.task is missing hand_landmarks_detector.tflite".to_string())
        }
    }
}

/// Decompress a single-member GZIP byte stream using the workspace's `zip` (flate2) crate
/// by wrapping the raw RFC-1951 DEFLATE payload in an in-memory minimal ZIP container.
fn gunzip_via_zip(gz: &[u8]) -> Result<Vec<u8>, String> {
    if gz.len() < 18 || gz[0] != 0x1f || gz[1] != 0x8b || gz[2] != 8 {
        return Err("Invalid GZIP header".to_string());
    }
    let flg = gz[3];
    let mut pos = 10usize;
    if flg & 0x04 != 0 {
        // FEXTRA
        if pos + 2 > gz.len() {
            return Err("Truncated GZIP FEXTRA".to_string());
        }
        let xlen = u16::from_le_bytes([gz[pos], gz[pos + 1]]) as usize;
        pos += 2 + xlen;
    }
    if flg & 0x08 != 0 {
        // FNAME (null-terminated)
        while pos < gz.len() && gz[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flg & 0x10 != 0 {
        // FCOMMENT (null-terminated)
        while pos < gz.len() && gz[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flg & 0x02 != 0 {
        // FHCRC
        pos += 2;
    }
    if pos + 8 > gz.len() {
        return Err("Truncated GZIP payload".to_string());
    }

    let deflate_payload = &gz[pos..gz.len() - 8];
    let trailer = &gz[gz.len() - 8..];
    let crc32 = u32::from_le_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
    let isize_uncompressed = u32::from_le_bytes([trailer[4], trailer[5], trailer[6], trailer[7]]);
    let comp_size = deflate_payload.len() as u32;

    // Construct a minimal valid single-entry ZIP with method 8 (DEFLATE)
    let name = b"t";
    let mut synthetic =
        Vec::with_capacity(30 + name.len() + deflate_payload.len() + 46 + name.len() + 22);
    // Local file header
    synthetic.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    synthetic.extend_from_slice(&20u16.to_le_bytes()); // version needed
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // flags
    synthetic.extend_from_slice(&8u16.to_le_bytes()); // method = DEFLATE
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // mod time
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // mod date
    synthetic.extend_from_slice(&crc32.to_le_bytes());
    synthetic.extend_from_slice(&comp_size.to_le_bytes());
    synthetic.extend_from_slice(&isize_uncompressed.to_le_bytes());
    synthetic.extend_from_slice(&(name.len() as u16).to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // extra len
    synthetic.extend_from_slice(name);
    synthetic.extend_from_slice(deflate_payload);

    let cd_offset = synthetic.len() as u32;
    // Central directory header
    synthetic.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    synthetic.extend_from_slice(&20u16.to_le_bytes()); // version made by
    synthetic.extend_from_slice(&20u16.to_le_bytes()); // version needed
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // flags
    synthetic.extend_from_slice(&8u16.to_le_bytes()); // method = DEFLATE
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // mod time
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // mod date
    synthetic.extend_from_slice(&crc32.to_le_bytes());
    synthetic.extend_from_slice(&comp_size.to_le_bytes());
    synthetic.extend_from_slice(&isize_uncompressed.to_le_bytes());
    synthetic.extend_from_slice(&(name.len() as u16).to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // extra len
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // comment len
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // disk number
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // internal attr
    synthetic.extend_from_slice(&0u32.to_le_bytes()); // external attr
    synthetic.extend_from_slice(&0u32.to_le_bytes()); // local header offset
    synthetic.extend_from_slice(name);

    let cd_size = (synthetic.len() as u32) - cd_offset;
    // End of central directory
    synthetic.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // disk
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    synthetic.extend_from_slice(&1u16.to_le_bytes()); // entries on disk
    synthetic.extend_from_slice(&1u16.to_le_bytes()); // total entries
    synthetic.extend_from_slice(&cd_size.to_le_bytes());
    synthetic.extend_from_slice(&cd_offset.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes()); // comment len

    let mut archive = zip::ZipArchive::new(Cursor::new(synthetic))
        .map_err(|e| format!("Failed to open GZIP-wrapped DEFLATE stream: {e}"))?;
    let mut entry = archive
        .by_index(0)
        .map_err(|e| format!("Failed to read GZIP stream entry: {e}"))?;
    let mut out = Vec::with_capacity(isize_uncompressed as usize);
    entry
        .read_to_end(&mut out)
        .map_err(|e| format!("Failed to inflate GZIP payload: {e}"))?;
    Ok(out)
}

// ---------------------------------------------------------------------------
// BlazePalm SSD anchor generation, decoding, NMS, and ROI projection
// ---------------------------------------------------------------------------

/// Generate the 2016 BlazePalm 192x192 SSD anchor centers:
/// - Stride 8 -> 24x24 grid x 2 anchors/cell = 1152
/// - Stride 16 (3 merged layers) -> 12x12 grid x 6 anchors/cell = 864
fn generate_blazepalm_anchors() -> Vec<[f32; 2]> {
    let mut anchors = Vec::with_capacity(2016);
    let specs: [(usize, usize); 2] = [(24, 2), (12, 6)];
    for (grid, per_cell) in specs {
        for y in 0..grid {
            let cy = (y as f32 + 0.5) / grid as f32;
            for x in 0..grid {
                let cx = (x as f32 + 0.5) / grid as f32;
                for _ in 0..per_cell {
                    anchors.push([cx, cy]);
                }
            }
        }
    }
    anchors
}

#[derive(Debug, Clone)]
struct PalmDetection {
    score: f32,
    ymin: f32,
    xmin: f32,
    ymax: f32,
    xmax: f32,
    keypoints: [[f32; 2]; 7],
}

fn decode_and_nms_palms(
    boxes: &[f32],
    scores: &[f32],
    anchors: &[[f32; 2]],
    pad_x: f32,
    pad_y: f32,
) -> Vec<PalmDetection> {
    let scale = PALM_INPUT_SIZE as f32;
    let inv_x = 1.0 / (1.0 - 2.0 * pad_x).max(1e-6);
    let inv_y = 1.0 / (1.0 - 2.0 * pad_y).max(1e-6);

    let mut candidates = Vec::new();
    for (i, &[ax, ay]) in anchors.iter().enumerate() {
        let raw_score = scores[i].clamp(-100.0, 100.0);
        let score = 1.0 / (1.0 + (-raw_score).exp());
        if score < PALM_MIN_SCORE {
            continue;
        }
        let b = &boxes[i * 18..(i + 1) * 18];
        let cx = b[0] / scale + ax;
        let cy = b[1] / scale + ay;
        let bw = b[2] / scale;
        let bh = b[3] / scale;

        let xmin = ((cx - bw * 0.5) - pad_x) * inv_x;
        let ymin = ((cy - bh * 0.5) - pad_y) * inv_y;
        let xmax = ((cx + bw * 0.5) - pad_x) * inv_x;
        let ymax = ((cy + bh * 0.5) - pad_y) * inv_y;

        let mut keypoints = [[0.0f32; 2]; 7];
        for k in 0..7 {
            let kx = b[4 + k * 2] / scale + ax;
            let ky = b[4 + k * 2 + 1] / scale + ay;
            keypoints[k] = [(kx - pad_x) * inv_x, (ky - pad_y) * inv_y];
        }

        candidates.push(PalmDetection {
            score,
            ymin,
            xmin,
            ymax,
            xmax,
            keypoints,
        });
    }

    // Weighted Non-Maximum Suppression (MediaPipe style)
    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut remaining = candidates;
    let mut output = Vec::new();

    while !remaining.is_empty() && output.len() < MAX_HANDS {
        let best = remaining[0].clone();
        let mut kept = Vec::new();
        let mut total_w = 0.0f32;
        let mut ymin = 0.0f32;
        let mut xmin = 0.0f32;
        let mut ymax = 0.0f32;
        let mut xmax = 0.0f32;
        let mut kps = [[0.0f32; 2]; 7];

        for cand in remaining {
            if box_iou(&best, &cand) > PALM_NMS_IOU_THRESH {
                let w = cand.score;
                total_w += w;
                ymin += cand.ymin * w;
                xmin += cand.xmin * w;
                ymax += cand.ymax * w;
                xmax += cand.xmax * w;
                for k in 0..7 {
                    kps[k][0] += cand.keypoints[k][0] * w;
                    kps[k][1] += cand.keypoints[k][1] * w;
                }
            } else {
                kept.push(cand);
            }
        }

        if total_w > 0.0 {
            let inv_w = 1.0 / total_w;
            for kp in &mut kps {
                kp[0] *= inv_w;
                kp[1] *= inv_w;
            }
            output.push(PalmDetection {
                score: best.score,
                ymin: ymin * inv_w,
                xmin: xmin * inv_w,
                ymax: ymax * inv_w,
                xmax: xmax * inv_w,
                keypoints: kps,
            });
        }
        remaining = kept;
    }

    output
}

fn box_iou(a: &PalmDetection, b: &PalmDetection) -> f32 {
    let iy0 = a.ymin.max(b.ymin);
    let ix0 = a.xmin.max(b.xmin);
    let iy1 = a.ymax.min(b.ymax);
    let ix1 = a.xmax.min(b.xmax);
    let inter = (iy1 - iy0).max(0.0) * (ix1 - ix0).max(0.0);
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = (a.ymax - a.ymin).max(0.0) * (a.xmax - a.xmin).max(0.0);
    let area_b = (b.ymax - b.ymin).max(0.0) * (b.xmax - b.xmin).max(0.0);
    let denom = area_a + area_b - inter;
    if denom > 0.0 { inter / denom } else { 0.0 }
}

#[derive(Debug, Clone, Copy)]
struct HandRoi {
    cx: f32,
    cy: f32,
    size: f32,
    rotation: f32,
}

fn normalize_radians(angle: f32) -> f32 {
    angle - 2.0 * PI * ((angle + PI) / (2.0 * PI)).floor()
}

/// Convert palm detection (normalized original image coords) into a square rotated ROI in pixel coords.
fn palm_detection_to_roi(det: &PalmDetection, img_w: f32, img_h: f32) -> HandRoi {
    // Keypoint 0 = wrist center, Keypoint 2 = middle finger MCP.
    let x0 = det.keypoints[0][0] * img_w;
    let y0 = det.keypoints[0][1] * img_h;
    let x1 = det.keypoints[2][0] * img_w;
    let y1 = det.keypoints[2][1] * img_h;

    let rotation = normalize_radians(FRAC_PI_2 - (-(y1 - y0)).atan2(x1 - x0));

    let bw = (det.xmax - det.xmin) * img_w;
    let bh = (det.ymax - det.ymin) * img_h;
    let mut cx = (det.xmin + det.xmax) * 0.5 * img_w;
    let mut cy = (det.ymin + det.ymax) * 0.5 * img_h;

    // MediaPipe RectTransformationCalculator: shift_y = -0.5, scale = 2.6, square_long = true
    let shift_y = -0.5 * bh;
    cx += -shift_y * rotation.sin();
    cy += shift_y * rotation.cos();
    let size = bw.max(bh) * 2.6;

    HandRoi {
        cx,
        cy,
        size,
        rotation,
    }
}

// ---------------------------------------------------------------------------
// Image preprocessing: letterbox & rotated bilinear ROI crop
// ---------------------------------------------------------------------------

#[inline]
fn sample_rgba_bilinear_norm(rgba: &[u8], w: u32, h: u32, x: f32, y: f32) -> [f32; 3] {
    let wf = w as f32;
    let hf = h as f32;
    if x < -0.5 || x > wf - 0.5 || y < -0.5 || y > hf - 0.5 {
        return [0.0, 0.0, 0.0];
    }
    let xc = x.clamp(0.0, wf - 1.0);
    let yc = y.clamp(0.0, hf - 1.0);
    let x0 = xc.floor() as usize;
    let y0 = yc.floor() as usize;
    let x1 = (x0 + 1).min(w as usize - 1);
    let y1 = (y0 + 1).min(h as usize - 1);
    let fx = xc - x0 as f32;
    let fy = yc - y0 as f32;

    let w00 = (1.0 - fx) * (1.0 - fy);
    let w01 = fx * (1.0 - fy);
    let w10 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    let wu = w as usize;
    let i00 = (y0 * wu + x0) * 4;
    let i01 = (y0 * wu + x1) * 4;
    let i10 = (y1 * wu + x0) * 4;
    let i11 = (y1 * wu + x1) * 4;

    const INV255: f32 = 1.0 / 255.0;
    let mut rgb = [0.0f32; 3];
    for c in 0..3 {
        let v = rgba[i00 + c] as f32 * w00
            + rgba[i01 + c] as f32 * w01
            + rgba[i10 + c] as f32 * w10
            + rgba[i11 + c] as f32 * w11;
        rgb[c] = v * INV255;
    }
    rgb
}

/// Letterbox resize an RGBA8 image into a square `target_size x target_size x 3` F32 buffer in `[0, 1]`.
/// Returns `(buffer, pad_x, pad_y)` where `pad_x, pad_y` are normalized `[0, 0.5)` border fractions.
fn letterbox_rgba_to_f32(
    rgba: &[u8],
    width: u32,
    height: u32,
    target_size: usize,
) -> (Vec<f32>, f32, f32) {
    let wf = width as f32;
    let hf = height as f32;
    let ar = wf / hf;
    let (pad_x, pad_y) = if ar > 1.0 {
        (0.0, (1.0 - 1.0 / ar) * 0.5)
    } else if ar < 1.0 {
        ((1.0 - ar) * 0.5, 0.0)
    } else {
        (0.0, 0.0)
    };
    let span_x = (1.0 - 2.0 * pad_x).max(1e-6);
    let span_y = (1.0 - 2.0 * pad_y).max(1e-6);

    let mut out = vec![0.0f32; target_size * target_size * 3];
    let inv_t = 1.0 / target_size as f32;

    for dy in 0..target_size {
        let v = (dy as f32 + 0.5) * inv_t;
        let src_v = (v - pad_y) / span_y;
        let sy = src_v * hf - 0.5;
        for dx in 0..target_size {
            let u = (dx as f32 + 0.5) * inv_t;
            let src_u = (u - pad_x) / span_x;
            let rgb = if (0.0..=1.0).contains(&src_u) && (0.0..=1.0).contains(&src_v) {
                let sx = src_u * wf - 0.5;
                sample_rgba_bilinear_norm(rgba, width, height, sx, sy)
            } else {
                [0.0, 0.0, 0.0]
            };
            let off = (dy * target_size + dx) * 3;
            out[off] = rgb[0];
            out[off + 1] = rgb[1];
            out[off + 2] = rgb[2];
        }
    }
    (out, pad_x, pad_y)
}

/// Bilinear rotated crop of `roi` into a `target_size x target_size x 3` F32 buffer in `[0, 1]`.
fn crop_rotated_roi_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    roi: &HandRoi,
    target_size: usize,
) -> Vec<f32> {
    let mut out = vec![0.0f32; target_size * target_size * 3];
    let inv_t = 1.0 / target_size as f32;
    let cos_r = roi.rotation.cos();
    let sin_r = roi.rotation.sin();

    for dy in 0..target_size {
        let v = (dy as f32 + 0.5) * inv_t - 0.5;
        let vy = v * roi.size;
        for dx in 0..target_size {
            let u = (dx as f32 + 0.5) * inv_t - 0.5;
            let ux = u * roi.size;
            let sx = roi.cx + (ux * cos_r - vy * sin_r) - 0.5;
            let sy = roi.cy + (ux * sin_r + vy * cos_r) - 0.5;
            let rgb = sample_rgba_bilinear_norm(rgba, width, height, sx, sy);
            let off = (dy * target_size + dx) * 3;
            out[off] = rgb[0];
            out[off + 1] = rgb[1];
            out[off + 2] = rgb[2];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const TASK_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/hand_landmarker.task";
    const TASK_GZIP_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/src/tracking/hand_landmarker.task.gzip";
    const SELFTEST_IMG_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/public/models/selftest-hand.jpg";

    #[test]
    fn detect_selftest_hand_real_model() {
        if !Path::new(TASK_PATH).exists() || !Path::new(SELFTEST_IMG_PATH).exists() {
            return;
        }
        let task_bytes = std::fs::read(TASK_PATH).expect("read hand_landmarker.task");
        let detector =
            HandLandmarkDetector::from_task_bytes(&task_bytes).expect("load HandLandmarkDetector");

        let img = image::open(SELFTEST_IMG_PATH)
            .expect("decode selftest-hand.jpg")
            .to_rgba8();
        let (w, h) = img.dimensions();
        let start = std::time::Instant::now();
        let hands = detector
            .detect_rgba(img.as_raw(), w, h)
            .expect("detect_rgba");
        let elapsed_ms = start.elapsed().as_millis();
        eprintln!(
            "[detector test] detected {} hand(s) in {elapsed_ms} ms: {:?}",
            hands.len(),
            hands
                .iter()
                .map(|hd| (
                    hd.side,
                    hd.score,
                    hd.handedness_score,
                    hd.landmarks_px[0],
                    hd.landmarks_px[8]
                ))
                .collect::<Vec<_>>()
        );

        assert_eq!(
            hands.len(),
            1,
            "expected exactly 1 hand on selftest-hand.jpg"
        );
        let hand = &hands[0];
        assert_eq!(
            hand.side,
            HandSide::Right,
            "selftest-hand.jpg is a right hand"
        );
        assert!(hand.score > 0.7, "expected score > 0.7, got {}", hand.score);

        // Verify all 21 landmarks lie reasonably inside image bounds and wrist is below fingertips.
        for (idx, lm) in hand.landmarks_px.iter().enumerate() {
            assert!(
                lm[0] >= 0.0 && lm[0] <= w as f32 && lm[1] >= 0.0 && lm[1] <= h as f32,
                "landmark {idx} out of bounds: {lm:?}"
            );
        }
        // Wrist (0) should be near bottom (larger y) than middle tip (12)
        assert!(
            hand.landmarks_px[0][1] > hand.landmarks_px[12][1] + 50.0,
            "wrist should be below middle fingertip: wrist={:?}, mid_tip={:?}",
            hand.landmarks_px[0],
            hand.landmarks_px[12]
        );
        // Thumb tip (4) should be left of pinky tip (20) on dorsal right hand
        assert!(
            hand.landmarks_px[4][0] < hand.landmarks_px[20][0],
            "thumb tip should be left of pinky tip: thumb={:?}, pinky={:?}",
            hand.landmarks_px[4],
            hand.landmarks_px[20]
        );
    }

    #[test]
    fn unpack_gzip_task_bundle() {
        if !Path::new(TASK_GZIP_PATH).exists() {
            return;
        }
        let gz_bytes = std::fs::read(TASK_GZIP_PATH).expect("read .task.gzip");
        let (palm, lm) = unpack_task_bundle(&gz_bytes).expect("unpack .task.gzip");
        assert_eq!(&palm[4..8], b"TFL3");
        assert_eq!(&lm[4..8], b"TFL3");
    }
}
