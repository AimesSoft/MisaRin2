//! HandRef M3：人台 + 6 款服装 1:1 制版细分（`TailoredRig`）+ 全 6 端原生 GPU Compute & Rayon CPU 双后端布料物理引擎。

pub mod archive;
pub mod cloth_wgsl;
pub mod pattern;
pub mod solver_cpu;
pub mod solver_gpu;
pub mod tailor;
pub mod torso;

pub use archive::{
    CLOTH_ARCHIVE_VERSION, ClothArchiveError, ClothArchiveRecord, FabricTuning,
    GarmentOptionsSnapshot, WindConfig, fnv1a_64_pattern_hash,
};
pub use cloth_wgsl::{
    CLOTH_WGSL_SOURCE, ClothWebGpuHeader, GPU_CLOTH_BLOB_HEADER_BYTES, GPU_CLOTH_BLOB_MAGIC,
    GPU_CLOTH_BLOB_VERSION, pack_cloth_webgpu_blob, parse_cloth_webgpu_header,
};
pub use pattern::{
    BeltRing, ButtonClosure, ClothDrag, ClothPattern, ConstraintGroup, EdgeConstraint,
    FabricParams, GarmentBuildConfig, HingeConstraint, PLEATED_LENGTH_DEFAULT_CM,
    PLEATED_LENGTH_MAX_CM, PLEATED_LENGTH_MIN_CM, SHIRT_BUTTON_COUNT, WindField,
    build_garment_pattern, build_garment_render_meshes, compute_vertex_anchors, pick_cloth_drag,
    update_cloth_drag_goal,
};
pub use solver_cpu::{
    BodyContactPlane, BodyContacts, BuiltClothTopology, ClothFabricSpec, ClothFastener,
    ClothStateSnapshot, ClothStepInput, ClothTopologyInput, CpuClothSolver, DEFAULT_SUBSTEPS,
    RestDetector, SUBSTEP_DT, WeaveSpec, build_cloth_topology, compute_body_contact_planes,
    compute_substeps, lead_carried_per_substep, step_duration, support_carried_per_substep,
};
pub use solver_gpu::{
    GPU_CLOTH_GRID_TABLE_SIZE, GpuClothClosure, GpuClothEdge, GpuClothGripItem, GpuClothGroup,
    GpuClothHinge, GpuClothParams, GpuClothPlane, GpuClothVertexDyn, UnifiedClothSolver,
    is_native_gpu_cloth_available, native_gpu_cloth_backend_name,
};
pub use tailor::TailoredRig;
pub use torso::{
    BodyHalf, BodyShape, Figure, GarmentFramingSpec, LOWER_PRESET_IDS, LegMesh, LegsJsonContour,
    SeatSpec, SupportMode, TORSO_DOFS, TORSO_JOINTS, TORSO_PARENT, TORSO_SCALE, TorsoAngles,
    TorsoFrames, TorsoGizmoHit, TorsoHandle, UPPER_PRESET_IDS, ViewportProjector,
    build_mannequin_mesh, build_support_prop_meshes, build_support_prop_meshes_with_target,
    build_torso_gizmo_overlay, directly_clear, drag_joint_or_arc, figure_for,
    garment_framing_points, garment_framing_points_with_figure, hit_test_joint, interpolate_frames,
    lower_figure, lower_leg_contours, preset_seat, reach, rest_torso_angles, stand_in_front,
    torso_angles_by_preset, torso_forward_kinematics, torso_handles, upper_figure,
};

use glam::Vec3;

use crate::handref::types::{
    GarmentKind, HandRefCamera, RenderMesh, ShirtFit, ShirtSleeve, UpperFigure, ViewportOverlay,
};

/// 人台到达目标姿态的位移收敛阈值（米，1:1 对齐 `ClothSimulation.ts:BODY_REST`）。
const BODY_REST: f32 = 2.0e-5;
/// 人台关节穿衣与切姿势时的最大线速度上限（米/秒，1:1 对齐 `ClothSimulation.ts:BODY_SPEED`）。
const BODY_SPEED: f32 = 2.0;
/// 拽布时的最大抓取目标移动速度（米/秒，对齐 `clothTime.ts:GRIP_SPEED`）。
const SESSION_GRIP_SPEED: f32 = 1.5;
/// 渐进穿衣安全步数上限。
const MAX_DRESSING_FRAMES: usize = 240;
/// 站姿穿衣到位后的静置垂顺松弛帧数（让袖口、衣摆、翻领与百褶自然垂顺）。
const STANDING_SETTLE_FRAMES: usize = 20;

fn build_topology_for_rig(rig: &TailoredRig) -> BuiltClothTopology {
    let (stretch_compliance, weave) = match rig.fabric.stretch {
        tailor::FabricStretch::Woven(w) => (
            None,
            Some(WeaveSpec {
                weft: w.weft,
                warp: w.warp,
                shear: w.shear,
            }),
        ),
        tailor::FabricStretch::Compliance(c) => (Some(c), None),
    };
    let fabric = ClothFabricSpec {
        density: rig.fabric.density,
        stretch_compliance,
        weave,
        warp_compression: rig.fabric.warp_compression_factor(),
        compression_compliance: solver_cpu::COMPRESSION_COMPLIANCE,
        rigidity: rig.fabric.rigidity,
        sharpness: rig.fabric.sharpness,
        thickness: rig.fabric.thickness,
        friction: rig.fabric.friction,
        damping: rig.fabric.damping,
    };
    let folds: Vec<(u32, u32, f32)> = rig
        .sewn_mesh
        .folds
        .iter()
        .map(|f| (f.a, f.b, f.angle))
        .collect();
    let fasteners: Vec<ClothFastener> = rig
        .sewn_mesh
        .fasteners
        .iter()
        .map(|f| ClothFastener {
            button: f.button,
            center: f.center,
            minus: f.minus,
            plus: f.plus,
            below: f.below,
            above: f.above,
            button_edge: f.button_edge,
            eye_edge: f.eye_edge,
            slot_half: tailor::SLOT_HALF,
            slot_radius: tailor::SLOT_RADIUS - tailor::SHANK_RADIUS,
        })
        .collect();
    let mut open_buttons: Vec<u32> = rig.open_buttons.iter().copied().collect();
    open_buttons.sort_unstable();

    build_cloth_topology(&ClothTopologyInput {
        index: &rig.sewn_mesh.index,
        cut_index: &rig.sewn_mesh.cut.index,
        cut_uv: &rig.sewn_mesh.cut.uv,
        gather: &rig.sewn_mesh.gather,
        tri_stiffness: &rig.sewn_mesh.stiffness,
        folds: &folds,
        cuff: &rig.sewn_mesh.cuff,
        pinned: &rig.effective_pinned,
        fasteners: &fasteners,
        open_buttons: &open_buttons,
        overlap: &rig.sewn_mesh.overlap,
        positions: &rig.sewn_mesh.positions,
        collar_start: rig.collar_start,
        leash: &rig.sewn_mesh.leash,
        backstop: &rig.guards.depth,
        grounded: rig.sewn_mesh.figure.grounded,
        fabric,
    })
}

fn build_solver_for_topo(topo: &BuiltClothTopology, prefer_gpu: bool) -> UnifiedClothSolver {
    if prefer_gpu {
        UnifiedClothSolver::from_built_topology(topo)
    } else {
        UnifiedClothSolver::from_built_topology_cpu_only(topo)
    }
}

/// 一次穿衣过程的进度。每次仅推进一个物理帧，允许宿主在两帧之间替换版型。
pub struct Dressing {
    approaching: usize,
    resting: usize,
}

/// HandRef M3 服装与人台高层状态机（1:1 对齐 `ClothSimulation.ts` + `DressedForm.ts` + `GarmentController.ts`）。
pub struct GarmentSession {
    pub config: GarmentBuildConfig,
    pub preset_id: Option<String>,
    pub seat_preset_id: Option<String>,
    pub seat: Option<SeatSpec>,
    pub angles: TorsoAngles,
    pub target_angles: TorsoAngles,
    pub frames: TorsoFrames,
    pub wind: WindConfig,
    pub selected_joint: Option<usize>,
    pub hovered_joint: Option<usize>,
    pub active_gizmo_drag: Option<(TorsoGizmoHit, TorsoAngles)>,
    pub cloth_drag: Option<ClothDrag>,

