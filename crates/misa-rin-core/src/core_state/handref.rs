//! `CoreState` 的 HandRef 3D 宿主集成模块（M1 手部 + M2 照片识手外置模型 + M3 服装物理/存档/多开悬浮窗 + A1 透明底烘焙）。

#[cfg(not(target_family = "wasm"))]
use std::collections::HashMap;
#[cfg(not(target_family = "wasm"))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
#[cfg(not(target_family = "wasm"))]
use std::sync::{Condvar, mpsc};

use misa_rin_creative::handref::garment::{
    PLEATED_LENGTH_MAX_CM, PLEATED_LENGTH_MIN_CM, SHIRT_BUTTON_COUNT,
};
use misa_rin_creative::handref::hand::{ANGLE_LOWER, ANGLE_UPPER, preset_angles, rest_angles};
use misa_rin_creative::handref::render::{orbit_camera, trackball_orbit_camera, zoom_camera};
use misa_rin_creative::handref::types::HAND_ANGLE_COUNT;
use misa_rin_formats::export::decode_bitmap_or_svg;
use misa_rin_protocol::misarin::{
    DialogKind, FloatingCardActionState, FloatingCardState, HandRefBakeResolution,
    HandRefGarmentKind, HandRefHandSide, HandRefHandStyle, HandRefHandsMode, HandRefShadingMode,
    HandRefShirtFit, HandRefShirtSleeve, HandRefSubject, HandRefUpperFigure, HandRefViewportTool,
};

use super::{
    CoreState, create_reference_card, encode_png_rgba, file_io, make_layer_from_rgba, mem_images,
    open_desktop_floating_card_window,
};
#[cfg(not(target_family = "wasm"))]
use crate::handref_host::HandRefRenderScene;
use crate::handref_host::{
    HANDREF_CARD_VIEWPORT_PREFIX, HANDREF_PLUGIN_ID, HANDREF_STUDIO_VIEWPORT_ID, ImportedModelKind,
    apply_light_preset_to_state, bake_resolution_px, build_fabric_tuning, build_wind_config,
    clamp_pleated_length_cm, hand_preset_items_localized, next_shading_mode, parse_subject_str,
    round_2dp, to_creative_garment_kind, to_creative_shirt_fit, to_creative_shirt_sleeve,
    to_creative_upper_figure, torso_preset_items_localized,
};

// =============================================================================
// 后台异步渲染 + 定时唤醒工作线程（零锁光栅化）
// =============================================================================

#[cfg(not(target_family = "wasm"))]
struct HandRefRenderJob {
    viewport_id: String,
    card_id: Option<String>,
    scene: HandRefRenderScene,
    width: u32,
    height: u32,
    generation: u64,
}

