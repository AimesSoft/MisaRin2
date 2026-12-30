//! 输入线程只维护最新目标和上个完成帧。求解器只在一处拥有，永远没有等待执行的帧队列。
use super::*;
use misa_rin_creative::handref::garment::{
    BodyHalf, BodyShape, ClothArchiveError, ClothDrag, Dressing, Figure, SeatSpec, TorsoAngles,
    TorsoFrames, TorsoGizmoHit, build_torso_gizmo_overlay, drag_joint_or_arc, figure_for,
    hit_test_joint, preset_seat, torso_angles_by_preset, update_cloth_drag_goal,
};
#[cfg(target_family = "wasm")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_family = "wasm"))]
use std::sync::mpsc;

const DT: f32 = 1.0 / 60.0;

struct Frame {
    meshes: Arc<[RenderMesh]>,
    pick: tailor::ClothPickSnapshot,
    body: BodyShape,
    config: GarmentBuildConfig,
    backend: &'static str,
}

impl Frame {
    fn capture(session: &GarmentSession) -> Self {
        Self {
            meshes: session.build_render_meshes().into(),
            pick: session.rig().pick_snapshot(),
            body: session.body_shape().clone(),
            config: session.config,
            backend: session.active_backend_name(),
        }
    }
}

#[derive(Default)]
struct Edits {
    rebuild: bool,
    dirty: bool,
    pose: bool,
    pull: Option<ClothDrag>,
    release: bool,
    // 连续输入覆盖未执行的目标，显式单步命令则按次数累计。
    step: bool,
    automatic: bool,
    explicit: usize,
}

struct Simulation {
    session: GarmentSession,
    dressing: Option<Dressing>,
    transition: usize,
    extra: usize,
    explicit: usize,
}

impl Simulation {
    fn start(target: &Target, edits: &mut Edits) -> Box<Self> {
        // The first request already carries the latest fit, length and kind.
        // Do not sew a default shirt first when opening a lower-body reference.
        edits.rebuild = false;
        let (session, dressing) = GarmentSession::begin_studio(target.config);
        Box::new(Self {
            session,
            dressing: Some(dressing),
            transition: 0,
            extra: 0,
            explicit: 0,
        })
    }

    fn busy(&self) -> bool {
        self.dressing.is_some() || self.transition > 0 || self.extra > 0 || self.explicit > 0
    }

    fn advance(&mut self, target: &Target, edits: Edits, _interactive: bool) -> bool {
        let s = &mut self.session;
        if edits.rebuild {
            self.dressing = Some(s.begin_rebuild(target.config));
            self.transition = 0;
            self.extra = 0;
            self.explicit = 0;
        }
        self.explicit = self.explicit.saturating_add(edits.explicit);
        let dressing = self.dressing.is_some();
        if let Some(progress) = &mut self.dressing {
            #[cfg(not(target_family = "wasm"))]
            let done = s.dress_frame(progress);
            #[cfg(target_family = "wasm")]
            let done = if _interactive {
                s.dress_interactive_web(progress, crate::native_bridge::wake_ui)
            } else {
                s.dress_frame(progress)
            };
            if !done {
                return false;
            }
            self.dressing = None;
        }
        if s.config.unbuttoned != target.config.unbuttoned {
            s.set_unbuttoned_mask(target.config.unbuttoned);
        }
        if s.config.tuning != target.config.tuning {
            s.set_tuning(target.config.tuning);
        }
        if s.wind != target.wind {
            s.set_wind(target.wind);
        }
        // A fresh session is already in its default standing pose. Replaying
        // that preset would add settling steps even with simulation paused.
        if edits.pose
            || (dressing
                && (target.seat.is_some()
                    || target.angles != tailor::standing_angles(s.figure())
                    || target.angles != s.target_angles
                    || target.preset_id != s.preset_id))
        {
            if let Some(id) = &target.preset_id {
                s.set_preset(id);
            } else {
                s.seat = target.seat;
                s.seat_preset_id = target.seat_id.clone();
                s.set_angles(target.angles);
            }
            self.transition = if dressing { 90 } else { 72 };
            self.extra = 0;
        }
        s.selected_joint = target.selected_joint;
        if let Some(grip) = edits.pull {
            s.cloth_drag = Some(grip);
        }
        // 姿态过渡在帧之间接受新目标。已合并的鼠标移动只求解一次，但松手不能丢掉最后一次拉动。
        if edits.step || self.transition > 0 || self.extra > 0 || self.explicit > 0 {
            #[cfg(not(target_family = "wasm"))]
            s.step_frame(DT);
            #[cfg(target_family = "wasm")]
            if _interactive {
                s.step_interactive_web(DT, crate::native_bridge::wake_ui);
            } else {
                s.step_frame(DT);
            }
            if self.transition > 0 {
                self.transition -= 1;
                if s.is_pose_settled() {
                    self.extra = self.transition.clamp(6, 12);
                    self.transition = 0;
                }
            } else if self.extra > 0 {
                self.extra -= 1;
                if s.is_asleep() {
                    self.extra = 0;
                }
            } else {
                self.explicit = self.explicit.saturating_sub(1);
            }
        }
        if edits.release {
            s.end_cloth_drag();
        }
        true
    }
}

