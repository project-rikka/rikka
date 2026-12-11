use animator_prop::{Anchor, AnchorKey, Error, Family, Holder, PropMotion};

fn held(holder: Holder) -> PropMotion {
    let mut motion = PropMotion::default();
    motion.anchor = Some(holder);
    motion
}

fn held_by(item: &str) -> PropMotion {
    held(Holder::item(item, None))
}

fn on_figure() -> PropMotion {
    held(Holder::Figure(Anchor {
        figure: "Miku".to_owned(),
        bone: "Right wrist".to_owned(),
    }))
}

#[test]
fn holders_are_placed_before_what_they_hold() {
    let free = PropMotion::default();
    let phone = on_figure();
    let screen = held_by("Phone");
    let camera = held_by("Screen");
    let family = Family::new([
        ("Camera", &camera),
        ("Screen", &screen),
        ("Desk", &free),
        ("Phone", &phone),
    ]);
    assert_eq!(family.order_at(0.0), [3, 1, 0, 2]);
    assert_eq!(family.parent_at(0, 0.0), Some(1));
    assert_eq!(
        family.parent_at(3, 0.0),
        None,
        "figure holders are not items"
    );
}

#[test]
fn the_order_follows_the_holder_keyed_at_the_frame() {
    let mut cup = held_by("Tray");
    cup.anchors_mut().insert(AnchorKey {
        frame: 30,
        anchor: Some(Holder::item("Hand prop", None)),
    });
    let tray = PropMotion::default();
    let hand = PropMotion::default();
    let family = Family::new([("Cup", &cup), ("Tray", &tray), ("Hand prop", &hand)]);
    assert_eq!(
        family.parent_at(0, 10.0),
        Some(2),
        "the first key holds before it"
    );
    assert_eq!(family.order_at(40.0), [2, 0, 1]);
}

#[test]
fn a_loop_left_by_a_file_still_places_every_item_once() {
    let one = held_by("Two");
    let two = held_by("One");
    let family = Family::new([("One", &one), ("Two", &two)]);
    let mut order = family.order_at(0.0);
    order.sort_unstable();
    assert_eq!(order, [0, 1]);
}

#[test]
fn refuses_holders_that_would_hang_an_item_from_itself() {
    let free = PropMotion::default();
    let mut screen = held_by("Phone");
    screen.anchors_mut().insert(AnchorKey {
        frame: 90,
        anchor: None,
    });
    let camera = held_by("Screen");
    let family = Family::new([("Phone", &free), ("Screen", &screen), ("Camera", &camera)]);
    let looped = family.admits("Phone", &Holder::item("Camera", Some("lens".to_owned())));
    assert!(
        matches!(&looped, Err(Error::Cycle { item, holder }) if item == "Phone" && holder == "Camera"),
        "any key of the chain counts, whatever the frame: {looped:?}"
    );
    assert!(matches!(
        family.admits("Phone", &Holder::item("Phone", None)),
        Err(Error::Cycle { .. })
    ));
    assert!(
        family
            .admits("Camera", &Holder::item("Phone", None))
            .is_ok()
    );
    assert!(
        family
            .admits("Phone", &on_figure().anchor.expect("held"))
            .is_ok()
    );
}

#[test]
fn renaming_item_rewrites_holders_and_keys() {
    let mut motion = held(Holder::item("Phone", Some("screen".to_owned())));
    motion.anchors_mut().insert(AnchorKey {
        frame: 10,
        anchor: Some(Holder::item("Phone", None)),
    });
    motion.anchors_mut().insert(AnchorKey {
        frame: 20,
        anchor: Some(Holder::item("Desk", None)),
    });
    motion.anchors_mut().insert(AnchorKey {
        frame: 30,
        anchor: None,
    });
    assert!(motion.rename_item("Phone", "Tablet"));
    assert_eq!(
        motion.anchor,
        Some(Holder::item("Tablet", Some("screen".to_owned())))
    );
    assert_eq!(motion.anchor_at(15.0), Some(&Holder::item("Tablet", None)));
    assert_eq!(motion.anchor_at(25.0), Some(&Holder::item("Desk", None)));
    assert_eq!(motion.anchors().keys(&()).len(), 3);
    assert!(!motion.rename_item("Phone", "Tablet"));
    let mut figure = on_figure();
    assert!(!figure.rename_item("Miku", "Rin"));
}
