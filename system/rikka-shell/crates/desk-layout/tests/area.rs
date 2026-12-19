use desk_layout::{Area, Frame, LEAST_SHARE, Size, Spot};
use rikka_types::Rect;

const SCREEN: Rect = Rect::new(0.0, 0.0, 1920.0, 1080.0);
const DESK: Rect = Rect::new(0.0, 40.0, 1920.0, 1040.0);

#[test]
fn rect_round_trips_through_spot() {
    let area = Area::new(SCREEN, DESK);
    let room = area.room();
    for (x, y) in [(0.0, 0.0), (137.0, 402.0), (1000.0, 11.0)] {
        let extent = Size::Medium.extent();
        let rect = Rect::new(
            room.min_x() + x,
            room.min_y() + y,
            extent.width,
            extent.height,
        );
        let spot = area.spot_of(rect);
        assert_eq!(area.place(Size::Medium, spot), rect, "{x},{y}");
    }
}

#[test]
fn spots_clamp_to_area() {
    let screen = Rect::new(0.0, 0.0, 800.0, 600.0);
    let area = Area::new(screen, screen);
    for spot in [Spot::new(f32::NAN, 2.0), Spot::new(-1.0, f32::INFINITY)] {
        let rect = area.place(Size::Small, spot);
        assert!(area.room().contains_rect(&rect), "{spot:?} gave {rect:?}");
    }
    let outside = Rect::new(-400.0, 900.0, 100.0, 100.0);
    assert!(area.room().contains_rect(&area.contain(outside)));
}

#[test]
fn frames_reach_the_screen_edges_past_the_taskbar() {
    let area = Area::new(SCREEN, DESK);
    let strip = area.frame_rect(Frame::new(0.0, 0.8, 1.0, 0.2));
    assert_eq!(strip, Rect::new(0.0, 864.0, 1920.0, 216.0));
    let whole = area.frame_rect(Frame::new(0.0, 0.0, 1.0, 1.0));
    assert_eq!(whole, SCREEN);
}

#[test]
fn rect_round_trips_through_frame() {
    let area = Area::new(SCREEN, DESK);
    for rect in [
        Rect::new(0.0, 0.0, 1920.0, 300.0),
        Rect::new(240.0, 720.0, 960.0, 360.0),
        Rect::new(1500.0, 10.0, 420.0, 1000.0),
    ] {
        assert_eq!(area.frame_rect(area.frame_of(rect)), rect);
    }
}

#[test]
fn frames_stay_on_screen_and_keep_a_least_size() {
    let cases = [
        Frame::new(0.9, 0.9, 0.5, 0.5),
        Frame::new(-3.0, f32::NAN, 0.0, 2.0),
        Frame::new(f32::INFINITY, 0.2, f32::NAN, 0.001),
    ];
    for frame in cases {
        assert!(
            frame.width >= LEAST_SHARE && frame.height >= LEAST_SHARE,
            "{frame:?}"
        );
        assert!(
            frame.left >= 0.0 && frame.left + frame.width <= 1.0,
            "{frame:?}"
        );
        assert!(
            frame.top >= 0.0 && frame.top + frame.height <= 1.0,
            "{frame:?}"
        );
    }
}

#[test]
fn held_rects_stay_on_screen() {
    let area = Area::new(SCREEN, DESK);
    let held = area.hold(Rect::new(-200.0, 1000.0, 600.0, 300.0));
    assert!(SCREEN.contains_rect(&held), "{held:?}");
    assert_eq!((held.width(), held.height()), (600.0, 300.0));
}