#[derive(Clone)]
pub(super) struct Target {
    pub config: GarmentBuildConfig,
    pub wind: WindConfig,
    pub preset_id: Option<String>,
    pub angles: TorsoAngles,
    pub selected_joint: Option<usize>,
    seat: Option<SeatSpec>,
    seat_id: Option<String>,
}

impl Target {
    fn initial() -> Self {
        let config = GarmentBuildConfig::default();
        let figure = figure_for(BodyHalf::Upper, config.upper_figure);
        Self {
            config,
            wind: WindConfig::default(),
            preset_id: Some("stand".into()),
            angles: tailor::standing_angles(figure),
            selected_joint: None,
            seat: None,
            seat_id: None,
        }
    }

    fn from_session(s: &GarmentSession) -> Self {
        Self {
            config: s.config,
            wind: s.wind,
            preset_id: s.preset_id.clone(),
            angles: s.target_angles,
            selected_joint: s.selected_joint,
            seat: s.seat,
            seat_id: s.seat_preset_id.clone(),
        }
    }

    fn figure(&self) -> &'static Figure {
        let half = if self.config.kind.is_upper() {
            BodyHalf::Upper
        } else {
            BodyHalf::Lower
        };
        figure_for(half, self.config.upper_figure)
    }

    fn goal(&self) -> TorsoFrames {
        let fig = self.figure();
        let support = if let Some(seat) = self.seat {
            SupportMode::Fixed(seat)
        } else if fig.grounded {
            SupportMode::Stool
        } else {
            SupportMode::Disabled
        };
        torso_forward_kinematics(fig, &self.angles, support)
    }
}

#[cfg(not(target_family = "wasm"))]
struct Worker {
    tx: mpsc::Sender<(Option<Box<Simulation>>, Target, Edits)>,
    rx: mpsc::Receiver<(Box<Simulation>, Option<Frame>)>,
}

#[cfg(not(target_family = "wasm"))]
impl Worker {
    fn new() -> Self {
        let (tx, requests) = mpsc::channel::<(Option<Box<Simulation>>, Target, Edits)>();
        let (results, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("misarin-cloth".into())
            .spawn(move || {
                while let Ok((sim, target, mut edits)) = requests.recv() {
                    let mut sim = sim.unwrap_or_else(|| Simulation::start(&target, &mut edits));
                    let start = std::time::Instant::now();
                    let automatic = edits.automatic;
                    let frame = sim
                        .advance(&target, edits, true)
                        .then(|| Frame::capture(&sim.session));
                    // 自由沉降和风力按物理时间推进，避免快速设备上空转。输入与换装不等待定时器。
                    if automatic {
                        let remaining =
                            std::time::Duration::from_secs_f32(DT).saturating_sub(start.elapsed());
                        if !remaining.is_zero() {
                            std::thread::sleep(remaining);
                        }
                    }
                    // 先归还唯一的求解器，再通知引擎。导出同步点不依赖 UI 锁或消息循环。
                    if results.send((sim, frame)).is_err() {
                        break;
                    }
                    crate::native_bridge::wake_ui();
                }
            })
            .expect("启动衣料计算线程失败");
        Self { tx, rx }
    }
}

// 与提交到视口的颜色帧一起保存拾取数据。后台求解可能已领先于屏幕一帧。
#[derive(Clone)]
pub(crate) struct DisplayedGarment {
    frame: Arc<Frame>,
    camera: HandRefCamera,
    width: u32,
    height: u32,
}

pub(crate) struct InteractiveGarment {
    pub(super) target: Target,
    pub(super) cloth_drag: Option<ClothDrag>,
    pub(super) active_gizmo_drag: Option<(TorsoGizmoHit, TorsoAngles)>,
    edits: Edits,
    sim: Option<Box<Simulation>>,
    frame: Option<Arc<Frame>>,
    displayed: Option<DisplayedGarment>,
    #[cfg(not(target_family = "wasm"))]
    worker: Option<Worker>,
    #[cfg(target_family = "wasm")]
    scheduled: Option<Arc<AtomicBool>>,
}

impl InteractiveGarment {
    pub(super) fn new() -> Self {
        Self {
            target: Target::initial(),
            frame: None,
            displayed: None,
            sim: None,
            edits: Edits::default(),
            cloth_drag: None,
            active_gizmo_drag: None,
            #[cfg(not(target_family = "wasm"))]
            worker: None,
            #[cfg(target_family = "wasm")]
            scheduled: None,
        }
    }

