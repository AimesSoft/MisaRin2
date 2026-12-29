//! 工作台只保留最近一次线稿。机位不变且主光方向开始变化时，
//! 再按需记录可见三角形与墨量。转镜头、改姿势和导出均不分配这份缓存。
use super::{
    AnimeLightingPreset, AnimePoseAsset, AnimePoseRenderParams, AnimeRenderMode,
    composite_studio_overlays, lineart::Relight, render_anime_pose_studio_rgba, render_pose_frame,
    resolve_anime_lighting,
};
use crate::anime_pose_ik::AnimePoseGizmoOverlay;
use glam::Vec3;
use std::sync::{Arc, Weak};

#[derive(Default)]
pub struct AnimePoseStudioRenderer {
    last: Option<Preview>,
}

struct Preview {
    asset: Weak<AnimePoseAsset>,
    size: (u32, u32),
    params: AnimePoseRenderParams,
    light: Option<Vec3>,
    clean: Vec<u8>,
    relight: Option<Relight>,
}

impl AnimePoseStudioRenderer {
    pub fn has_preview(&self) -> bool {
        self.last.is_some()
    }

    pub fn render(
        &mut self,
        asset: &Arc<AnimePoseAsset>,
        params: &AnimePoseRenderParams,
        w: u32,
        h: u32,
        reference: Option<(&[u8], u32, u32, f32)>,
        gizmo: Option<&AnimePoseGizmoOverlay>,
    ) -> Vec<u8> {
        let (w, h) = (w.clamp(32, 4096), h.clamp(32, 4096));
        // 缓存仅供工作台实时视口使用，限制与工作台尺寸上限一致。
        if params.render_mode != AnimeRenderMode::LineArt || w > 1200 || h > 1200 {
            self.last = None;
            return render_anime_pose_studio_rgba(asset, params, w, h, reference, gizmo);
        }
        // 线稿的所有光照输入最终只通过主光方向生效。保留其余参数，
        // 尤其是与灯光一起下发的视场角，防止错误复用上一机位的墨线。
        let key = AnimePoseRenderParams {
            lighting_preset: AnimeLightingPreset::Sun,
            sun_time_hours: 0.0,
            sun_azimuth_offset_deg: 0.0,
            light_azimuth_deg: 0.0,
            light_elevation_deg: 0.0,
            follow_camera_light: false,
            ambient_strength: 0.0,
            rim_strength: 0.0,
            cel_threshold: 0.0,
            ..params.clone()
        };
        let light = params.line_shade.then(|| {
            let (camera, _, _) = AnimePoseAsset::camera_matrices(params, w as f32 / h as f32);
            let direction = (camera - params.camera_target()).normalize_or_zero();
            resolve_anime_lighting(params, direction).key_dir
        });
        let identity = Arc::downgrade(asset);
        let hit = self.last.as_mut().filter(|last| {
            last.size == (w, h) && last.asset.ptr_eq(&identity) && last.params == key
        });
        let preview = if let Some(previous) = hit {
            if previous.light != light {
                if let (Some(surface), Some(dir)) = (&previous.relight, light) {
                    surface.draw(asset, dir, &mut previous.clean);
                } else {
                    previous.clean =
                        render_pose_frame(asset, params, w, h, Some(&mut previous.relight));
                }
                previous.light = light;
            }
            previous
        } else {
            self.last = None;
            self.last.insert(Preview {
                asset: identity,
                size: (w, h),
                params: key,
                light,
                clean: render_pose_frame(asset, params, w, h, None),
                relight: None,
            })
        };
        // 叠影和骨骼可以单独移动，始终在当前干净底图的副本上绘制。
        composite_studio_overlays(preview.clean.clone(), w, h, reference, gizmo)
    }
}
