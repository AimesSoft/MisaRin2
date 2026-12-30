//! WebGPU 预览通过视口现有的 RAF 轮询显示。仅最终静帧需要编码 PNG、同步协议状态。

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Mutex, Weak};

use js_sys::{Function, Promise};
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::preview::PreviewDevice;
use super::{CoreState, HandRefRenderJob, PREVIEW_IDLE_MS};
use crate::{clock::now_monotonic_ms, mem_images, native_bridge};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = setTimeout)]
    fn set_timeout(callback: &Function, millis: u32);
}

struct Frame {
    job: HandRefRenderJob,
    core: Weak<Mutex<CoreState>>,
}

impl Frame {
    fn is_current(&self) -> bool {
        self.core.upgrade().is_some_and(|core| {
            self.job
                .is_current(&core.lock().unwrap_or_else(|e| e.into_inner()))
        })
    }

    fn publish_preview(&self, before: u64, rgba: Vec<u8>) -> bool {
        let job = &self.job;
        let Some(core) = self.core.upgrade() else {
            return false;
        };
        let mut guard = core.lock().unwrap_or_else(|e| e.into_inner());
        let Some(generation) = job.active_generation(&guard) else {
            return false;
        };
        if native_bridge::viewport3d_revision(&job.viewport_id) != before {
            return false;
        }
        let current = generation == job.generation;
        if !current
            && !QUEUE.with_borrow(|queue| {
                queue.pending.iter().any(|next| {
                    next.core.ptr_eq(&self.core) && job.followed_by(&next.job, generation)
                })
            })
        {
            return false;
        }
        job.update_picking(&mut guard);
        native_bridge::publish_viewport3d_rgba(&job.viewport_id, job.width, job.height, rgba);
        current
    }

    fn finish(self) {
        if !self.is_current() {
            return;
        }
        let job = &self.job;
        let rgba = job.scene.render_rgba(job.width, job.height);
        let slot = if job.card_id.is_some() {
            format!("vp3d/{}", job.viewport_id)
        } else {
            "vp3d/handref_studio".to_owned()
        };
        let fallback = mem_images::put_rgba(&slot, &rgba, job.width, job.height);
        let Some(frame) =
            native_bridge::prepare_viewport3d_rgba(&job.viewport_id, job.width, job.height, rgba)
        else {
            return;
        };
        let Some(core) = self.core.upgrade() else {
            return;
        };
        {
            let mut guard = core.lock().unwrap_or_else(|e| e.into_inner());
            if !job.is_current(&guard) {
                return;
            }
            job.update_picking(&mut guard);
            let rev = frame.publish() as i64;
            if let Some(id) = &job.card_id {
                let Some(card) = guard.floating_cards.iter_mut().find(|c| c.id == *id) else {
                    return;
                };
                card.viewport_revision = rev;
                card.viewport_url = fallback;
            } else {
                guard.handref_state.studio_viewport_revision = rev;
                guard.handref_state.studio_viewport_url = fallback;
            }
            guard.bridge_mutated = true;
        }
        native_bridge::wake_ui();
    }
}

#[derive(Default)]
struct Queue {
    gpu: PreviewDevice,
    busy: bool,
    pending: VecDeque<Frame>,
    idle: VecDeque<(f64, Frame)>,
    timer_running: bool,
}

thread_local! {
    static QUEUE: RefCell<Queue> = RefCell::new(Queue::default());
}

pub(super) fn enqueue(job: HandRefRenderJob, core: Weak<Mutex<CoreState>>) {
    let start = QUEUE.with_borrow_mut(|queue| {
        queue
            .idle
            .retain(|(_, f)| f.job.viewport_id != job.viewport_id);
        let frame = Frame { job, core };
        if let Some(slot) = queue
            .pending
            .iter_mut()
            .find(|f| f.job.viewport_id == frame.job.viewport_id)
        {
            *slot = frame;
        } else {
            queue.pending.push_back(frame);
        }
        !std::mem::replace(&mut queue.busy, true)
    });
    if start {
        spawn_local(drain());
    }
}

async fn drain() {
    // 设备初始化和回读都需让出 JS 事件循环。这里只移出 GPU，不持有队列借用或核心锁。
    let mut gpu = QUEUE.with_borrow_mut(|queue| std::mem::take(&mut queue.gpu));
    while let Some(frame) = QUEUE.with_borrow_mut(|queue| queue.pending.pop_front()) {
        if !frame.is_current() {
            continue;
        }
        let before = native_bridge::viewport3d_revision(&frame.job.viewport_id);
        if let Some(rgba) = gpu.render(&frame.job).await {
            if frame.publish_preview(before, rgba) {
                schedule_refinement(frame);
            }
        } else {
            frame.finish();
        }
    }
    QUEUE.with_borrow_mut(|queue| {
        queue.gpu = gpu;
        queue.busy = false;
    });
}

fn schedule_refinement(frame: Frame) {
    let start = QUEUE.with_borrow_mut(|queue| {
        queue
            .idle
            .push_back((now_monotonic_ms() + f64::from(PREVIEW_IDLE_MS), frame));
        !std::mem::replace(&mut queue.timer_running, true)
    });
    if start {
        spawn_local(refine_when_idle());
    }
}

// 共用一个定时器。新输入直接移除对应静帧，避免为每次鼠标移动保留一份完整场景。
async fn refine_when_idle() {
    loop {
        let deadline = QUEUE.with_borrow(|queue| queue.idle.front().map(|(due, _)| *due));
        let Some(deadline) = deadline else {
            QUEUE.with_borrow_mut(|queue| queue.timer_running = false);
            return;
        };
        let wait = (deadline - now_monotonic_ms()).ceil() as u32;
        let timer = Promise::new(&mut |resolve, _| set_timeout(&resolve, wait));
        let _ = JsFuture::from(timer).await;
        let ready = QUEUE.with_borrow_mut(|queue| {
            queue
                .idle
                .pop_front_if(|(due, _)| *due <= now_monotonic_ms())
        });
        if let Some((_, frame)) = ready {
            frame.finish();
        }
    }
}