    rig: TailoredRig,
    legacy_pattern: ClothPattern,
    body: BodyShape,
    contacts: BodyContacts,
    solver: UnifiedClothSolver,
    standing_frames: TorsoFrames,
    goal_frames: TorsoFrames,
    route: Vec<TorsoFrames>,
    standing_snapshot: Option<ClothStateSnapshot>,
    cloth_drag_grip_origin: Vec3,
    driven_prev: bool,
    wind_field: WindField,
    rest_detector: RestDetector,
    push_buf: Vec<[f32; 3]>,
    carried_sub_buf: Vec<[f32; 3]>,
    prefer_gpu: bool,
    #[cfg(target_family = "wasm")]
    web: Option<WebStep>,
    #[cfg(target_family = "wasm")]
    web_wake: Option<fn()>,
}

#[cfg(target_family = "wasm")]
struct WebStep {
    ticket: solver_gpu::web::Ticket,
    interactive: bool,
    anchors: tailor::SkinnedSolverAnchors,
    grip: Option<ClothDrag>,
    dt: f32,
    substeps: u32,
    stool_from: f32,
}

impl GarmentSession {
    /// Only build the requested pattern. The studio advances dressing one
    /// step at a time and publishes the mesh once the standing pose is ready.
    pub fn begin_studio(config: GarmentBuildConfig) -> (Self, Dressing) {
        let mut s = Self::from_pattern(config, true);
        let progress = s.begin_dressing();
        (s, progress)
    }
}

#[cfg(target_family = "wasm")]
impl GarmentSession {
    pub fn dress_interactive_web(&mut self, progress: &mut Dressing, wake: fn()) -> bool {
        debug_assert!(self.web.is_none());
        self.web_wake = Some(wake);
        let done = self.dress_frame(progress);
        self.web_wake = None;
        done
    }

    pub async fn prepare_web_gpu() {
        solver_gpu::web::prepare().await;
    }
    pub fn step_interactive_web(&mut self, dt: f32, wake: fn()) {
        debug_assert!(self.web.is_none());
        self.web_wake = Some(wake);
        self.step_frame(dt);
        self.web_wake = None;
    }

    pub fn web_step_pending(&self) -> bool {
        self.web.is_some()
    }

    /// A synchronous archive or bake can force completion. On a pending
    /// readback, replay exactly this step on CPU using the original anchors.
    pub fn poll_web_step(&mut self, force: bool) -> bool {
        if !force
            && self
                .web
                .as_ref()
                .is_some_and(|pending| !pending.ticket.ready())
        {
            return false;
        }
        let Some(pending) = self.web.take() else {
            return true;
        };
        let step = ClothStepInput {
            dt: pending.dt,
            substeps: pending.substeps,
            anchors: &pending.anchors.position,
            anchor_normals: &pending.anchors.normal,
            carried: &self.carried_sub_buf,
            slides: &pending.anchors.slide,
            push: &self.push_buf,
            planes: &self.contacts.planes,
            active_closures: &[],
            grip: pending.grip.as_ref(),
            stool_from: pending.stool_from,
            stool_to: self.frames.stool,
            has_board: self.frames.board,
            has_floor: self.figure().grounded,
            self_collision: true,
        };
        self.solver.complete_web(&step, pending.ticket);
        self.rest_detector.observe(self.solver.positions());
        if !pending.interactive {
            return true;
        }
        self.rig.update(
            self.solver.positions(),
            &self.body,
            &self.frames,
            self.solver.touched_masks(),
        );
        true
    }
}

impl GarmentSession {
    /// 按指定服装配置初始化会话，自动选择原生 GPU（wgpu）或 Rayon CPU，
    /// 并执行完整的 `prepare_standing()` 渐进穿衣与站姿悬垂松弛。
    pub fn new(config: GarmentBuildConfig) -> Self {
        Self::new_with_backend(config, true)
    }

    /// 指定是否优先使用原生 GPU Compute（测试中可用于强制 CPU 对照）。
    pub fn new_with_backend(config: GarmentBuildConfig, prefer_gpu: bool) -> Self {
        let mut session = Self::from_pattern(config, prefer_gpu);
        session.prepare_standing();
        session
    }

    fn from_pattern(mut config: GarmentBuildConfig, prefer_gpu: bool) -> Self {
        config.pleated_length_cm = config
            .pleated_length_cm
            .clamp(PLEATED_LENGTH_MIN_CM, PLEATED_LENGTH_MAX_CM);

        let rig = TailoredRig::with_substep_dt(config, SUBSTEP_DT);
        let legacy_pattern = rig.to_legacy_cloth_pattern();
        let topo = build_topology_for_rig(&rig);
        let solver = build_solver_for_topo(&topo, prefer_gpu);
        let figure = rig.sewn_mesh.figure;

        let default_preset = if config.kind.is_upper() {
            "stand"
        } else {
            "upright"
        };
        let standing_ang = tailor::standing_angles(figure);
        let standing_mode = if figure.grounded {
            SupportMode::Stool
        } else {
            SupportMode::Disabled
        };
        let standing_frames = torso_forward_kinematics(figure, &standing_ang, standing_mode);
        let pattern_pose = rig.sewn_mesh.pattern_frames.clone();
        let mut body = rig.create_body_shape();
        body.set_pose(&pattern_pose);
        let contacts = BodyContacts::new(
            &rig.effective_pinned,
            rig.fabric.thickness,
            topo.self_distance,
        );
        let n = rig.sewn_mesh.positions.len();

        Self {
            config,
            preset_id: Some(default_preset.to_string()),
            seat_preset_id: None,
            seat: None,
            angles: standing_ang,
            target_angles: standing_ang,
            frames: pattern_pose,
            wind: WindConfig::default(),
            selected_joint: None,
            hovered_joint: None,
            active_gizmo_drag: None,
            cloth_drag: None,
            rig,
            legacy_pattern,
            body,
            contacts,
            solver,
            standing_frames: standing_frames.clone(),
            goal_frames: standing_frames.clone(),
            route: vec![standing_frames],
            standing_snapshot: None,
            cloth_drag_grip_origin: Vec3::ZERO,
            driven_prev: false,
            wind_field: WindField::default(),
            rest_detector: RestDetector::new(),
            push_buf: vec![[0.0; 3]; n],
            carried_sub_buf: vec![[0.0; 3]; n],
            prefer_gpu,
            #[cfg(target_family = "wasm")]
            web: None,
            #[cfg(target_family = "wasm")]
            web_wake: None,
        }
    }

