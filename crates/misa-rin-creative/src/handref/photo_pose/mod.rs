//! HandRef M2: Photo / clipboard hand pose estimation engine.
//!
//! Pure-Rust, zero-C++ pipeline (works on desktop, mobile, and WebAssembly):
//! 1. `tflite`: FlatBuffer (`TFL3`) parser + F32 inference engine (pre-decodes F16 weights).
//! 2. `detector`: MediaPipe `hand_landmarker.task` (ZIP / `.task.gzip`) two-stage BlazePalm + 21-landmark detector.
//! 3. `fitter`: HandRef 29D single-hand MAP & 60D dual-hand joint kinematic fitter with optional external priors.

pub mod detector;
pub mod fitter;
pub mod tflite;

pub use detector::{DetectedHand, HandLandmarkDetector, validate_task_bundle};
pub use fitter::{
    BoneGirth, FittedHand, FitterRig, HandFitter, OptionalPriors, OrderModelData, PosePriorData,
    fit_detected_hands, load_order_model_json, load_pose_prior_json,
};

/// Official Google MediaPipe Hand Landmarker Float16 task bundle download URL (Apache-2.0).
pub const HAND_LANDMARKER_DOWNLOAD_URL: &str = "https://storage.googleapis.com/mediapipe-models/hand_landmarker/hand_landmarker/float16/1/hand_landmarker.task";

/// Validate a user-supplied `posePrior.json` file.
pub fn validate_pose_prior_json(bytes: &[u8]) -> Result<(), String> {
    let _ = load_pose_prior_json(bytes)?;
    Ok(())
}

/// Validate a user-supplied `orderModel.json` file.
pub fn validate_order_model_json(bytes: &[u8]) -> Result<(), String> {
    let _ = load_order_model_json(bytes)?;
    Ok(())
}

/// End-to-end result of photo/clipboard hand detection and 3D anatomical pose fitting.
#[derive(Debug, Clone)]
pub struct PhotoPoseResult {
    pub hands: Vec<FittedHand>,
    pub used_pose_prior: bool,
    pub used_order_model: bool,
}

/// Thread-safe (`Send + Sync`) photo/clipboard hand pose engine.
#[derive(Debug, Clone)]
pub struct PhotoPoseEngine {
    detector: HandLandmarkDetector,
    priors: OptionalPriors,
}

impl PhotoPoseEngine {
    /// Construct the engine from a `hand_landmarker.task` (or `.task.gzip`) byte buffer
    /// and optional external `posePrior.json` / `orderModel.json` weights.
    pub fn from_task_bytes(
        task_bytes: &[u8],
        pose_prior_json: Option<&[u8]>,
        order_model_json: Option<&[u8]>,
    ) -> Result<Self, String> {
        let detector = HandLandmarkDetector::from_task_bytes(task_bytes)?;
        let pose_prior = match pose_prior_json {
            Some(bytes) => Some(load_pose_prior_json(bytes)?),
            None => None,
        };
        let order_model = match order_model_json {
            Some(bytes) => Some(load_order_model_json(bytes)?),
            None => None,
        };
        Ok(Self {
            detector,
            priors: OptionalPriors {
                pose_prior,
                order_model,
            },
        })
    }

    /// Whether the optional 28D GMM pose prior (`posePrior.json`) is loaded.
    pub fn has_pose_prior(&self) -> bool {
        self.priors.pose_prior.is_some()
    }

    /// Whether the optional 12D 5-NN occlusion order model (`orderModel.json`) is loaded.
    pub fn has_order_model(&self) -> bool {
        self.priors.order_model.is_some()
    }

    /// Decode an encoded image (PNG or JPEG), detect up to 2 hands, and fit 3D hand poses.
    pub fn detect_and_fit_image_bytes(
        &self,
        image_bytes: &[u8],
        rig: &FitterRig,
    ) -> Result<PhotoPoseResult, String> {
        let img = image::load_from_memory(image_bytes)
            .map_err(|e| format!("Failed to decode image bytes: {e}"))?
            .to_rgba8();
        let (width, height) = img.dimensions();
        self.detect_and_fit_rgba(img.as_raw(), width, height, rig)
    }

