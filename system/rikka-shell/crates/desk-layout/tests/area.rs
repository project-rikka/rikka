use desk_layout::{Area, Size, Spot};
use rikka_types::Rect;

#[test]
fn rect_round_trips_through_spot() {
    let area = Area::for_desk(Rect::new(0.0, 40.0, 1920.0, 1040.0));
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
    let area = Area::for_desk(Rect::new(0.0, 0.0, 800.0, 600.0));
    for spot in [Spot::new(f32::NAN, 2.0), Spot::new(-1.0, f32::INFINITY)] {
        let rect = area.place(Size::Small, spot);
        assert!(area.room().contains_rect(&rect), "{spot:?} gave {rect:?}");
    }
    let outside = Rect::new(-400.0, 900.0, 100.0, 100.0);
    assert!(area.room().contains_rect(&area.contain(outside)));
}
