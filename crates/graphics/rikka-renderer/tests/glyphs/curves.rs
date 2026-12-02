use rikka_renderer::{Node, OffscreenTarget, Scene};
use rikka_test_renderer::TestRenderer;
use rikka_text::{TextPaint, TextSpec};
use rikka_types::{Color, Rect};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 200;

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer("rikka-renderer-glyph-curves")
        .expect("a Vulkan 1.3 device is required for these tests")
}

fn draw(renderer: &mut TestRenderer, target: &mut OffscreenTarget, scene: &mut Scene) -> Vec<u8> {
    renderer.draw(scene, &mut *target).unwrap();
    renderer.read_pixels(target).unwrap()
}

#[test]
fn zoomed_text_settles_to_static_pixels() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(WIDTH, HEIGHT).unwrap();
    let layout = TextSpec::new("Zoom settles 東京", 15.0).layout(Some(400.0));
    let at = |scale: f32| TextPaint::new(layout.clone()).scaled(scale);
    let rect = Rect::new(8.0, 8.0, 600.0, 60.0);

    let mut rested = Scene::new();
    rested.insert(Node::text(rect, at(1.5)).fill(Color::WHITE));
    let expected = draw(&mut renderer, &mut target, &mut rested);

    let mut zoomed = Scene::new();
    let text = zoomed.insert(Node::text(rect, at(1.0)).fill(Color::WHITE));
    draw(&mut renderer, &mut target, &mut zoomed);
    for scale in [1.1, 1.2, 1.3, 1.4, 1.5] {
        zoomed.edit(text).text(at(scale));
        renderer.draw(&mut zoomed, &mut target).unwrap();
    }
    assert!(zoomed.is_animating(), "a zoom keeps frames coming");
    let mut frames = 0;
    while zoomed.is_animating() {
        assert!(frames < 120, "the zoom settled within 120 frames");
        renderer.draw(&mut zoomed, &mut target).unwrap();
        frames += 1;
    }
    let settled = draw(&mut renderer, &mut target, &mut zoomed);
    assert!(
        settled == expected,
        "settled text matches text drawn at rest"
    );
}
