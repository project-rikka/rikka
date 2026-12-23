use rikka_renderer::{Blur, Body, Node, Scene, Spread};
use rikka_test_renderer::TestRenderer;
use rikka_types::{Color, Frost, Lens, LuminanceBound, Rect, RoundedRect};

const SIDE: u32 = 128;
const PANE: Rect = Rect::new(16.0, 16.0, 96.0, 96.0);
const TOLERANCE: f32 = 0.02;

const BACKDROPS: [Color; 7] = [
    Color::BLACK,
    Color::rgb(0.05, 0.0, 0.1),
    Color::rgb(0.1, 0.1, 0.9),
    Color::rgb(0.9, 0.4, 0.1),
    Color::rgb(0.2, 0.5, 0.95),
    Color::rgb(0.1, 0.95, 0.2),
    Color::WHITE,
];

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer("rikka-renderer-frost")
        .expect("a Vulkan 1.3 device is required for these tests")
}

fn drawn(
    renderer: &mut TestRenderer,
    backdrop: Color,
    frost: Frost,
    lens: Option<Lens>,
) -> Vec<u8> {
    let mut scene = Scene::new();
    scene.set_background(backdrop);
    let mut pane = Node::rect(PANE)
        .fill(Color::TRANSPARENT)
        .backdrop(Blur::with_radius(4.0).with_frost(Some(frost)));
    if let Some(lens) = lens {
        pane = pane.lens(lens);
    }
    scene.insert(pane);
    let mut target = renderer.create_target(SIDE, SIDE).unwrap();
    renderer.draw(&mut scene, &mut target).unwrap();
    renderer.read_pixels(&mut target).unwrap()
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> Color {
    let at = ((y * SIDE + x) * 4) as usize;
    Color::rgb8(pixels[at], pixels[at + 1], pixels[at + 2])
}

#[test]
fn frost_folds_every_backdrop_into_its_luminance_bound() {
    let mut renderer = renderer();
    for bound in [LuminanceBound::AtLeast(0.5), LuminanceBound::AtMost(0.11)] {
        let frost = Frost::new(bound).with_saturation(1.5);
        let mut seen: Vec<(f32, f32)> = BACKDROPS
            .iter()
            .map(|backdrop| {
                let pixels = drawn(&mut renderer, *backdrop, frost, None);
                let shown = pixel(&pixels, SIDE / 2, SIDE / 2).relative_luminance();
                let held = match bound {
                    LuminanceBound::AtLeast(least) => shown >= least - TOLERANCE,
                    LuminanceBound::AtMost(most) => shown <= most + TOLERANCE,
                };
                assert!(held, "{backdrop:?} shows at {shown} under {bound:?}");
                (backdrop.relative_luminance(), shown)
            })
            .collect();
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(
            seen.windows(2).all(|pair| pair[0].1 < pair[1].1),
            "brighter backdrops stay brighter under {bound:?}: {seen:?}"
        );
    }
}

#[test]
fn frost_keeps_the_hue_and_adds_none_to_grey() {
    let mut renderer = renderer();
    for bound in [LuminanceBound::AtLeast(0.5), LuminanceBound::AtMost(0.11)] {
        let frost = Frost::new(bound).with_saturation(1.5);
        let mut shown = |backdrop: Color| {
            let pixels = drawn(&mut renderer, backdrop, frost, None);
            pixel(&pixels, SIDE / 2, SIDE / 2)
        };
        let orange = shown(Color::rgb(0.9, 0.4, 0.1));
        assert!(orange.r > orange.g && orange.g > orange.b, "{orange:?}");
        let sky = shown(Color::rgb(0.2, 0.5, 0.95));
        assert!(sky.b > sky.g && sky.g > sky.r, "{sky:?}");
        let [red, green, blue, _] = shown(Color::rgb(0.5, 0.5, 0.5)).to_rgba8();
        let (low, high) = (red.min(green).min(blue), red.max(green).max(blue));
        assert!(high - low <= 2, "grey stays grey: {red} {green} {blue}");
    }
}

#[test]
fn flat_lens_lights_the_rim_without_bending() {
    let mut renderer = renderer();
    let frost = Frost::new(LuminanceBound::AtMost(0.11));
    let backdrop = Color::rgb(0.3, 0.3, 0.3);
    let plain = drawn(&mut renderer, backdrop, frost, None);
    let sheen = drawn(&mut renderer, backdrop, frost, Some(Lens::flat()));
    let at = |pixels: &[u8], y: u32| pixel(pixels, SIDE / 2, y).relative_luminance();
    let top = PANE.min_y() as u32;
    assert!(at(&sheen, top) > at(&plain, top) + 0.05, "the rim is lit");
    for depth in 3..PANE.height() as u32 / 2 {
        let (sheen, plain) = (at(&sheen, top + depth), at(&plain, top + depth));
        assert!((sheen - plain).abs() < TOLERANCE, "{depth} px in");
    }

    let shape = RoundedRect::rect(PANE);
    let blur = Blur::with_radius(12.0).with_frost(Some(frost));
    let reads = |lens| Spread::new(shape, &blur, lens, Body::default()).reads();
    assert_eq!(reads(Some(Lens::flat())), reads(None));
    assert_eq!(reads(Some(Lens::new())), 0.0);
}
