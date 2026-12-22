use rikka_renderer::{Blur, Body, Framed, Joined, Node, NodeId, Scene, Spread};
use rikka_test_renderer::TestRenderer;
use rikka_types::{Color, CornerRadii, Lens, Rect, RoundedRect};

const WIDTH: usize = 320;
const HEIGHT: usize = 240;
const PANE: Rect = Rect::new(60.0, 60.0, 200.0, 120.0);
const RADIUS: f32 = 16.0;
const DOCK: Rect = Rect::new(0.0, 0.0, WIDTH as f32, 40.0);
const LIMB: Rect = Rect::new(100.0, 40.0, 120.0, 90.0);

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer("rikka-renderer-lens")
        .expect("a Vulkan 1.3 device is required for these tests")
}

fn blur() -> Blur {
    Blur::with_radius(6.0)
}

fn glass(shape: RoundedRect) -> Node {
    Node::rounded_rect(shape.rect, shape.radii)
        .fill(Color::TRANSPARENT)
        .backdrop(blur())
        .lens(Lens::new())
        .z(10)
}

fn pane() -> RoundedRect {
    RoundedRect::new(PANE, RADIUS)
}

fn ground(scene: &mut Scene) {
    scene.set_background(Color::rgb(0.2, 0.3, 0.4));
    for stripe in 0..10 {
        let x = stripe as f32 * 32.0;
        scene.insert(
            Node::rect(Rect::new(x, 0.0, 12.0, HEIGHT as f32)).fill(Color::rgb(0.3, 0.6, 0.5)),
        );
    }
}

fn drawn(renderer: &mut TestRenderer, scene: &mut Scene) -> Vec<u8> {
    let mut target = renderer.create_target(WIDTH as u32, HEIGHT as u32).unwrap();
    renderer.draw(scene, &mut target).unwrap();
    renderer.read_pixels(&mut target).unwrap()
}

fn at(pixels: &[u8], x: usize, y: usize) -> &[u8] {
    &pixels[(y * WIDTH + x) * 4..][..4]
}

fn assert_same(case: &str, within: Rect, got: &[u8], want: &[u8]) {
    for y in within.min_y() as usize..within.max_y() as usize {
        for x in within.min_x() as usize..within.max_x() as usize {
            let (got, want) = (at(got, x, y), at(want, x, y));
            let off = got.iter().zip(want).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(
                off.is_some_and(|off| off <= 2),
                "{case}: pixel ({x}, {y}) is {got:?}, expected {want:?}"
            );
        }
    }
}

#[test]
fn glass_shows_nothing_from_beside_it() {
    let mut renderer = renderer();
    let mut neighboured = |colour: Option<Color>| {
        let mut scene = Scene::new();
        ground(&mut scene);
        for beside in colour.iter().flat_map(|colour| {
            [
                Rect::new(PANE.min_x(), PANE.min_y() - 40.0, PANE.width(), 40.0),
                Rect::new(PANE.max_x(), PANE.min_y(), 40.0, PANE.height()),
                Rect::new(PANE.min_x(), PANE.max_y(), PANE.width(), 40.0),
                Rect::new(PANE.min_x() - 40.0, PANE.min_y(), 40.0, PANE.height()),
            ]
            .map(|rect| (rect, *colour))
        }) {
            scene.insert(Node::rect(beside.0).fill(beside.1));
        }
        scene.insert(glass(pane()));
        drawn(&mut renderer, &mut scene)
    };
    let alone = neighboured(None);
    let surrounded = neighboured(Some(Color::rgb(1.0, 0.0, 0.0)));
    assert_same("red all around the pane", PANE, &surrounded, &alone);

    let spread = Spread::new(pane(), &blur(), Some(Lens::new()), Body::default());
    let mut stale = Vec::new();
    spread.stale_regions(
        Rect::new(PANE.min_x(), PANE.min_y() - 40.0, PANE.width(), 40.0),
        &mut stale,
    );
    assert_eq!(stale, []);
}

#[test]
fn rim_shows_what_lies_further_in() {
    let mut renderer = renderer();
    let mut scene = Scene::new();
    scene.set_background(Color::BLACK);
    scene.insert(
        Node::rect(Rect::new(
            PANE.min_x(),
            PANE.min_y() + 24.0,
            PANE.width(),
            12.0,
        ))
        .fill(Color::WHITE),
    );
    scene.insert(
        Node::rounded_rect(PANE, RADIUS)
            .fill(Color::TRANSPARENT)
            .backdrop(blur())
            .lens(Lens::new().with_highlight(0.0)),
    );
    let pixels = drawn(&mut renderer, &mut scene);
    let (x, top) = (PANE.center().x as usize, PANE.min_y() as usize);
    let level = |depth: usize| at(&pixels, x, top + depth)[1];
    assert!(level(0) > 120, "band bent out to the rim: {}", level(0));
    assert!(level(10) < 20, "glass between them is clear: {}", level(10));
    assert!(level(30) > 200, "band under the flat face: {}", level(30));
}

