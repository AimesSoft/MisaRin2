//! 跨平台预览的视口有效性判断与设备生命周期。
use misa_rin_creative::handref::render::gpu::PreviewGpu;
use misa_rin_protocol::misarin::DialogKind;

use super::{CoreState, HandRefRenderJob};

impl HandRefRenderJob {
    pub(super) fn update_picking(&self, core: &mut CoreState) {
        if self.card_id.is_none() {
            core.handref_host
                .garment_mut()
                .set_displayed(self.garment.clone());
        }
    }

    /// 请求出队后仍在绘制，必须以宿主当前代数为准。关闭视口、切换主体后旧请求直接失效。
    pub(super) fn active_generation(&self, core: &CoreState) -> Option<u64> {
        if let Some(id) = &self.card_id {
            let card = core.handref_scenes.get(id)?;
            if card.subject == self.subject {
                return core.handref_card_gens.get(id).copied();
            }
        } else if core.active_dialog == DialogKind::HandRefStudio
            && core.handref_state.subject == self.subject
        {
            return Some(core.handref_studio_gen);
        }
        None
    }

    pub(super) fn is_current(&self, core: &CoreState) -> bool {
        self.active_generation(core) == Some(self.generation)
    }

    /// 连续输入快于 GPU 回读时，可以显示刚完成的预览，前提是下一帧还在排队。
    pub(super) fn followed_by(&self, next: &Self, current: u64) -> bool {
        self.viewport_id == next.viewport_id
            && self.subject == next.subject
            && (self.width, self.height) == (next.width, next.height)
            && next.generation == current
    }
}

#[derive(Default)]
pub(super) struct PreviewDevice {
    gpu: Option<PreviewGpu>,
    unavailable: bool,
}

impl PreviewDevice {
    pub(super) async fn render(&mut self, job: &HandRefRenderJob) -> Option<Vec<u8>> {
        if self.unavailable {
            return None;
        }
        let first_frame = self.gpu.is_none();
        if first_frame {
            match PreviewGpu::new().await {
                Ok(gpu) => {
                    log::info!("HandRef GPU 预览后端 {}", gpu.backend());
                    self.gpu = Some(gpu);
                }
                Err(err) => {
                    log::warn!("HandRef GPU 初始化失败，使用软件渲染：{err}");
                    self.unavailable = true;
                    return None;
                }
            }
        }
        let scene = &job.scene;
        match self
            .gpu
            .as_mut()?
            .render(
                &scene.meshes,
                &scene.camera,
                &scene.light,
                &scene.shading,
                scene.overlay.as_ref(),
                (job.width, job.height),
            )
            .await
        {
            Ok(rgba) => Some(rgba),
            Err(err) => {
                // 运行中丢失的设备在下一次请求时重建。若新设备连首帧都无法完成，
                // 保留原软件渲染路径，避免每次拖动都重新初始化驱动和管线。
                log::warn!("HandRef GPU 预览失败，使用软件渲染：{err}");
                self.gpu = None;
                self.unavailable = first_frame;
                None
            }
        }
    }
}
