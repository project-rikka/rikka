use rikka_renderer::{Node, NodeId, Scene};
use rikka_types::{Color, Rect};

#[test]
fn painted_over_reports_visible_nodes_above() {
    let mut scene = Scene::new();
    let area = Rect::new(0.0, 100.0, 400.0, 300.0);
    let window = scene.insert(Node::rect(area).fill(Color::WHITE).z(10));
    scene.insert(Node::rect(Rect::new(0.0, 0.0, 400.0, 500.0)).z(5));
    scene.insert(Node::rect(Rect::new(500.0, 100.0, 50.0, 50.0)).z(20));
    scene.insert(
        Node::rect(Rect::new(100.0, 200.0, 50.0, 50.0))
            .z(20)
            .visible(false),
    );
    assert_eq!(scene.painted_over(window, area), None);

    scene.insert(Node::rect(Rect::new(-10.0, 380.0, 30.0, 30.0)).z(30));
    scene.insert(Node::rect(Rect::new(380.0, 390.0, 40.0, 40.0)).z(30));
    assert_eq!(
        scene.painted_over(window, area),
        Some(Rect::new(0.0, 380.0, 400.0, 20.0))
    );
}

#[test]
fn painted_over_answers_the_same_before_and_after_the_order_settles() {
    let mut renderer = rikka_test_renderer::renderer("rikka-renderer-covering")
        .expect("a Vulkan 1.3 device is required for these tests");
    let mut target = renderer.create_target(64, 64).unwrap();
    let mut scene = Scene::new();
    let area = Rect::new(0.0, 0.0, 64.0, 64.0);
    let nodes: Vec<NodeId> = [
        (Rect::new(0.0, 0.0, 64.0, 64.0), 0, true),
        (Rect::new(4.0, 4.0, 40.0, 30.0), 3, true),
        (Rect::new(30.0, 20.0, 20.0, 20.0), 3, false),
        (Rect::new(10.0, 40.0, 50.0, 10.0), 7, true),
        (Rect::new(50.0, 2.0, 8.0, 8.0), 7, true),
        (Rect::new(20.0, 10.0, 6.0, 6.0), 1, true),
    ]
    .into_iter()
    .map(|(rect, z, visible)| {
        scene.insert(Node::rect(rect).fill(Color::WHITE).z(z).visible(visible))
    })
    .collect();
    let answers = |scene: &Scene| -> Vec<Option<Rect>> {
        nodes
            .iter()
            .map(|node| scene.painted_over(*node, area))
            .collect()
    };
    let unsettled = answers(&scene);
    renderer.draw(&mut scene, &mut target).unwrap();
    assert_eq!(answers(&scene), unsettled);

    scene.edit(nodes[5]).z(9);
    let restacked = answers(&scene);
    renderer.draw(&mut scene, &mut target).unwrap();
    assert_eq!(answers(&scene), restacked);
    assert_ne!(restacked, unsettled);

    scene.remove(nodes[3]);
    let removed: Vec<Option<Rect>> = [0, 1, 2, 4, 5]
        .map(|index| scene.painted_over(nodes[index], area))
        .into();
    renderer.draw(&mut scene, &mut target).unwrap();
    let settled: Vec<Option<Rect>> = [0, 1, 2, 4, 5]
        .map(|index| scene.painted_over(nodes[index], area))
        .into();
    assert_eq!(settled, removed);
}
