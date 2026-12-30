//! WebGPU objects stay on the browser thread, outside the shared engine state.
//! One working mesh is enough for the studio. Switching solvers reuploads the
//! last completed CPU state, never another garment's in-flight result.
use super::super::solver_cpu::{ClothStepInput, DriveMode, GRAVITY, RELEASE_STEPS};
use super::{UnifiedClothSolver as Solver, kernels, native::Cloth};
use crate::gpu_compute::Compute;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};

struct Context {
    gpu: Rc<Compute>,
    pipelines: Rc<[wgpu::ComputePipeline]>,
    mesh: Option<(Arc<()>, Cloth)>,
    readback: Option<wgpu::Buffer>,
}

thread_local! {
    static STARTED: Cell<bool> = const { Cell::new(false) };
    static DEVICE: RefCell<Option<Context>> = const { RefCell::new(None) };
}

pub async fn prepare() {
    if STARTED.replace(true) {
        return;
    }
    let Some(gpu) = Compute::new().await else {
        return;
    };
    if gpu.limits.max_storage_buffers_per_shader_stage < 8 {
        return;
    }
    gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let pipelines = kernels::compile(&gpu);
    if let Some(err) = gpu.device.pop_error_scope().await {
        log::warn!("WebGPU 布料管线初始化失败 {err}");
        return;
    }
    if let Some(pipelines) = pipelines {
        DEVICE.set(Some(Context {
            gpu: Rc::new(gpu),
            pipelines: pipelines.into(),
            mesh: None,
            readback: None,
        }));
    }
}

pub(super) struct WebSolver {
    enabled: bool,
    pub(super) active: bool,
    mesh: Option<Arc<()>>,
}

impl WebSolver {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            active: false,
            mesh: None,
        }
    }
    pub fn invalidate(&mut self) {
        self.active = false;
        self.mesh = None;
    }
}

pub(in crate::handref::garment) struct Ticket(Arc<AtomicU8>);

impl Ticket {
    pub(in crate::handref::garment) fn ready(&self) -> bool {
        self.0.load(Ordering::Acquire) != 0
    }
}

impl Solver {
    /// Resetting velocity after dressing or restoring a pose changes only
    /// vertex state. Keep the resident topology and the active backend.
    pub(super) fn sync_web_state(&self) -> Option<()> {
        let token = self.web.mesh.as_ref()?;
        DEVICE.with_borrow(|slot| {
            let ctx = slot.as_ref()?;
            let (id, mesh) = ctx.mesh.as_ref()?;
            if !Arc::ptr_eq(id, token) || ctx.readback.is_some() {
                return None;
            }
            mesh.upload_state(self)
        })
    }

    pub(in crate::handref::garment) fn submit_web(
        &mut self,
        input: &ClothStepInput<'_>,
        wake: fn(),
    ) -> Option<Ticket> {
        if !self.web.enabled {
            return None;
        }
        DEVICE.with_borrow_mut(|slot| {
            let ctx = slot.as_mut()?;
            if !ctx.gpu.ready() {
                return None;
            }
            let token = self.web.mesh.get_or_insert_with(|| Arc::new(())).clone();
            if !ctx
                .mesh
                .as_ref()
                .is_some_and(|(id, _)| Arc::ptr_eq(id, &token))
            {
                ctx.mesh = None;
                ctx.readback = None;
                ctx.mesh = Some((
                    token,
                    Cloth::create(self, ctx.gpu.clone(), ctx.pipelines.clone())?,
                ));
            }
            let drive = input
                .grip
                .filter(|g| !g.items.is_empty())
                .map(|_| DriveMode::Grab);
            let params = self.prepare_gpu_step(input, GRAVITY, drive);
            let buf = ctx.mesh.as_mut()?.1.submit(self, &params)?;
            let done = Arc::new(AtomicU8::new(0));
            let response = done.clone();
            buf.slice(..).map_async(wgpu::MapMode::Read, move |status| {
                response.store(if status.is_ok() { 1 } else { 2 }, Ordering::Release);
                wake();
            });
            ctx.readback = Some(buf);
            Some(Ticket(done))
        })
    }

    pub(in crate::handref::garment) fn complete_web(
        &mut self,
        input: &ClothStepInput<'_>,
        ticket: Ticket,
    ) {
        let result = DEVICE.with_borrow_mut(|slot| {
            let ctx = slot.as_mut()?;
            if !Arc::ptr_eq(self.web.mesh.as_ref()?, &ctx.mesh.as_ref()?.0) {
                return None;
            }
            let buf = ctx.readback.take()?;
            let state = ticket.0.load(Ordering::Acquire);
            if state != 1 || !ctx.gpu.ready() {
                // Save/export can request completion before mapAsync. Dropping
                // this mesh detaches its callback from any later submission.
                ctx.mesh = None;
                return None;
            }
            let ok = Cloth::apply(self, &buf.slice(..).get_mapped_range());
            buf.unmap();
            ok
        });
        if result.is_some() {
            self.web.active = true;
            if !self.gpu_button_pulls.is_empty() {
                self.cpu.set_release_step(
                    (self.cpu.release_step() + input.substeps).min(RELEASE_STEPS),
                );
            }
            self.cpu.apply_gpu_readback_metadata(
                input.planes,
                &self.out_touched_raw,
                input.stool_to,
            );
        } else {
            self.web.invalidate();
            self.cpu.step(input);
        }
    }
}
