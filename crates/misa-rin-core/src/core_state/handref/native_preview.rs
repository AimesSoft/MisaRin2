//! 交互帧和完整静帧各有一条队列和一条消费线程，重绘静帧不会阻塞 GPU 预览。
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

#[cfg(test)]
use misa_rin_protocol::misarin::HandRefSubject;

use super::preview::PreviewDevice;
use super::{CoreState, HandRefRenderJob, PREVIEW_IDLE_MS, encode_png_rgba};
use crate::{mem_images, native_bridge};

#[derive(Default)]
struct Jobs {
    pending: VecDeque<Arc<HandRefRenderJob>>,
    refine: VecDeque<(Instant, Arc<HandRefRenderJob>)>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

impl Jobs {
    fn enqueue(&mut self, job: HandRefRenderJob) {
        self.refine
            .retain(|(_, f)| f.viewport_id != job.viewport_id);
        // 连续操作中的视口原位替换，消费后才重新排到队尾，避免其他悬浮窗饥饿。
        let next = Arc::new(job);
        if let Some(slot) = self
            .pending
            .iter_mut()
            .find(|f| f.viewport_id == next.viewport_id)
        {
            *slot = next;
        } else {
            self.pending.push_back(next);
        }
    }

    fn may_publish(&self, job: &HandRefRenderJob, generation: u64, refine: bool) -> bool {
        !self.shutdown
            && (job.generation == generation
                || (!refine
                    && self
                        .pending
                        .iter()
                        .any(|next| job.followed_by(next, generation))))
    }
}

#[derive(Default)]
pub(crate) struct HandRefAsyncWorker {
    jobs: Mutex<Jobs>,
    cv: Condvar,
}

impl HandRefAsyncWorker {
    pub(crate) fn new() -> Arc<Self> {
        let worker = Arc::new(Self::default());
        for (name, refine) in [("misarin-handref", false), ("misarin-handref-still", true)] {
            let bg = Arc::clone(&worker);
            std::thread::Builder::new()
                .name(name.into())
                .spawn(move || bg.run(refine))
                .expect("启动 HandRef 预览线程失败");
        }
        worker
    }

    fn run(&self, refine: bool) {
        let mut gpu = PreviewDevice::default();
        while let Some((job, weak)) = self.next(refine) {
            if !weak.upgrade().is_some_and(|core| {
                let state = core.lock().unwrap_or_else(|p| p.into_inner());
                if refine {
                    job.is_current(&state)
                } else {
                    job.active_generation(&state).is_some()
                }
            }) {
                continue;
            }
            let preview = if !refine {
                pollster::block_on(gpu.render(&job))
            } else {
                None
            };
            let interactive = preview.is_some();
            let rgba = preview.unwrap_or_else(|| job.scene.render_rgba(job.width, job.height));
            let Some(frame) = native_bridge::prepare_viewport3d_rgba(
                &job.viewport_id,
                job.width,
                job.height,
                rgba,
            ) else {
                continue;
            };
            let Some(core) = weak.upgrade() else { return };
            let revision = {
                // 与主线程入队保持相同锁序。代数校验和提交在同一临界区完成，
                // 即使新任务已出队、仍在 GPU 上绘制，旧静帧也不能覆盖它。
                let mut state = core.lock().unwrap_or_else(|p| p.into_inner());
                let Some(generation) = job.active_generation(&state) else {
                    continue;
                };
                let mut jobs = self.jobs.lock().unwrap_or_else(|p| p.into_inner());
                if !jobs.may_publish(&job, generation, refine) {
                    continue;
                }
                if interactive && generation == job.generation {
                    let due = Instant::now() + Duration::from_millis(PREVIEW_IDLE_MS.into());
                    jobs.refine.push_back((due, Arc::clone(&job)));
                    self.cv.notify_all();
                }
                job.update_picking(&mut state);
                frame.publish()
            };
            if !interactive {
                init_fallback(&core, &job, revision);
            }
        }
    }

    fn next(&self, refine: bool) -> Option<(Arc<HandRefRenderJob>, Weak<Mutex<CoreState>>)> {
        let mut jobs = self.jobs.lock().unwrap_or_else(|p| p.into_inner());
        while !jobs.shutdown {
            if refine {
                if let Some((due, _)) = jobs.refine.front() {
                    let wait = due.saturating_duration_since(Instant::now());
                    if wait.is_zero() {
                        let (_, job) = jobs.refine.pop_front()?;
                        return Some((job, jobs.core.clone()));
                    }
                    jobs = self
                        .cv
                        .wait_timeout(jobs, wait)
                        .unwrap_or_else(|p| p.into_inner())
                        .0;
                    continue;
                }
            } else if let Some(job) = jobs.pending.pop_front() {
                return Some((job, jobs.core.clone()));
            }
            jobs = self.cv.wait(jobs).unwrap_or_else(|p| p.into_inner());
        }
        None
    }