    pub fn for_display(
        &self,
        camera: HandRefCamera,
        width: u32,
        height: u32,
    ) -> Option<DisplayedGarment> {
        Some(DisplayedGarment {
            frame: self.frame.clone()?,
            camera,
            width,
            height,
        })
    }
    pub fn set_displayed(&mut self, frame: Option<DisplayedGarment>) {
        self.displayed = frame;
    }
    pub fn active_backend_name(&self) -> &'static str {
        self.frame.as_ref().map_or("", |frame| frame.backend)
    }
    pub fn meshes(&self) -> Result<Arc<[RenderMesh]>, String> {
        self.frame
            .as_ref()
            .map(|frame| frame.meshes.clone())
            .ok_or_else(|| "服装尚未就绪".to_owned())
    }
    pub fn config(&self) -> GarmentBuildConfig {
        self.target.config
    }
    pub fn wind(&self) -> WindConfig {
        self.target.wind
    }
    pub fn angles(&self) -> TorsoAngles {
        self.target.angles
    }
    pub fn select_joint(&mut self, joint: Option<usize>) {
        self.target.selected_joint = joint;
    }
    pub fn is_asleep(&self) -> bool {
        self.sim
            .as_ref()
            .is_some_and(|sim| !sim.busy() && sim.session.is_asleep())
            && !self.edits.dirty
    }

    pub fn pending(&self) -> bool {
        #[cfg(target_family = "wasm")]
        if self
            .sim
            .as_ref()
            .is_some_and(|sim| sim.session.web_step_pending())
        {
            return true;
        }
        self.edits.dirty || self.sim.as_ref().is_none_or(|s| s.busy())
    }

