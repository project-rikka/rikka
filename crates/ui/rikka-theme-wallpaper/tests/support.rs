use rikka_gpu::Compute;
use rikka_picture::SharedGpu;
use rikka_test_renderer::TestRenderer;

pub(crate) struct Published {
    compute: Compute,
    _renderer: TestRenderer,
}

impl Drop for Published {
    fn drop(&mut self) {
        self.compute
            .wait_idle()
            .expect("the wallpaper's GPU work finishes");
    }
}

pub(crate) fn publish_gpu() -> Published {
    let renderer = rikka_test_renderer::compute_renderer("rikka-theme-wallpaper")
        .expect("a Vulkan 1.3 device with compute is required for these tests");
    let compute = renderer
        .gpu()
        .compute()
        .expect("the test device can run compute work");
    SharedGpu::publish_compute(compute.clone());
    Published {
        compute,
        _renderer: renderer,
    }
}
