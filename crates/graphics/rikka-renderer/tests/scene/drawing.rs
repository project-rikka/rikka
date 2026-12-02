use rikka_gpu::Pixels;
use rikka_renderer::{Blur, ImageSource, Node, Scene, Stroke, Transform};
use rikka_test_renderer::TestRenderer;
use rikka_text::TextSpec;
use rikka_types::{Color, Point, Rect, RoundedRect};

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer("rikka-renderer-test")
        .expect("a Vulkan 1.3 device is required for these tests")
}

type Pixel = (u8, u8, u8, u8);

fn pixel(pixels: &[u8], width: usize, x: usize, y: usize) -> Pixel {
    let i = (y * width + x) * 4;
    (pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3])
}

#[test]
fn circle_sdf_coverage() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(256, 256).unwrap();
    let mut scene = Scene::new();
    scene.set_background(Color::rgb(1.0, 0.0, 0.0));
    scene.insert(
        Node::circle(Point::new(128.0, 128.0), 64.0)
            .fill(Color::rgb(0.0, 0.0, 1.0))
            .stroke(Stroke::new(4.0, Color::WHITE)),
    );

    renderer.draw(&mut scene, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    assert_eq!(pixel(&px, 256, 128, 128), (0, 0, 255, 255), "circle center");
    assert_eq!(pixel(&px, 256, 70, 70), (255, 0, 0, 255), "bbox corner");
    assert_eq!(pixel(&px, 256, 128, 66), (255, 255, 255, 255), "stroke");
}

#[test]
fn clip_masks_node_to_rounded_corners() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(256, 256).unwrap();
    let mut scene = Scene::new();
    scene.set_background(Color::rgb(1.0, 0.0, 0.0));
    let window = Rect::new(64.0, 64.0, 128.0, 128.0);
    let disc = scene.insert(
        Node::circle(Point::new(128.0, 128.0), 200.0)
            .fill(Color::rgb(0.0, 0.0, 1.0))
            .clip(RoundedRect::new(window, 32.0)),
    );

    renderer.draw(&mut scene, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    assert_eq!(pixel(&px, 256, 128, 128), (0, 0, 255, 255), "middle");
    assert_eq!(pixel(&px, 256, 128, 70), (0, 0, 255, 255), "top edge");
    assert_eq!(pixel(&px, 256, 70, 70), (255, 0, 0, 255), "rounded corner");
    assert_eq!(pixel(&px, 256, 40, 128), (255, 0, 0, 255), "past the clip");

    scene.edit(disc).clip(RoundedRect::rect(window));
    renderer.draw(&mut scene, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    assert_eq!(pixel(&px, 256, 70, 70), (0, 0, 255, 255), "square corner");
    assert_eq!(pixel(&px, 256, 40, 128), (255, 0, 0, 255), "past the clip");
}

#[test]
fn text_renders_glyphs() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(512, 128).unwrap();
    let mut scene = Scene::new();
    scene.set_background(Color::BLACK);
    scene.insert(
        Node::text(
            Rect::new(8.0, 8.0, 496.0, 112.0),
            TextSpec::new("Rikka renderer 日本語テキスト", 24.0).layout(Some(496.0)),
        )
        .fill(Color::WHITE),
    );

    renderer.draw(&mut scene, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    let lit = px
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 32 || p[1] > 32 || p[2] > 32)
        .count();
    assert!(lit > 200, "expected glyph coverage, found {lit} lit pixels");
}

#[test]
fn color_emoji_ignore_fill() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(128, 64).unwrap();
    let mut scene = Scene::new();
    scene.set_background(Color::BLACK);
    scene.insert(
        Node::text(
            Rect::new(8.0, 4.0, 112.0, 56.0),
            TextSpec::new("\u{1F600}\u{1F49A}", 40.0).layout(Some(112.0)),
        )
        .fill(Color::WHITE),
    );

    renderer.draw(&mut scene, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    let pixels = px.as_chunks::<4>().0;
    let yellow = pixels
        .iter()
        .filter(|p| p[0] > 160 && p[1] > 120 && p[2] < 90)
        .count();
    let green = pixels
        .iter()
        .filter(|p| p[1] > 100 && p[1] > p[0].saturating_add(30) && p[1] > p[2].saturating_add(30))
        .count();
    assert!(yellow > 100, "the face drew {yellow} yellow pixels");
    assert!(green > 100, "the heart drew {green} green pixels");
}

