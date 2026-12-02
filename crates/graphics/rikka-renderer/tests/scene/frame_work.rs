use std::time::Instant;

use rikka_renderer::{FrameWork, Node, NodeId, OffscreenTarget, Scene};
use rikka_test_renderer::TestRenderer;
use rikka_text::TextSpec;
use rikka_types::{Color, Rect};

const SIDE: u32 = 64;

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer("rikka-renderer-frame-work")
        .expect("a Vulkan 1.3 device is required for these tests")
}

fn lit(pixels: &[u8]) -> usize {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 32 || p[1] > 32 || p[2] > 32)
        .count()
}

fn drawn(
    renderer: &mut TestRenderer,
    scene: &mut Scene,
    target: &mut OffscreenTarget,
) -> FrameWork {
    let before = renderer.frame_work();
    renderer.draw(scene, target).unwrap();
    renderer.frame_work().since(before)
}

fn busy(scene: &mut Scene) -> Vec<NodeId> {
    (0..4000)
        .map(|index| {
            let rect = Rect::new(
                (index % 40) as f32 * 24.0,
                (index / 40) as f32 * 10.0,
                22.0,
                9.0,
            );
            let node = match index % 4 {
                0 => Node::text(
                    rect,
                    TextSpec::new(format!("{index}"), 8.0).layout(Some(rect.width())),
                ),
                _ => Node::rounded_rect(rect, 2.0),
            };
            scene.insert(node.z(index).fill(Color::WHITE))
        })
        .collect()
}

#[test]
fn one_changed_node_reemits_only_it() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(1024, 1024).unwrap();
    let mut scene = Scene::new();
    let ids = busy(&mut scene);
    let first = drawn(&mut renderer, &mut scene, &mut target);
    assert_eq!(first.emitted, 4000);

    let started = Instant::now();
    let mut work = FrameWork::default();
    for frame in 0..200 {
        let shade = if frame % 2 == 0 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        scene.edit(ids[7]).fill(shade);
        work.add(drawn(&mut renderer, &mut scene, &mut target));
    }
    renderer.read_pixels(&mut target).unwrap();
    eprintln!("one node: {:?} a frame, {work:?}", started.elapsed() / 200);
    assert_eq!(work.emitted, 200, "only the edited node is made again");
    assert_eq!(work.restructured, 0);
    assert_eq!(work.uploaded_instances, 200, "and only it is sent");
    assert!(work.walked <= 200);

    let started = Instant::now();
    let before = renderer.frame_work();
    for frame in 0..50 {
        for (z, id) in ids.iter().enumerate() {
            scene.edit(*id).z(z as i32 + frame + 1);
        }
        renderer.draw(&mut scene, &mut target).unwrap();
    }
    renderer.read_pixels(&mut target).unwrap();
    let shifted = renderer.frame_work().since(before);
    eprintln!(
        "shifted z: {:?} a frame, {shifted:?}",
        started.elapsed() / 50
    );
    assert_eq!(
        shifted.frames, 0,
        "an order that keeps its sequence draws nothing"
    );
    assert!(!scene.has_damage());
}

#[test]
fn moved_text_shifts_without_reemit() {
    let mut renderer = renderer();
    let mut moved = renderer.create_target(SIDE, SIDE).unwrap();
    let mut fresh = renderer.create_target(SIDE, SIDE).unwrap();
    let words = || TextSpec::new("moved\nwords", 14.0).layout(Some(60.0));
    let mut scene = Scene::new();
    scene.set_background(Color::BLACK);
    let label =
        scene.insert(Node::text(Rect::new(2.0, 1.25, 60.0, 30.0), words()).fill(Color::WHITE));
    drawn(&mut renderer, &mut scene, &mut moved);

    let there = Rect::new(3.0, 20.75, 60.0, 30.0);
    scene.edit(label).rect(there);
    let work = drawn(&mut renderer, &mut scene, &mut moved);
    assert_eq!(work.emitted, 0, "the glyphs were shifted, not made again");
    assert_eq!(work.uploaded_instances, 0, "only the node's move was sent");

    let mut placed = Scene::new();
    placed.set_background(Color::BLACK);
    placed.insert(Node::text(there, words()).fill(Color::WHITE));
    drawn(&mut renderer, &mut placed, &mut fresh);
    let shifted = renderer.read_pixels(&mut moved).unwrap();
    let fresh_pixels = renderer.read_pixels(&mut fresh).unwrap();
    assert!(lit(&fresh_pixels) > 0);
    assert!(
        shifted == fresh_pixels,
        "shifted text differs from text drawn in place"
    );
}