    pub fn active_backend_name(&self) -> &'static str {
        self.solver.active_backend_name()
    }

    pub fn is_using_gpu(&self) -> bool {
        self.solver.is_using_gpu()
    }

    pub fn is_asleep(&self) -> bool {
        let moving_to_goal = !self.is_pose_settled();
        self.rest_detector.asleep
            && !moving_to_goal
            && self.cloth_drag.is_none()
            && (self.wind.speed <= 1e-4 || self.wind.held)
    }

    /// 返回当前人台与凳面是否已收敛到达目标姿态 `goal_frames`。
    pub fn is_pose_settled(&self) -> bool {
        self.body.travel_to(&self.goal_frames) <= BODY_REST
            && (self.frames.stool - self.goal_frames.stool).abs() <= BODY_REST
    }

    pub fn pattern(&self) -> &ClothPattern {
        &self.legacy_pattern
    }

    pub fn rig(&self) -> &TailoredRig {
        &self.rig
    }

    pub fn half(&self) -> BodyHalf {
        self.rig.sewn_mesh.figure.half
    }

    pub fn figure(&self) -> &'static Figure {
        self.rig.sewn_mesh.figure
    }

    pub fn cloth_positions(&self) -> &[[f32; 3]] {
        self.solver.positions()
    }

    pub fn pattern_hash(&self) -> u64 {
        self.rig.topology.pattern_hash
    }

    /// 1:1 `ClothSimulation.prepareStanding`（`ClothSimulation.ts:173-199`）：
    /// 从版型绑定姿态（双肩外展 `40°`、双髋外展 `9°`）按 `BODY_SPEED = 2.0 m/s` 渐进走回自然站姿，
    /// 静置松弛垂顺后清零速度、更新 1 阶 Loop 细分曲面与辅料，并保存 `standing_snapshot` 供后续切换姿势瞬时复用。
    pub fn prepare_standing(&mut self) {
        let mut progress = self.begin_dressing();
        while !self.dress_frame(&mut progress) {}
        self.restore_target_pose();
    }

    fn begin_dressing(&mut self) -> Dressing {
        self.standing_snapshot = None;
        let figure = self.figure();
        let pattern_pose = self.rig.sewn_mesh.pattern_frames.clone();
        self.body = self.rig.create_body_shape();
        self.body.set_pose(&pattern_pose);
        self.rig.solver_skin.set_pose(&pattern_pose);
        self.frames = pattern_pose;

        let standing_ang = tailor::standing_angles(figure);
        let standing_mode = if figure.grounded {
            SupportMode::Stool
        } else {
            SupportMode::Disabled
        };
        let standing = torso_forward_kinematics(figure, &standing_ang, standing_mode);
        self.standing_frames = standing.clone();
        self.route.clear();
        self.route.push(standing.clone());
        self.cloth_drag = None;
        self.driven_prev = false;
        self.rest_detector.wake();

        Dressing {
            approaching: MAX_DRESSING_FRAMES,
            resting: STANDING_SETTLE_FRAMES,
        }
    }

    /// 返回 true 时，站立布形已就绪，可切换至目标姿势。
    pub fn dress_frame(&mut self, progress: &mut Dressing) -> bool {
        if progress.approaching > 0 {
            self.advance_physics_step(1.0 / 60.0, false);
            progress.approaching -= 1;
            if self.body.travel_to(&self.standing_frames) <= BODY_REST
                && (self.frames.stool - self.standing_frames.stool).abs() <= BODY_REST
            {
                progress.approaching = 0;
            }
            return false;
        }
        if progress.resting > 0 {
            self.rest_detector.wake();
            self.advance_physics_step(1.0 / 60.0, false);
            progress.resting -= 1;
            if progress.resting > 0 {
                return false;
            }
            #[cfg(target_family = "wasm")]
            if self.web_step_pending() {
                return false;
            }
        } else if self.standing_snapshot.is_some() {
            return true;
        }

        let standing = self.standing_frames.clone();
        // 清零穿衣过程残余速度，与后续从站姿快照出发的起点完全一致
        self.frames = standing.clone();
        self.body.set_pose(&standing);
        self.rig.solver_skin.set_pose(&standing);
        self.solver.reset_velocities(standing.stool);
        self.contacts.find(
            &self.body,
            self.solver.positions(),
            self.solver.velocities(),
            0.0,
            0.0,
        );
        self.rig.update(
            self.solver.positions(),
            &self.body,
            &standing,
            &self.contacts.touched,
        );
        self.standing_snapshot = Some(self.solver.save_standing());

        self.goal_frames = standing;
        self.route.clear();
        self.route.push(self.goal_frames.clone());
        self.rest_detector = RestDetector::new();
        true
    }

    fn restore_target_pose(&mut self) {
        let figure = self.figure();
        let standing_ang = tailor::standing_angles(figure);
        // 若当前目标姿态并非默认站姿（例如在 akimbo 或 sit 状态下切换尺码/裙长/解扣重建），自动从站姿快照路由并步进到位
        let wants_non_standing = self.target_angles != standing_ang || self.seat.is_some();
        if wants_non_standing {
            if let Some(pid) = self.preset_id.clone() {
                let _ = self.set_preset(&pid);
            } else {
                let goal =
                    torso_forward_kinematics(figure, &self.target_angles, self.support_mode());
                self.goal_frames = goal.clone();
                self.route.clear();
                self.route.push(goal);
                self.rest_detector.wake();
            }
            self.settle_pose_transition(90);
        } else {
            self.angles = standing_ang;
            self.target_angles = standing_ang;
        }
    }

    /// 同步步进至目标人台姿势到位并附带轻微垂顺松弛（供宿主切换预设或重建后直接呈现稳态画面）。
    pub fn settle_pose_transition(&mut self, max_frames: usize) {
        let cap = max_frames.max(1);
        let mut reached = false;
        let mut used = 0usize;
        while used < cap {
            self.step_frame(1.0 / 60.0);
            used += 1;
            if self.body.travel_to(&self.goal_frames) <= BODY_REST
                && (self.frames.stool - self.goal_frames.stool).abs() <= BODY_REST
            {
                reached = true;
                break;
            }
        }
        if reached {
            let extra = 12usize.min(cap.saturating_sub(used).max(6));
            for _ in 0..extra {
                if self.is_asleep() {
                    break;
                }
                self.step_frame(1.0 / 60.0);
            }
        }
    }

    /// 切换服装款式 / 上下装 / 体型 / 衬衫版型 / 百褶裙长，自动重建 1:1 纸样、求解器并执行 `prepare_standing()`。
    pub fn rebuild_garment(&mut self, new_config: GarmentBuildConfig) {
        let mut progress = self.begin_rebuild(new_config);
        while !self.dress_frame(&mut progress) {}
        self.restore_target_pose();
    }

    /// 交互宿主以小步推进穿衣，不在一次输入回调中做完全部松弛和姿态过渡。
    pub fn begin_rebuild(&mut self, mut new_config: GarmentBuildConfig) -> Dressing {
        new_config.pleated_length_cm = new_config
            .pleated_length_cm
            .clamp(PLEATED_LENGTH_MIN_CM, PLEATED_LENGTH_MAX_CM);
        let half_changed = new_config.kind.is_upper() != self.config.kind.is_upper();
        self.config = new_config;

        if half_changed {
            let preset = if new_config.kind.is_upper() {
                "stand"
            } else {
                "upright"
            };
            self.preset_id = Some(preset.to_string());
            self.seat_preset_id = None;
            self.seat = None;
            let ang = torso_angles_by_preset(preset).unwrap_or_else(rest_torso_angles);
            self.angles = ang;
            self.target_angles = ang;
            self.selected_joint = None;
        }

        self.rig = TailoredRig::with_substep_dt(new_config, SUBSTEP_DT);
        self.legacy_pattern = self.rig.to_legacy_cloth_pattern();
        let topo = build_topology_for_rig(&self.rig);
        self.solver = build_solver_for_topo(&topo, self.prefer_gpu);
        self.contacts = BodyContacts::new(
            &self.rig.effective_pinned,
            self.rig.fabric.thickness,
            topo.self_distance,
        );
        let n = self.rig.sewn_mesh.positions.len();
        self.push_buf = vec![[0.0; 3]; n];
        self.carried_sub_buf = vec![[0.0; 3]; n];
        self.cloth_drag = None;
        self.active_gizmo_drag = None;
        self.begin_dressing()
    }

    pub fn set_garment_kind(&mut self, kind: GarmentKind) {
        let mut cfg = self.config;
        cfg.kind = kind;
        cfg.tuning = FabricTuning {
            stiffness: 1.0,
            sharpness: FabricParams::for_kind(kind).sharpness,
        };
        self.rebuild_garment(cfg);
    }

    pub fn set_upper_figure(&mut self, upper: UpperFigure) {
        let mut cfg = self.config;
        cfg.upper_figure = upper;
        self.rebuild_garment(cfg);
    }

    pub fn set_shirt_options(&mut self, fit: ShirtFit, sleeve: ShirtSleeve) {
        let mut cfg = self.config;
        cfg.shirt_fit = fit;
        cfg.shirt_sleeve = sleeve;
        self.rebuild_garment(cfg);
    }

    /// 动态切换衬衫第 `0..7` 颗纽扣的扣合/解开状态：
    /// 当第 1 颗领扣 `(mask & 1) != 0` 解开时自动释放前领座 `effective_pinned`，并触发 `240` 子步 `releaseButtons` 门襟微敞力。
    pub fn set_unbuttoned_mask(&mut self, mask: u8) {
        let clamped = mask & ((1u8 << SHIRT_BUTTON_COUNT) - 1);
        let prev_mask = self.config.unbuttoned;
        if prev_mask == clamped {
            return;
        }
        let prev_open_count = self.rig.open_buttons.len();
        let cur_pos = self.solver.positions().to_vec();
        let cur_vel = self.solver.velocities().to_vec();
        let cur_stool = self.frames.stool;

        self.config.unbuttoned = clamped;
        self.rig.set_unbuttoned(clamped);
        self.legacy_pattern = self.rig.to_legacy_cloth_pattern();

        let new_button_opened =
            self.rig.open_buttons.len() > prev_open_count || (clamped & !prev_mask) != 0;
        let neck_pin_changed = (prev_mask & 1) != (clamped & 1);

        if neck_pin_changed {
            // 领座前端固定点集合变化，重建拓扑染色与碰撞固定掩码并无损保留当前布形与速度
            let topo = build_topology_for_rig(&self.rig);
            self.contacts = BodyContacts::new(
                &self.rig.effective_pinned,
                self.rig.fabric.thickness,
                topo.self_distance,
            );
            self.solver = build_solver_for_topo(&topo, self.prefer_gpu);
            if !new_button_opened {
                self.solver.reset(cur_stool, true);
            }
            self.solver.set_state(&cur_pos, Some(&cur_vel));
        } else {
            let mut open_buttons: Vec<u32> = self.rig.open_buttons.iter().copied().collect();
            open_buttons.sort_unstable();
            self.solver.sync_open_buttons(&open_buttons);
        }

        if let Some(ref mut snap) = self.standing_snapshot {
            if new_button_opened {
                snap.release_step = 0;
            }
        }

        self.contacts.find(
            &self.body,
            self.solver.positions(),
            self.solver.velocities(),
            0.0,
            0.0,
        );
        self.rig.update(
            self.solver.positions(),
            &self.body,
            &self.frames,
            &self.contacts.touched,
        );
        self.rest_detector.wake();
    }

    pub fn toggle_button(&mut self, button_idx: usize) {
        if button_idx < SHIRT_BUTTON_COUNT {
            let next = self.config.unbuttoned ^ (1u8 << button_idx);
            self.set_unbuttoned_mask(next);
        }
    }

    pub fn set_pleated_length_cm(&mut self, cm: u32) {
        let mut cfg = self.config;
        cfg.pleated_length_cm = cm.clamp(PLEATED_LENGTH_MIN_CM, PLEATED_LENGTH_MAX_CM);
        self.rebuild_garment(cfg);
    }

    /// 实时调节面料软硬 `stiffness ∈ [0.25, 4.0]` 与折痕锐度 `sharpness ∈ [0.0, 1.0]`。
    pub fn set_tuning(&mut self, tuning: FabricTuning) {
        let clamped = FabricTuning {
            stiffness: tuning.stiffness.clamp(0.25, 4.0),
            sharpness: tuning.sharpness.clamp(0.0, 1.0),
        };
        self.config.tuning = clamped;
        self.rig.set_tuning(clamped);
        self.legacy_pattern.fabric = FabricParams::tuned(self.config.kind, clamped);
        self.solver
            .update_fabric_tuning(self.rig.fabric.rigidity, self.rig.fabric.sharpness);
        self.rest_detector.wake();
    }

    pub fn set_wind(&mut self, wind: WindConfig) {
        self.wind = WindConfig {
            speed: wind.speed.clamp(0.0, 6.0),
            azimuth_deg: wind.azimuth_deg,
            held: wind.held,
        };
        if !self.wind.held && self.wind.speed > 0.0 {
            self.rest_detector.wake();
        }
    }

    /// 切换上装/下装预设姿势（1:1 对齐 `ClothSimulation.ts:185-196` + `GarmentController.ts:319-325`）：
    /// 先从 `standing_snapshot` 还原站姿布形，若目标预设带座位（`sit` / `kneesTogether`）则执行 `stand_in_front`
    /// 前移站姿与布料并调用 `skirt.gather` 顺下后裙摆，再按 `BODY_SPEED = 2.0 m/s` 沿路由平滑走入目标姿势。
    pub fn set_preset(&mut self, preset_id: &str) -> bool {
        let Some(next_angles) = torso_angles_by_preset(preset_id) else {
            return false;
        };
        let figure = self.figure();
        self.preset_id = Some(preset_id.to_string());
        self.seat = preset_seat(preset_id);
        self.seat_preset_id = if self.seat.is_some() {
            Some(preset_id.to_string())
        } else {
            None
        };
        self.angles = next_angles;
        self.target_angles = next_angles;
        self.cloth_drag = None;
        self.active_gizmo_drag = None;

        let goal_mode = self.support_mode();
        let goal_frames = torso_forward_kinematics(figure, &next_angles, goal_mode);

        if let Some(snap) = self.standing_snapshot.clone() {
            self.solver.restore_standing(&snap);
            if self.seat.is_some() {
                let mut start_frames = self.standing_frames.clone();
                let forward = stand_in_front(&mut start_frames, &goal_frames);
                let mut pos = self.solver.positions().to_vec();
                for p in &mut pos {
                    p[2] += forward;
                }
                if let Some(ref skirt) = self.rig.sewn_mesh.skirt {
                    skirt.gather(&start_frames, &mut pos);
                }
                self.reset_pose_to(&start_frames);
                self.solver.set_positions(&pos);
                self.solver.reset(start_frames.stool, false);
            } else {
                let start = self.standing_frames.clone();
                self.reset_pose_to(&start);
                self.solver.reset_velocities(start.stool);
            }
        }

        self.goal_frames = goal_frames.clone();
        self.route.push(goal_frames);
        self.contacts.find(
            &self.body,
            self.solver.positions(),
            self.solver.velocities(),
            0.0,
            0.0,
        );
        self.rig.update(
            self.solver.positions(),
            &self.body,
            &self.frames,
            &self.contacts.touched,
        );
        self.rest_detector.wake();
        true
    }

    /// 直接设置全部 27 个关节角度（用于滑杆微调或恢复快照），沿路由做连续碰撞扫掠过渡。
    pub fn set_angles(&mut self, angles: TorsoAngles) {
        self.angles = angles;
        self.target_angles = angles;
        self.preset_id = None;
        let goal = torso_forward_kinematics(self.figure(), &self.angles, self.support_mode());
        self.goal_frames = goal.clone();
        self.route.push(goal);
        self.rest_detector.wake();
    }

    fn reset_pose_to(&mut self, frames: &TorsoFrames) {
        self.route.clear();
        self.cloth_drag = None;
        self.driven_prev = false;
        self.rest_detector.wake();
        self.frames = frames.clone();
        self.body.set_pose(frames);
        self.rig.solver_skin.set_pose(frames);
    }

    fn support_mode(&self) -> SupportMode {
        if let Some(seat) = self.seat {
            SupportMode::Fixed(seat)
        } else if self.preset_id.as_deref() == Some("sit") {
            SupportMode::Board
        } else if self.figure().grounded {
            SupportMode::Stool
        } else {
            SupportMode::Disabled
        }
    }

    // ------------------------------------------------------------------------
    // 物理步进（1:1 ClothSimulation.ts:273-315）
    // ------------------------------------------------------------------------

    /// 推进一帧人台路由插值、连续切平面碰撞与布料物理计算，并同步更新 1 阶 Loop 细分曲面与辅料。
    pub fn step_frame(&mut self, dt: f32) {
        if self.advance_physics_step(dt, true) {
            self.rig.update(
                self.solver.positions(),
                &self.body,
                &self.frames,
                self.solver.touched_masks(),
            );
        }
    }

    pub fn step_frames(&mut self, count: usize, dt: f32) {
        for _ in 0..count {
            self.step_frame(dt);
        }
    }

    fn advance_physics_step(&mut self, dt: f32, use_user_forces: bool) -> bool {
        let dt = dt.clamp(1.0 / 240.0, 1.0 / 20.0);
        let figure = self.figure();
        if self.route.is_empty() {
            self.route.push(self.goal_frames.clone());
        }

        // 1:1 ClothSimulation.ts:282-286：若后续路点可无碰撞直达则跳过中间路点
        let mut ahead = self.route.len().saturating_sub(1);
        while ahead > 0 && !directly_clear(figure, &self.frames, &self.route[ahead]) {
            ahead -= 1;
        }
        if ahead > 0 {
            self.route.drain(0..ahead);
        }
        while self.route.len() > 1 && self.body.travel_to(&self.route[0]) <= BODY_REST {
            self.route.remove(0);
        }

        let target_frames = self.route[0].clone();
        let travel = self.body.travel_to(&target_frames);
        let active_wind = if use_user_forces && figure.grounded && !self.wind.held {
            self.wind
        } else {
            WindConfig::default()
        };
        let active_grip = if use_user_forces {
            self.cloth_drag.as_ref()
        } else {
            None
        };
        let driven = active_wind.speed > 1e-4 || active_grip.is_some();
        if travel > BODY_REST
            || (target_frames.stool - self.frames.stool).abs() > BODY_REST
            || driven
            || self.driven_prev
        {
            self.rest_detector.wake();
        }
        self.driven_prev = driven;
        if use_user_forces && self.rest_detector.asleep {
            return false;
        }

        let substeps = compute_substeps(dt);
        let duration = step_duration(dt);
        let limit = if figure.grounded {
            (BODY_SPEED * duration).min(self.solver.contact_travel(duration))
        } else {
            BODY_SPEED * duration
        };
        let share = if travel > 1e-9 {
            (limit / travel).min(1.0)
        } else {
            1.0
        };

        let prev_frames = self.frames.clone();
        let mut next_frames = interpolate_frames(figure, &prev_frames, &target_frames, share);
        // 限制圆凳/坐板与骨盆相互靠近的速度（ClothSimulation.ts:297）
        let max_stool = prev_frames.stool + limit + next_frames.p[torso::JOINT_PELVIS].y
            - prev_frames.p[torso::JOINT_PELVIS].y;
        next_frames.stool = next_frames.stool.min(max_stool).max(0.0);

        // 更新 BodyShape（内部保留 prev -> next 扫掠轨迹）与蒙皮锚点牵引
        self.body.set_pose(&next_frames);
        let pulled = self
            .rig
            .pull_solver_anchors(&next_frames, self.solver.positions());
        let inv_sub = 1.0 / (substeps.max(1) as f32);
        self.carried_sub_buf.resize(pulled.carried.len(), [0.0; 3]);
        for (dst, src) in self.carried_sub_buf.iter_mut().zip(pulled.carried.iter()) {
            *dst = [src[0] * inv_sub, src[1] * inv_sub, src[2] * inv_sub];
        }

        // 风力场 + 裙装入座大腿后侧顺拢推力（ClothSimulation.ts:299-300）
        self.wind_field.compute_push(
            active_wind,
            duration,
            self.rig.fabric.density,
            self.solver.positions(),
            self.solver.velocities(),
            &self.rig.sewn_mesh.index,
            &mut self.push_buf,
        );
        if self.rig.sewn_mesh.skirt.is_some()
            && next_frames.p[torso::JOINT_PELVIS].z > figure.rest[torso::JOINT_PELVIS].z
        {
            tailor::smooth_skirt(
                &next_frames,
                figure,
                self.solver.positions(),
                self.solver.velocities(),
                &mut self.push_buf,
            );
        }

        let grip_speed = if active_grip.is_some() {
            SESSION_GRIP_SPEED
        } else {
            0.0
        };
        self.contacts.find(
            &self.body,
            self.solver.positions(),
            self.solver.velocities(),
            duration,
            grip_speed,
        );

        let step_in = ClothStepInput {
            dt: duration,
            substeps,
            anchors: &pulled.position,
            anchor_normals: &pulled.normal,
            carried: &self.carried_sub_buf,
            slides: &pulled.slide,
            push: &self.push_buf,
            planes: &self.contacts.planes,
            active_closures: &[],
            grip: active_grip,
            stool_from: prev_frames.stool,
            stool_to: next_frames.stool,
            has_board: next_frames.board,
            has_floor: figure.grounded,
            self_collision: true,
        };
        #[cfg(target_family = "wasm")]
        if let Some(wake) = self.web_wake
            && let Some(ticket) = self.solver.submit_web(&step_in, wake)
        {
            self.web = Some(WebStep {
                ticket,
                interactive: use_user_forces,
                anchors: pulled,
                grip: active_grip.cloned(),
                dt: duration,
                substeps,
                stool_from: prev_frames.stool,
            });
            self.frames = next_frames;
            return false;
        }
        self.solver.step(&step_in);
        self.frames = next_frames;
        self.rest_detector.observe(self.solver.positions());
        true
    }

    // ------------------------------------------------------------------------
    // 屏幕射线拽布（含人台/圆凳/皮带遮挡与细分重心回传）与关节弧线 Gizmo 交互
    // ------------------------------------------------------------------------

    pub fn begin_cloth_drag(
        &mut self,
        camera: &HandRefCamera,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
    ) -> bool {
        let figure = self.figure();
        let mut occluders = Vec::with_capacity(3);
        occluders.push(build_mannequin_mesh(
            self.half(),
            self.config.upper_figure,
            &self.frames,
            Some(&self.body),
        ));
        occluders.extend(build_support_prop_meshes_with_target(
            figure,
            &self.frames,
            self.goal_frames.stool,
        ));

        let Some(hit) = self
            .rig
            .pick_cloth_screen(camera, width, height, px, py, &occluders)
        else {
            self.cloth_drag = None;
            return false;
        };
        if hit.solver_influences.is_empty() {
            self.cloth_drag = None;
            return false;
        }

        let plane_origin = Vec3::from_array(hit.point_body);
        let grip_origin = Vec3::from_array(hit.grip_origin_body);
        self.cloth_drag_grip_origin = grip_origin;
        self.cloth_drag = Some(ClothDrag {
            items: hit.solver_influences,
            goal: grip_origin,
            plane_origin,
        });
        self.rest_detector.wake();
        true
    }

    pub fn move_cloth_drag(
        &mut self,
        camera: &HandRefCamera,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
    ) {
        let figure = self.figure();
        let grip_origin = self.cloth_drag_grip_origin;
        if let Some(ref mut drag) = self.cloth_drag {
            let proj = ViewportProjector::from_camera(camera, width, height);
            let (ray_o, ray_d) = proj.unproject_body_ray(figure, px, py);
            let cam_fwd = (Vec3::from_array(camera.target) - Vec3::from_array(camera.eye))
                .normalize_or(Vec3::NEG_Z);
            let denom = ray_d.dot(cam_fwd);
            if denom.abs() > 1e-5 {
                let t = (drag.plane_origin - ray_o).dot(cam_fwd) / denom;
                let plane_hit = ray_o + ray_d * t.max(0.05);
                let offset = plane_hit - drag.plane_origin;
                drag.goal = grip_origin + offset;
            }
            self.rest_detector.wake();
        }
    }

    pub fn end_cloth_drag(&mut self) {
        self.cloth_drag = None;
    }

    pub fn hit_test_gizmo(
        &self,
        camera: &HandRefCamera,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
    ) -> Option<TorsoGizmoHit> {
        hit_test_joint(
            camera,
            width,
            height,
            self.figure(),
            &self.goal_frames,
            &self.angles,
            self.selected_joint,
            self.seat,
            px,
            py,
        )
    }

    pub fn begin_joint_drag(
        &mut self,
        camera: &HandRefCamera,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
    ) -> Option<TorsoGizmoHit> {
        let hit = self.hit_test_gizmo(camera, width, height, px, py)?;
        let joint = match hit {
            TorsoGizmoHit::JointHandle { joint, .. } | TorsoGizmoHit::DofArc { joint, .. } => joint,
        };
        self.selected_joint = Some(joint);
        self.active_gizmo_drag = Some((hit, self.angles));
        Some(hit)
    }

    pub fn move_joint_drag(
        &mut self,
        camera: &HandRefCamera,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
    ) -> bool {
        let Some((hit, start_angles)) = self.active_gizmo_drag else {
            return false;
        };
        let next = drag_joint_or_arc(
            camera,
            width,
            height,
            self.figure(),
            &start_angles,
            &self.angles,
            self.seat,
            hit,
            px,
            py,
        );
        self.angles = next;
        self.target_angles = next;
        self.preset_id = None;
        let mode = self.support_mode();
        let goal = torso_forward_kinematics(self.figure(), &self.angles, mode);
        self.goal_frames = goal.clone();
        self.route.push(goal);
        self.rest_detector.wake();
        true
    }

    pub fn end_joint_drag(&mut self) {
        self.active_gizmo_drag = None;
    }

    // ------------------------------------------------------------------------
    // 渲染输出、自动取景包围点、Gizmo 覆盖层、存档与 WebGPU 导出
    // ------------------------------------------------------------------------

    /// 返回当前版型与目标姿态在场景空间（`TORSO_SCALE = 0.4`）中的稳定取景包围点集
    /// （1:1 对齐 `garmentFraming.ts:garmentPoints`，供 `render::fit_camera_to_points` 自动构图）。
    pub fn framing_points(&self) -> Vec<[f32; 3]> {
        let spec = GarmentFramingSpec::from_garment_options(
            self.config.kind,
            self.config.upper_figure,
            self.config.shirt_fit,
            self.config.shirt_sleeve,
            Some(self.config.pleated_length_cm),
        );
        garment_framing_points_with_figure(self.figure(), &self.goal_frames, &spec)
    }

    /// 导出完整 1:1 商业级场景渲染网格：
    /// 1. Surface Nets 水密封口人台（`#b9b4ab` + `DRESS_FORM_FINISH`）
    /// 2. 倒角圆台 / 伸缩圆凳 / 圆角坐板（`visible_stool_height`）
    /// 3. 1 阶 Loop 细分曲面成衣 + 4096px 缝线凹凸贴图 + 三维翻领 + 门襟卷边 + 四孔立体纽扣/扣脚 + 皮革/牛角扣腰带
    pub fn build_render_meshes(&self) -> Vec<RenderMesh> {
        let figure = self.figure();
        let mut meshes = Vec::with_capacity(6);
        meshes.push(build_mannequin_mesh(
            self.half(),
            self.config.upper_figure,
            &self.frames,
            Some(&self.body),
        ));
        meshes.extend(build_support_prop_meshes_with_target(
            figure,
            &self.frames,
            self.goal_frames.stool,
        ));
        meshes.extend(self.rig.build_dressed_render_meshes());
        meshes
    }

    /// 当前帧的人台外形，供异步预览的关节覆盖层定位。
    pub fn body_shape(&self) -> &BodyShape {
        &self.body
    }

    /// 生成关节/骨骼/选中关节极限弧线覆盖层。
    pub fn build_gizmo_overlay(
        &self,
        camera: &HandRefCamera,
        width: u32,
        height: u32,
    ) -> ViewportOverlay {
        let active_dof = match self.active_gizmo_drag {
            Some((TorsoGizmoHit::DofArc { dof_index, .. }, _)) => Some(dof_index),
            _ => None,
        };
        build_torso_gizmo_overlay(
            camera,
            width,
            height,
            self.figure(),
            &self.goal_frames,
            &self.angles,
            self.selected_joint,
            self.hovered_joint,
            active_dof,
            self.seat,
            Some(&self.body),
        )
    }

    /// 导出当前布形存档记录。
    pub fn save_archive(&self) -> ClothArchiveRecord {
        let mut flat = Vec::with_capacity(self.solver.positions().len() * 3);
        for p in self.solver.positions() {
            flat.extend_from_slice(p);
        }
        ClothArchiveRecord {
            version: CLOTH_ARCHIVE_VERSION,
            pattern_hash: self.pattern_hash(),
            options: GarmentOptionsSnapshot {
                kind: self.config.kind,
                upper_figure: self.config.upper_figure,
                shirt_fit: self.config.shirt_fit,
                shirt_sleeve: self.config.shirt_sleeve,
                unbuttoned: self.config.unbuttoned,
                pleated_length_cm: self.config.pleated_length_cm,
                tuning: self.config.tuning,
            },
            preset_id: self.preset_id.clone(),
            seat_preset_id: self.seat_preset_id.clone(),
            angles: self.angles.to_vec(),
            wind: self.wind,
            positions: flat,
        }
    }

    /// 校验并恢复布形存档（拒绝哈希不匹配、顶点数不符或含 NaN/Inf 的坏数据），同步重建接触、细分曲面与辅料。
    pub fn load_archive(&mut self, record: &ClothArchiveRecord) -> Result<(), ClothArchiveError> {
        record.validate_self()?;
        let mut new_cfg = GarmentBuildConfig {
            kind: record.options.kind,
            upper_figure: record.options.upper_figure,
            shirt_fit: record.options.shirt_fit,
            shirt_sleeve: record.options.shirt_sleeve,
            unbuttoned: record.options.unbuttoned,
            pleated_length_cm: record
                .options
                .pleated_length_cm
                .clamp(PLEATED_LENGTH_MIN_CM, PLEATED_LENGTH_MAX_CM),
            tuning: record.options.tuning,
        };
        new_cfg.pleated_length_cm = new_cfg
            .pleated_length_cm
            .clamp(PLEATED_LENGTH_MIN_CM, PLEATED_LENGTH_MAX_CM);

        // 先在候选 TailoredRig 上校验 pattern_hash 与顶点数，防止坏存档污染当前会话
        let candidate_rig = TailoredRig::with_substep_dt(new_cfg, SUBSTEP_DT);
        record.validate_for_pattern(
            candidate_rig.topology.pattern_hash,
            candidate_rig.sewn_mesh.positions.len(),
        )?;

        let need_rebuild = self.config.kind != new_cfg.kind
            || self.config.upper_figure != new_cfg.upper_figure
            || self.config.shirt_fit != new_cfg.shirt_fit
            || self.config.shirt_sleeve != new_cfg.shirt_sleeve
            || self.config.pleated_length_cm != new_cfg.pleated_length_cm
            || self.pattern_hash() != candidate_rig.topology.pattern_hash;

        if need_rebuild {
            self.config = new_cfg;
            self.rig = candidate_rig;
            self.legacy_pattern = self.rig.to_legacy_cloth_pattern();
            let topo = build_topology_for_rig(&self.rig);
            self.solver = build_solver_for_topo(&topo, self.prefer_gpu);
            self.contacts = BodyContacts::new(
                &self.rig.effective_pinned,
                self.rig.fabric.thickness,
                topo.self_distance,
            );
            let n = self.rig.sewn_mesh.positions.len();
            self.push_buf = vec![[0.0; 3]; n];
            self.carried_sub_buf = vec![[0.0; 3]; n];
            self.prepare_standing();
        } else {
            self.set_unbuttoned_mask(new_cfg.unbuttoned);
            self.set_tuning(new_cfg.tuning);
        }

        self.preset_id = record.preset_id.clone();
        self.seat_preset_id = record.seat_preset_id.clone();
        self.seat = record.seat_preset_id.as_deref().and_then(preset_seat);
        self.angles.copy_from_slice(&record.angles);
        self.target_angles = self.angles;
        self.wind = record.wind;

        let mode = self.support_mode();
        let posed = torso_forward_kinematics(self.figure(), &self.angles, mode);
        self.reset_pose_to(&posed);
        self.goal_frames = posed.clone();
        self.route.push(posed.clone());

        let restored: Vec<[f32; 3]> = record
            .positions
            .chunks_exact(3)
            .map(|c| [c[0], c[1], c[2]])
            .collect();
        self.solver.set_positions(&restored);
        self.solver.reset(posed.stool, true);
        let _ = self
            .rig
            .pull_solver_anchors(&posed, self.solver.positions());
        self.contacts.find(
            &self.body,
            self.solver.positions(),
            self.solver.velocities(),
            0.0,
            0.0,
        );
        self.rig.update(
            self.solver.positions(),
            &self.body,
            &self.frames,
            &self.contacts.touched,
        );
        self.rest_detector.asleep = true;
        Ok(())
    }

    /// 打包 WebGPU `"MRCL"` 二进制布料缓冲。
    pub fn export_webgpu_blob(&self) -> Vec<u8> {
        self.solver.export_webgpu_blob()
    }

    /// 接收外部计算后端（如 WebGPU Cloth Compute）回传的顶点世界位置并同步细分曲面与辅料。
    pub fn apply_external_positions(&mut self, positions: &[[f32; 3]]) -> bool {
        if positions.len() != self.rig.sewn_mesh.positions.len() {
            return false;
        }
        if !positions
            .iter()
            .all(|p| p[0].is_finite() && p[1].is_finite() && p[2].is_finite())
        {
            return false;
        }
        self.solver.set_state(positions, None);
        self.contacts.find(
            &self.body,
            self.solver.positions(),
            self.solver.velocities(),
            0.0,
            0.0,
        );
        self.rig.update(
            self.solver.positions(),
            &self.body,
            &self.frames,
            &self.contacts.touched,
        );
        self.rest_detector.observe(self.solver.positions());
        true
    }
}