#[test]
fn framing_glass_lights_only_its_opening() {
    let bands = bands();
    let framed = Framed::new(bands, RADIUS).expect("bands close around an opening");
    let far = CornerRadii::new(0.0, 0.0, 12.0, 12.0);
    let hanging = Joined::new(RoundedRect::rect(bands[0]), RoundedRect::new(LIMB, far));
    let mut renderer = renderer();
    for joined in [None, hanging] {
        let mut scene = Scene::new();
        scene.set_background(Color::rgb(0.5, 0.5, 0.5));
        let body = Body {
            joined,
            framed: Some(framed),
        };
        scene.insert(glass(RoundedRect::rect(bands[0])).body(body));
        if let Some(joined) = joined {
            scene.insert(glass(joined.limb()).body(body));
        }
        for band in &bands[1..] {
            scene.insert(glass(RoundedRect::rect(*band)).body(framed));
        }
        for (square, hollow) in framed.fillets() {
            scene.insert(
                glass(RoundedRect::rect(square))
                    .body(framed)
                    .cut_out(hollow),
            );
        }
        let pixels = drawn(&mut renderer, &mut scene);
        let flat = at(&pixels, WIDTH / 2, 10)[0];
        for (x, y) in [
            (4, 39),
            (4, 40),
            (WIDTH - 4, 39),
            (WIDTH - 4, 40),
            (4, HEIGHT - 11),
            (4, HEIGHT - 10),
            (0, HEIGHT / 2),
            (WIDTH / 2, 0),
            (WIDTH / 2, HEIGHT - 1),
            (11, 41),
        ] {
            let seen = at(&pixels, x, y)[0];
            assert!(
                seen.abs_diff(flat) <= 2,
                "({x}, {y}) is {seen}, the flat glass {flat}, limb: {}",
                joined.is_some()
            );
        }
        let edge = at(&pixels, 60, 39)[0];
        assert!(edge > flat + 10, "the opening's edge is lit: {edge}");
    }
}

fn bands() -> [Rect; 4] {
    const SIDE: f32 = 10.0;
    let (width, height) = (WIDTH as f32, HEIGHT as f32);
    [
        DOCK,
        Rect::new(width - SIDE, 40.0, SIDE, height - 40.0 - SIDE),
        Rect::new(0.0, height - SIDE, width, SIDE),
        Rect::new(0.0, 40.0, SIDE, height - 40.0 - SIDE),
    ]
}

#[test]
fn framing_glass_bends_on_past_its_seams() {
    let bands = bands();
    let framed = Framed::new(bands, RADIUS).expect("bands close around an opening");
    let mut scene = Scene::new();
    for row in 0..80 {
        let level = row as f32 / 80.0;
        scene.insert(
            Node::rect(Rect::new(0.0, row as f32, WIDTH as f32, 1.0))
                .fill(Color::rgb(level, level, level)),
        );
    }
    let [top_left, top_right, ..] = framed.fillets();
    let pieces = [
        (RoundedRect::rect(bands[0]), None),
        (RoundedRect::rect(top_left.0), Some(top_left.1)),
        (RoundedRect::rect(top_right.0), Some(top_right.1)),
    ];
    for (shape, hollow) in pieces {
        let node = glass(shape)
            .lens(Lens::new().with_highlight(0.0))
            .body(framed);
        scene.insert(match hollow {
            Some(hollow) => node.cut_out(hollow),
            None => node,
        });
    }
    let mut renderer = renderer();
    let pixels = drawn(&mut renderer, &mut scene);
    for x in [21, WIDTH - 22] {
        let (above, below) = (at(&pixels, x, 39)[0], at(&pixels, x, 40)[0]);
        assert!(
            above.abs_diff(below) <= 12,
            "glass is cut at the seam at {x}: {above} above, {below} below"
        );
    }
}

struct Desk {
    scene: Scene,
    marker: NodeId,
    pane: NodeId,
}

fn desk(marker: Rect, radius: f32) -> Desk {
    let mut scene = Scene::new();
    ground(&mut scene);
    let marker = scene.insert(Node::rect(marker).fill(Color::rgb(0.9, 0.2, 0.1)));
    let pane = scene.insert(glass(RoundedRect::new(PANE, radius)));
    let far = CornerRadii::new(0.0, 0.0, 12.0, 12.0);
    let joined = Joined::new(RoundedRect::rect(DOCK), RoundedRect::new(LIMB, far))
        .expect("limb hangs off the dock");
    for shape in [joined.host(), joined.limb()] {
        scene.insert(glass(shape).body(joined).z(20));
    }
    for (square, hollow) in joined.fillets().into_iter().flatten() {
        scene.insert(
            glass(RoundedRect::rect(square))
                .body(joined)
                .cut_out(hollow)
                .z(20),
        );
    }
    Desk {
        scene,
        marker,
        pane,
    }
}

#[test]
fn partial_redraws_match_fresh_ones() {
    let whole = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    let mut renderer = renderer();
    let mut target = renderer.create_target(WIDTH as u32, HEIGHT as u32).unwrap();
    let marker = |x: f32, y: f32| Rect::new(x, y, 10.0, 10.0);
    let start = marker(0.0, 200.0);
    let mut desk_kept = desk(start, RADIUS);
    renderer.draw(&mut desk_kept.scene, &mut target).unwrap();

    for (x, y, radius) in [
        (64.0, 100.0, RADIUS),
        (84.0, 150.0, RADIUS),
        (150.0, 160.0, RADIUS),
        (246.0, 166.0, RADIUS),
        (246.0, 166.0, 40.0),
        (246.0, 166.0, 0.0),
        (150.0, 4.0, 0.0),
        (90.0, 36.0, 0.0),
        (208.0, 60.0, 0.0),
        (160.0, 30.0, RADIUS),
        (262.0, 120.0, RADIUS),
    ] {
        desk_kept.scene.edit(desk_kept.marker).rect(marker(x, y));
        desk_kept.scene.edit(desk_kept.pane).radii(radius);
        renderer.draw(&mut desk_kept.scene, &mut target).unwrap();
        let got = renderer.read_pixels(&mut target).unwrap();
        let want = drawn(&mut renderer, &mut desk(marker(x, y), radius).scene);
        let case = format!("marker at ({x}, {y}), radius {radius}");
        assert_same(&case, whole, &got, &want);
    }
}
