use rikka_image::Region;
use rikka_types::Point;
use settings_avatar::Framing;

#[test]
fn crop_stays_a_square_inside_the_photo() {
    let start = Framing::new(400, 300);
    let cases = [
        (start, Region::new(50, 0, 300, 300)),
        (
            start.panned(Point::new(1000.0, 1000.0)),
            Region::new(100, 0, 300, 300),
        ),
        (
            start.panned(Point::new(-1000.0, 0.0)),
            Region::new(0, 0, 300, 300),
        ),
        (
            start.zoomed(2.0, Point::new(0.0, 0.0)),
            Region::new(25, 0, 150, 150),
        ),
        (
            start.zoomed(2.0, Point::new(400.0, 300.0)),
            Region::new(225, 150, 150, 150),
        ),
        (
            start.zoomed(0.25, Point::new(0.0, 0.0)),
            Region::new(50, 0, 300, 300),
        ),
    ];
    for (framing, region) in cases {
        assert_eq!(framing.region(), region, "{framing:?}");
    }
}
