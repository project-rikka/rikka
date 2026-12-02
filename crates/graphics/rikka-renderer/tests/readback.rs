use rikka_renderer::{Node, Scene, TexelRect};
use rikka_types::{Color, Rect};

const SIDE: u32 = 16;

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * SIDE + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

#[test]
fn readback_areas_refresh_only_those_areas() {
    let mut renderer = rikka_test_renderer::renderer("rikka-renderer-readback")
        .expect("a Vulkan 1.3 device is required for these tests");
    let mut target = renderer.create_target(SIDE, SIDE).unwrap();
    let mut scene = Scene::new();
    scene.set_background(Color::BLACK);
    let whole = Rect::new(0.0, 0.0, SIDE as f32, SIDE as f32);
    let fill = scene.insert(Node::rect(whole).fill(Color::rgb(1.0, 0.0, 0.0)));
    renderer.draw(&mut scene, &mut target).unwrap();
    let mut readback = renderer.create_readback();
    renderer.start_readback(&mut target, &mut readback).unwrap();
    assert!(renderer.wait_for_pixels(&mut readback).unwrap());

    scene.edit(fill).fill(Color::rgb(0.0, 0.0, 1.0));
    renderer.draw(&mut scene, &mut target).unwrap();
    renderer
        .start_readback_of(
            &mut target,
            &mut readback,
            &[TexelRect::new([4, 2], [6, 3])],
        )
        .unwrap();
    assert!(renderer.wait_for_pixels(&mut readback).unwrap());

    let pixels = readback.pixels();
    assert_eq!(pixels.len(), (SIDE * SIDE * 4) as usize);
    assert_eq!(
        pixel(pixels, 4, 2),
        [0, 0, 255, 255],
        "the area is read again"
    );
    assert_eq!(pixel(pixels, 9, 4), [0, 0, 255, 255], "to its far corner");
    assert_eq!(
        pixel(pixels, 10, 4),
        [255, 0, 0, 255],
        "beside it the old frame stays"
    );
    assert_eq!(pixel(pixels, 4, 5), [255, 0, 0, 255], "and below it");
}