    pub(crate) fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        self.jobs.lock().unwrap_or_else(|p| p.into_inner()).core = core;
    }

    pub(super) fn enqueue(&self, job: HandRefRenderJob) {
        self.jobs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .enqueue(job);
        self.cv.notify_all();
    }

    pub(crate) fn shutdown(&self) {
        self.jobs.lock().unwrap_or_else(|p| p.into_inner()).shutdown = true;
        self.cv.notify_all();
    }
}

// 原生视口直接订阅帧版本，协议图像只需初始化一次。编码不占用 CoreState 锁。
fn init_fallback(core: &Mutex<CoreState>, job: &HandRefRenderJob, revision: u64) {
    let needs_init = |state: &CoreState| {
        job.is_current(state)
            && if let Some(id) = &job.card_id {
                state
                    .floating_cards
                    .iter()
                    .find(|c| &c.id == id)
                    .is_some_and(|c| {
                        c.viewport_revision == 0
                            || mem_images::is_blank_placeholder(&c.viewport_url)
                    })
            } else {
                state.handref_state.studio_viewport_revision == 0
                    || mem_images::is_blank_placeholder(&state.handref_state.studio_viewport_url)
            }
    };
    if !needs_init(&core.lock().unwrap_or_else(|p| p.into_inner())) {
        return;
    }
    let Some(frame) = native_bridge::read_viewport3d_frame(&job.viewport_id)
        .filter(|frame| frame.revision == revision)
    else {
        return;
    };
    let png = encode_png_rgba(&frame.rgba, frame.width, frame.height).ok();
    let mut state = core.lock().unwrap_or_else(|p| p.into_inner());
    if !needs_init(&state) {
        return;
    }
    if let Some(id) = &job.card_id {
        if let Some(card) = state.floating_cards.iter_mut().find(|c| &c.id == id) {
            card.viewport_revision = revision as i64;
            if let Some(png) = png {
                card.viewport_url = mem_images::put_png(&format!("vp3d/{}", job.viewport_id), png);
            }
        }
    } else {
        state.handref_state.studio_viewport_revision = revision as i64;
        if let Some(png) = png {
            state.handref_state.studio_viewport_url =
                mem_images::put_png("vp3d/handref_studio", png);
        }
    }
    state.bridge_mutated = true;
    drop(state);
    native_bridge::wake_ui();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handref_host::HandRefRenderScene;

    fn request(id: &str, generation: u64) -> HandRefRenderJob {
        HandRefRenderJob {
            viewport_id: id.to_owned(),
            card_id: None,
            garment: None,
            subject: HandRefSubject::Upper,
            scene: HandRefRenderScene {
                meshes: Default::default(),
                camera: Default::default(),
                light: Default::default(),
                shading: Default::default(),
                overlay: None,
            },
            width: 800,
            height: 600,
            generation,
        }
    }

    #[test]
    fn handref_stale_refinement_cannot_overwrite_a_dequeued_preview() {
        let mut jobs = Jobs::default();
        let old = request("studio", 1);
        jobs.enqueue(request("studio", 2));
        assert!(jobs.may_publish(&old, 2, false));
        assert!(!jobs.may_publish(&old, 2, true));
        let in_flight = jobs.pending.pop_front().unwrap();
        assert!(!jobs.may_publish(&old, 2, true));
        assert!(jobs.may_publish(&in_flight, 2, false));
        jobs.shutdown = true;
        assert!(!jobs.may_publish(&in_flight, 2, false));
    }

    #[test]
    fn handref_queue_coalesces_without_reordering_or_crossing_subjects() {
        let mut jobs = Jobs::default();
        let old = request("studio", 1);
        jobs.refine
            .push_back((Instant::now(), Arc::new(request("studio", 1))));
        jobs.enqueue(request("studio", 2));
        jobs.enqueue(request("card", 1));
        let mut hands = request("studio", 3);
        hands.subject = HandRefSubject::Hands;
        jobs.enqueue(hands);
        assert!(jobs.refine.is_empty());
        assert_eq!(jobs.pending.len(), 2);
        assert!(!jobs.may_publish(&old, 3, false));
        assert_eq!(jobs.pending.pop_front().unwrap().generation, 3);
        jobs.enqueue(request("studio", 4));
        assert_eq!(jobs.pending.front().unwrap().viewport_id, "card");
    }
}
