use rikka_renderer::{Blur, Node, Scene, TargetFormat, TexelRect};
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

#[test]
fn bgra_targets_hold_the_same_frame_with_red_and_blue_swapped() {
    let mut renderer = rikka_test_renderer::renderer("rikka-renderer-readback")
        .expect("a Vulkan 1.3 device is required for these tests");
    let mut scene = Scene::new();
    scene.set_background(Color::rgb(0.1, 0.2, 0.3));
    let side = SIDE as f32;
    scene.insert(Node::rect(Rect::new(0.0, 0.0, side / 2.0, side)).fill(Color::rgb(0.9, 0.4, 0.1)));
    scene.insert(
        Node::rounded_rect(Rect::new(3.0, 3.0, 9.0, 7.0), 3.0)
            .fill(Color::rgba(0.2, 0.7, 0.9, 0.6))
            .z(1),
    );
    scene.insert(
        Node::rounded_rect(Rect::new(6.0, 5.0, 8.0, 8.0), 2.0)
            .fill(Color::TRANSPARENT)
            .backdrop(Blur::with_radius(4.0))
            .z(2),
    );
    let mut read = |format: TargetFormat| {
        let mut target = renderer.create_target_as(SIDE, SIDE, format).unwrap();
        renderer.draw(&mut scene, &mut target).unwrap();
        let mut readback = renderer.create_readback();
        renderer.start_readback(&mut target, &mut readback).unwrap();
        assert!(renderer.wait_for_pixels(&mut readback).unwrap());
        readback.pixels().to_vec()
    };
    let rgba = read(TargetFormat::Rgba8);
    let bgra = read(TargetFormat::Bgra8);
    let swapped: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|texel| [texel[2], texel[1], texel[0], texel[3]])
        .collect();
    assert_eq!(bgra, swapped);
}
