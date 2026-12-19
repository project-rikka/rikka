use desk_layout::{EDGES, Snapper, handle, stretch};
use rikka_types::{Point, Rect, ResizeEdge, Size};

const RECT: Rect = Rect::new(100.0, 100.0, 400.0, 200.0);
const SCREEN: Rect = Rect::new(0.0, 0.0, 1000.0, 800.0);

#[test]
fn stretching_moves_only_the_gripped_edges() {
    let least = Size::new(50.0, 50.0);
    let cases = [
        (
            ResizeEdge::Right,
            Point::new(80.0, 40.0),
            Rect::new(100.0, 100.0, 480.0, 200.0),
        ),
        (
            ResizeEdge::TopLeft,
            Point::new(-30.0, -20.0),
            Rect::new(70.0, 80.0, 430.0, 220.0),
        ),
        (
            ResizeEdge::Left,
            Point::new(900.0, 0.0),
            Rect::new(450.0, 100.0, 50.0, 200.0),
        ),
        (
            ResizeEdge::BottomRight,
            Point::new(900.0, 900.0),
            Rect::new(100.0, 100.0, 900.0, 700.0),
        ),
        (
            ResizeEdge::Top,
            Point::new(0.0, -500.0),
            Rect::new(100.0, 0.0, 400.0, 300.0),
        ),
    ];
    for (edge, by, expected) in cases {
        assert_eq!(stretch(edge, RECT, by, least, SCREEN), expected, "{edge:?}");
    }
}

#[test]
fn handles_sit_on_their_edges() {
    for edge in EDGES {
        let point = handle(edge, RECT);
        let on_x = [RECT.min_x(), RECT.center().x, RECT.max_x()].contains(&point.x);
        let on_y = [RECT.min_y(), RECT.center().y, RECT.max_y()].contains(&point.y);
        assert!(
            on_x && on_y && point != RECT.center(),
            "{edge:?} at {point:?}"
        );
    }
}

#[test]
fn stretching_snaps_only_the_dragged_edges() {
    let others = [Rect::new(600.0, 100.0, 200.0, 100.0)];
    let snapper = Snapper::new(SCREEN, &others).reach(8.0);
    let widened = snapper.stretch(Rect::new(100.0, 105.0, 495.0, 300.0), ResizeEdge::Right);
    assert_eq!(widened.rect, Rect::new(100.0, 105.0, 500.0, 300.0));
    let cornered = snapper.stretch(Rect::new(4.0, 300.0, 300.0, 200.0), ResizeEdge::TopLeft);
    assert_eq!(cornered.rect, Rect::new(0.0, 300.0, 304.0, 200.0));
}
