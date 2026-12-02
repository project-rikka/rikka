use rikka_renderer::{GroupClip, Node, Scene, SceneFrame};
use rikka_types::{Color, Point, Rect, RoundedRect};

#[test]
fn scene_frame_reused_group_and_layer_slots_apply_cleanly() {
    let mut source = Scene::new();
    let mut mirror = Scene::new();
    let mut frame = SceneFrame::default();

    let group_a = source.create_group();
    let layer_a = source.create_layer();
    source.set_group(
        group_a,
        None,
        Point::new(10.0, 20.0),
        Rect::new(0.0, 0.0, 100.0, 100.0),
    );
    source.set_group_clip(
        group_a,
        GroupClip::Narrow(RoundedRect::rect(Rect::new(0.0, 0.0, 50.0, 50.0))),
    );
    source.set_layer(layer_a, None, 0.5);
    source.take_frame(&mut frame);
    mirror.apply(&mut frame);

    source.remove_group(group_a);
    let group_b = source.create_group();
    source.set_group(
        group_b,
        None,
        Point::new(30.0, 40.0),
        Rect::new(0.0, 0.0, 80.0, 80.0),
    );
    source.remove_layer(layer_a);
    let layer_b = source.create_layer();
    source.set_layer(layer_b, None, 0.25);
    let node = source.insert(
        Node::rect(Rect::new(0.0, 0.0, 10.0, 10.0))
            .group(group_b)
            .layer(layer_b)
            .fill(Color::WHITE),
    );
    source.take_frame(&mut frame);
    mirror.apply(&mut frame);

    assert!(mirror.get(node).is_some());
    assert!(mirror.has_damage());
}
