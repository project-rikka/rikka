use animator_prop::{Anchor, AnchorKey, Holder, PropLevels, PropMotion};
use rikka_model_core::glam::{Vec3, Vec4Swizzles};

fn anchor(figure: &str, bone: &str) -> Option<Holder> {
    Some(Holder::Figure(Anchor {
        figure: figure.to_owned(),
        bone: bone.to_owned(),
    }))
}

#[test]
fn placement_scales_then_turns_then_moves() {
    let levels = PropLevels {
        x: 1.0,
        y: 2.0,
        yaw: 90.0,
        scale: 2.0,
        ..PropLevels::default()
    };
    let moved = levels.transform() * Vec3::NEG_Z.extend(1.0);
    assert!(
        moved.xyz().abs_diff_eq(Vec3::new(-1.0, 2.0, 0.0), 1e-5),
        "a positive yaw turns the front counter-clockwise seen from above: {moved}"
    );
    let pitched = PropLevels {
        pitch: 90.0,
        ..PropLevels::default()
    };
    assert!(
        (pitched.transform() * Vec3::NEG_Z.extend(0.0))
            .xyz()
            .abs_diff_eq(Vec3::Y, 1e-5),
        "a positive pitch lifts the front"
    );
}

#[test]
fn attachment_follows_the_key_held_at_the_frame() {
    let mut motion = PropMotion::default();
    motion.anchor = anchor("Miku", "Right wrist");
    assert_eq!(
        motion.anchor_at(30.0),
        anchor("Miku", "Right wrist").as_ref()
    );
    motion.anchors_mut().insert(AnchorKey {
        frame: 20,
        anchor: anchor("Miku", "Head"),
    });
    motion.anchors_mut().insert(AnchorKey {
        frame: 40,
        anchor: None,
    });
    assert_eq!(motion.anchor_at(0.0), anchor("Miku", "Head").as_ref());
    assert_eq!(motion.anchor_at(39.9), anchor("Miku", "Head").as_ref());
    assert_eq!(
        motion.anchor_at(40.0),
        None,
        "a key may drop the attachment"
    );
    assert_eq!(motion.last_frame(), 40);
}
