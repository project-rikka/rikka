use rikka_nt_measures::geometry::{Point, Rect};

#[test]
fn windows_stay_within_16_bit_coordinates() {
    let cases = [
        ((10, -20, 300, 400), Rect::new(10, -20, 310, 380)),
        (
            (-32000, -32000, 160, 28),
            Rect::new(-32000, -32000, -31840, -31972),
        ),
        (
            (i32::MIN, i32::MAX, 5, 5),
            Rect::new(-32768, 32767, -32763, 32772),
        ),
        ((0, 0, -1, i32::MAX), Rect::new(0, 0, 0, 32767)),
    ];
    for ((left, top, width, height), expected) in cases {
        assert_eq!(Rect::of_window(left, top, width, height), expected);
    }
}

#[test]
fn windows_opened_at_a_point_have_an_edge_there() {
    const REACH: i32 = 8;
    let at = Point { x: 1715, y: 70 };
    let cases = [
        ("not yet sized", Rect::from_size(1715, 70, 2, 1), true),
        ("to the right", Rect::from_size(1715, 70, 200, 456), true),
        ("to the left", Rect::from_size(1486, 70, 229, 456), true),
        ("above", Rect::from_size(1600, -386, 229, 456), true),
        ("a little apart", Rect::from_size(1720, 75, 200, 456), true),
        ("too far apart", Rect::from_size(1730, 70, 200, 456), false),
        ("all around", Rect::from_size(0, 0, 1920, 1080), false),
        ("elsewhere", Rect::from_size(320, 180, 1280, 720), false),
    ];
    for (name, rect, is_opened_there) in cases {
        assert_eq!(rect.has_edge_near(at, REACH), is_opened_there, "{name}");
    }
}
