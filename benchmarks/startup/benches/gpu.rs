use rikka_gpu::Gpu;
use rikka_renderer::Renderer;

const SAMPLES: usize = 7;
const NAME: &str = "startup-bench";

fn main() {
    startup_bench::run("device and renderer", SAMPLES, |sample| {
        let gpu = sample.time("app device (Gpu::build)", || {
            Gpu::builder().app_name(NAME).build().expect("a device")
        });
        let renderer = sample.time("app renderer (Renderer::new)", || {
            Renderer::new(&gpu).expect("a renderer")
        });
        drop(renderer);
        drop(gpu);
        let gpu = sample.time("shell device (video decode, compute)", || {
            Gpu::builder()
                .app_name(NAME)
                .video_decode()
                .compute_support()
                .build()
                .expect("a device")
        });
        sample.time("shell renderer", || {
            Renderer::new(&gpu).expect("a renderer")
        });
    });
}
