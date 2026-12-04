use rikka_test_property::{Source, check};
use rikka_types::{CornerRadii, Point, Rect, RoundedRect};

const FIELD: i32 = 16;

const SHAPE: RoundedRect = RoundedRect {
    rect: Rect::new(10.0, 10.0, 100.0, 40.0),
    radii: CornerRadii::uniform(8.0),
};

fn rect(source: &mut Source) -> Rect {
    let (x, y) = (source.int(-2..=FIELD), source.int(-2..=FIELD));
    let (width, height) = (source.int(0..=FIELD), source.int(0..=FIELD));
    Rect::new(x as f32, y as f32, width as f32, height as f32)
}

#[test]
fn subtract_keeps_exactly_the_uncovered_pixels_in_disjoint_parts() {
    check(
        |source| (rect(source), rect(source)),
        |(whole, taken)| subtract_keeps_uncovered_pixels(whole, taken),
    );
}

fn subtract_keeps_uncovered_pixels(whole: Rect, taken: Rect) {
    let mut parts = Vec::new();
    whole.subtract(&taken, &mut parts);
    assert!(
        parts.iter().all(|part| whole.contains_rect(part)),
        "{parts:?}"
    );
    for x in -2..2 * FIELD {
        for y in -2..2 * FIELD {
            let point = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            assert_eq!(
                parts.iter().any(|part| part.contains(point)),
                whole.contains(point) && !taken.contains(point),
                "{point:?} in {parts:?}"
            );
        }
    }
    for (index, one) in parts.iter().enumerate() {
        for other in &parts[index + 1..] {
            assert!(!one.intersects(other), "{one:?} overlaps {other:?}");
        }
    }
}

#[test]
fn clip_squares_only_reached_corners() {
    assert_eq!(
        SHAPE.intersect(Rect::new(0.0, 0.0, 200.0, 200.0)),
        Some(SHAPE)
    );
    assert_eq!(SHAPE.intersect(Rect::new(300.0, 0.0, 10.0, 10.0)), None);

    let clipped = SHAPE.intersect(Rect::new(0.0, 0.0, 60.0, 200.0)).unwrap();
    assert_eq!(clipped.rect, Rect::new(10.0, 10.0, 50.0, 40.0));
    assert_eq!(clipped.radii, CornerRadii::new(8.0, 0.0, 0.0, 8.0));
}

#[test]
fn inset_corners_stay_concentric() {
    let inset = RoundedRect::rect(Rect::new(11.0, 13.0, 50.0, 30.0));
    let clipped = inset.intersect(SHAPE).unwrap();
    assert_eq!(clipped.radii, CornerRadii::new(5.0, 0.0, 0.0, 1.0));

    let square = RoundedRect::rect(Rect::new(10.0, 10.0, 100.0, 20.0));
    let shared = square.intersect(SHAPE).unwrap();
    assert_eq!(shared.radii, CornerRadii::new(8.0, 8.0, 0.0, 0.0));
    assert_eq!(SHAPE.intersect(square), Some(shared));
}
