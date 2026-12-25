//! MediaPipe Pose Landmarker (BlazePose GHUM 3D) pure-Rust two-stage detector.
//!
//! Unpacks official `pose_landmarker_full.task` or `pose_landmarker_lite.task`
//! (both `.task` ZIP and `.task.gzip` containers) and runs:
//! 1. Stage 1 (`pose_detector.tflite`, `224x224`, normalized `[-1.0, 1.0]`):
//!    2254-anchor SSD person/hip-alignment detector + weighted NMS + `pose_detection_to_roi`.
//! 2. Stage 2 (`pose_landmarks_detector.tflite`, `256x256`, normalized `[0.0, 1.0]`):
//!    33-landmark 2.5D image-space keypoints + `64x64x39` heatmap 7x7 refinement + GHUM 3D world
//!    coordinates (meters), plus official MediaPipe `PoseLandmarksToRoi` iterative ROI refinement
//!    from auxiliary landmarks 33 & 34, pruning the unused `256x256` segmentation mask branch via
//!    [`TfliteModel::run_selected_outputs`], with an upright centered fallback ROI for
//!    half-body / tightly cropped anime illustrations.

use std::f32::consts::{FRAC_PI_2, PI};
use std::io::{Cursor, Read};

use glam::Vec3;

use crate::handref::photo_pose::tflite::TfliteModel;

/// Official Google MediaPipe Pose Landmarker Full (Float16) bundle URL (Apache-2.0).
pub const POSE_LANDMARKER_FULL_DOWNLOAD_URL: &str = "https://storage.googleapis.com/mediapipe-models/pose_landmarker/pose_landmarker_full/float16/1/pose_landmarker_full.task";

/// Official Google MediaPipe Pose Landmarker Lite (Float16) bundle URL (Apache-2.0).
pub const POSE_LANDMARKER_LITE_DOWNLOAD_URL: &str = "https://storage.googleapis.com/mediapipe-models/pose_landmarker/pose_landmarker_lite/float16/1/pose_landmarker_lite.task";

const POSE_DETECTOR_INPUT_SIZE: usize = 224;
const POSE_LANDMARK_INPUT_SIZE: usize = 256;
const POSE_NUM_ANCHORS: usize = 2254;
const POSE_BOX_COORDS: usize = 12;
const POSE_DETECTOR_MIN_SCORE: f32 = 0.35;
const POSE_DETECTOR_HIGH_CONF_SCORE: f32 = 0.70;
const POSE_NMS_IOU_THRESH: f32 = 0.3;
const STAGE2_FALLBACK_TRIGGER_PRESENCE: f32 = 0.90;
const STAGE2_MIN_ACCEPT_PRESENCE: f32 = 0.3;
const STAGE2_MAX_ROI_REFINEMENTS: usize = 3;
const HEATMAP_SIZE: usize = 64;
const HEATMAP_CHANNELS: usize = 39;
const HEATMAP_KERNEL_RADIUS: isize = 3;
const HEATMAP_MIN_CONFIDENCE: f32 = 0.5;

/// Output of the two-stage MediaPipe BlazePose GHUM 3D landmark pipeline for one person.
#[derive(Debug, Clone)]
pub struct DetectedBodyPose {
    /// Overall pose presence confidence in `[0.0, 1.0]`.
    pub score: f32,
    /// 33 BlazePose landmarks in original image pixel coordinates `[px, py, pz_px]`.
    pub landmarks_px: [[f32; 3]; 33],
    /// 33 BlazePose landmarks in normalized `[0.0, 1.0]` original image coordinates `[px / width, py / height]`.
    pub landmarks_2d_norm: [[f32; 2]; 33],
    /// 33 GHUM 3D world landmarks in right-handed camera-aligned coordinates (meters, origin at mid-hip):
    /// `+X` right on screen (front-facing character's anatomical left), `+Y` up, `+Z` toward camera.
    pub world_3d: [Vec3; 33],
    /// Per-landmark visibility probability in `[0.0, 1.0]`.
    pub visibility: [f32; 33],
    /// Per-landmark presence probability in `[0.0, 1.0]`.
    pub presence: [f32; 33],
}

/// Validate a `pose_landmarker_full.task` / `pose_landmarker_lite.task` (or `.task.gzip`) bundle.
pub fn validate_pose_task_bundle(task_bytes: &[u8]) -> Result<(), String> {
    let _ = PoseLandmarkDetector::from_task_bytes(task_bytes)?;
    Ok(())
}

/// Unpacked MediaPipe `pose_landmarker_*.task` two-stage detector (`Send + Sync`).
#[derive(Debug, Clone)]
pub struct PoseLandmarkDetector {
    detector_model: TfliteModel,
    landmark_model: TfliteModel,
    anchors: Vec<[f32; 2]>,
    selected_landmark_slots: Vec<usize>,
    has_heatmap: bool,
}

