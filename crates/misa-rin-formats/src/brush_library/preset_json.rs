use serde_json::Value;

use crate::rin::CanvasLayerBlendMode;

use super::preset::{BrushPreset, BrushShape};

impl BrushPreset {
    pub fn from_json_value(json: &serde_json::Map<String, Value>) -> Self {
        let shape_index = json
            .get("shape")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(0, 3) as u8;
        let shape_id = json
            .get("shapeId")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let resolved_shape = shape_id
            .as_deref()
            .and_then(BrushShape::from_id)
            .unwrap_or_else(|| BrushShape::from_u8(shape_index));
        let screentone_shape_index = json
            .get("screentoneShape")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(0, 3) as u8;

        let hardness = json.get("hardness").and_then(Value::as_f64).unwrap_or(0.8);
        let preset = Self {
            id: json
                .get("id")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("brush_{}", crate::rin::now_micros())),
            name: json
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Brush")
                .to_string(),
            shape: resolved_shape,
            shape_id,
            author: json
                .get("author")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            version: json
                .get("version")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            spacing: json.get("spacing").and_then(Value::as_f64).unwrap_or(0.15),
            hardness,
            flow: json.get("flow").and_then(Value::as_f64).unwrap_or(1.0),
            scatter: json.get("scatter").and_then(Value::as_f64).unwrap_or(0.0),
            random_rotation: json
                .get("randomRotation")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            smooth_rotation: json
                .get("smoothRotation")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            rotation_jitter: json
                .get("rotationJitter")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            antialias_level: json
                .get("antialiasLevel")
                .and_then(Value::as_i64)
                .unwrap_or(1) as i32,
            hollow_enabled: json
                .get("hollowEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            hollow_ratio: json
                .get("hollowRatio")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            hollow_erase_occluded_parts: json
                .get("hollowEraseOccludedParts")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            auto_sharp_taper: json
                .get("autoSharpTaper")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            snap_to_pixel: json
                .get("snapToPixel")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            screentone_enabled: json
                .get("screentoneEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            screentone_spacing: json
                .get("screentoneSpacing")
                .and_then(Value::as_f64)
                .unwrap_or(10.0),
            screentone_dot_size: json
                .get("screentoneDotSize")
                .and_then(Value::as_f64)
                .unwrap_or(0.6),
            screentone_rotation: json
                .get("screentoneRotation")
                .and_then(Value::as_f64)
                .unwrap_or(45.0),
            screentone_softness: json
                .get("screentoneSoftness")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            screentone_shape: BrushShape::from_u8(screentone_shape_index),
            ratio: json.get("ratio").and_then(Value::as_f64).unwrap_or(1.0),
            hfade: json
                .get("hfade")
                .and_then(Value::as_f64)
                .unwrap_or(hardness),
            vfade: json
                .get("vfade")
                .and_then(Value::as_f64)
                .unwrap_or(hardness),
            spikes: json.get("spikes").and_then(Value::as_u64).unwrap_or(2) as u32,
            density: json.get("density").and_then(Value::as_f64).unwrap_or(1.0),
            randomness: json
                .get("randomness")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            use_auto_spacing: json
                .get("useAutoSpacing")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            auto_spacing_coeff: json
                .get("autoSpacingCoeff")
                .and_then(Value::as_f64)
                .unwrap_or(0.8),
            isotropic_spacing: json
                .get("isotropicSpacing")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            paint_mode: json.get("paintMode").and_then(Value::as_u64).unwrap_or(0) as u32,
            creamy_alpha_darken: json
                .get("creamyAlphaDarken")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            opacity: json.get("opacity").and_then(Value::as_f64).unwrap_or(1.0),
            size_dynamics_enabled: json
                .get("sizeDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            size_curve: json
                .get("sizeCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            size_sensor: json
                .get("sizeSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            opacity_dynamics_enabled: json
                .get("opacityDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            opacity_curve: json
                .get("opacityCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            opacity_sensor: json
                .get("opacitySensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            flow_dynamics_enabled: json
                .get("flowDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            flow_curve: json
                .get("flowCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            flow_sensor: json
                .get("flowSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            softness_dynamics_enabled: json
                .get("softnessDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            softness_curve: json
                .get("softnessCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            softness_sensor: json
                .get("softnessSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            rotation_dynamics_enabled: json
                .get("rotationDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            rotation_curve: json
                .get("rotationCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            rotation_sensor: json
                .get("rotationSensor")
                .and_then(Value::as_str)
                .unwrap_or("drawingAngle")
                .to_string(),
            ratio_dynamics_enabled: json
                .get("ratioDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            ratio_curve: json
                .get("ratioCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            ratio_sensor: json
                .get("ratioSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            curve_combine_mode: json
                .get("curveCombineMode")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            blend_mode: json
                .get("blendMode")
                .map(blend_mode_from_json_value)
                .unwrap_or(CanvasLayerBlendMode::Normal),
            masked_brush_enabled: json
                .get("maskedBrushEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            masked_brush_shape: {
                let raw_idx = json
                    .get("maskedBrushShape")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .clamp(0, 3) as u8;
                json.get("maskedBrushShapeId")
                    .and_then(Value::as_str)
                    .and_then(BrushShape::from_id)
                    .unwrap_or_else(|| BrushShape::from_u8(raw_idx))
            },
            masked_brush_shape_id: json
                .get("maskedBrushShapeId")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            masked_brush_size_scale: json
                .get("maskedBrushSizeScale")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            masked_brush_hardness: json
                .get("maskedBrushHardness")
                .and_then(Value::as_f64)
                .unwrap_or(0.8),
            masked_brush_ratio: json
                .get("maskedBrushRatio")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            masked_brush_rotation: json
                .get("maskedBrushRotation")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            masked_brush_rotation_jitter: json
                .get("maskedBrushRotationJitter")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            masked_brush_scatter: json
                .get("maskedBrushScatter")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            masked_brush_blend_mode: json
                .get("maskedBrushBlendMode")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            masked_brush_opacity: json
                .get("maskedBrushOpacity")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            pattern_enabled: json
                .get("patternEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            pattern_id: json
                .get("patternId")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            pattern_scale: json
                .get("patternScale")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            pattern_strength: json
                .get("patternStrength")
                .and_then(Value::as_f64)
                .unwrap_or(0.5),
            pattern_mode: json.get("patternMode").and_then(Value::as_u64).unwrap_or(0) as u32,
            pattern_invert: json
                .get("patternInvert")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            spacing_dynamics_enabled: json
                .get("spacingDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            spacing_curve: json
                .get("spacingCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            spacing_sensor: json
                .get("spacingSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            scatter_dynamics_enabled: json
                .get("scatterDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            scatter_curve: json
                .get("scatterCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            scatter_sensor: json
                .get("scatterSensor")
                .and_then(Value::as_str)
                .unwrap_or("pressure")
                .to_string(),
            color_dynamics_enabled: json
                .get("colorDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            hue_jitter: json.get("hueJitter").and_then(Value::as_f64).unwrap_or(0.0),
            saturation_jitter: json
                .get("saturationJitter")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            value_jitter: json
                .get("valueJitter")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            hue_dynamics_enabled: json
                .get("hueDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            hue_curve: json
                .get("hueCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            hue_sensor: json
                .get("hueSensor")
                .and_then(Value::as_str)
                .unwrap_or("fuzzyDab")
                .to_string(),
            saturation_dynamics_enabled: json
                .get("saturationDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            saturation_curve: json
                .get("saturationCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            saturation_sensor: json
                .get("saturationSensor")
                .and_then(Value::as_str)
                .unwrap_or("fuzzyDab")
                .to_string(),
            value_dynamics_enabled: json
                .get("valueDynamicsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            value_curve: json
                .get("valueCurve")
                .and_then(Value::as_str)
                .unwrap_or("0,0;1,1;")
                .to_string(),
            value_sensor: json
                .get("valueSensor")
                .and_then(Value::as_str)
                .unwrap_or("fuzzyDab")
                .to_string(),
            is_eraser: json
                .get("isEraser")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            smudge_enabled: json
                .get("smudgeEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            smudge_rate: json
                .get("smudgeRate")
                .and_then(Value::as_f64)
                .unwrap_or(0.5),
            color_rate: json.get("colorRate").and_then(Value::as_f64).unwrap_or(0.5),
            smudge_dulling: json
                .get("smudgeDulling")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            smudge_overlay: json
                .get("smudgeOverlay")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            source_engine: json
                .get("sourceEngine")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            pack_id: json
                .get("packId")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            pack_name: json
                .get("packName")
                .and_then(Value::as_str)
                .map(ToString::to_string),
        };
        preset.sanitized()
    }

    pub fn to_json_map(&self) -> serde_json::Map<String, Value> {
        let mut map = serde_json::Map::new();
        map.insert("id".into(), Value::String(self.id.clone()));
        map.insert("name".into(), Value::String(self.name.clone()));
        map.insert("shape".into(), Value::from(self.shape as u8));
        map.insert(
            "shapeId".into(),
            self.shape_id
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "author".into(),
            self.author
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "version".into(),
            self.version
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert("spacing".into(), Value::from(self.spacing));
        map.insert("hardness".into(), Value::from(self.hardness));
        map.insert("flow".into(), Value::from(self.flow));
        map.insert("scatter".into(), Value::from(self.scatter));
        map.insert("randomRotation".into(), Value::from(self.random_rotation));
        map.insert("smoothRotation".into(), Value::from(self.smooth_rotation));
        map.insert("rotationJitter".into(), Value::from(self.rotation_jitter));
        map.insert("antialiasLevel".into(), Value::from(self.antialias_level));
        map.insert("hollowEnabled".into(), Value::from(self.hollow_enabled));
        map.insert("hollowRatio".into(), Value::from(self.hollow_ratio));
        map.insert(
            "hollowEraseOccludedParts".into(),
            Value::from(self.hollow_erase_occluded_parts),
        );
        map.insert("autoSharpTaper".into(), Value::from(self.auto_sharp_taper));
        map.insert("snapToPixel".into(), Value::from(self.snap_to_pixel));
        map.insert(
            "screentoneEnabled".into(),
            Value::from(self.screentone_enabled),
        );
        map.insert(
            "screentoneSpacing".into(),
            Value::from(self.screentone_spacing),
        );
        map.insert(
            "screentoneDotSize".into(),
            Value::from(self.screentone_dot_size),
        );
        map.insert(
            "screentoneRotation".into(),
            Value::from(self.screentone_rotation),
        );
        map.insert(
            "screentoneSoftness".into(),
            Value::from(self.screentone_softness),
        );
        map.insert(
            "screentoneShape".into(),
            Value::from(self.screentone_shape as u8),
        );
        map.insert("ratio".into(), Value::from(self.ratio));
        map.insert("hfade".into(), Value::from(self.hfade));
        map.insert("vfade".into(), Value::from(self.vfade));
        map.insert("spikes".into(), Value::from(self.spikes));
        map.insert("density".into(), Value::from(self.density));
        map.insert("randomness".into(), Value::from(self.randomness));
        map.insert("useAutoSpacing".into(), Value::from(self.use_auto_spacing));
        map.insert(
            "autoSpacingCoeff".into(),
            Value::from(self.auto_spacing_coeff),
        );
        map.insert(
            "isotropicSpacing".into(),
            Value::from(self.isotropic_spacing),
        );
        map.insert("paintMode".into(), Value::from(self.paint_mode));
        map.insert(
            "creamyAlphaDarken".into(),
            Value::from(self.creamy_alpha_darken),
        );
        map.insert("opacity".into(), Value::from(self.opacity));
        map.insert(
            "sizeDynamicsEnabled".into(),
            Value::from(self.size_dynamics_enabled),
        );
        map.insert("sizeCurve".into(), Value::String(self.size_curve.clone()));
        map.insert("sizeSensor".into(), Value::String(self.size_sensor.clone()));
        map.insert(
            "opacityDynamicsEnabled".into(),
            Value::from(self.opacity_dynamics_enabled),
        );
        map.insert(
            "opacityCurve".into(),
            Value::String(self.opacity_curve.clone()),
        );
        map.insert(
            "opacitySensor".into(),
            Value::String(self.opacity_sensor.clone()),
        );
        map.insert(
            "flowDynamicsEnabled".into(),
            Value::from(self.flow_dynamics_enabled),
        );
        map.insert("flowCurve".into(), Value::String(self.flow_curve.clone()));
        map.insert("flowSensor".into(), Value::String(self.flow_sensor.clone()));
        map.insert(
            "softnessDynamicsEnabled".into(),
            Value::from(self.softness_dynamics_enabled),
        );
        map.insert(
            "softnessCurve".into(),
            Value::String(self.softness_curve.clone()),
        );
        map.insert(
            "softnessSensor".into(),
            Value::String(self.softness_sensor.clone()),
        );
        map.insert(
            "rotationDynamicsEnabled".into(),
            Value::from(self.rotation_dynamics_enabled),
        );
        map.insert(
            "rotationCurve".into(),
            Value::String(self.rotation_curve.clone()),
        );
        map.insert(
            "rotationSensor".into(),
            Value::String(self.rotation_sensor.clone()),
        );
        map.insert(
            "ratioDynamicsEnabled".into(),
            Value::from(self.ratio_dynamics_enabled),
        );
        map.insert("ratioCurve".into(), Value::String(self.ratio_curve.clone()));
        map.insert(
            "ratioSensor".into(),
            Value::String(self.ratio_sensor.clone()),
        );
        map.insert(
            "curveCombineMode".into(),
            Value::from(self.curve_combine_mode),
        );
        map.insert(
            "blendMode".into(),
            Value::String(self.blend_mode.as_name().to_string()),
        );
        map.insert(
            "maskedBrushEnabled".into(),
            Value::from(self.masked_brush_enabled),
        );
        map.insert(
            "maskedBrushShape".into(),
            Value::from(self.masked_brush_shape as u8),
        );
        map.insert(
            "maskedBrushShapeId".into(),
            self.masked_brush_shape_id
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "maskedBrushSizeScale".into(),
            Value::from(self.masked_brush_size_scale),
        );
        map.insert(
            "maskedBrushHardness".into(),
            Value::from(self.masked_brush_hardness),
        );
        map.insert(
            "maskedBrushRatio".into(),
            Value::from(self.masked_brush_ratio),
        );
        map.insert(
            "maskedBrushRotation".into(),
            Value::from(self.masked_brush_rotation),
        );
        map.insert(
            "maskedBrushRotationJitter".into(),
            Value::from(self.masked_brush_rotation_jitter),
        );
        map.insert(
            "maskedBrushScatter".into(),
            Value::from(self.masked_brush_scatter),
        );
        map.insert(
            "maskedBrushBlendMode".into(),
            Value::from(self.masked_brush_blend_mode),
        );
        map.insert(
            "maskedBrushOpacity".into(),
            Value::from(self.masked_brush_opacity),
        );
        map.insert("patternEnabled".into(), Value::from(self.pattern_enabled));
        map.insert(
            "patternId".into(),
            self.pattern_id
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert("patternScale".into(), Value::from(self.pattern_scale));
        map.insert("patternStrength".into(), Value::from(self.pattern_strength));
        map.insert("patternMode".into(), Value::from(self.pattern_mode));
        map.insert("patternInvert".into(), Value::from(self.pattern_invert));
        map.insert(
            "spacingDynamicsEnabled".into(),
            Value::from(self.spacing_dynamics_enabled),
        );
        map.insert(
            "spacingCurve".into(),
            Value::String(self.spacing_curve.clone()),
        );
        map.insert(
            "spacingSensor".into(),
            Value::String(self.spacing_sensor.clone()),
        );
        map.insert(
            "scatterDynamicsEnabled".into(),
            Value::from(self.scatter_dynamics_enabled),
        );
        map.insert(
            "scatterCurve".into(),
            Value::String(self.scatter_curve.clone()),
        );
        map.insert(
            "scatterSensor".into(),
            Value::String(self.scatter_sensor.clone()),
        );
        map.insert(
            "colorDynamicsEnabled".into(),
            Value::from(self.color_dynamics_enabled),
        );
        map.insert("hueJitter".into(), Value::from(self.hue_jitter));
        map.insert(
            "saturationJitter".into(),
            Value::from(self.saturation_jitter),
        );
        map.insert("valueJitter".into(), Value::from(self.value_jitter));
        map.insert(
            "hueDynamicsEnabled".into(),
            Value::from(self.hue_dynamics_enabled),
        );
        map.insert("hueCurve".into(), Value::String(self.hue_curve.clone()));
        map.insert("hueSensor".into(), Value::String(self.hue_sensor.clone()));
        map.insert(
            "saturationDynamicsEnabled".into(),
            Value::from(self.saturation_dynamics_enabled),
        );
        map.insert(
            "saturationCurve".into(),
            Value::String(self.saturation_curve.clone()),
        );
        map.insert(
            "saturationSensor".into(),
            Value::String(self.saturation_sensor.clone()),
        );
        map.insert(
            "valueDynamicsEnabled".into(),
            Value::from(self.value_dynamics_enabled),
        );
        map.insert("valueCurve".into(), Value::String(self.value_curve.clone()));
        map.insert(
            "valueSensor".into(),
            Value::String(self.value_sensor.clone()),
        );
        map.insert("isEraser".into(), Value::from(self.is_eraser));
        map.insert("smudgeEnabled".into(), Value::from(self.smudge_enabled));
        map.insert("smudgeRate".into(), Value::from(self.smudge_rate));
        map.insert("colorRate".into(), Value::from(self.color_rate));
        map.insert("smudgeDulling".into(), Value::from(self.smudge_dulling));
        map.insert("smudgeOverlay".into(), Value::from(self.smudge_overlay));
        map.insert(
            "sourceEngine".into(),
            self.source_engine
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "packId".into(),
            self.pack_id
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "packName".into(),
            self.pack_name
                .as_ref()
                .map(|s| Value::String(s.clone()))
                .unwrap_or(Value::Null),
        );
        map
    }

    pub fn is_same_as(&self, other: &Self) -> bool {
        #[inline]
        fn approx(x: f64, y: f64) -> bool {
            (x - y).abs() <= 1e-12
        }
        let a = self.sanitized();
        let b = other.sanitized();
        a.name == b.name
            && a.resolved_shape_id() == b.resolved_shape_id()
            && approx(a.spacing, b.spacing)
            && approx(a.hardness, b.hardness)
            && approx(a.flow, b.flow)
            && approx(a.scatter, b.scatter)
            && a.random_rotation == b.random_rotation
            && a.smooth_rotation == b.smooth_rotation
            && approx(a.rotation_jitter, b.rotation_jitter)
            && a.antialias_level == b.antialias_level
            && a.hollow_enabled == b.hollow_enabled
            && approx(a.hollow_ratio, b.hollow_ratio)
            && a.hollow_erase_occluded_parts == b.hollow_erase_occluded_parts
            && a.auto_sharp_taper == b.auto_sharp_taper
            && a.snap_to_pixel == b.snap_to_pixel
            && a.screentone_enabled == b.screentone_enabled
            && approx(a.screentone_spacing, b.screentone_spacing)
            && approx(a.screentone_dot_size, b.screentone_dot_size)
            && approx(a.screentone_rotation, b.screentone_rotation)
            && approx(a.screentone_softness, b.screentone_softness)
            && a.screentone_shape == b.screentone_shape
            && approx(a.ratio, b.ratio)
            && approx(a.hfade, b.hfade)
            && approx(a.vfade, b.vfade)
            && a.spikes == b.spikes
            && approx(a.density, b.density)
            && approx(a.randomness, b.randomness)
            && a.use_auto_spacing == b.use_auto_spacing
            && approx(a.auto_spacing_coeff, b.auto_spacing_coeff)
            && a.isotropic_spacing == b.isotropic_spacing
            && a.paint_mode == b.paint_mode
            && a.creamy_alpha_darken == b.creamy_alpha_darken
            && approx(a.opacity, b.opacity)
            && a.size_dynamics_enabled == b.size_dynamics_enabled
            && a.size_curve == b.size_curve
            && a.size_sensor == b.size_sensor
            && a.opacity_dynamics_enabled == b.opacity_dynamics_enabled
            && a.opacity_curve == b.opacity_curve
            && a.opacity_sensor == b.opacity_sensor
            && a.flow_dynamics_enabled == b.flow_dynamics_enabled
            && a.flow_curve == b.flow_curve
            && a.flow_sensor == b.flow_sensor
            && a.softness_dynamics_enabled == b.softness_dynamics_enabled
            && a.softness_curve == b.softness_curve
            && a.softness_sensor == b.softness_sensor
            && a.rotation_dynamics_enabled == b.rotation_dynamics_enabled
            && a.rotation_curve == b.rotation_curve
            && a.rotation_sensor == b.rotation_sensor
            && a.ratio_dynamics_enabled == b.ratio_dynamics_enabled
            && a.ratio_curve == b.ratio_curve
            && a.ratio_sensor == b.ratio_sensor
            && a.curve_combine_mode == b.curve_combine_mode
            && a.blend_mode == b.blend_mode
            && a.masked_brush_enabled == b.masked_brush_enabled
            && a.masked_brush_shape == b.masked_brush_shape
            && a.masked_brush_shape_id == b.masked_brush_shape_id
            && approx(a.masked_brush_size_scale, b.masked_brush_size_scale)
            && approx(a.masked_brush_hardness, b.masked_brush_hardness)
            && approx(a.masked_brush_ratio, b.masked_brush_ratio)
            && approx(a.masked_brush_rotation, b.masked_brush_rotation)
            && approx(
                a.masked_brush_rotation_jitter,
                b.masked_brush_rotation_jitter,
            )
            && approx(a.masked_brush_scatter, b.masked_brush_scatter)
            && a.masked_brush_blend_mode == b.masked_brush_blend_mode
            && approx(a.masked_brush_opacity, b.masked_brush_opacity)
            && a.pattern_enabled == b.pattern_enabled
            && a.pattern_id == b.pattern_id
            && approx(a.pattern_scale, b.pattern_scale)
            && approx(a.pattern_strength, b.pattern_strength)
            && a.pattern_mode == b.pattern_mode
            && a.pattern_invert == b.pattern_invert
            && a.spacing_dynamics_enabled == b.spacing_dynamics_enabled
            && a.spacing_curve == b.spacing_curve
            && a.spacing_sensor == b.spacing_sensor
            && a.scatter_dynamics_enabled == b.scatter_dynamics_enabled
            && a.scatter_curve == b.scatter_curve
            && a.scatter_sensor == b.scatter_sensor
            && a.color_dynamics_enabled == b.color_dynamics_enabled
            && approx(a.hue_jitter, b.hue_jitter)
            && approx(a.saturation_jitter, b.saturation_jitter)
            && approx(a.value_jitter, b.value_jitter)
            && a.hue_dynamics_enabled == b.hue_dynamics_enabled
            && a.hue_curve == b.hue_curve
            && a.hue_sensor == b.hue_sensor
            && a.saturation_dynamics_enabled == b.saturation_dynamics_enabled
            && a.saturation_curve == b.saturation_curve
            && a.saturation_sensor == b.saturation_sensor
            && a.value_dynamics_enabled == b.value_dynamics_enabled
            && a.value_curve == b.value_curve
            && a.value_sensor == b.value_sensor
            && a.is_eraser == b.is_eraser
            && a.smudge_enabled == b.smudge_enabled
            && approx(a.smudge_rate, b.smudge_rate)
            && approx(a.color_rate, b.color_rate)
            && a.smudge_dulling == b.smudge_dulling
            && a.smudge_overlay == b.smudge_overlay
            && a.source_engine == b.source_engine
            && a.pack_id == b.pack_id
            && a.pack_name == b.pack_name
            && a.author == b.author
            && a.version == b.version
    }
}

fn blend_mode_from_json_value(v: &Value) -> CanvasLayerBlendMode {
    if let Some(n) = v.as_u64() {
        return CanvasLayerBlendMode::from_u8(n.min(26) as u8);
    }
    if let Some(n) = v.as_i64() {
        return CanvasLayerBlendMode::from_u8(n.clamp(0, 26) as u8);
    }
    if let Some(s) = v.as_str() {
        if let Some(mode) = CanvasLayerBlendMode::from_name(s) {
            return mode;
        }
        if let Ok(n) = s.trim().parse::<u8>() {
            return CanvasLayerBlendMode::from_u8(n);
        }
    }
    CanvasLayerBlendMode::Normal
}
