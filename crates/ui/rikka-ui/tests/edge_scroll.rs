use std::time::{Duration, Instant};

use rikka_types::{Point, Rect};
use rikka_ui::scroll::{EdgeAxes, EdgeScroll};

const VIEW: Rect = Rect::new(100.0, 50.0, 400.0, 300.0);
const FRAME: Duration = Duration::from_millis(16);

fn travel(pointer: Point, axes: EdgeAxes) -> Option<Point> {
    let mut scroll = EdgeScroll::default();
    let start = Instant::now();
    let first = scroll.step(VIEW, pointer, axes, start)?;
    assert_eq!(first, Point::ZERO, "the first frame only starts the clock");
    scroll.step(VIEW, pointer, axes, start + FRAME)
}

#[test]
fn travel_grows_with_the_overshoot_toward_the_nearer_edge() {
    let middle = Point::new(300.0, 200.0);
    assert_eq!(travel(middle, EdgeAxes::Both), None, "the middle is calm");
    let near = travel(Point::new(110.0, 200.0), EdgeAxes::Both).expect("near the left edge");
    let past = travel(Point::new(40.0, 200.0), EdgeAxes::Both).expect("past the left edge");
    assert!(near.x < 0.0 && near.y == 0.0, "{near:?}");
    assert!(
        past.x < near.x,
        "farther out scrolls faster: {past:?} {near:?}"
    );
    let below = travel(Point::new(300.0, 360.0), EdgeAxes::Both).expect("below the view");
    assert!(below.y > 0.0 && below.x == 0.0, "{below:?}");
    let far = travel(Point::new(-5000.0, 200.0), EdgeAxes::Both).expect("far out");
    let farther = travel(Point::new(-9000.0, 200.0), EdgeAxes::Both).expect("farther out");
    assert_eq!(far, farther, "the speed is capped");
}

#[test]
fn only_the_asked_axes_scroll() {
    let corner = Point::new(90.0, 40.0);
    let both = travel(corner, EdgeAxes::Both).expect("both axes");
    assert!(both.x < 0.0 && both.y < 0.0);
    let across = travel(corner, EdgeAxes::Horizontal).expect("across");
    assert_eq!(across, Point::new(both.x, 0.0));
    assert_eq!(travel(Point::new(300.0, 40.0), EdgeAxes::Horizontal), None);
}

#[test]
fn a_stall_never_jumps() {
    let mut scroll = EdgeScroll::default();
    let pointer = Point::new(VIEW.max_x() + 10.0, 200.0);
    let start = Instant::now();
    scroll.step(VIEW, pointer, EdgeAxes::Horizontal, start);
    let stalled = scroll
        .step(
            VIEW,
            pointer,
            EdgeAxes::Horizontal,
            start + Duration::from_secs(5),
        )
        .expect("still scrolling");
    let mut fresh = EdgeScroll::default();
    fresh.step(VIEW, pointer, EdgeAxes::Horizontal, start);
    let brief = fresh
        .step(VIEW, pointer, EdgeAxes::Horizontal, start + FRAME)
        .expect("scrolling");
    assert!(
        stalled.x > brief.x && stalled.x < brief.x * 4.0,
        "{stalled:?} {brief:?}"
    );
}
