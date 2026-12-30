//! 工作台服装基准，只测引擎耗时，不包含窗口显示和交互队列。
//! cargo run --release -p misa-rin-creative --example handref_perf

use std::hint::black_box;
use std::time::Instant;

use misa_rin_creative::handref::{
    GarmentKind, HandRefCamera, HandRefLight, HandRefShading,
    garment::GarmentSession,
    render::{DEFAULT_CAMERA_FILL, fit_camera_to_points, orbit_camera, render_handref},
};

const SIZE: (u32, u32) = (1200, 980);
const SAMPLES: usize = 9;

fn median_ms<T>(mut run: impl FnMut(usize) -> T) -> f64 {
    // 首次调用预热缓存和线程池。只计时到结果就绪，释放输出缓冲区不计入耗时。
    drop(black_box(run(0)));
    let mut times = [0.0; SAMPLES];
    for (i, ms) in times.iter_mut().enumerate() {
        let start = Instant::now();
        let output = black_box(run(i + 1));
        *ms = start.elapsed().as_secs_f64() * 1000.0;
        drop(output);
    }
    times.sort_unstable_by(f64::total_cmp);
    times[SAMPLES / 2]
}

fn measure(name: &str, session: &mut GarmentSession) {
    let (w, h) = SIZE;
    // 与工作台默认的三分之四视角及自动取景一致。
    let camera = fit_camera_to_points(
        &HandRefCamera {
            eye: [0.5, 0.15, 0.8],
            target: [0.0; 3],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        },
        &session.framing_points(),
        w as f32 / h as f32,
        DEFAULT_CAMERA_FILL,
    );
    let meshes = session.build_render_meshes();
    let light = HandRefLight::default();
    let shading = HandRefShading::default();
    let view = |i: usize| orbit_camera(&camera, (i as f32 - 3.0) * 0.035, 0.0);
    let full = median_ms(|i| render_handref(&meshes, &view(i), &light, &shading, None, SIZE));
    println!("{name}  CPU 完整渲染 {full:.2} ms");
    #[cfg(not(target_family = "wasm"))]
    {
        use misa_rin_creative::handref::render::gpu::PreviewGpu;
        let mut gpu = pollster::block_on(PreviewGpu::new()).expect("初始化 GPU 预览失败");
        let preview = median_ms(|i| {
            let rgba =
                pollster::block_on(gpu.render(&meshes, &view(i), &light, &shading, None, SIZE))
                    .expect("GPU 预览渲染失败");
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            rgba
        });
        println!(
            "  {} 预览含回读 {preview:.2} ms  加速 {:.2} 倍",
            gpu.backend(),
            full / preview
        );
    }

    let (x, y) = (w as f32 * 0.5, h as f32 * 0.5);
    let pick = median_ms(|_| {
        assert!(
            session.begin_cloth_drag(&camera, w, h, x, y),
            "{name} 拾取失败"
        );
        session.end_cloth_drag();
    });
    assert!(session.begin_cloth_drag(&camera, w, h, x, y));
    let step = median_ms(|i| {
        let offset = i as f32;
        session.move_cloth_drag(&camera, w, h, x + 3.0 * offset, y - 2.0 * offset);
        session.step_frame(1.0 / 60.0);
    });
    session.end_cloth_drag();

    println!(
        "  布料后端 {}  拾取 {pick:.2} ms  拖布同步步进 {step:.2} ms",
        session.active_backend_name()
    );
}

fn main() {
    println!("工作台 {}×{}，预热后取 {SAMPLES} 次中位数", SIZE.0, SIZE.1);
    let mut session = GarmentSession::new(Default::default());
    measure("衬衫", &mut session);
    session.set_garment_kind(GarmentKind::Pleated);
    measure("百褶裙", &mut session);
}