impl PoseLandmarkDetector {
    /// Load from raw `pose_landmarker_full.task` / `pose_landmarker_lite.task` (ZIP or `.task.gzip`) bytes.
    pub fn from_task_bytes(task_bytes: &[u8]) -> Result<Self, String> {
        let (det_bytes, lm_bytes) = unpack_pose_task_bundle(task_bytes)?;
        let detector_model = TfliteModel::from_bytes(&det_bytes)
            .map_err(|e| format!("Failed to load pose_detector.tflite: {e}"))?;
        let landmark_model = TfliteModel::from_bytes(&lm_bytes)
            .map_err(|e| format!("Failed to load pose_landmarks_detector.tflite: {e}"))?;

        let det_in = detector_model.input_shapes();
        if det_in.first().copied()
            != Some(&[1, POSE_DETECTOR_INPUT_SIZE, POSE_DETECTOR_INPUT_SIZE, 3][..])
        {
            return Err(format!(
                "Unexpected pose_detector.tflite input shape: {det_in:?}"
            ));
        }

        let lm_in = landmark_model.input_shapes();
        if lm_in.first().copied()
            != Some(&[1, POSE_LANDMARK_INPUT_SIZE, POSE_LANDMARK_INPUT_SIZE, 3][..])
        {
            return Err(format!(
                "Unexpected pose_landmarks_detector.tflite input shape: {lm_in:?}"
            ));
        }

        let det_out_elems: Vec<usize> = detector_model
            .output_shapes()
            .iter()
            .map(|s| s.iter().copied().product::<usize>())
            .collect();
        if !det_out_elems.contains(&(POSE_NUM_ANCHORS * POSE_BOX_COORDS))
            || !det_out_elems.contains(&POSE_NUM_ANCHORS)
        {
            return Err(format!(
                "Unexpected pose_detector.tflite output element counts: {det_out_elems:?}"
            ));
        }

        // Locate Stage 2 outputs by element count:
        // - 195 (39 * 5): 2D + relative Z + visibility logit + presence logit
        // - 1: pose_presence [0..1]
        // - 117 (39 * 3): GHUM 3D world landmarks (meters)
        // - 159744 (64 * 64 * 39): optional heatmap for MediaPipe 7x7 2D landmark refinement
        let out_shapes = landmark_model.output_shapes();
        let out_names = landmark_model.output_names();
        let out_elems: Vec<usize> = out_shapes
            .iter()
            .map(|s| s.iter().copied().product::<usize>())
            .collect();

        let lm_2d_slot = out_elems
            .iter()
            .position(|&n| n == 195)
            .ok_or_else(|| {
                format!("pose_landmarks_detector.tflite missing 195-float landmarks output (got {out_shapes:?})")
            })?;
        let presence_slot = out_names
            .iter()
            .enumerate()
            .find(|&(i, name)| *name == "Identity_1" && out_elems[i] == 1)
            .map(|(i, _)| i)
            .or_else(|| out_elems.iter().position(|&n| n == 1))
            .ok_or_else(|| {
                format!("pose_landmarks_detector.tflite missing 1-float pose_presence output (got {out_shapes:?})")
            })?;
        let world_3d_slot = out_elems
            .iter()
            .position(|&n| n == 117)
            .ok_or_else(|| {
                format!("pose_landmarks_detector.tflite missing 117-float world_3d output (got {out_shapes:?})")
            })?;
        let heatmap_slot = out_elems
            .iter()
            .position(|&n| n == HEATMAP_SIZE * HEATMAP_SIZE * HEATMAP_CHANNELS);

        let mut selected_landmark_slots = vec![lm_2d_slot, presence_slot, world_3d_slot];
        if let Some(hm_slot) = heatmap_slot {
            selected_landmark_slots.push(hm_slot);
        }

        Ok(Self {
            detector_model,
            landmark_model,
            anchors: generate_blazepose_anchors(),
            selected_landmark_slots,
            has_heatmap: heatmap_slot.is_some(),
        })
    }

    /// Decode an encoded image (PNG or JPEG) and detect a 33-point full-body 3D pose.
    pub fn detect_image_bytes(
        &self,
        image_bytes: &[u8],
    ) -> Result<Option<DetectedBodyPose>, String> {
        let img = image::load_from_memory(image_bytes)
            .map_err(|e| format!("Failed to decode image bytes: {e}"))?
            .to_rgba8();
        let (width, height) = img.dimensions();
        self.detect_rgba(img.as_raw(), width, height)
    }

