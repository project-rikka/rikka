mod host;

use rikka_renderer::{Error, Node, Renderer, Scene};
use rikka_types::{Color, Rect};

use host::{Host, SIDE};

const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * SIDE + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

fn transparent_scene() -> Scene {
    let mut scene = Scene::new();
    scene.set_background(Color::TRANSPARENT);
    scene
}

#[test]
fn external_draw_keeps_the_host_image_beneath_the_scene() {
    let _gpu = rikka_test_renderer::lock_gpu();
    let host = Host::new();
    host.paint_halves(GREEN, GREEN);
    let mut renderer = Renderer::new(
        &rikka_gpu::Gpu::builder()
            .external(host.device())
            .build()
            .unwrap(),
    )
    .unwrap();
    let mut target = renderer.create_external_target();
    let mut scene = transparent_scene();
    let half = SIDE as f32 / 2.0;
    scene
        .insert(Node::rect(Rect::new(0.0, 0.0, half, SIDE as f32)).fill(Color::rgb(1.0, 0.0, 0.0)));

    renderer
        .draw(&mut scene, unsafe { target.onto(host.image()) })
        .unwrap();
    let pixels = host.read();

    assert_eq!(pixel(&pixels, 4, 8), [255, 0, 0, 255], "the scene draws");
    assert_eq!(
        pixel(&pixels, SIDE - 4, 8),
        [0, 255, 0, 255],
        "the host image stays beside it"
    );

    host.paint_halves(GREEN, GREEN);
    renderer
        .draw(&mut scene, unsafe { target.onto(host.image()) })
        .unwrap();
    let again = host.read();
    assert_eq!(
        pixel(&again, 4, 8),
        [255, 0, 0, 255],
        "an unchanged scene draws again over a new frame"
    );
}

#[test]
fn external_device_without_the_needed_features_is_refused() {
    let _gpu = rikka_test_renderer::lock_gpu();
    let host = Host::new();
    let refused = rikka_gpu::Gpu::builder()
        .external(host.bare_device())
        .build()
        .and_then(|gpu| Renderer::new(&gpu));
    assert!(
        matches!(refused, Err(Error::Unsupported(_))),
        "a device created without descriptor indexing cannot be drawn with"
    );
}