    // 只在有显式修改、姿态尚未到位，或需要推进沉降时启动一次。
    pub fn launch(&mut self) {
        if !self.pending() {
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        if self.sim.is_some() || self.worker.is_none() {
            // A missing solver with an existing worker means it is in flight.
            self.worker
                .get_or_insert_with(Worker::new)
                .tx
                .send((
                    self.sim.take(),
                    self.target.clone(),
                    std::mem::take(&mut self.edits),
                ))
                .expect("衣料计算线程已退出");
        }
        #[cfg(target_family = "wasm")]
        if self.scheduled.is_none() {
            let timer = Arc::new(AtomicBool::new(false));
            if self.sim.is_none() {
                // Start the first fitting step when adapter discovery finishes.
                // A missing response must still allow the CPU solver to start.
                let ready = timer.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    GarmentSession::prepare_web_gpu().await;
                    ready.store(true, Ordering::Release);
                    crate::native_bridge::wake_ui();
                });
                schedule_web_tick(&timer, 5000);
            } else {
                schedule_web_tick(&timer, 16);
            }
            self.scheduled = Some(timer);
        }
    }

    // 引擎 wake 的消费端，只交换就绪快照。Web 单线程在定时器回调之间让出控制权。
    pub fn poll(&mut self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        {
            if self.sim.is_some() {
                return false;
            }
            let Some(worker) = &self.worker else {
                return false;
            };
            let Ok((sim, frame)) = worker.rx.try_recv() else {
                return false;
            };
            self.sim = Some(sim);
            if let Some(frame) = frame.filter(|_| !self.edits.rebuild) {
                self.frame = Some(Arc::new(frame));
                return true;
            }
            false
        }
        #[cfg(target_family = "wasm")]
        {
            let timed_out = self
                .scheduled
                .as_ref()
                .is_some_and(|t| t.load(Ordering::Acquire));
            if self.sim.is_none() && !timed_out {
                return false;
            }
            let sim = self
                .sim
                .get_or_insert_with(|| Simulation::start(&self.target, &mut self.edits));
            if sim.session.web_step_pending() {
                if !sim.session.poll_web_step(timed_out) {
                    return false;
                }
                self.scheduled = None;
                if self.edits.rebuild || sim.dressing.is_some() {
                    return false;
                }
                self.frame = Some(Arc::new(Frame::capture(&sim.session)));
                return true;
            }
            if !timed_out {
                return false;
            }
            self.scheduled = None;
            let ready = sim.advance(&self.target, std::mem::take(&mut self.edits), true);
            if sim.session.web_step_pending() {
                // mapAsync wakes us. Fall back on timeout if the device
                // vanishes without delivering a callback.
                let watchdog = Arc::new(AtomicBool::new(false));
                schedule_web_tick(&watchdog, 2000);
                self.scheduled = Some(watchdog);
                return false;
            }
            if ready {
                self.frame = Some(Arc::new(Frame::capture(&sim.session)));
                return true;
            }
            false
        }
    }

    /// 保存、烘焙和快照要求输入顺序一致，在这些显式操作才等待未完成的目标。
    pub fn finish(&mut self) {
        #[cfg(target_family = "wasm")]
        if self.sim.is_none() && self.scheduled.is_none() {
            // The first use may be a floating card without a studio launch.
            wasm_bindgen_futures::spawn_local(GarmentSession::prepare_web_gpu());
        }
        #[cfg(not(target_family = "wasm"))]
        if let (None, Some(worker)) = (&self.sim, &self.worker) {
            let (sim, frame) = worker.rx.recv().expect("衣料计算线程已退出");
            self.sim = Some(sim);
            if let Some(frame) = frame {
                self.frame = Some(Arc::new(frame));
            }
        }
        let sim = self
            .sim
            .get_or_insert_with(|| Simulation::start(&self.target, &mut self.edits));
        #[cfg(target_family = "wasm")]
        {
            self.scheduled = None;
            if sim.session.web_step_pending() {
                sim.session.poll_web_step(true);
                if sim.dressing.is_none() {
                    self.frame = Some(Arc::new(Frame::capture(&sim.session)));
                }
            }
        }
        if self.edits.dirty || sim.busy() {
            while self.edits.dirty || sim.busy() {
                sim.advance(&self.target, std::mem::take(&mut self.edits), false);
            }
            self.frame = Some(Arc::new(Frame::capture(&sim.session)));
        }
    }

    pub fn save_archive(&mut self) -> ClothArchiveRecord {
        self.finish();
        self.sim.as_ref().unwrap().session.save_archive()
    }
    pub fn load_archive(&mut self, record: &ClothArchiveRecord) -> Result<(), ClothArchiveError> {
        self.finish();
        let s = &mut self.sim.as_mut().unwrap().session;
        s.load_archive(record)?;
        self.target = Target::from_session(s);
        self.frame = Some(Arc::new(Frame::capture(s)));
        self.active_gizmo_drag = None;
        self.cloth_drag = None;
        Ok(())
    }

    pub fn rebuild_garment(&mut self, cfg: GarmentBuildConfig) {
        if cfg.kind.is_upper() != self.target.config.kind.is_upper() {
            self.set_preset(if cfg.kind.is_upper() {
                "stand"
            } else {
                "upright"
            });
            self.target.selected_joint = None;
        }
        self.target.config = cfg;
        self.active_gizmo_drag = None;
        self.cloth_drag = None;
        self.edits = Edits {
            rebuild: true,
            dirty: true,
            ..Default::default()
        };
    }

    pub fn set_garment_kind(&mut self, kind: CreativeGarmentKind) {
        let mut cfg = self.target.config;
        if cfg.kind == kind {
            return;
        }
        cfg.kind = kind;
        cfg.tuning = FabricTuning {
            stiffness: 1.0,
            sharpness: FabricParams::for_kind(kind).sharpness,
        };
        self.rebuild_garment(cfg);
    }

    pub fn set_upper_figure(&mut self, upper_figure: CreativeUpperFigure) {
        if self.target.config.upper_figure != upper_figure {
            self.rebuild_garment(GarmentBuildConfig {
                upper_figure,
                ..self.target.config
            });
        }
    }

    pub fn set_shirt_options(
        &mut self,
        shirt_fit: CreativeShirtFit,
        shirt_sleeve: CreativeShirtSleeve,
    ) {
        let cfg = GarmentBuildConfig {
            shirt_fit,
            shirt_sleeve,
            ..self.target.config
        };
        if cfg != self.target.config {
            self.rebuild_garment(cfg);
        }
    }

    pub fn set_pleated_length_cm(&mut self, pleated_length_cm: u32) {
        if self.target.config.pleated_length_cm != pleated_length_cm {
            self.rebuild_garment(GarmentBuildConfig {
                pleated_length_cm,
                ..self.target.config
            });
        }
    }

    pub fn set_unbuttoned_mask(&mut self, mask: u8) {
        self.target.config.unbuttoned = mask;
        self.edits.dirty = true;
    }
    pub fn toggle_button(&mut self, i: usize) {
        self.set_unbuttoned_mask(self.target.config.unbuttoned ^ (1 << i));
    }
    pub fn set_tuning(&mut self, tuning: FabricTuning) {
        self.target.config.tuning = tuning;
        self.edits.dirty = true;
    }
    pub fn set_wind(&mut self, wind: WindConfig) {
        self.target.wind = wind;
        self.edits.dirty = true;
    }
    pub fn set_preset(&mut self, id: &str) -> bool {
        let Some(angles) = torso_angles_by_preset(id) else {
            return false;
        };
        self.target.angles = angles;
        self.target.preset_id = Some(id.to_owned());
        self.target.seat = preset_seat(id);
        self.target.seat_id = self.target.seat.map(|_| id.to_owned());
        self.active_gizmo_drag = None;
        self.cloth_drag = None;
        self.edits.pull = None;
        self.edits.dirty = true;
        self.edits.pose = true;
        true
    }
    pub fn set_angles(&mut self, angles: TorsoAngles) {
        self.target.angles = angles;
        self.target.preset_id = None;
        self.edits.dirty = true;
        self.edits.pose = true;
    }
    pub fn request_auto_step(&mut self) {
        self.edits.dirty = true;
        self.edits.step = true;
        self.edits.automatic = true;
    }
    pub fn step_frames(&mut self, n: usize) {
        self.edits.dirty = true;
        self.edits.explicit = self.edits.explicit.saturating_add(n);
    }

    pub fn framing_points(&self) -> Vec<[f32; 3]> {
        let cfg = self.target.config;
        let spec = GarmentFramingSpec::from_garment_options(
            cfg.kind,
            cfg.upper_figure,
            cfg.shirt_fit,
            cfg.shirt_sleeve,
            Some(cfg.pleated_length_cm),
        );
        garment_framing_points_with_figure(self.target.figure(), &self.target.goal(), &spec)
    }

    pub fn frame_matches_target(&self) -> bool {
        self.frame
            .as_ref()
            .is_some_and(|f| self.matches_config(f.config))
    }

    fn matches_config(&self, old: GarmentBuildConfig) -> bool {
        let new = self.target.config;
        old.kind == new.kind
            && old.upper_figure == new.upper_figure
            && old.shirt_sleeve == new.shirt_sleeve
            && old.shirt_fit == new.shirt_fit
            && old.pleated_length_cm == new.pleated_length_cm
    }

    pub fn begin_cloth_drag(&mut self, u: f32, v: f32) -> bool {
        let Some(shown) = self.displayed.as_ref() else {
            return false;
        };
        if !self.matches_config(shown.frame.config)
            || !self.frame_matches_target()
            || self.edits.rebuild
        {
            return false;
        }
        let (w, h) = (shown.width, shown.height);
        self.cloth_drag = shown.frame.pick.pick(
            &shown.camera,
            w,
            h,
            u * w as f32,
            v * h as f32,
            &shown.frame.meshes,
        );
        self.cloth_drag.is_some()
    }
    pub fn move_cloth_drag(&mut self, cam: &HandRefCamera, w: u32, h: u32, x: f32, y: f32) {
        if let Some(mut grip) = self.cloth_drag.clone() {
            let offset = grip.goal - grip.plane_origin;
            update_cloth_drag_goal(&mut grip, cam, w, h, self.target.figure(), x, y);
            grip.goal += offset;
            self.edits.pull = Some(grip);
            self.edits.release = false;
            self.edits.step = true;
            self.edits.dirty = true;
        }
    }
    pub fn cancel_pointer(&mut self) {
        self.active_gizmo_drag = None;
        if self.cloth_drag.is_some() {
            self.end_cloth_drag();
        }
    }
    pub fn end_cloth_drag(&mut self) {
        self.cloth_drag = None;
        self.edits.release = true;
        self.edits.dirty = true;
    }
    pub fn begin_joint_drag(
        &mut self,
        cam: &HandRefCamera,
        w: u32,
        h: u32,
        x: f32,
        y: f32,
    ) -> Option<TorsoGizmoHit> {
        let t = &self.target;
        let hit = hit_test_joint(
            cam,
            w,
            h,
            t.figure(),
            &t.goal(),
            &t.angles,
            t.selected_joint,
            t.seat,
            x,
            y,
        )?;
        self.target.selected_joint = Some(match hit {
            TorsoGizmoHit::JointHandle { joint, .. } | TorsoGizmoHit::DofArc { joint, .. } => joint,
        });
        self.active_gizmo_drag = Some((hit, self.target.angles));
        Some(hit)
    }
    pub fn move_joint_drag(&mut self, cam: &HandRefCamera, w: u32, h: u32, x: f32, y: f32) -> bool {
        let Some((hit, start)) = self.active_gizmo_drag else {
            return false;
        };
        let t = &self.target;
        let angles = drag_joint_or_arc(cam, w, h, t.figure(), &start, &t.angles, t.seat, hit, x, y);
        self.set_angles(angles);
        true
    }
    pub fn end_joint_drag(&mut self) {
        self.active_gizmo_drag = None;
    }
    pub fn build_gizmo_overlay(&self, cam: &HandRefCamera, w: u32, h: u32) -> ViewportOverlay {
        let active = match self.active_gizmo_drag {
            Some((TorsoGizmoHit::DofArc { dof_index, .. }, _)) => Some(dof_index),
            _ => None,
        };
        let t = &self.target;
        build_torso_gizmo_overlay(
            cam,
            w,
            h,
            t.figure(),
            &t.goal(),
            &t.angles,
            t.selected_joint,
            None,
            active,
            t.seat,
            self.frame.as_ref().map(|frame| &frame.body),
        )
    }

    pub fn apply_external_positions(&mut self, positions: &[[f32; 3]]) -> bool {
        if self.pending() {
            return false;
        }
        let s = &mut self.sim.as_mut().unwrap().session;
        if !s.apply_external_positions(positions) {
            return false;
        }
        self.frame = Some(Arc::new(Frame::capture(s)));
        true
    }
}

#[cfg(target_family = "wasm")]
fn schedule_web_tick(timer_ready: &Arc<AtomicBool>, millis: u32) {
    let timer_ready = Arc::downgrade(timer_ready);
    use wasm_bindgen::prelude::wasm_bindgen;
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = setTimeout)]
        fn set_timeout(callback: &js_sys::Function, millis: u32);
    }
    wasm_bindgen_futures::spawn_local(async move {
        let timer = js_sys::Promise::new(&mut |resolve, _| set_timeout(&resolve, millis));
        let _ = wasm_bindgen_futures::JsFuture::from(timer).await;
        if let Some(ready) = timer_ready.upgrade() {
            ready.store(true, Ordering::Release);
            crate::native_bridge::wake_ui();
        }
    });
}