    /// Run two-stage BlazePose detection and 33-point 2D/3D landmark extraction on an RGBA8 image.
    pub fn detect_rgba(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Option<DetectedBodyPose>, String> {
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

        let img_w = width as f32;
        let img_h = height as f32;

        // Stage 1: Letterbox image to 224x224 normalized to [-1.0, 1.0] (BORDER_ZERO -> -1.0).
        let (det_input, pad_x, pad_y) =
            letterbox_rgba_minus1_to_1(rgba, width, height, POSE_DETECTOR_INPUT_SIZE);
        let det_outs = self.detector_model.invoke(&det_input)?;

        let boxes = det_outs
            .iter()
            .find(|v| v.len() == POSE_NUM_ANCHORS * POSE_BOX_COORDS)
            .ok_or_else(|| {
                format!(
                    "Unexpected pose_detector boxes output lengths: {:?}",
                    det_outs.iter().map(|v| v.len()).collect::<Vec<_>>()
                )
            })?;
        let scores = det_outs
            .iter()
            .find(|v| v.len() == POSE_NUM_ANCHORS)
            .ok_or_else(|| {
                format!(
                    "Unexpected pose_detector scores output lengths: {:?}",
                    det_outs.iter().map(|v| v.len()).collect::<Vec<_>>()
                )
            })?;

        let primary_det = decode_and_nms_poses(boxes, scores, &self.anchors, pad_x, pad_y)
            .into_iter()
            .next();

        let primary_candidate = if let Some(det) = primary_det {
            let roi = pose_detection_to_roi(&det, img_w, img_h);
            let pose = self.eval_stage2_with_roi_refinement(rgba, width, height, roi)?;
            if det.score >= POSE_DETECTOR_HIGH_CONF_SCORE
                && pose.score >= STAGE2_FALLBACK_TRIGGER_PRESENCE
            {
                return Ok(Some(pose));
            }
            Some(pose)
        } else {
            None
        };

        // Fallback ROI for low-confidence Stage 1 detections or half-body / tightly cropped anime illustrations.
        let fallback_roi = PoseRoi {
            cx: img_w * 0.5,
            cy: img_h * 0.52,
            size: img_w.max(img_h) * 1.15,
            rotation: 0.0,
        };
        let fallback_pose =
            self.eval_stage2_with_roi_refinement(rgba, width, height, fallback_roi)?;

        let best = match primary_candidate {
            Some(primary) if primary.score >= fallback_pose.score => primary,
            _ => fallback_pose,
        };

        if best.score >= STAGE2_MIN_ACCEPT_PRESENCE {
            Ok(Some(best))
        } else {
            Ok(None)
        }
    }

    /// Run Stage 2 landmark extraction with official MediaPipe `PoseLandmarksToRoi` iterative ROI
    /// refinement using auxiliary landmarks 33 (mid-hip) & 34 (full-body alignment boundary).
    fn eval_stage2_with_roi_refinement(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        initial_roi: PoseRoi,
    ) -> Result<DetectedBodyPose, String> {
        let mut cur_roi = initial_roi;
        let (mut best_pose, mut next_roi_opt) =
            self.eval_stage2_roi(rgba, width, height, &cur_roi)?;

        for _ in 0..STAGE2_MAX_ROI_REFINEMENTS {
            if best_pose.score < STAGE2_MIN_ACCEPT_PRESENCE {
                break;
            }
            let Some(next_roi) = next_roi_opt else {
                break;
            };
            if roi_has_converged(&cur_roi, &next_roi) {
                break;
            }
            let (cand_pose, cand_next_roi) =
                self.eval_stage2_roi(rgba, width, height, &next_roi)?;
            if cand_pose.score + 0.04 >= best_pose.score {
                best_pose = cand_pose;
                cur_roi = next_roi;
                next_roi_opt = cand_next_roi;
            } else {
                break;
            }
        }
        Ok(best_pose)
    }

    fn eval_stage2_roi(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        roi: &PoseRoi,
    ) -> Result<(DetectedBodyPose, Option<PoseRoi>), String> {
        let lm_input =
            crop_rotated_roi_rgba_0_to_1(rgba, width, height, roi, POSE_LANDMARK_INPUT_SIZE);
        let outs = self
            .landmark_model
            .run_selected_outputs(&[&lm_input], &self.selected_landmark_slots)?;

        let raw_195 = &outs[0];
        let raw_presence = &outs[1];
        let raw_117 = &outs[2];
        let heatmap_opt = if self.has_heatmap {
            outs.get(3).map(|v| v.as_slice())
        } else {
            None
        };
        if raw_195.len() < 195 || raw_presence.is_empty() || raw_117.len() < 117 {
            return Err(format!(
                "Stage 2 output buffer lengths too short: ({}, {}, {})",
                raw_195.len(),
                raw_presence.len(),
                raw_117.len()
            ));
        }

        let pose_score = raw_presence[0].clamp(0.0, 1.0);
        let img_w = width as f32;
        let img_h = height as f32;
        let cos_r = roi.rotation.cos();
        let sin_r = roi.rotation.sin();
        let inv_lm = 1.0 / POSE_LANDMARK_INPUT_SIZE as f32;

        let mut landmarks_px = [[0.0f32; 3]; 33];
        let mut landmarks_2d_norm = [[0.0f32; 2]; 33];
        let mut world_3d = [Vec3::ZERO; 33];
        let mut visibility = [0.0f32; 33];
        let mut presence = [0.0f32; 33];

        for i in 0..33 {
            let base2d = i * 5;
            let mut x_norm = raw_195[base2d] * inv_lm;
            let mut y_norm = raw_195[base2d + 1] * inv_lm;
            if let Some(hm) = heatmap_opt {
                (x_norm, y_norm) = refine_landmark_from_heatmap(hm, i, x_norm, y_norm);
            }
            let u = x_norm - 0.5;
            let v = y_norm - 0.5;
            let z_rel = raw_195[base2d + 2] * inv_lm;
            let vis = sigmoid(raw_195[base2d + 3]);
            let pres = sigmoid(raw_195[base2d + 4]);

            let px = roi.cx + (u * cos_r - v * sin_r) * roi.size;
            let py = roi.cy + (u * sin_r + v * cos_r) * roi.size;
            let pz = z_rel * roi.size;

            landmarks_px[i] = [px, py, pz];
            landmarks_2d_norm[i] = [px / img_w, py / img_h];
            visibility[i] = vis;
            presence[i] = pres;

            let base3d = i * 3;
            let wx0 = raw_117[base3d];
            let wy0 = raw_117[base3d + 1];
            let wz0 = raw_117[base3d + 2];

            // Un-rotate around Z by ROI rotation, then flip from MediaPipe image coords
            // (+X right, +Y down, +Z away from camera) to right-handed camera coords
            // (+X right, +Y up, +Z toward camera).
            let wx = wx0 * cos_r - wy0 * sin_r;
            let wy = wx0 * sin_r + wy0 * cos_r;
            let wz = wz0;
            world_3d[i] = Vec3::new(wx, -wy, -wz);
        }

        // Decode official MediaPipe auxiliary full-body alignment landmarks 33 (mid-hip) & 34 (scale boundary)
        let aux_to_px = |idx: usize| -> [f32; 2] {
            let base = idx * 5;
            let u = raw_195[base] * inv_lm - 0.5;
            let v = raw_195[base + 1] * inv_lm - 0.5;
            [
                roi.cx + (u * cos_r - v * sin_r) * roi.size,
                roi.cy + (u * sin_r + v * cos_r) * roi.size,
            ]
        };
        let p33 = aux_to_px(33);
        let p34 = aux_to_px(34);
        let refined_roi = roi_from_alignment_points_px(p33, p34, img_w, img_h);

        Ok((
            DetectedBodyPose {
                score: pose_score,
                landmarks_px,
                landmarks_2d_norm,
                world_3d,
                visibility,
                presence,
            },
            refined_roi,
        ))
    }
}

/// Extract `(pose_detector.tflite, pose_landmarks_detector.tflite)` from a `.task` ZIP or `.task.gzip`.
fn unpack_pose_task_bundle(bytes: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    let owned_zip;
    let zip_bytes = if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        owned_zip = gunzip_via_zip(bytes)?;
        owned_zip.as_slice()
    } else {
        bytes
    };

    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| format!("Invalid pose_landmarker.task ZIP archive: {e}"))?;

    let mut det_bytes = None;
    let mut lm_bytes = None;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry {i}: {e}"))?;
        let name = entry.name().to_string();
        if name.ends_with("pose_detector.tflite") {
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("Failed reading {name}: {e}"))?;
            det_bytes = Some(buf);
        } else if name.ends_with("pose_landmarks_detector.tflite") {
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("Failed reading {name}: {e}"))?;
            lm_bytes = Some(buf);
        }
    }

    match (det_bytes, lm_bytes) {
        (Some(d), Some(l)) => Ok((d, l)),
        (None, _) => Err("pose_landmarker.task is missing pose_detector.tflite".to_string()),
        (_, None) => {
            Err("pose_landmarker.task is missing pose_landmarks_detector.tflite".to_string())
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
        if pos + 2 > gz.len() {
            return Err("Truncated GZIP FEXTRA".to_string());
        }
        let xlen = u16::from_le_bytes([gz[pos], gz[pos + 1]]) as usize;
        pos += 2 + xlen;
    }
    if flg & 0x08 != 0 {
        while pos < gz.len() && gz[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flg & 0x10 != 0 {
        while pos < gz.len() && gz[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flg & 0x02 != 0 {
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

    let name = b"t";
    let mut synthetic =
        Vec::with_capacity(30 + name.len() + deflate_payload.len() + 46 + name.len() + 22);
    // Local file header
    synthetic.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    synthetic.extend_from_slice(&20u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&8u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&crc32.to_le_bytes());
    synthetic.extend_from_slice(&comp_size.to_le_bytes());
    synthetic.extend_from_slice(&isize_uncompressed.to_le_bytes());
    synthetic.extend_from_slice(&(name.len() as u16).to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(name);
    synthetic.extend_from_slice(deflate_payload);

    let cd_offset = synthetic.len() as u32;
    // Central directory header
    synthetic.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    synthetic.extend_from_slice(&20u16.to_le_bytes());
    synthetic.extend_from_slice(&20u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&8u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&crc32.to_le_bytes());
    synthetic.extend_from_slice(&comp_size.to_le_bytes());
    synthetic.extend_from_slice(&isize_uncompressed.to_le_bytes());
    synthetic.extend_from_slice(&(name.len() as u16).to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&0u32.to_le_bytes());
    synthetic.extend_from_slice(&0u32.to_le_bytes());
    synthetic.extend_from_slice(name);

    let cd_size = (synthetic.len() as u32) - cd_offset;
    // End of central directory
    synthetic.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());
    synthetic.extend_from_slice(&1u16.to_le_bytes());
    synthetic.extend_from_slice(&1u16.to_le_bytes());
    synthetic.extend_from_slice(&cd_size.to_le_bytes());
    synthetic.extend_from_slice(&cd_offset.to_le_bytes());
    synthetic.extend_from_slice(&0u16.to_le_bytes());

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
// BlazePose 224x224 SSD anchors, decoding, weighted NMS, and ROI calculation
// ---------------------------------------------------------------------------

#[inline]
fn sigmoid(x: f32) -> f32 {
    let clamped = x.clamp(-80.0, 80.0);
    1.0 / (1.0 + (-clamped).exp())
}

/// Generate the 2254 BlazePose 224x224 SSD anchor centers:
/// - Stride 8  -> 28x28 grid x 2 anchors/cell = 1568
/// - Stride 16 -> 14x14 grid x 2 anchors/cell = 392
/// - Stride 32 ->  7x7  grid x 6 anchors/cell = 294
fn generate_blazepose_anchors() -> Vec<[f32; 2]> {
    let mut anchors = Vec::with_capacity(POSE_NUM_ANCHORS);
    let specs: [(usize, usize); 3] = [(28, 2), (14, 2), (7, 6)];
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
struct PoseDetection {
    score: f32,
    ymin: f32,
    xmin: f32,
    ymax: f32,
    xmax: f32,
    keypoints: [[f32; 2]; 4],
}

fn decode_and_nms_poses(
    boxes: &[f32],
    scores: &[f32],
    anchors: &[[f32; 2]],
    pad_x: f32,
    pad_y: f32,
) -> Vec<PoseDetection> {
    let scale = POSE_DETECTOR_INPUT_SIZE as f32;
    let inv_x = 1.0 / (1.0 - 2.0 * pad_x).max(1e-6);
    let inv_y = 1.0 / (1.0 - 2.0 * pad_y).max(1e-6);

    let mut candidates = Vec::new();
    for (i, &[ax, ay]) in anchors.iter().enumerate() {
        let score = sigmoid(scores[i]);
        if score < POSE_DETECTOR_MIN_SCORE {
            continue;
        }
        let b = &boxes[i * POSE_BOX_COORDS..(i + 1) * POSE_BOX_COORDS];
        let cx = b[0] / scale + ax;
        let cy = b[1] / scale + ay;
        let bw = b[2] / scale;
        let bh = b[3] / scale;

        let xmin = ((cx - bw * 0.5) - pad_x) * inv_x;
        let ymin = ((cy - bh * 0.5) - pad_y) * inv_y;
        let xmax = ((cx + bw * 0.5) - pad_x) * inv_x;
        let ymax = ((cy + bh * 0.5) - pad_y) * inv_y;

        let mut keypoints = [[0.0f32; 2]; 4];
        for k in 0..4 {
            let kx = b[4 + k * 2] / scale + ax;
            let ky = b[4 + k * 2 + 1] / scale + ay;
            keypoints[k] = [(kx - pad_x) * inv_x, (ky - pad_y) * inv_y];
        }

        candidates.push(PoseDetection {
            score,
            ymin,
            xmin,
            ymax,
            xmax,
            keypoints,
        });
    }

    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut remaining = candidates;
    let mut output = Vec::new();

    while !remaining.is_empty() {
        let best = remaining[0].clone();
        let mut kept = Vec::new();
        let mut total_w = 0.0f32;
        let mut ymin = 0.0f32;
        let mut xmin = 0.0f32;
        let mut ymax = 0.0f32;
        let mut xmax = 0.0f32;
        let mut kps = [[0.0f32; 2]; 4];

        for cand in remaining {
            if box_iou(&best, &cand) > POSE_NMS_IOU_THRESH {
                let w = cand.score;
                total_w += w;
                ymin += cand.ymin * w;
                xmin += cand.xmin * w;
                ymax += cand.ymax * w;
                xmax += cand.xmax * w;
                for k in 0..4 {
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
            output.push(PoseDetection {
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

fn box_iou(a: &PoseDetection, b: &PoseDetection) -> f32 {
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
struct PoseRoi {
    cx: f32,
    cy: f32,
    size: f32,
    rotation: f32,
}

fn normalize_radians(angle: f32) -> f32 {
    angle - 2.0 * PI * ((angle + PI) / (2.0 * PI)).floor()
}

/// MediaPipe `pose_detection_to_roi` (AlignmentPointsRectsCalculator + 1.25x scale):
/// - `kp0`: mid-hip center
/// - `kp1`: full-body scale & orientation alignment point
fn pose_detection_to_roi(det: &PoseDetection, img_w: f32, img_h: f32) -> PoseRoi {
    let x0 = det.keypoints[0][0] * img_w;
    let y0 = det.keypoints[0][1] * img_h;
    let x1 = det.keypoints[1][0] * img_w;
    let y1 = det.keypoints[1][1] * img_h;

    let radius = (x1 - x0).hypot(y1 - y0);
    let size = (2.0 * radius * 1.25).max(32.0);
    let rotation = normalize_radians(FRAC_PI_2 - (-(y1 - y0)).atan2(x1 - x0));

    PoseRoi {
        cx: x0,
        cy: y0,
        size,
        rotation,
    }
}

fn roi_from_alignment_points_px(
    p0: [f32; 2],
    p1: [f32; 2],
    img_w: f32,
    img_h: f32,
) -> Option<PoseRoi> {
    if !p0[0].is_finite() || !p0[1].is_finite() || !p1[0].is_finite() || !p1[1].is_finite() {
        return None;
    }
    let radius = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
    let max_dim = img_w.max(img_h).max(32.0);
    if radius < 12.0 || radius > max_dim * 2.5 {
        return None;
    }
    let size = (2.0 * radius * 1.25).clamp(32.0, max_dim * 2.4);
    let rotation = normalize_radians(FRAC_PI_2 - (-(p1[1] - p0[1])).atan2(p1[0] - p0[0]));
    Some(PoseRoi {
        cx: p0[0],
        cy: p0[1],
        size,
        rotation,
    })
}

fn roi_has_converged(prev: &PoseRoi, next: &PoseRoi) -> bool {
    let shift = (next.cx - prev.cx).hypot(next.cy - prev.cy);
    let scale_ratio = next.size / prev.size.max(1.0);
    let rot_diff = normalize_radians(next.rotation - prev.rotation).abs();
    shift < prev.size * 0.04
        && (0.92..=1.08).contains(&scale_ratio)
        && rot_diff < 4.0f32.to_radians()
}

/// Official MediaPipe `RefineLandmarksFromHeatmapCalculator` (7x7 kernel, min_confidence = 0.5).
fn refine_landmark_from_heatmap(
    heatmap: &[f32],
    landmark_idx: usize,
    x_norm: f32,
    y_norm: f32,
) -> (f32, f32) {
    if heatmap.len() < HEATMAP_SIZE * HEATMAP_SIZE * HEATMAP_CHANNELS
        || landmark_idx >= HEATMAP_CHANNELS
    {
        return (x_norm, y_norm);
    }
    let hm_w = HEATMAP_SIZE as isize;
    let hm_h = HEATMAP_SIZE as isize;
    let center_col = (x_norm * HEATMAP_SIZE as f32) as isize;
    let center_row = (y_norm * HEATMAP_SIZE as f32) as isize;
    if center_col < 0 || center_col >= hm_w || center_row < 0 || center_row >= hm_h {
        return (x_norm, y_norm);
    }

    let begin_col = (center_col - HEATMAP_KERNEL_RADIUS).max(0);
    let end_col = (center_col + HEATMAP_KERNEL_RADIUS + 1).min(hm_w);
    let begin_row = (center_row - HEATMAP_KERNEL_RADIUS).max(0);
    let end_row = (center_row + HEATMAP_KERNEL_RADIUS + 1).min(hm_h);

    let mut sum = 0.0f32;
    let mut weighted_col = 0.0f32;
    let mut weighted_row = 0.0f32;
    let mut max_conf = 0.0f32;

    for row in begin_row..end_row {
        let row_off = (row as usize) * HEATMAP_SIZE;
        for col in begin_col..end_col {
            let idx = (row_off + col as usize) * HEATMAP_CHANNELS + landmark_idx;
            let conf = sigmoid(heatmap[idx]);
            sum += conf;
            max_conf = max_conf.max(conf);
            weighted_col += (col as f32) * conf;
            weighted_row += (row as f32) * conf;
        }
    }

    if max_conf >= HEATMAP_MIN_CONFIDENCE && sum > 0.0 {
        let inv = 1.0 / (sum * HEATMAP_SIZE as f32);
        (weighted_col * inv, weighted_row * inv)
    } else {
        (x_norm, y_norm)
    }
}

// ---------------------------------------------------------------------------
// Image preprocessing: Stage 1 [-1, 1] letterbox & Stage 2 [0, 1] rotated crop
// ---------------------------------------------------------------------------

#[inline]
fn sample_rgba_bilinear_raw255(rgba: &[u8], w: u32, h: u32, x: f32, y: f32) -> Option<[f32; 3]> {
    let wf = w as f32;
    let hf = h as f32;
    if x < -0.5 || x > wf - 0.5 || y < -0.5 || y > hf - 0.5 {
        return None;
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

    let mut rgb = [0.0f32; 3];
    for c in 0..3 {
        rgb[c] = rgba[i00 + c] as f32 * w00
            + rgba[i01 + c] as f32 * w01
            + rgba[i10 + c] as f32 * w10
            + rgba[i11 + c] as f32 * w11;
    }
    Some(rgb)
}

/// Letterbox resize an RGBA8 image into `target_size x target_size x 3` normalized to `[-1.0, 1.0]`,
/// filling letterbox padding borders with `-1.0` (matching MediaPipe `BORDER_ZERO` black border).
fn letterbox_rgba_minus1_to_1(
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

    let mut out = vec![-1.0f32; target_size * target_size * 3];
    let inv_t = 1.0 / target_size as f32;
    const INV_127_5: f32 = 1.0 / 127.5;

    for dy in 0..target_size {
        let v = (dy as f32 + 0.5) * inv_t;
        let src_v = (v - pad_y) / span_y;
        let sy = src_v * hf - 0.5;
        for dx in 0..target_size {
            let u = (dx as f32 + 0.5) * inv_t;
            let src_u = (u - pad_x) / span_x;
            if (0.0..=1.0).contains(&src_u) && (0.0..=1.0).contains(&src_v) {
                let sx = src_u * wf - 0.5;
                if let Some(raw_rgb) = sample_rgba_bilinear_raw255(rgba, width, height, sx, sy) {
                    let off = (dy * target_size + dx) * 3;
                    out[off] = (raw_rgb[0] - 127.5) * INV_127_5;
                    out[off + 1] = (raw_rgb[1] - 127.5) * INV_127_5;
                    out[off + 2] = (raw_rgb[2] - 127.5) * INV_127_5;
                }
            }
        }
    }
    (out, pad_x, pad_y)
}

/// Bilinear rotated crop of `roi` into `target_size x target_size x 3` normalized to `[0.0, 1.0]`,
/// filling out-of-image pixels with `0.0`.
fn crop_rotated_roi_rgba_0_to_1(
    rgba: &[u8],
    width: u32,
    height: u32,
    roi: &PoseRoi,
    target_size: usize,
) -> Vec<f32> {
    let mut out = vec![0.0f32; target_size * target_size * 3];
    let inv_t = 1.0 / target_size as f32;
    let cos_r = roi.rotation.cos();
    let sin_r = roi.rotation.sin();
    const INV_255: f32 = 1.0 / 255.0;

    for dy in 0..target_size {
        let v = (dy as f32 + 0.5) * inv_t - 0.5;
        let vy = v * roi.size;
        for dx in 0..target_size {
            let u = (dx as f32 + 0.5) * inv_t - 0.5;
            let ux = u * roi.size;
            let sx = roi.cx + (ux * cos_r - vy * sin_r) - 0.5;
            let sy = roi.cy + (ux * sin_r + vy * cos_r) - 0.5;
            if let Some(raw_rgb) = sample_rgba_bilinear_raw255(rgba, width, height, sx, sy) {
                let off = (dy * target_size + dx) * 3;
                out[off] = raw_rgb[0] * INV_255;
                out[off + 1] = raw_rgb[1] * INV_255;
                out[off + 2] = raw_rgb[2] * INV_255;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const FULL_TASK_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/3c041dc3-7448-4bb2-b98e-452da37bb430/scratch/pose_landmarker_full.task";
    const LITE_TASK_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/3c041dc3-7448-4bb2-b98e-452da37bb430/scratch/pose_landmarker_lite.task";

    #[test]
    fn blazepose_anchor_generation_count_and_bounds() {
        let anchors = generate_blazepose_anchors();
        assert_eq!(anchors.len(), 2254);
        assert!((anchors[0][0] - 0.5 / 28.0).abs() < 1e-6);
        assert!((anchors[0][1] - 0.5 / 28.0).abs() < 1e-6);
        assert!((anchors[2253][0] - 6.5 / 7.0).abs() < 1e-6);
        assert!((anchors[2253][1] - 6.5 / 7.0).abs() < 1e-6);
        for &[ax, ay] in &anchors {
            assert!((0.0..=1.0).contains(&ax) && (0.0..=1.0).contains(&ay));
        }
    }

    #[test]
    fn pose_roi_rotation_and_scale_conventions() {
        let make_det = |kp0: [f32; 2], kp1: [f32; 2]| PoseDetection {
            score: 0.9,
            ymin: 0.1,
            xmin: 0.2,
            ymax: 0.9,
            xmax: 0.8,
            keypoints: [kp0, kp1, [0.0, 0.0], [0.0, 0.0]],
        };

        // 1. Upright person: kp1 directly above kp0 (y1 < y0) -> rotation == 0.0
        let det_upright = make_det([0.5, 0.6], [0.5, 0.2]);
        let roi_up = pose_detection_to_roi(&det_upright, 500.0, 500.0);
        assert!((roi_up.cx - 250.0).abs() < 1e-4);
        assert!((roi_up.cy - 300.0).abs() < 1e-4);
        assert!((roi_up.size - 2.0 * 200.0 * 1.25).abs() < 1e-4);
        assert!(roi_up.rotation.abs() < 1e-5, "got {}", roi_up.rotation);

        // 2. Person tilted 90 deg clockwise (head to +X right: x1 > x0, y1 == y0) -> rotation == +PI/2
        let det_right = make_det([0.5, 0.5], [0.8, 0.5]);
        let roi_right = pose_detection_to_roi(&det_right, 400.0, 400.0);
        assert!((roi_right.rotation - FRAC_PI_2).abs() < 1e-5);

        // 3. Tiny radius clamps ROI size to >= 32.0 px
        let det_tiny = make_det([0.5, 0.5], [0.5, 0.495]);
        let roi_tiny = pose_detection_to_roi(&det_tiny, 200.0, 200.0);
        assert_eq!(roi_tiny.size, 32.0);
    }

    fn draw_capsule_segment(
        rgba: &mut [u8],
        w: u32,
        h: u32,
        a: [f32; 2],
        b: [f32; 2],
        radius: f32,
        color: [u8; 4],
    ) {
        let min_x = (a[0].min(b[0]) - radius - 1.0).max(0.0) as u32;
        let max_x = ((a[0].max(b[0]) + radius + 1.0).ceil() as u32).min(w.saturating_sub(1));
        let min_y = (a[1].min(b[1]) - radius - 1.0).max(0.0) as u32;
        let max_y = ((a[1].max(b[1]) + radius + 1.0).ceil() as u32).min(h.saturating_sub(1));
        let abx = b[0] - a[0];
        let aby = b[1] - a[1];
        let ab2 = (abx * abx + aby * aby).max(1e-6);
        let r2 = radius * radius;

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = (((px - a[0]) * abx + (py - a[1]) * aby) / ab2).clamp(0.0, 1.0);
                let dx = px - (a[0] + abx * t);
                let dy = py - (a[1] + aby * t);
                if dx * dx + dy * dy <= r2 {
                    let idx = ((y * w + x) * 4) as usize;
                    rgba[idx..idx + 4].copy_from_slice(&color);
                }
            }
        }
    }

    fn synthesize_mannequin_rgba(w: u32, h: u32) -> Vec<u8> {
        let mut rgba = vec![235u8; (w * h * 4) as usize];
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        let skin = [215, 175, 150, 255];
        let shirt = [60, 90, 145, 255];
        let pants = [45, 50, 65, 255];
        let hair = [45, 35, 35, 255];

        // Torso & pelvis
        draw_capsule_segment(&mut rgba, w, h, [160.0, 120.0], [160.0, 210.0], 26.0, shirt);
        draw_capsule_segment(&mut rgba, w, h, [145.0, 120.0], [175.0, 120.0], 22.0, shirt);
        draw_capsule_segment(&mut rgba, w, h, [148.0, 215.0], [172.0, 215.0], 20.0, pants);
        // Neck & head
        draw_capsule_segment(&mut rgba, w, h, [160.0, 92.0], [160.0, 110.0], 9.0, skin);
        draw_capsule_segment(&mut rgba, w, h, [160.0, 66.0], [160.0, 74.0], 20.0, skin);
        draw_capsule_segment(&mut rgba, w, h, [160.0, 56.0], [160.0, 58.0], 19.0, hair);
        // Arms
        draw_capsule_segment(&mut rgba, w, h, [132.0, 122.0], [104.0, 175.0], 9.5, shirt);
        draw_capsule_segment(&mut rgba, w, h, [104.0, 175.0], [92.0, 225.0], 8.0, skin);
        draw_capsule_segment(&mut rgba, w, h, [188.0, 122.0], [216.0, 175.0], 9.5, shirt);
        draw_capsule_segment(&mut rgba, w, h, [216.0, 175.0], [228.0, 225.0], 8.0, skin);
        // Legs
        draw_capsule_segment(&mut rgba, w, h, [146.0, 222.0], [140.0, 305.0], 13.0, pants);
        draw_capsule_segment(&mut rgba, w, h, [140.0, 305.0], [138.0, 382.0], 10.5, skin);
        draw_capsule_segment(&mut rgba, w, h, [174.0, 222.0], [180.0, 305.0], 13.0, pants);
        draw_capsule_segment(&mut rgba, w, h, [180.0, 305.0], [182.0, 382.0], 10.5, skin);

        rgba
    }

    #[test]
    fn validate_real_pose_landmarker_bundle_and_forward_pass() {
        for path in [FULL_TASK_PATH, LITE_TASK_PATH] {
            if !Path::new(path).exists() {
                continue;
            }
            let task_bytes = std::fs::read(path).expect("read pose_landmarker task bundle");
            validate_pose_task_bundle(&task_bytes).expect("validate_pose_task_bundle");

            let detector = PoseLandmarkDetector::from_task_bytes(&task_bytes)
                .expect("PoseLandmarkDetector::from_task_bytes");
            let (w, h) = (320, 420);
            let rgba = synthesize_mannequin_rgba(w, h);
            let res = detector
                .detect_rgba(&rgba, w, h)
                .expect("forward inference must not error");
            if let Some(pose) = res {
                assert!((0.0..=1.0).contains(&pose.score));
                for i in 0..33 {
                    assert!(pose.landmarks_px[i][0].is_finite());
                    assert!(pose.landmarks_px[i][1].is_finite());
                    assert!(pose.world_3d[i].is_finite());
                    assert!((0.0..=1.0).contains(&pose.visibility[i]));
                    assert!((0.0..=1.0).contains(&pose.presence[i]));
                }
            }
        }
    }
}
