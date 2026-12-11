use std::sync::Arc;

use rikka_renderer::Renderer;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{Camera, Frame};
use rikka_sync::Mutex;
use rikka_types::Rect;
use rikka_ui::consume::{OffscreenConsumer, live_offscreens};
use rikka_ui::{OffscreenBuild, OffscreenRender};
use rikka_viewport::{SceneCtx, Viewport3d, ViewportScene};

const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Built { width: u32, height: u32 },
    Recorded(u32),
}

struct Logged {
    log: Arc<Mutex<Vec<Step>>>,
    drafts: u32,
    skips: bool,
}

impl ViewportScene for Logged {
    type Draft = u32;

    fn build(&mut self, ctx: SceneCtx<'_>) -> Option<u32> {
        self.log.lock().push(Step::Built {
            width: ctx.width,
            height: ctx.height,
        });
        self.drafts += 1;
        (!self.skips).then_some(self.drafts)
    }

    fn record(&mut self, draft: u32, _renderer: &mut Renderer) -> Option<Frame> {
        self.log.lock().push(Step::Recorded(draft));
        Some(Frame::new(Camera::look_at(
            Vec3::new(0.0, 0.0, 4.0),
            Vec3::ZERO,
            Vec3::Y,
            1.0,
            WIDTH as f32 / HEIGHT as f32,
            0.05,
        )))
    }
}

fn shown(viewport: &Viewport3d) -> Box<dyn OffscreenRender> {
    assert_eq!(
        viewport.drawn_at(
            Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
            WIDTH,
            HEIGHT
        ),
        None
    );
    live_offscreens()
        .into_iter()
        .find(|offscreen| offscreen.id() == viewport.id())
        .expect("a shown viewport is a live offscreen")
        .renderer()
}

#[test]
fn a_viewport_records_each_draft_once_after_building_it() {
    let mut renderer = rikka_test_renderer::renderer_3d("rikka-viewport-test")
        .expect("a Vulkan 1.3 device with the mesh feature set is required for these tests");
    let log = Arc::new(Mutex::new(Vec::new()));
    let viewport = Viewport3d::new();
    viewport.set_scene(Logged {
        log: Arc::clone(&log),
        drafts: 0,
        skips: false,
    });
    let mut render = shown(&viewport);
    let uploads = renderer.uploads();
    for _ in 0..2 {
        render.build(OffscreenBuild {
            gpu: renderer.gpu(),
            uploads: &uploads,
            width: WIDTH,
            height: HEIGHT,
        });
        assert!(render.record(&mut renderer).is_some());
    }
    render.record(&mut renderer);
    assert_eq!(
        *log.lock(),
        [
            Step::Built {
                width: WIDTH,
                height: HEIGHT
            },
            Step::Recorded(1),
            Step::Built {
                width: WIDTH,
                height: HEIGHT
            },
            Step::Recorded(2),
        ]
    );
}

#[test]
fn a_build_without_a_draft_records_nothing() {
    let mut renderer = rikka_test_renderer::renderer_3d("rikka-viewport-test")
        .expect("a Vulkan 1.3 device with the mesh feature set is required for these tests");
    let log = Arc::new(Mutex::new(Vec::new()));
    let viewport = Viewport3d::new();
    viewport.set_scene(Logged {
        log: Arc::clone(&log),
        drafts: 0,
        skips: true,
    });
    let mut render = shown(&viewport);
    let uploads = renderer.uploads();
    render.build(OffscreenBuild {
        gpu: renderer.gpu(),
        uploads: &uploads,
        width: WIDTH,
        height: HEIGHT,
    });
    assert_eq!(render.record(&mut renderer), None);
    assert_eq!(
        *log.lock(),
        [Step::Built {
            width: WIDTH,
            height: HEIGHT
        }]
    );
}
