use rikka_timeline::{TimeScale, ZoomRange};

const RANGE: ZoomRange = ZoomRange {
    farthest: 0.05,
    nearest: 48.0,
};

fn scale(width: f32, end: f64) -> TimeScale {
    let mut scale = TimeScale::new(4.0, RANGE);
    scale.set_width(width);
    scale.set_end(end);
    scale
}

#[test]
fn zooming_keeps_the_frame_under_the_pointer() {
    let mut scale = scale(800.0, 10_000.0);
    scale.scroll_to(300.0);
    for (factor, around) in [(1.2, 250.0), (0.5, 40.0), (3.0, 799.0)] {
        let pinned = scale.frame_at(around);
        scale.zoom_at(factor, around);
        assert!(
            (scale.frame_at(around) - pinned).abs() < 1e-9,
            "{factor} at {around}"
        );
    }
}

#[test]
fn scrolling_stops_at_the_start_and_half_a_view_past_the_end() {
    let mut scale = scale(400.0, 1_000.0);
    scale.scroll_by(-50.0);
    assert_eq!(scale.first(), 0.0);
    scale.scroll_by(1e9);
    assert_eq!(scale.first(), 1_000.0 - scale.span() / 2.0);
    let mut short = self::scale(400.0, 50.0);
    short.scroll_by(1e9);
    assert_eq!(short.first(), 0.0);
    assert!(!short.extent().scrolls());
}

#[test]
fn following_pages_ahead_only_when_the_frame_leaves_the_view() {
    let mut scale = scale(400.0, 10_000.0);
    scale.follow(50.0);
    assert_eq!(scale.first(), 0.0);
    scale.follow(500.0);
    assert!(scale.first() < 500.0 && scale.last() > 500.0);
    let shown = scale.first();
    scale.follow(scale.first() + 1.0);
    assert_eq!(scale.first(), shown);
}