// ============================================================================
// 单元测试（覆盖全部 6 款 1:1 制版成衣、prepare_standing、Metal GPU vs CPU、坐姿入座、解扣、拽布/Gizmo、存档校验）
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handref::render::{DEFAULT_CAMERA_FILL, fit_camera_to_points};
    use crate::handref::types::TORSO_ANGLE_COUNT;

    fn assert_positions_healthy(positions: &[[f32; 3]], label: &str) {
        assert!(!positions.is_empty(), "{label}: positions empty");
        for (i, p) in positions.iter().enumerate() {
            assert!(
                p[0].is_finite() && p[1].is_finite() && p[2].is_finite(),
                "{label}: NaN/Inf at vertex {i}: {p:?}"
            );
            assert!(
                p[0].abs() < 3.0 && p[1] > -1.0 && p[1] < 3.0 && p[2].abs() < 3.0,
                "{label}: diverged vertex {i}: {p:?}"
            );
        }
    }

    #[test]
    fn legs_glb_and_json_loaded_accurately() {
        let legs = LegMesh::load_default().expect("legs.glb 应能从内置压缩包成功解析");
        assert_eq!(legs.rest_positions.len(), 2912, "legs.glb 顶点数应为 2912");
        assert_eq!(legs.indices.len(), 5652 * 3, "legs.glb 三角形数应为 5652");
        assert_eq!(legs.joints.len(), 2912);
        assert_eq!(legs.weights.len(), 2912);
        for w in &legs.weights {
            let sum: f32 = w.iter().sum();
            assert!(sum > 0.95 && sum <= 1.05, "归一化权重和异常: {w:?}");
            for &v in w {
                assert!((0.0..=1.0).contains(&v));
            }
        }
        let lower = lower_figure();
        assert!(lower.grounded);
        assert!(!lower.primitives.is_empty());
        assert!(!lower.support.is_empty());
        assert_eq!(
            lower_leg_contours().len(),
            2,
            "legs.json 应包含左右两腿轮廓点云"
        );
        let seat_sit = preset_seat("sit").expect("sit 预设应有固定坐板座位");
        assert!(seat_sit.board && seat_sit.stool > 0.2);
        let seat_kt = preset_seat("kneesTogether").expect("kneesTogether 预设应有固定圆凳座位");
        assert!(!seat_kt.board && seat_kt.stool > 0.2);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn metal_gpu_backend_available_on_macos() {
        assert!(
            is_native_gpu_cloth_available(),
            "macOS 上 Metal GPU Compute 布料后端应可用"
        );
        assert_eq!(native_gpu_cloth_backend_name(), "Metal");
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn wgpu_backend_available_on_windows() {
        assert!(
            is_native_gpu_cloth_available(),
            "Windows 硬件 GPU 机上 wgpu 布料计算后端应可用"
        );
        assert!(matches!(
            native_gpu_cloth_backend_name(),
            "DX12" | "Vulkan" | "OpenGL"
        ));
    }

    #[test]
    fn all_six_garments_gpu_and_cpu_parity_and_stability() {
        let all_kinds = [
            GarmentKind::Shirt,
            GarmentKind::Coat,
            GarmentKind::Down,
            GarmentKind::Pleated,
            GarmentKind::Skirt,
            GarmentKind::Trousers,
        ];
        for kind in all_kinds {
            let mut cfg = GarmentBuildConfig::default();
            cfg.kind = kind;
            cfg.tuning = FabricTuning {
                stiffness: 1.0,
                sharpness: FabricParams::for_kind(kind).sharpness,
            };
            let mut gpu_sess = GarmentSession::new_with_backend(cfg, true);
            let mut cpu_sess = GarmentSession::new_with_backend(cfg, false);

            #[cfg(target_os = "macos")]
            {
                assert!(
                    gpu_sess.is_using_gpu(),
                    "{kind:?} 应在 macOS 上启用 Metal GPU"
                );
                assert_eq!(gpu_sess.active_backend_name(), "Metal");
            }
            #[cfg(target_os = "windows")]
            {
                assert!(gpu_sess.is_using_gpu(), "{kind:?} 应在 Windows 上启用 wgpu");
                assert_eq!(
                    gpu_sess.active_backend_name(),
                    native_gpu_cloth_backend_name()
                );
            }
            assert_eq!(cpu_sess.active_backend_name(), "CPU (Rayon)");

            // 切换到典型动态姿势 + 风力
            if kind.is_upper() {
                gpu_sess.set_preset("akimbo");
                cpu_sess.set_preset("akimbo");
            } else {
                gpu_sess.set_preset("sit");
                cpu_sess.set_preset("sit");
                let w = WindConfig {
                    speed: 2.5,
                    azimuth_deg: 90.0,
                    held: false,
                };
                gpu_sess.set_wind(w);
                cpu_sess.set_wind(w);
            }

            let started_on_gpu = gpu_sess.is_using_gpu();
            gpu_sess.step_frames(18, 1.0 / 60.0);
            assert_eq!(
                gpu_sess.is_using_gpu(),
                started_on_gpu,
                "{kind:?} 求解中途退回 CPU"
            );
            cpu_sess.step_frames(18, 1.0 / 60.0);

            assert_positions_healthy(gpu_sess.cloth_positions(), &format!("{kind:?}-GPU"));
            assert_positions_healthy(cpu_sess.cloth_positions(), &format!("{kind:?}-CPU"));

            let gp = gpu_sess.cloth_positions();
            let cp = cpu_sess.cloth_positions();
            assert_eq!(gp.len(), cp.len());
            let mut sum_dist = 0.0f32;
            for (a, b) in gp.iter().zip(cp.iter()) {
                let dx = a[0] - b[0];
                let dy = a[1] - b[1];
                let dz = a[2] - b[2];
                sum_dist += (dx * dx + dy * dy + dz * dz).sqrt();
            }
            let mean_dist = sum_dist / gp.len() as f32;
            assert!(
                mean_dist < 0.055,
                "{kind:?} GPU vs CPU 平均偏差过大: {mean_dist:.4} m"
            );

            // 核验 1 阶 Loop 细分 RenderMesh 导出契约（缝线贴图、part_ids、double_sided & front_face_shadow_only）
            let meshes = gpu_sess.build_render_meshes();
            assert!(
                meshes.iter().any(|m| m.part_id == 1),
                "{kind:?} 缺少水密人台网格"
            );
            let fabric = meshes
                .iter()
                .find(|m| m.part_id >= 6)
                .expect("应包含 1 阶 Loop 细分成衣网格");
            assert!(fabric.double_sided);
            assert!(fabric.front_face_shadow_only);
            assert!(
                fabric.seam_texture.is_some(),
                "{kind:?} 缺少 4096px 缝线凹凸贴图"
            );
            assert!(
                fabric.part_ids.is_some(),
                "{kind:?} 缺少裁片逐顶点 part_ids"
            );
            assert!(
                fabric.positions.len() > gp.len() * 2,
                "{kind:?} 显示网格应已完成 1 阶 Loop 细分 ({} vs {})",
                fabric.positions.len(),
                gp.len()
            );
        }
    }

    #[test]
    fn garment_long_run_120_frames_and_variants_stable() {
        let mut sess = GarmentSession::new(GarmentBuildConfig {
            kind: GarmentKind::Shirt,
            upper_figure: UpperFigure::Female,
            shirt_fit: ShirtFit::Loose,
            shirt_sleeve: ShirtSleeve::Short,
            unbuttoned: 0b0000_0111, // 解开上面 3 颗扣（含第 1 颗领扣释放前领座）
            ..Default::default()
        });
        assert_eq!(sess.pattern().all_closures.len(), 7);
        assert_eq!(sess.rig().open_buttons.len(), 3);
        sess.set_preset("raise");
        sess.step_frames(60, 1.0 / 60.0);
        sess.set_preset("twist");
        sess.step_frames(60, 1.0 / 60.0);
        assert_positions_healthy(sess.cloth_positions(), "shirt-120-frames");

        // 验证动态解扣 / 扣回领扣无发散
        sess.set_unbuttoned_mask(0);
        sess.step_frames(15, 1.0 / 60.0);
        sess.set_unbuttoned_mask(0b0000_0011);
        sess.step_frames(25, 1.0 / 60.0);
        assert_positions_healthy(sess.cloth_positions(), "shirt-dynamic-unbutton");

        // 验证百褶裙长度 30..=85 cm 可调及入座
        sess.set_garment_kind(GarmentKind::Pleated);
        sess.set_pleated_length_cm(75);
        assert_eq!(sess.config.pleated_length_cm, 75);
        sess.set_preset("sit");
        sess.settle_pose_transition(75);
        assert_positions_healthy(sess.cloth_positions(), "pleated-75cm-sit");
    }

    #[test]
    fn cloth_drag_and_joint_gizmo_hit_test() {
        let mut sess = GarmentSession::new(GarmentBuildConfig::default());
        let (w, h) = (800u32, 600u32);
        let probe_cam = HandRefCamera {
            eye: [0.0, 0.02, 1.2],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        };
        let camera = fit_camera_to_points(
            &probe_cam,
            &sess.framing_points(),
            w as f32 / h as f32,
            DEFAULT_CAMERA_FILL,
        );

        // 1. 屏幕中心命中衬衫正面（遮挡体防穿透后背）并拖拽
        assert!(
            sess.begin_cloth_drag(&camera, w, h, 400.0, 300.0),
            "屏幕中心应命中衬衫正面细分曲面"
        );
        let before = sess.cloth_positions().to_vec();
        sess.move_cloth_drag(&camera, w, h, 480.0, 270.0);
        sess.step_frames(8, 1.0 / 60.0);
        let max_move = sess
            .cloth_positions()
            .iter()
            .zip(before.iter())
            .map(|(a, b)| {
                ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
            })
            .fold(0.0f32, f32::max);
        assert!(
            max_move > 0.005,
            "拽布后应产生明显位移, max_move={max_move}"
        );
        sess.end_cloth_drag();

        // 2. 投影右肘控制点并执行 Gizmo 命中测试 + IK 拖拽 + 覆盖层生成
        let proj = ViewportProjector::from_camera(&camera, w, h);
        let elbow_screen = proj
            .project_body_point(sess.figure(), sess.goal_frames.p[torso::JOINT_ELBOW_R])
            .expect("右肘应在视口内");
        let hit = sess
            .begin_joint_drag(&camera, w, h, elbow_screen[0], elbow_screen[1])
            .expect("点击右肘屏幕投影位置应命中关节控制点");
        assert!(matches!(hit, TorsoGizmoHit::JointHandle { .. }));
        let ov = sess.build_gizmo_overlay(&camera, w, h);
        assert!(!ov.lines.is_empty(), "应包含骨骼连线");
        assert!(!ov.circles.is_empty(), "应包含关节点圆圈");
        assert!(!ov.polylines.is_empty(), "选中关节应包含活动极限弧线");

        let before_angles = sess.angles;
        assert!(sess.move_joint_drag(
            &camera,
            w,
            h,
            elbow_screen[0] - 40.0,
            elbow_screen[1] - 35.0
        ));
        assert_ne!(sess.angles, before_angles, "拖拽控制点后关节角应更新");
        sess.step_frames(4, 1.0 / 60.0);
        sess.end_joint_drag();
    }

    #[test]
    fn archive_save_load_hash_and_nan_validation() {
        let mut sess = GarmentSession::new(GarmentBuildConfig {
            kind: GarmentKind::Coat,
            ..Default::default()
        });
        sess.set_preset("hold");
        sess.step_frames(10, 1.0 / 60.0);

        let saved = sess.save_archive();
        let json = saved.to_json().expect("存档序列化应成功");
        let parsed = ClothArchiveRecord::from_json(&json).expect("存档反序列化应成功");

        // 正常恢复
        let mut sess2 = GarmentSession::new(GarmentBuildConfig::default());
        sess2.load_archive(&parsed).expect("合法存档应成功加载");
        assert_eq!(sess2.config.kind, GarmentKind::Coat);
        assert_eq!(sess2.cloth_positions().len(), sess.cloth_positions().len());

        // 哈希不匹配必须被拒绝
        let mut bad_hash = parsed.clone();
        bad_hash.pattern_hash ^= 0xDEAD_BEEF;
        let err = sess2.load_archive(&bad_hash).unwrap_err();
        assert!(matches!(err, ClothArchiveError::PatternHashMismatch { .. }));

        // 含 NaN 必须被拒绝
        let mut bad_nan = parsed.clone();
        bad_nan.positions[0] = f32::NAN;
        assert_eq!(
            bad_nan.validate_self(),
            Err(ClothArchiveError::InvalidFloatData)
        );

        // 关节数错误必须被拒绝
        let mut bad_angles = parsed;
        bad_angles.angles = vec![0.0; TORSO_ANGLE_COUNT - 1];
        assert!(matches!(
            bad_angles.validate_self(),
            Err(ClothArchiveError::AngleCountMismatch { .. })
        ));
    }

    #[test]
    fn webgpu_mrcl_blob_and_wgsl_valid() {
        let sess = GarmentSession::new_with_backend(GarmentBuildConfig::default(), false);
        let blob = sess.export_webgpu_blob();
        let hdr = parse_cloth_webgpu_header(&blob).expect("MRCL 头应可正常解析");
        assert_eq!(hdr.version, GPU_CLOTH_BLOB_VERSION);
        assert_eq!(hdr.vertex_count as usize, sess.cloth_positions().len());
        assert!(hdr.edge_count > 0 && hdr.hinge_count > 0);
        for entry in [
            "fn cloth_pull_fabric",
            "fn cloth_integrate",
            "fn cloth_solve_stretch",
            "fn cloth_solve_bend",
            "fn cloth_solve_buttons",
            "fn cloth_clear_hash",
            "fn cloth_build_hash",
            "fn cloth_solve_self_collision",
            "fn cloth_constrain",
            "fn cloth_update_velocity",
            "fn cloth_damp_internal",
        ] {
            assert!(
                CLOTH_WGSL_SOURCE.contains(entry),
                "WGSL 缺少计算入口 {entry}"
            );
        }
    }
}
