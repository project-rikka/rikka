use rikka_compositor_geometry::{Logical, Rect};
use rikka_compositor_snap::{shape_of, slots};

fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect<i32, Logical> {
    Rect::new((x, y).into(), (w, h).into())
}

#[test]
fn cards_fit_the_zone_without_overlap() {
    let zone = rect(960, 40, 960, 1040);
    let aspect = 16.0 / 9.0;
    for count in 1..=12 {
        let slots = slots(zone, aspect, count);
        assert_eq!(slots.len(), count.min(9), "{count} windows");
        for (index, slot) in slots.iter().enumerate() {
            assert!(zone.contains_rect(slot.card), "{:?}", slot.card);
            assert!(slot.card.contains_rect(slot.picture));
            assert!(slot.card.contains_rect(slot.label));
            assert!(!slot.picture.overlaps(slot.label));
            assert_eq!(slot.label.size.w, slot.picture.size.w);
            let drawn = shape_of(slot.picture.size);
            assert!((drawn - aspect).abs() < 0.05, "picture is {drawn}");
            for other in &slots[index + 1..] {
                assert!(!slot.card.overlaps(other.card), "{slot:?} over {other:?}");
            }
        }
    }
    assert!(slots(zone, aspect, 0).is_empty());
    assert!(slots(rect(0, 0, 60, 60), aspect, 3).is_empty());
}