#[cfg(not(target_family = "wasm"))]
struct HandRefWorkerState {
    latest_studio: Option<HandRefRenderJob>,
    latest_cards: HashMap<String, HandRefRenderJob>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct HandRefAsyncWorker {
    state: Mutex<HandRefWorkerState>,
    cv: Condvar,
    cloth_tick_armed: AtomicBool,
}

#[cfg(not(target_family = "wasm"))]
impl HandRefAsyncWorker {
    pub(crate) fn new() -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(HandRefWorkerState {
                latest_studio: None,
                latest_cards: HashMap::new(),
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
            cloth_tick_armed: AtomicBool::new(false),
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-handref".into())
            .spawn(move || {
                loop {
                    let (job_opt, core_arc) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(job) = guard.latest_studio.take() {
                                break (Some(job), guard.core.upgrade());
                            }
                            if let Some(first_key) = guard.latest_cards.keys().next().cloned() {
                                if let Some(job) = guard.latest_cards.remove(&first_key) {
                                    break (Some(job), guard.core.upgrade());
                                }
                            }
                            if bg.cloth_tick_armed.load(Ordering::Acquire) {
                                let (g, timeout) = bg
                                    .cv
                                    .wait_timeout(guard, std::time::Duration::from_millis(16))
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = g;
                                if timeout.timed_out()
                                    && bg.cloth_tick_armed.swap(false, Ordering::AcqRel)
                                {
                                    break (None, guard.core.upgrade());
                                }
                            } else {
                                guard = bg
                                    .cv
                                    .wait(guard)
                                    .unwrap_or_else(|poison| poison.into_inner());
                            }
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };
                    let Some(job) = job_opt else {
                        // 通知宿主引擎推进下一帧布料沉降
                        crate::native_bridge::wake_ui();
                        continue;
                    };

                    let rgba = job.scene.render_rgba(job.width, job.height);
                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                        &job.viewport_id,
                        job.width,
                        job.height,
                        rgba,
                    );

                    if let Some(card_id) = job.card_id {
                        let need_init_ui = {
                            let guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.handref_card_gens.get(&card_id).copied() == Some(job.generation)
                                && guard
                                    .floating_cards
                                    .iter()
                                    .find(|c| c.id == card_id)
                                    .is_some_and(|c| {
                                        c.viewport_revision == 0
                                            || mem_images::is_blank_placeholder(&c.viewport_url)
                                    })
                        };
                        if need_init_ui {
                            let png = crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                .and_then(|frame| {
                                    encode_png_rgba(&frame.rgba, frame.width, frame.height).ok()
                                });
                            let mut should_wake = false;
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.handref_card_gens.get(&card_id).copied()
                                    == Some(job.generation)
                                {
                                    if let Some(card) =
                                        guard.floating_cards.iter_mut().find(|c| c.id == card_id)
                                    {
                                        card.viewport_revision = vp_rev as i64;
                                        if let Some(png) = png {
                                            let slot = format!("vp3d/{}", job.viewport_id);
                                            card.viewport_url = mem_images::put_png(&slot, png);
                                        }
                                        guard.bridge_mutated = true;
                                        should_wake = true;
                                    }
                                }
                            }
                            if should_wake {
                                crate::native_bridge::wake_ui();
                            }
                        }
                    } else {
                        let need_init_ui = {
                            let guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.handref_studio_gen == job.generation
                                && (guard.handref_state.studio_viewport_revision == 0
                                    || mem_images::is_blank_placeholder(
                                        &guard.handref_state.studio_viewport_url,
                                    ))
                        };
                        if need_init_ui {
                            let png = crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                .and_then(|frame| {
                                    encode_png_rgba(&frame.rgba, frame.width, frame.height).ok()
                                });
                            let mut should_wake = false;
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.handref_studio_gen == job.generation {
                                    guard.handref_state.studio_viewport_revision = vp_rev as i64;
                                    if let Some(png) = png {
                                        guard.handref_state.studio_viewport_url =
                                            mem_images::put_png("vp3d/handref_studio", png);
                                    }
                                    guard.bridge_mutated = true;
                                    should_wake = true;
                                }
                            }
                            if should_wake {
                                crate::native_bridge::wake_ui();
                            }
                        }
                    }
                }
            });
        worker
    }

    pub(crate) fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.core = core;
    }

    fn enqueue_studio(&self, job: HandRefRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest_studio = Some(job);
        }
        self.cv.notify_one();
    }

    fn enqueue_card(&self, card_id: String, job: HandRefRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest_cards.insert(card_id, job);
        }
        self.cv.notify_one();
    }

    pub(crate) fn arm_cloth_tick(&self) {
        self.cloth_tick_armed.store(true, Ordering::Release);
        self.cv.notify_one();
    }

    pub(crate) fn shutdown(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.shutdown = true;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct HandRefAsyncWorker;

#[cfg(target_family = "wasm")]
impl HandRefAsyncWorker {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    pub(crate) fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    pub(crate) fn arm_cloth_tick(&self) {}

    pub(crate) fn shutdown(&self) {}
}

// =============================================================================
// CoreState HandRef 宿主方法实现
// =============================================================================

impl CoreState {
    pub(crate) fn ensure_handref_assets(&mut self) {
        if !self.handref_host.is_hand_loaded() && self.handref_host.last_error().is_none() {
            self.reload_handref_assets();
        }
    }

    pub(crate) fn prepare_handref_for_open(&mut self) {
        if !self.handref_host.is_hand_loaded() {
            self.reload_handref_assets();
        }
        self.handref_refresh_models();
    }

    pub(crate) fn reload_handref_assets(&mut self) {
        let vfs = self.plugins.plugin_assets_vfs(HANDREF_PLUGIN_ID);
        self.handref_host.load_plugin_assets(
            self.plugins.plugin_assets_dir(HANDREF_PLUGIN_ID).as_deref(),
            vfs.as_deref(),
        );
        self.handref_state.model_loaded = self.handref_host.is_hand_loaded();
        self.handref_state.active_cloth_backend =
            self.handref_host.active_cloth_backend_name().to_string();
        if let Some(err) = self.handref_host.last_error() {
            self.handref_state.error_message = err.to_string();
        } else {
            self.handref_state.error_message.clear();
        }
        self.handref_refresh_models();
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
    }

    pub(crate) fn refresh_handref_for_locale(&mut self, locale: &str) {
        self.handref_state.hand_presets = hand_preset_items_localized(locale);
        self.handref_host
            .sync_dof_sliders_to_state(&mut self.handref_state, locale);
        let is_upper = self.handref_state.subject != HandRefSubject::Lower;
        self.handref_state.torso_presets = torso_preset_items_localized(is_upper, locale);
        for card in &mut self.floating_cards {
            if card.plugin_id == HANDREF_PLUGIN_ID {
                if let Some(scene) = self.handref_scenes.get(&card.id) {
                    card.title =
                        crate::i18n::handref_card_title(&scene.subject, locale).to_string();
                    card.subtitle =
                        crate::i18n::handref_shading_label(&scene.shading_mode, locale).to_string();
                }
            }
        }
    }

    // -------------------------------------------------------------------------
    // 工作台与多实例活体悬浮小窗
    // -------------------------------------------------------------------------

    fn handref_studio_aspect(&self) -> f32 {
        let w = self.handref_studio_viewport_w.clamp(128, 1200) as f32;
        let h = self.handref_studio_viewport_h.clamp(128, 1200) as f32;
        w / h.max(1.0)
    }

    fn auto_frame_handref_garment_studio(&mut self) {
        let subj = self.handref_state.subject.clone();
        if matches!(subj, HandRefSubject::Upper | HandRefSubject::Lower) {
            let aspect = self.handref_studio_aspect();
            let fov = self.handref_state.camera_fov_deg as f32;
            self.handref_host
                .auto_frame_garment_camera(&subj, aspect, fov);
        }
    }

    pub fn open_handref_studio(&mut self, subject_opt: Option<&str>) -> Result<(), String> {
        self.prepare_handref_for_open();
        if let Some(s) = subject_opt.and_then(parse_subject_str) {
            self.handref_apply_subject_internal(s);
        } else if self.handref_state.subject != HandRefSubject::Hands {
            let subj = self.handref_state.subject.clone();
            self.handref_host
                .ensure_garment_synced_for_subject(&subj, &self.handref_state);
            self.auto_frame_handref_garment_studio();
        }
        self.active_dialog = DialogKind::HandRefStudio;
        self.render_handref_studio_now();
        Ok(())
    }

    pub fn open_handref_floating_card(
        &mut self,
        subject_opt: Option<&str>,
    ) -> Result<String, String> {
        self.prepare_handref_for_open();
        let subject_override = subject_opt.and_then(parse_subject_str);
        let effective_subject = subject_override
            .clone()
            .unwrap_or_else(|| self.handref_state.subject.clone());

        if effective_subject == HandRefSubject::Hands && !self.handref_host.is_hand_loaded() {
            return Err(self
                .handref_host
                .last_error()
                .unwrap_or("未加载手部 3D 模型")
                .to_string());
        }

        let seq = self.next_card_seq;
        self.next_card_seq = self.next_card_seq.wrapping_add(1);
        let card_id = format!("handref_card_{seq}");
        let viewport_id = format!("{HANDREF_CARD_VIEWPORT_PREFIX}{card_id}");
        let cascade = (self.floating_cards.len() % 8) as f64 * 28.0;
        let z = self.next_card_z_order;
        self.next_card_z_order += 1;

        let scene = self.handref_host.snapshot_card_scene(
            card_id.clone(),
            &self.handref_state,
            subject_override,
        )?;
        let shading_mode = scene.shading_mode.clone();
        self.handref_scenes.insert(card_id.clone(), scene);

        let locale = self.effective_locale_tag();
        // 按钮 ID 与 handref-3d/main.js 的 onCardAction 精确对齐：
        // cycle_shading, open_studio, bake, reset_camera, close
        let actions = vec![
            FloatingCardActionState {
                id: "cycle_shading".to_string(),
                label: crate::i18n::floating_card_action_label("cycle_shading", "Shading", locale),
                icon: "contrast".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "open_studio".to_string(),
                label: crate::i18n::floating_card_action_label("open_studio", "Studio", locale),
                icon: "sliders".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "bake".to_string(),
                label: crate::i18n::floating_card_action_label("bake", "Bake", locale),
                icon: "layers".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "reset_camera".to_string(),
                label: crate::i18n::floating_card_action_label(
                    "reset_camera",
                    "Reset Camera",
                    locale,
                ),
                icon: "refresh".to_string(),
                active: false,
                enabled: true,
            },
            FloatingCardActionState {
                id: "close".to_string(),
                label: crate::i18n::floating_card_action_label("close", "Close", locale),
                icon: "close".to_string(),
                active: false,
                enabled: true,
            },
        ];

        self.floating_cards.push(FloatingCardState {
            id: card_id.clone(),
            plugin_id: HANDREF_PLUGIN_ID.to_string(),
            title: crate::i18n::handref_card_title(&effective_subject, locale).to_string(),
            subtitle: crate::i18n::handref_shading_label(&shading_mode, locale).to_string(),
            x: 36.0 + cascade,
            y: 36.0 + cascade,
            width: 350.0,
            height: 410.0,
            z_order: z,
            viewport_id,
            viewport_revision: 0,
            viewport_url: mem_images::blank_placeholder(),
            show_zoom_slider: true,
            zoom: 1.0,
            zoom_min: 0.4,
            zoom_max: 4.0,
            show_six_view_labels: false,
            actions,
        });

        self.handref_state.active_card_id = card_id.clone();
        self.render_handref_card_now(&card_id);
        open_desktop_floating_card_window(&card_id);
        Ok(card_id)
    }

    pub fn handref_card_cycle_shading(
        &mut self,
        card_id: &str,
    ) -> Result<HandRefShadingMode, String> {
        let Some(scene) = self.handref_scenes.get_mut(card_id) else {
            return Err(format!("未找到 HandRef 悬浮窗: {card_id}"));
        };
        let next = next_shading_mode(&scene.shading_mode);
        scene.shading_mode = next.clone();
        let locale = self.effective_locale_tag();
        if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
            card.subtitle = crate::i18n::handref_shading_label(&next, locale).to_string();
        }
        self.render_handref_card_now(card_id);
        Ok(next)
    }

    pub fn handref_card_open_studio(&mut self, card_id: &str) -> Result<(), String> {
        self.prepare_handref_for_open();
        let Some(scene) = self.handref_scenes.get(card_id).cloned() else {
            return Err(format!("未找到 HandRef 悬浮窗: {card_id}"));
        };
        let locale = self.effective_locale_tag().to_string();
        self.handref_state.active_card_id = card_id.to_string();
        self.handref_host
            .restore_from_card_scene(&scene, &mut self.handref_state, &locale);
        self.active_dialog = DialogKind::HandRefStudio;
        self.render_handref_studio_now();
        Ok(())
    }

    pub fn handref_card_reset_camera(&mut self, card_id: &str) -> bool {
        let Some(scene) = self.handref_scenes.get_mut(card_id) else {
            return false;
        };
        scene.camera = scene.default_camera;
        scene.zoom = 1.0;
        if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
            card.zoom = 1.0;
        }
        self.render_handref_card_now(card_id);
        true
    }

    pub fn handref_card_bake_to_canvas(&mut self, card_id: &str) -> Result<(), String> {
        let Some(scene) = self.handref_scenes.get(card_id).cloned() else {
            return Err(format!("未找到 HandRef 悬浮窗: {card_id}"));
        };
        let (bw, bh) = bake_resolution_px(&self.handref_state.bake_resolution);
        let render_scene = scene.build_render_scene(true, self.handref_state.bake_include_bg);
        let rgba = render_scene.render_rgba(bw, bh);

        let locale = self.effective_locale_tag();
        let detail = format!(
            "{} · {}",
            crate::i18n::handref_card_title(&scene.subject, locale),
            crate::i18n::handref_shading_label(&scene.shading_mode, locale)
        );
        self.insert_handref_baked_rgba_layer(&rgba, bw, bh, &detail);
        Ok(())
    }

    // -------------------------------------------------------------------------
    // 主体、工具、视角与手部控制（M1）
    // -------------------------------------------------------------------------

    fn handref_apply_subject_internal(&mut self, subject: HandRefSubject) {
        self.handref_state.subject = subject.clone();
        let locale = self.effective_locale_tag().to_string();
        match subject {
            HandRefSubject::Hands => {
                self.handref_state.viewport_tool = HandRefViewportTool::Orbit;
                self.handref_host
                    .sync_dof_sliders_to_state(&mut self.handref_state, &locale);
            }
            HandRefSubject::Upper | HandRefSubject::Lower => {
                self.handref_host
                    .ensure_garment_synced_for_subject(&subject, &self.handref_state);
                self.handref_host
                    .sync_garment_to_state(&mut self.handref_state, &locale);
                self.auto_frame_handref_garment_studio();
                self.arm_handref_cloth_settle(16);
            }
        }
        let cam = self.handref_host.camera_for(&self.handref_state.subject);
        self.handref_state.camera_fov_deg = round_2dp(cam.fov_deg as f64);
    }

    pub fn handref_set_subject(&mut self, subject: HandRefSubject) {
        self.ensure_handref_assets();
        self.handref_apply_subject_internal(subject);
        self.render_handref_studio_now();
    }

    pub fn handref_set_viewport_tool(&mut self, tool: HandRefViewportTool) {
        self.handref_state.viewport_tool = tool;
        self.render_handref_studio_now();
    }

    pub fn handref_set_camera_view_preset(&mut self, preset_id: &str) -> bool {
        self.ensure_handref_assets();
        if self.handref_state.subject == HandRefSubject::Hands {
            let _ = self
                .handref_host
                .build_hand_scene_meshes(&self.handref_state);
            let ok = self
                .handref_host
                .apply_hand_view_preset(preset_id, self.handref_state.camera_fov_deg as f32);
            if ok {
                self.render_handref_studio_now();
            }
            ok
        } else {
            let subj = self.handref_state.subject.clone();
            let aspect = self.handref_studio_aspect();
            let fov = self.handref_state.camera_fov_deg as f32;
            let ok = self
                .handref_host
                .apply_garment_view_preset(&subj, preset_id, aspect, fov);
            if ok {
                self.render_handref_studio_now();
            }
            ok
        }
    }

    pub fn handref_set_camera_fov(&mut self, fov_deg: f64) {
        let clamped = round_2dp(fov_deg.clamp(8.0, 100.0));
        self.handref_state.camera_fov_deg = clamped;
        self.handref_host
            .set_fov_for(&self.handref_state.subject, clamped);
        self.render_handref_studio_now();
    }

    pub fn handref_set_hands_mode(&mut self, mode: HandRefHandsMode) {
        self.handref_state.hands_mode = mode;
        self.handref_host.right_placement = None;
        self.handref_host.left_placement = None;
        self.render_handref_studio_now();
    }

    pub fn handref_set_single_side(&mut self, side: HandRefHandSide) {
        self.handref_state.single_side = side.clone();
        self.handref_state.edit_side = side;
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_dof_sliders_to_state(&mut self.handref_state, &locale);
        self.render_handref_studio_now();
    }

    pub fn handref_set_edit_side(&mut self, side: HandRefHandSide) {
        self.handref_state.edit_side = side;
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_dof_sliders_to_state(&mut self.handref_state, &locale);
    }

    pub fn handref_set_hand_style(&mut self, style: HandRefHandStyle) {
        self.handref_state.hand_style = style;
        self.render_handref_studio_now();
    }

    pub fn handref_set_boniness(&mut self, boniness: f64) {
        self.handref_state.boniness = round_2dp(boniness.clamp(0.0, 1.0));
        self.render_handref_studio_now();
    }

    pub fn handref_apply_hand_preset(&mut self, preset_id: &str) -> Result<(), String> {
        let Some(angles) = preset_angles(preset_id) else {
            return Err(format!("未知手势预设: {preset_id}"));
        };
        self.handref_state.active_hand_preset_id = preset_id.to_string();
        let edit_side = self.handref_state.edit_side.clone();
        *self.handref_host.active_edit_angles_mut(&edit_side) = angles;
        match edit_side {
            HandRefHandSide::Right => self.handref_host.right_placement = None,
            HandRefHandSide::Left => self.handref_host.left_placement = None,
        }
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_dof_sliders_to_state(&mut self.handref_state, &locale);
        self.render_handref_studio_now();
        Ok(())
    }

    pub fn handref_set_hand_dof(&mut self, index: i64, value_deg: f64) -> Result<(), String> {
        if !(0..HAND_ANGLE_COUNT as i64).contains(&index) {
            return Err(format!("关节自由度索引越界: {index}"));
        }
        let idx = index as usize;
        let rad = (value_deg as f32)
            .to_radians()
            .clamp(ANGLE_LOWER[idx], ANGLE_UPPER[idx]);
        let edit_side = self.handref_state.edit_side.clone();
        self.handref_host.active_edit_angles_mut(&edit_side)[idx] = rad;
        self.handref_state.active_hand_preset_id = "custom".to_string();
        if let Some(slider) = self
            .handref_state
            .hand_dof_sliders
            .iter_mut()
            .find(|s| s.index == index)
        {
            slider.value_deg = round_2dp(rad.to_degrees() as f64);
        } else {
            let locale = self.effective_locale_tag().to_string();
            self.handref_host
                .sync_dof_sliders_to_state(&mut self.handref_state, &locale);
        }
        self.render_handref_studio_now();
        Ok(())
    }

    pub fn handref_reset_hand_pose(&mut self) {
        let relaxed = preset_angles("relaxed").unwrap_or_else(rest_angles);
        let edit_side = self.handref_state.edit_side.clone();
        *self.handref_host.active_edit_angles_mut(&edit_side) = relaxed;
        self.handref_host.right_placement = None;
        self.handref_host.left_placement = None;
        self.handref_state.active_hand_preset_id = "relaxed".to_string();
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_dof_sliders_to_state(&mut self.handref_state, &locale);
        self.render_handref_studio_now();
    }

    pub fn handref_mirror_hand_pose(&mut self) {
        let src = *self
            .handref_host
            .active_edit_angles(&self.handref_state.edit_side);
        match self.handref_state.edit_side {
            HandRefHandSide::Right => self.handref_host.left_angles = src,
            HandRefHandSide::Left => self.handref_host.right_angles = src,
        }
        self.render_handref_studio_now();
    }

    // -------------------------------------------------------------------------
    // M2 / A2 照片识手与外置模型管理
    // -------------------------------------------------------------------------

    pub fn handref_refresh_models(&mut self) {
        let status = self.handref_host.scan_models_status();
        self.handref_state.models_dir = status.models_dir;
        self.handref_state.has_task_model = status.has_task_model;
        self.handref_state.has_pose_prior = status.has_pose_prior;
        self.handref_state.has_order_model = status.has_order_model;
    }

    pub fn handref_open_models_dir(&mut self) -> Result<(), String> {
        self.handref_host.open_models_dir()
    }

    pub fn handref_import_model_file(&mut self, path: &str) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("模型文件路径不能为空".to_string());
        }
        let bytes = file_io::read_bytes(trimmed).map_err(|e| e.message)?;
        let kind = self.handref_host.import_external_model_bytes(&bytes)?;
        self.handref_refresh_models();
        self.handref_state.photo_status = match kind {
            ImportedModelKind::HandLandmarkerTask => {
                "已导入 hand_landmarker.task（照片识手已就绪）".to_string()
            }
            ImportedModelKind::PosePriorJson => "已导入外置姿态先验 posePrior.json".to_string(),
            ImportedModelKind::OrderModelJson => "已导入外置遮挡排序 orderModel.json".to_string(),
        };
        Ok(())
    }

    pub fn handref_download_task_model(&mut self) -> Result<(), String> {
        #[cfg(target_family = "wasm")]
        {
            Err("Web 端暂不支持自动下载本地模型文件".to_string())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            if self.handref_state.downloading_model {
                return Ok(());
            }
            self.handref_state.downloading_model = true;
            self.handref_state.download_progress = 0.0;
            self.handref_state.photo_status =
                "正在下载开源 MediaPipe hand_landmarker.task...".to_string();
            let models_dir = self.handref_host.models_dir().to_path_buf();
            let progress_atomic = Arc::clone(&self.handref_dl_progress);
            progress_atomic.store(0, Ordering::Release);
            let (tx, rx) = mpsc::channel();
            self.handref_dl_rx = Some(rx);

            std::thread::Builder::new()
                .name("misarin-handref-dl".into())
                .spawn(move || {
                    let res =
                        crate::handref_host::download_task_model_to_dir(&models_dir, |prog| {
                            let scaled = (prog.clamp(0.0, 1.0) * 10000.0).round() as u32;
                            progress_atomic.store(scaled, Ordering::Release);
                            crate::native_bridge::wake_ui();
                        });
                    let _ = tx.send(res);
                    crate::native_bridge::wake_ui();
                })
                .map_err(|e| format!("启动下载线程失败: {e}"))?;
            Ok(())
        }
    }

    pub fn handref_fit_photo_path(&mut self, path: &str) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("照片路径不能为空".to_string());
        }
        let bytes = file_io::read_bytes(trimmed).map_err(|e| e.message)?;
        let decoded = decode_bitmap_or_svg(&bytes, Some(1024)).map_err(|e| e.to_string())?;
        self.spawn_handref_photo_fit(decoded.rgba, decoded.width, decoded.height)
    }

    pub fn handref_fit_photo_clipboard(&mut self) -> Result<(), String> {
        if let Ok(Some(bytes)) = bern::platform::read_clipboard_image() {
            if let Ok(decoded) = decode_bitmap_or_svg(&bytes, Some(1024)) {
                return self.spawn_handref_photo_fit(decoded.rgba, decoded.width, decoded.height);
            }
        }
        if let Some(clip) = self.clipboard.clone() {
            let mut rgba = Vec::with_capacity(clip.pixels.len() * 4);
            for &px in &clip.pixels {
                rgba.push(((px >> 16) & 0xff) as u8);
                rgba.push(((px >> 8) & 0xff) as u8);
                rgba.push((px & 0xff) as u8);
                rgba.push(((px >> 24) & 0xff) as u8);
            }
            return self.spawn_handref_photo_fit(rgba, clip.width, clip.height);
        }
        Err("剪贴板中未检测到图片，请先复制一张手部照片".to_string())
    }

    fn spawn_handref_photo_fit(
        &mut self,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        #[cfg(target_family = "wasm")]
        {
            let _ = (rgba, width, height);
            Err("Web 端暂不支持本地照片识手推理".to_string())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.ensure_handref_assets();
            let engine = self.handref_host.load_or_get_photo_engine()?;
            let rig = self.handref_host.build_fitter_rig();
            self.handref_state.photo_fitting = true;
            self.handref_state.photo_status = "正在识别手部 21 关键点并拟合 3D 骨骼...".to_string();
            let (tx, rx) = mpsc::channel();
            self.handref_photo_rx = Some(rx);
            std::thread::Builder::new()
                .name("misarin-handref-photo".into())
                .spawn(move || {
                    let res = engine.detect_and_fit_rgba(&rgba, width, height, &rig);
                    let _ = tx.send(res);
                    crate::native_bridge::wake_ui();
                })
                .map_err(|e| format!("启动识手线程失败: {e}"))?;
            Ok(())
        }
    }

    // -------------------------------------------------------------------------
    // M3 服装与人台控制、后台布料沉降与布形存档
    // -------------------------------------------------------------------------

    pub(crate) fn arm_handref_cloth_settle(&mut self, ticks: u32) {
        self.handref_cloth_settle_ticks = self.handref_cloth_settle_ticks.max(ticks);
        self.publish_handref_webgpu_cloth_packet();
        if self.handref_state.cloth_sim_running
            && self.handref_state.subject != HandRefSubject::Hands
        {
            self.handref_worker.arm_cloth_tick();
        }
    }

    fn publish_handref_webgpu_cloth_packet(&self) {
        if self.handref_state.subject != HandRefSubject::Hands {
            let blob = self.handref_host.garment().export_webgpu_blob();
            crate::native_bridge::publish_viewport3d_cloth_packet(HANDREF_STUDIO_VIEWPORT_ID, blob);
        }
    }

    pub fn handref_set_upper_figure(&mut self, figure: HandRefUpperFigure) {
        self.handref_host
            .garment_mut()
            .set_upper_figure(to_creative_upper_figure(&figure));
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.auto_frame_handref_garment_studio();
        self.arm_handref_cloth_settle(16);
        self.render_handref_studio_now();
    }

    pub fn handref_set_garment_kind(&mut self, kind: HandRefGarmentKind) {
        let creative = to_creative_garment_kind(&kind);
        self.handref_state.subject = if creative.is_upper() {
            self.handref_state.upper_kind = kind;
            HandRefSubject::Upper
        } else {
            self.handref_state.lower_kind = kind;
            HandRefSubject::Lower
        };
        self.handref_host.garment_mut().set_garment_kind(creative);
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.auto_frame_handref_garment_studio();
        self.arm_handref_cloth_settle(16);
        self.render_handref_studio_now();
    }

    pub fn handref_set_shirt_options(&mut self, fit: HandRefShirtFit, sleeve: HandRefShirtSleeve) {
        self.handref_host.garment_mut().set_shirt_options(
            to_creative_shirt_fit(&fit),
            to_creative_shirt_sleeve(&sleeve),
        );
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.auto_frame_handref_garment_studio();
        self.arm_handref_cloth_settle(16);
        self.render_handref_studio_now();
    }

    pub fn handref_toggle_shirt_button(&mut self, index: i64) -> Result<(), String> {
        if !(0..SHIRT_BUTTON_COUNT as i64).contains(&index) {
            return Err(format!("纽扣序号越界: {index}"));
        }
        self.handref_host
            .garment_mut()
            .toggle_button(index as usize);
        self.handref_host.garment_mut().step_frames(4, 1.0 / 60.0);
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.arm_handref_cloth_settle(16);
        self.render_handref_studio_now();
        Ok(())
    }

    pub fn handref_set_shirt_unbuttoned_mask(&mut self, mask: i64) {
        let clamped = (mask & ((1i64 << SHIRT_BUTTON_COUNT) - 1)) as u8;
        self.handref_host.garment_mut().set_unbuttoned_mask(clamped);
        self.handref_host.garment_mut().step_frames(4, 1.0 / 60.0);
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.arm_handref_cloth_settle(16);
        self.render_handref_studio_now();
    }

    pub fn handref_set_pleated_length(&mut self, length_cm: f64) {
        let cm = clamp_pleated_length_cm(length_cm);
        self.handref_state.pleated_length_cm =
            (cm as f64).clamp(PLEATED_LENGTH_MIN_CM as f64, PLEATED_LENGTH_MAX_CM as f64);
        self.handref_host.garment_mut().set_pleated_length_cm(cm);
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.auto_frame_handref_garment_studio();
        self.arm_handref_cloth_settle(16);
        self.render_handref_studio_now();
    }

    pub fn handref_set_fabric_tuning(&mut self, stiffness: f64, sharpness: f64) {
        self.handref_host
            .garment_mut()
            .set_tuning(build_fabric_tuning(stiffness, sharpness));
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.arm_handref_cloth_settle(18);
        self.render_handref_studio_now();
    }

    pub fn handref_set_fabric_stiffness_log2(&mut self, log2_val: f64) {
        let clamped_log2 = log2_val.clamp(-2.0, 2.0);
        let stiffness = 2.0_f64.powf(clamped_log2);
        let sharpness = self.handref_state.fabric_sharpness;
        self.handref_set_fabric_tuning(stiffness, sharpness);
    }

    pub fn handref_set_wind(&mut self, speed: f64, azimuth_deg: f64, held: bool) {
        self.handref_host
            .garment_mut()
            .set_wind(build_wind_config(speed, azimuth_deg, held));
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        if !held && speed > 1e-4 {
            self.arm_handref_cloth_settle(30);
        }
        self.render_handref_studio_now();
    }

    pub fn handref_apply_torso_preset(&mut self, preset_id: &str) -> Result<(), String> {
        if !self.handref_host.garment_mut().set_preset(preset_id) {
            return Err(format!("未知人台预设: {preset_id}"));
        }
        // 同步走完路由核心段并略作垂顺，确保切姿势首帧立显清晰造型与自然褶皱，后台继续细微沉降
        self.handref_host.garment_mut().settle_pose_transition(72);
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.auto_frame_handref_garment_studio();
        self.arm_handref_cloth_settle(24);
        self.render_handref_studio_now();
        Ok(())
    }

    pub fn handref_select_torso_joint(&mut self, joint_index: i64) {
        let next =
            if (0..misa_rin_creative::handref::TORSO_JOINT_COUNT as i64).contains(&joint_index) {
                Some(joint_index as usize)
            } else {
                None
            };
        self.handref_host.garment_mut().selected_joint = next;
        self.handref_state.selected_torso_joint = next.map(|j| j as i64).unwrap_or(-1);
        self.render_handref_studio_now();
    }

    pub fn handref_set_torso_dof(&mut self, index: i64, value_deg: f64) -> Result<(), String> {
        use misa_rin_creative::handref::garment::torso::TORSO_DOFS;
        if !(0..TORSO_DOFS.len() as i64).contains(&index) {
            return Err(format!("人台自由度索引越界: {index}"));
        }
        let i = index as usize;
        let dof = TORSO_DOFS[i];
        let rad = (value_deg as f32)
            .to_radians()
            .clamp(dof.min_rad(), dof.max_rad());
        let mut angles = self.handref_host.garment().target_angles;
        angles[i] = rad;
        let joint = dof.joint;
        self.handref_host.garment_mut().selected_joint = Some(joint);
        self.handref_host.garment_mut().set_angles(angles);
        self.handref_host.garment_mut().step_frames(3, 1.0 / 60.0);
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.arm_handref_cloth_settle(20);
        self.render_handref_studio_now();
        Ok(())
    }

    pub fn handref_redrape_cloth(&mut self) {
        let cfg = self.handref_host.garment().config;
        self.handref_host.garment_mut().rebuild_garment(cfg);
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.auto_frame_handref_garment_studio();
        self.arm_handref_cloth_settle(16);
        self.render_handref_studio_now();
    }

    pub fn handref_set_cloth_sim_running(&mut self, running: bool) {
        self.handref_state.cloth_sim_running = running;
        if running {
            self.arm_handref_cloth_settle(24);
        }
    }

    pub fn handref_step_cloth(&mut self, frames: i64) {
        let n = frames.clamp(1, 60) as usize;
        self.handref_host.garment_mut().step_frames(n, 1.0 / 60.0);
        self.publish_handref_webgpu_cloth_packet();
        self.render_handref_studio_now();
    }

    pub fn handref_save_cloth_archive(&mut self, name: &str) -> Result<(), String> {
        let effective_name = if name.trim().is_empty() {
            self.handref_state.suggested_archive_name.clone()
        } else {
            name.to_string()
        };
        let saved = self.handref_host.save_cloth_archive(&effective_name)?;
        let kind = self.handref_host.garment().config.kind;
        let locale = self.effective_locale_tag().to_string();
        let names = self.handref_host.list_cloth_archives(kind);
        self.handref_state.suggested_archive_name =
            crate::handref_host::suggest_next_archive_name(kind, &names, &locale);
        self.handref_state.cloth_archives = names
            .iter()
            .map(|n| misa_rin_protocol::misarin::HandRefPresetItem {
                id: n.clone(),
                label: n.clone(),
            })
            .collect();
        self.handref_state.cloth_archive_names = names;
        self.handref_state.cloth_archive_status = format!("已保存布形存档「{saved}」");
        Ok(())
    }

    pub fn handref_load_cloth_archive(&mut self, name: &str) -> Result<(), String> {
        let loaded = self.handref_host.load_cloth_archive(name)?;
        let locale = self.effective_locale_tag().to_string();
        self.handref_host
            .sync_garment_to_state(&mut self.handref_state, &locale);
        self.auto_frame_handref_garment_studio();
        self.handref_state.cloth_archive_status = format!("已加载布形存档「{loaded}」");
        self.render_handref_studio_now();
        Ok(())
    }

    pub fn handref_delete_cloth_archive(&mut self, name: &str) -> Result<(), String> {
        let deleted = self.handref_host.delete_cloth_archive(name)?;
        let kind = self.handref_host.garment().config.kind;
        let locale = self.effective_locale_tag().to_string();
        let names = self.handref_host.list_cloth_archives(kind);
        self.handref_state.suggested_archive_name =
            crate::handref_host::suggest_next_archive_name(kind, &names, &locale);
        self.handref_state.cloth_archives = names
            .iter()
            .map(|n| misa_rin_protocol::misarin::HandRefPresetItem {
                id: n.clone(),
                label: n.clone(),
            })
            .collect();
        self.handref_state.cloth_archive_names = names;
        self.handref_state.cloth_archive_status = format!("已删除布形存档「{deleted}」");
        Ok(())
    }

    // -------------------------------------------------------------------------
    // 着色、打光、烘焙（A1 默认透明底）、添加参考图与导出 PNG
    // -------------------------------------------------------------------------

    pub fn handref_set_shading_mode(&mut self, mode: HandRefShadingMode) {
        self.handref_state.shading_mode = mode;
        self.render_handref_studio_now();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handref_set_shading_params(
        &mut self,
        skin_tone_index: i64,
        bg_index: i64,
        notan_threshold: f64,
        toon_steps: i64,
        line_width: f64,
        line_threshold_deg: f64,
        line_shade: bool,
    ) {
        self.handref_state.skin_tone_index = skin_tone_index.clamp(0, 3);
        self.handref_state.bg_index = bg_index.clamp(0, 3);
        self.handref_state.notan_threshold = round_2dp(notan_threshold.clamp(0.05, 0.95));
        self.handref_state.toon_steps = toon_steps.clamp(2, 4);
        self.handref_state.line_width = round_2dp(line_width.clamp(0.5, 4.0));
        self.handref_state.line_threshold_deg = round_2dp(line_threshold_deg.clamp(2.0, 45.0));
        self.handref_state.line_shade = line_shade;
        self.render_handref_studio_now();
    }

    pub fn handref_apply_light_preset(&mut self, preset_id: &str) -> Result<(), String> {
        if !apply_light_preset_to_state(&mut self.handref_state, preset_id) {
            return Err(format!("未知灯光预设: {preset_id}"));
        }
        self.render_handref_studio_now();
        Ok(())
    }

    pub fn handref_set_light_params(
        &mut self,
        azimuth_deg: f64,
        elevation_deg: f64,
        intensity: f64,
        ambient: f64,
        rim: f64,
    ) {
        self.handref_state.light_preset_id = "custom".to_string();
        self.handref_state.light_azimuth_deg = round_2dp(azimuth_deg.clamp(-180.0, 180.0));
        self.handref_state.light_elevation_deg = round_2dp(elevation_deg.clamp(-85.0, 85.0));
        self.handref_state.light_intensity = round_2dp(intensity.clamp(0.2, 6.0));
        self.handref_state.light_ambient = round_2dp(ambient.clamp(0.0, 2.0));
        self.handref_state.light_rim = round_2dp(rim.clamp(0.0, 2.5));
        self.render_handref_studio_now();
    }

    pub fn handref_set_bake_options(
        &mut self,
        resolution: HandRefBakeResolution,
        include_bg: bool,
    ) {
        self.handref_state.bake_resolution = resolution;
        self.handref_state.bake_include_bg = include_bg;
    }

    fn insert_handref_baked_rgba_layer(&mut self, rgba: &[u8], bw: u32, bh: u32, detail: &str) {
        let limit = self.prefs.history_limit;
        let locale = self.effective_locale_tag();
        let layer_name = crate::i18n::handref_layer_name(locale, detail);
        {
            let doc = self.active_doc_mut();
            doc.push_undo(limit as usize);
            let layer =
                make_layer_from_rgba(layer_name.clone(), rgba, bw, bh, doc.width, doc.height);
            let new_id = layer.id.clone();
            doc.layers.push(layer);
            doc.selected_layer_id = new_id;
            doc.mark_changed(true);
        }
        self.schedule_thumbnail_refresh();
        crate::native_bridge::bump_pixel_revision();
        crate::native_bridge::bump_revision();
        let notice = crate::i18n::notice_baked_to_layer(locale, &layer_name);
        self.handref_state.busy_status = notice.clone();
        self.status_notice = notice;
    }

    pub fn handref_bake_to_canvas(&mut self) -> Result<(), String> {
        self.ensure_handref_assets();
        let (bw, bh) = bake_resolution_px(&self.handref_state.bake_resolution);
        let scene =
            self.handref_host
                .build_studio_render_scene(&self.handref_state, bw, bh, true)?;
        let rgba = scene.render_rgba(bw, bh);
        let locale = self.effective_locale_tag();
        let detail = format!(
            "{} · {}",
            crate::i18n::handref_card_title(&self.handref_state.subject, locale),
            crate::i18n::handref_shading_label(&self.handref_state.shading_mode, locale)
        );
        self.insert_handref_baked_rgba_layer(&rgba, bw, bh, &detail);
        Ok(())
    }

    pub fn handref_add_as_reference(&mut self) -> Result<(), String> {
        self.ensure_handref_assets();
        let (bw, bh) = bake_resolution_px(&self.handref_state.bake_resolution);
        let scene =
            self.handref_host
                .build_studio_render_scene(&self.handref_state, bw, bh, false)?;
        let rgba = scene.render_rgba(bw, bh);
        let locale = self.effective_locale_tag();
        let title =
            crate::i18n::handref_card_title(&self.handref_state.subject, locale).to_string();
        let card = create_reference_card(title, bw, bh, rgba, self.reference_cards.len(), None);
        self.active_reference_id = card.id.clone();
        self.reference_cards.push(card);
        self.panels.reference_panel_open = true;
        self.panels.reference_open_revision = self.panels.reference_open_revision.saturating_add(1);
        crate::native_bridge::bump_ref_revision();
        self.handref_state.busy_status = "已添加到参考图面板".to_string();
        self.status_notice = "已将 HandRef 视图添加为参考图".to_string();
        Ok(())
    }

    pub fn handref_export_png(&mut self, path: &str) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("导出路径不能为空".to_string());
        }
        self.ensure_handref_assets();
        let (bw, bh) = bake_resolution_px(&self.handref_state.bake_resolution);
        let scene =
            self.handref_host
                .build_studio_render_scene(&self.handref_state, bw, bh, true)?;
        let rgba = scene.render_rgba(bw, bh);
        let png = encode_png_rgba(&rgba, bw, bh).map_err(|e| e.to_string())?;
        file_io::write_bytes(trimmed, &png).map_err(|e| e.message)?;
        self.handref_state.busy_status = format!("已导出 PNG ({bw}×{bh})");
        Ok(())
    }

    // -------------------------------------------------------------------------
    // 视口渲染调度与后台任务轮询
    // -------------------------------------------------------------------------

    pub fn render_handref_studio_now(&mut self) {
        self.ensure_handref_assets();
        let w = self.handref_studio_viewport_w.clamp(128, 1200);
        let h = self.handref_studio_viewport_h.clamp(128, 1200);
        let scene =
            match self
                .handref_host
                .build_studio_render_scene(&self.handref_state, w, h, false)
            {
                Ok(s) => s,
                Err(err) => {
                    self.handref_state.error_message = err;
                    return;
                }
            };
        self.handref_state.error_message.clear();
        self.handref_studio_gen = self.handref_studio_gen.wrapping_add(1);

        #[cfg(target_family = "wasm")]
        {
            let rgba = scene.render_rgba(w, h);
            self.handref_state.studio_viewport_url =
                mem_images::put_rgba("vp3d/handref_studio", &rgba, w, h);
            let rev = crate::native_bridge::publish_viewport3d_rgba(
                HANDREF_STUDIO_VIEWPORT_ID,
                w,
                h,
                rgba,
            );
            self.handref_state.studio_viewport_revision = rev as i64;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.handref_worker.enqueue_studio(HandRefRenderJob {
                viewport_id: HANDREF_STUDIO_VIEWPORT_ID.to_string(),
                card_id: None,
                scene,
                width: w,
                height: h,
                generation: self.handref_studio_gen,
            });
        }
    }

    pub fn render_handref_card_now(&mut self, card_id: &str) {
        let Some(scene) = self.handref_scenes.get(card_id).cloned() else {
            return;
        };
        let w = scene.viewport_width.clamp(128, 960);
        let h = scene.viewport_height.clamp(128, 960);
        let render_scene = scene.build_render_scene(false, false);
        let vp_id = format!("{HANDREF_CARD_VIEWPORT_PREFIX}{card_id}");
        let _card_gen = {
            let entry = self
                .handref_card_gens
                .entry(card_id.to_string())
                .or_insert(0);
            *entry = entry.wrapping_add(1);
            *entry
        };

        #[cfg(target_family = "wasm")]
        {
            let rgba = render_scene.render_rgba(w, h);
            let slot = format!("vp3d/{vp_id}");
            let fallback = mem_images::put_rgba(&slot, &rgba, w, h);
            let rev = crate::native_bridge::publish_viewport3d_rgba(&vp_id, w, h, rgba);
            if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
                card.viewport_revision = rev as i64;
                card.viewport_url = fallback;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.handref_worker.enqueue_card(
                card_id.to_string(),
                HandRefRenderJob {
                    viewport_id: vp_id,
                    card_id: Some(card_id.to_string()),
                    scene: render_scene,
                    width: w,
                    height: h,
                    generation: _card_gen,
                },
            );
        }
    }

    /// 供 `native_bridge::dispatch_viewport3d_pointer` 调用：处理人偶 IK/FK Gizmo 与 HandRef 拽布/关节弧线拾取。
    pub fn host3d_viewport_pointer(
        &mut self,
        viewport_id: &str,
        phase: u32,
        u: f64,
        v: f64,
        button: u32,
        modifiers: u32,
    ) -> bool {
        let vp = viewport_id.trim();
        if vp == crate::anime_pose_host::ANIME_POSE_STUDIO_VIEWPORT_ID {
            return self.host3d_anime_pose_viewport_pointer(phase, u, v, button, modifiers);
        }
        if vp != HANDREF_STUDIO_VIEWPORT_ID {
            return false;
        }
        let w = self.handref_studio_viewport_w.clamp(128, 1200);
        let h = self.handref_studio_viewport_h.clamp(128, 1200);
        let consumed = self.handref_host.handle_studio_pointer(
            &self.handref_state,
            w,
            h,
            phase,
            u,
            v,
            button,
            modifiers,
        );
        if consumed {
            if phase == 1 || phase == 2 {
                self.arm_handref_cloth_settle(14);
            }
            self.render_handref_studio_now();
        }
        consumed
    }

    /// 接收 Web 端 `viewport_3d.web.js` WebGPU 布料计算回传的顶点位置并刷新工作台视口。
    pub fn host3d_viewport_submit_cloth_positions(
        &mut self,
        viewport_id: &str,
        positions_xyz: &[f32],
    ) -> bool {
        if viewport_id.trim() != HANDREF_STUDIO_VIEWPORT_ID || positions_xyz.len() % 3 != 0 {
            return false;
        }
        let positions: Vec<[f32; 3]> = positions_xyz
            .chunks_exact(3)
            .map(|c| [c[0], c[1], c[2]])
            .collect();
        if self
            .handref_host
            .garment_mut()
            .apply_external_positions(&positions)
        {
            self.render_handref_studio_now();
            true
        } else {
            false
        }
    }

    /// 在 `MisaRinEngine::wake()` 中调用：轮询模型下载进度、后台照片识手结果与布料后台沉降。
    pub fn poll_handref_background_tasks(&mut self) -> bool {
        let mut changed = false;

        #[cfg(not(target_family = "wasm"))]
        {
            // 1. 轮询开源模型下载进度与结果
            if self.handref_state.downloading_model {
                let prog = (self.handref_dl_progress.load(Ordering::Acquire) as f64 / 10000.0)
                    .clamp(0.0, 1.0);
                if (prog - self.handref_state.download_progress).abs() >= 0.01 {
                    self.handref_state.download_progress = round_2dp(prog);
                    changed = true;
                }
            }
            let dl_done = self
                .handref_dl_rx
                .as_ref()
                .and_then(|rx| rx.try_recv().ok());
            if let Some(res) = dl_done {
                self.handref_dl_rx = None;
                self.handref_state.downloading_model = false;
                match res {
                    Ok(_) => {
                        self.handref_state.download_progress = 1.0;
                        self.handref_refresh_models();
                        self.handref_state.photo_status =
                            "hand_landmarker.task 下载完成，可直接从照片或剪贴板识手".to_string();
                    }
                    Err(err) => {
                        self.handref_state.photo_status = err;
                    }
                }
                changed = true;
            }

            // 2. 轮询后台照片识手结果
            let photo_done = self
                .handref_photo_rx
                .as_ref()
                .and_then(|rx| rx.try_recv().ok());
            if let Some(res) = photo_done {
                self.handref_photo_rx = None;
                self.handref_state.photo_fitting = false;
                let locale = self.effective_locale_tag().to_string();
                match res {
                    Ok(fit) => {
                        match self.handref_host.apply_photo_pose_result(
                            &fit,
                            &mut self.handref_state,
                            &locale,
                        ) {
                            Ok(msg) => {
                                self.handref_state.photo_status = msg;
                                self.render_handref_studio_now();
                            }
                            Err(err) => {
                                self.handref_state.photo_status = err;
                            }
                        }
                    }
                    Err(err) => {
                        self.handref_state.photo_status = format!("照片识手失败: {err}");
                    }
                }
                changed = true;
            }
        }

        // 3. 布料平滑后台沉降步进（非阻塞，沉降至静止后自动休眠）
        if self.active_dialog == DialogKind::HandRefStudio
            && self.handref_state.subject != HandRefSubject::Hands
            && self.handref_state.cloth_sim_running
        {
            let wind_active = self.handref_state.subject == HandRefSubject::Lower
                && !self.handref_host.garment().wind.held
                && self.handref_host.garment().wind.speed > 1e-4;
            let should_step = (self.handref_cloth_settle_ticks > 0 || wind_active)
                && !self.handref_host.garment().is_asleep();
            if should_step {
                self.handref_host.garment_mut().step_frames(2, 1.0 / 60.0);
                if self.handref_cloth_settle_ticks > 0 {
                    self.handref_cloth_settle_ticks =
                        self.handref_cloth_settle_ticks.saturating_sub(1);
                }
                self.render_handref_studio_now();
                if (self.handref_cloth_settle_ticks > 0 || wind_active)
                    && !self.handref_host.garment().is_asleep()
                {
                    self.handref_worker.arm_cloth_tick();
                }
                changed = true;
            }
        }

        changed
    }

    // -------------------------------------------------------------------------
    // 浮窗视口手势 helpers（供 core_state.rs host3d_viewport_* 调用）
    // -------------------------------------------------------------------------

    pub(crate) fn handref_card_orbit(
        &mut self,
        card_id: &str,
        dyaw_deg: f64,
        dpitch_deg: f64,
    ) -> bool {
        let Some(scene) = self.handref_scenes.get_mut(card_id) else {
            return false;
        };
        let dyaw = (dyaw_deg as f32).to_radians();
        let dpitch = (dpitch_deg as f32).to_radians();
        scene.camera = match scene.subject {
            HandRefSubject::Hands => trackball_orbit_camera(&scene.camera, dyaw, dpitch),
            HandRefSubject::Upper | HandRefSubject::Lower => {
                orbit_camera(&scene.camera, dyaw, dpitch)
            }
        };
        let cid = card_id.to_string();
        self.render_handref_card_now(&cid);
        true
    }

    pub(crate) fn handref_card_zoom(&mut self, card_id: &str, factor: f64) -> bool {
        let Some(scene) = self.handref_scenes.get_mut(card_id) else {
            return false;
        };
        let next_zoom = (scene.zoom * factor).clamp(0.4, 4.0);
        let ratio = next_zoom / scene.zoom.max(1e-4);
        scene.zoom = next_zoom;
        scene.camera = zoom_camera(&scene.camera, (1.0 / ratio) as f32);
        if let Some(card) = self.floating_cards.iter_mut().find(|c| c.id == card_id) {
            card.zoom = next_zoom;
        }
        let cid = card_id.to_string();
        self.render_handref_card_now(&cid);
        true
    }

    pub(crate) fn handref_card_set_zoom(&mut self, card_id: &str, zoom: f64) -> bool {
        let Some(scene) = self.handref_scenes.get_mut(card_id) else {
            return false;
        };
        let next_zoom = zoom.clamp(0.4, 4.0);
        let ratio = next_zoom / scene.zoom.max(1e-4);
        scene.zoom = next_zoom;
        scene.camera = zoom_camera(&scene.camera, (1.0 / ratio) as f32);
        let cid = card_id.to_string();
        self.render_handref_card_now(&cid);
        true
    }

    pub(crate) fn handref_card_resize(&mut self, card_id: &str, width: u32, height: u32) -> bool {
        let Some(scene) = self.handref_scenes.get_mut(card_id) else {
            return false;
        };
        if scene.viewport_width == width && scene.viewport_height == height {
            return false;
        }
        scene.viewport_width = width;
        scene.viewport_height = height;
        let cid = card_id.to_string();
        self.render_handref_card_now(&cid);
        true
    }
}