    /// Detect up to 2 hands and fit 3D hand poses directly from raw RGBA8 pixels (e.g. clipboard).
    pub fn detect_and_fit_rgba(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        rig: &FitterRig,
    ) -> Result<PhotoPoseResult, String> {
        let detected = self.detector.detect_rgba(rgba, width, height)?;
        let hands = fit_detected_hands(&detected, width, height, rig, &self.priors);
        Ok(PhotoPoseResult {
            hands,
            used_pose_prior: self.priors.pose_prior.is_some(),
            used_order_model: self.priors.order_model.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handref::types::HandSide;
    use std::path::Path;

    const TASK_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/hand_landmarker.task";
    const SELFTEST_IMG_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/public/models/selftest-hand.jpg";
    const POSE_PRIOR_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/src/tracking/posePrior.json";
    const ORDER_MODEL_PATH: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/src/tracking/occlusion/orderModel.json";

    #[test]
    fn end_to_end_selftest_with_and_without_priors() {
        if !Path::new(TASK_PATH).exists() || !Path::new(SELFTEST_IMG_PATH).exists() {
            return;
        }
        let task_bytes = std::fs::read(TASK_PATH).expect("read task");
        let img_bytes = std::fs::read(SELFTEST_IMG_PATH).expect("read selftest-hand.jpg");
        let rig = FitterRig::default_anatomical();

        // 1. Without optional priors (graceful fallback)
        let engine_no_priors = PhotoPoseEngine::from_task_bytes(&task_bytes, None, None)
            .expect("engine without priors");
        let res_no_priors = engine_no_priors
            .detect_and_fit_image_bytes(&img_bytes, &rig)
            .expect("fit without priors");
        assert!(!res_no_priors.used_pose_prior);
        assert!(!res_no_priors.used_order_model);
        assert_eq!(res_no_priors.hands.len(), 1);
        let h0 = &res_no_priors.hands[0];
        assert_eq!(h0.side, HandSide::Right);
        assert!(h0.score > 0.7);
        assert!(
            h0.fit_error_m < 0.015,
            "fit error too large without priors: {}",
            h0.fit_error_m
        );
        eprintln!(
            "[e2e no-priors] side={:?} score={:.3} fit_err={:.4}m center={:?} angles_idx_mid={:.2?}",
            h0.side,
            h0.score,
            h0.fit_error_m,
            h0.hand_center,
            &h0.angles[5..13]
        );

        // 2. With posePrior.json + orderModel.json
        if Path::new(POSE_PRIOR_PATH).exists() && Path::new(ORDER_MODEL_PATH).exists() {
            let pp_bytes = std::fs::read(POSE_PRIOR_PATH).expect("read posePrior.json");
            let om_bytes = std::fs::read(ORDER_MODEL_PATH).expect("read orderModel.json");
            validate_pose_prior_json(&pp_bytes).expect("validate posePrior.json");
            validate_order_model_json(&om_bytes).expect("validate orderModel.json");

            let engine_full =
                PhotoPoseEngine::from_task_bytes(&task_bytes, Some(&pp_bytes), Some(&om_bytes))
                    .expect("engine with priors");
            let res_full = engine_full
                .detect_and_fit_image_bytes(&img_bytes, &rig)
                .expect("fit with priors");
            assert!(res_full.used_pose_prior);
            assert!(res_full.used_order_model);
            assert_eq!(res_full.hands.len(), 1);
            let h1 = &res_full.hands[0];
            assert_eq!(h1.side, HandSide::Right);
            assert!(h1.score > 0.7);
            assert!(
                h1.fit_error_m < 0.015,
                "fit error too large with priors: {}",
                h1.fit_error_m
            );
            eprintln!(
                "[e2e full-priors] side={:?} score={:.3} fit_err={:.4}m center={:?} angles_idx_mid={:.2?}",
                h1.side,
                h1.score,
                h1.fit_error_m,
                h1.hand_center,
                &h1.angles[5..13]
            );
        }
    }

    #[test]
    fn flipped_left_hand_and_dual_hand_non_square_interaction() {
        if !Path::new(TASK_PATH).exists() || !Path::new(SELFTEST_IMG_PATH).exists() {
            return;
        }
        let task_bytes = std::fs::read(TASK_PATH).expect("read task");
        let pp_bytes = std::fs::read(POSE_PRIOR_PATH).ok();
        let om_bytes = std::fs::read(ORDER_MODEL_PATH).ok();
        let engine =
            PhotoPoseEngine::from_task_bytes(&task_bytes, pp_bytes.as_deref(), om_bytes.as_deref())
                .expect("engine");
        let rig = FitterRig::default_anatomical();

        let src = image::open(SELFTEST_IMG_PATH)
            .expect("decode selftest-hand.jpg")
            .to_rgba8();
        let (w, h) = src.dimensions();

        // 1. Horizontally flipped selftest-hand.jpg -> anatomical Left hand
        let mut flipped = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let s = ((y * w + (w - 1 - x)) * 4) as usize;
                let d = ((y * w + x) * 4) as usize;
                flipped[d..d + 4].copy_from_slice(&src.as_raw()[s..s + 4]);
            }
        }
        let left_res = engine
            .detect_and_fit_rgba(&flipped, w, h, &rig)
            .expect("fit flipped left hand");
        assert_eq!(left_res.hands.len(), 1);
        assert_eq!(
            left_res.hands[0].side,
            HandSide::Left,
            "horizontally flipped right hand must be detected as Left"
        );
        assert!(left_res.hands[0].score > 0.7);
        assert!(left_res.hands[0].fit_error_m < 0.015);

        // 2. Non-square 512x256 composite: Left hand on left half, Right hand on right half
        let comp_w = w * 2;
        let comp_h = h;
        let mut comp = vec![0u8; (comp_w * comp_h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let s_l = ((y * w + x) * 4) as usize;
                let d_l = ((y * comp_w + x) * 4) as usize;
                comp[d_l..d_l + 4].copy_from_slice(&flipped[s_l..s_l + 4]);

                let s_r = ((y * w + x) * 4) as usize;
                let d_r = ((y * comp_w + (x + w)) * 4) as usize;
                comp[d_r..d_r + 4].copy_from_slice(&src.as_raw()[s_r..s_r + 4]);
            }
        }
        let dual_res = engine
            .detect_and_fit_rgba(&comp, comp_w, comp_h, &rig)
            .expect("fit dual hands");
        assert_eq!(
            dual_res.hands.len(),
            2,
            "expected 2 hands on 512x256 composite, got {}",
            dual_res.hands.len()
        );
        let left_h = dual_res
            .hands
            .iter()
            .find(|h| h.side == HandSide::Left)
            .expect("left hand present");
        let right_h = dual_res
            .hands
            .iter()
            .find(|h| h.side == HandSide::Right)
            .expect("right hand present");
        assert!(
            left_h.hand_center[0] < right_h.hand_center[0],
            "left hand center x ({}) should be left of right hand center x ({})",
            left_h.hand_center[0],
            right_h.hand_center[0]
        );
        eprintln!(
            "[e2e dual 512x256] Left center={:?} err={:.4}m | Right center={:?} err={:.4}m",
            left_h.hand_center, left_h.fit_error_m, right_h.hand_center, right_h.fit_error_m
        );
    }
}