fn ramp(profile: impl Iterator<Item = u8>) -> usize {
    profile.filter(|value| (32..=223).contains(value)).count()
}

#[test]
fn blur_reach_is_isotropic() {
    const PANE: Rect = Rect::new(32.0, 32.0, 192.0, 192.0);

    let mut renderer = renderer();
    let mut target = renderer.create_target(256, 256).unwrap();

    let glassed = |half: Rect| {
        let mut scene = Scene::new();
        scene.set_background(Color::BLACK);
        scene.insert(Node::rect(half).fill(Color::WHITE));
        scene.insert(
            Node::rounded_rect(PANE, 0.0)
                .fill(Color::TRANSPARENT)
                .backdrop(Blur::new(12.0)),
        );
        scene
    };

    let mut across = glassed(Rect::new(0.0, 0.0, 128.0, 256.0));
    renderer.draw(&mut across, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    let horizontal = ramp((96..160).map(|x| pixel(&px, 256, x, 128).0));

    let mut down = glassed(Rect::new(0.0, 0.0, 256.0, 128.0));
    renderer.draw(&mut down, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    let vertical = ramp((96..160).map(|y| pixel(&px, 256, 128, y).0));

    assert!(
        (24..=32).contains(&horizontal) && (24..=32).contains(&vertical),
        "a blur of twelve pixels spread {horizontal} across and {vertical} down"
    );
    assert!(
        horizontal.abs_diff(vertical) <= 3,
        "the blur reached {horizontal} pixels across and {vertical} down"
    );
}

#[test]
fn partial_damage_never_clears_target() {
    const RED: (u8, u8, u8, u8) = (255, 0, 0, 255);

    let mut renderer = renderer();
    let mut target = renderer.create_target(256, 256).unwrap();

    let mut whole = Scene::new();
    whole.set_background(Color::rgb(1.0, 0.0, 0.0));
    renderer.draw(&mut whole, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    assert_eq!(pixel(&px, 256, 200, 200), RED, "painted whole");

    let mut piece = Scene::immediate();
    let corner = Rect::new(0.0, 0.0, 32.0, 32.0);
    piece.insert(
        Node::rounded_rect(corner, 0.0)
            .fill(Color::WHITE.with_alpha(0.5))
            .clip(corner)
            .backdrop(Blur::new(6.0)),
    );
    let out = renderer.draw(&mut piece, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();

    assert_eq!(
        pixel(&px, 256, 200, 200),
        RED,
        "what nothing damaged is still there"
    );
    assert!(
        !out.needs_full_redraw,
        "glass reads the target it lands on, so no full redraw is needed"
    );
}

fn quarters(renderer: &mut TestRenderer, size: u32) -> rikka_renderer::TextureId {
    const QUARTERS: [[u8; 4]; 4] = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 255, 255],
    ];

    let half = size / 2;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let quarter = usize::from(y >= half) * 2 + usize::from(x >= half);
            pixels.extend_from_slice(&QUARTERS[quarter]);
        }
    }
    renderer
        .textures()
        .create(Pixels::premultiplied(size, size, pixels))
        .unwrap()
}

type Quarters = [Pixel; 4];

const RED: Pixel = (255, 0, 0, 255);
const GREEN: Pixel = (0, 255, 0, 255);
const BLUE: Pixel = (0, 0, 255, 255);
const WHITE: Pixel = (255, 255, 255, 255);

#[test]
fn buffer_transforms_match_wl_output() {
    const CASES: [(Transform, Quarters); 8] = [
        (Transform::Normal, [RED, GREEN, BLUE, WHITE]),
        (Transform::Rotate90, [BLUE, RED, WHITE, GREEN]),
        (Transform::Rotate180, [WHITE, BLUE, GREEN, RED]),
        (Transform::Rotate270, [GREEN, WHITE, RED, BLUE]),
        (Transform::Flipped, [GREEN, RED, WHITE, BLUE]),
        (Transform::Flipped90, [RED, BLUE, GREEN, WHITE]),
        (Transform::Flipped180, [BLUE, WHITE, RED, GREEN]),
        (Transform::Flipped270, [WHITE, GREEN, BLUE, RED]),
    ];

    let mut renderer = renderer();
    let texture = quarters(&mut renderer, 128);
    let mut target = renderer.create_target(128, 128).unwrap();

    for (transform, expected) in CASES {
        let mut scene = Scene::new();
        scene.set_background(Color::BLACK);
        scene.insert(
            Node::image(Rect::new(0.0, 0.0, 128.0, 128.0), texture)
                .source(ImageSource::whole().transform(transform)),
        );
        renderer.draw(&mut scene, &mut target).unwrap();
        let px = renderer.read_pixels(&mut target).unwrap();
        for (quarter, want) in expected.into_iter().enumerate() {
            let (x, y) = (32 + (quarter & 1) * 64, 32 + (quarter >> 1) * 64);
            assert_eq!(pixel(&px, 128, x, y), want, "{transform:?} at ({x}, {y})");
        }
    }

    renderer.textures().destroy(texture);
}

#[test]
fn crowded_scene_partial_redraw_matches_full() {
    const WIDE: u32 = 256;
    const SIDE: i32 = 20;

    let mut renderer = renderer();
    let mut target = renderer.create_target(WIDE, WIDE).unwrap();
    let mut scene = Scene::new();
    scene.set_background(Color::rgb(0.1, 0.1, 0.1));

    let mut tiles = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = Rect::new(x as f32 * 12.0 + 2.0, y as f32 * 12.0 + 2.0, 9.0, 9.0);
            let shade = (x + y) as f32 / (2.0 * SIDE as f32);
            tiles.push(scene.insert(Node::rounded_rect(at, 2.0).fill(Color::rgb(shade, 0.2, 0.8))));
        }
    }
    scene.insert(Node::text(
        Rect::new(8.0, 200.0, 240.0, 40.0),
        TextSpec::new("the quick brown fox jumps over the lazy dog", 16.0).layout(Some(240.0)),
    ));

    renderer.draw(&mut scene, &mut target).unwrap();
    let whole = renderer.read_pixels(&mut target).unwrap();

    let moved = tiles[SIDE as usize * 7 + 6];
    scene.edit(moved).fill(Color::rgb(1.0, 1.0, 0.0));
    let out = renderer.draw(&mut scene, &mut target).unwrap();
    assert!(out.rendered(), "a change to one tile is a repair");
    let repaired = renderer.read_pixels(&mut target).unwrap();

    scene.damage_all();
    renderer.draw(&mut scene, &mut target).unwrap();
    let again = renderer.read_pixels(&mut target).unwrap();

    assert_ne!(whole, repaired, "the tile that changed is in the picture");
    assert_eq!(
        repaired, again,
        "a scene repaired in one place is what drawing all of it gives"
    );
}

#[test]
fn full_circle_arc_has_no_seam_gap() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(64, 64).unwrap();
    let mut scene = Scene::new();
    scene.set_background(Color::BLACK);
    scene.insert(
        Node::arc(Point::new(32.0, 32.0), 24.0, 0.0, std::f32::consts::TAU)
            .stroke(Stroke::new(6.0, Color::WHITE)),
    );
    renderer.draw(&mut scene, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    for (x, y) in [(53, 32), (10, 32), (32, 10), (32, 53)] {
        let (r, g, b, _) = pixel(&px, 64, x, y);
        assert!(
            r > 240 && g > 240 && b > 240,
            "full arc seam at ({x}, {y}) was ({r}, {g}, {b})"
        );
    }
}

#[test]
fn cutout_and_clip_side_table_match_expected_pixels() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(64, 64).unwrap();
    for immediate in [false, true] {
        let mut scene = if immediate {
            Scene::immediate()
        } else {
            Scene::new()
        };
        scene.set_background(Color::BLACK);
        scene.insert(
            Node::rect(Rect::new(0.0, 0.0, 64.0, 64.0))
                .fill(Color::rgb(0.0, 1.0, 0.0))
                .clip(RoundedRect::rect(Rect::new(8.0, 8.0, 48.0, 48.0)))
                .cut_out(RoundedRect::rect(Rect::new(24.0, 24.0, 16.0, 16.0))),
        );
        renderer.draw(&mut scene, &mut target).unwrap();
        let px = renderer.read_pixels(&mut target).unwrap();
        assert_eq!(pixel(&px, 64, 4, 4), (0, 0, 0, 255), "outside clip");
        assert_eq!(pixel(&px, 64, 16, 16), (0, 255, 0, 255), "inside clip");
        assert_eq!(pixel(&px, 64, 32, 32), (0, 0, 0, 255), "inside cutout");
    }
}
