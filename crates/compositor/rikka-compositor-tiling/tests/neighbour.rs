use rikka_compositor_geometry::{Direction, Logical, Rect};
use rikka_compositor_tiling::{entered, neighbour};

fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect<i32, Logical> {
    Rect::new((x, y).into(), (w, h).into())
}

fn tiles() -> [(u32, Rect<i32, Logical>); 4] {
    [
        (0, rect(0, 0, 100, 100)),
        (1, rect(110, 0, 100, 45)),
        (2, rect(110, 55, 100, 45)),
        (3, rect(220, 0, 100, 100)),
    ]
}

fn others(from: u32) -> impl Iterator<Item = (u32, Rect<i32, Logical>)> {
    tiles().into_iter().filter(move |(tile, _)| *tile != from)
}

fn tile(window: u32) -> Rect<i32, Logical> {
    tiles()[window as usize].1
}

#[test]
fn neighbour_is_the_nearest_tile_sharing_an_edge() {
    let cases = [
        (0, Direction::Right, Some(1)),
        (0, Direction::Left, None),
        (1, Direction::Down, Some(2)),
        (1, Direction::Up, None),
        (1, Direction::Right, Some(3)),
        (2, Direction::Left, Some(0)),
        (3, Direction::Left, Some(1)),
    ];
    for (from, direction, expected) in cases {
        assert_eq!(
            neighbour(tile(from), direction, others(from), |_| 0),
            expected,
            "{from} {direction:?}"
        );
    }
}

#[test]
fn neighbour_ties_go_to_the_most_recently_focused() {
    let recency = [2, 1];
    let rank = |window: u32| {
        recency
            .iter()
            .position(|recent| *recent == window)
            .unwrap_or(usize::MAX)
    };
    assert_eq!(
        neighbour(tile(0), Direction::Right, others(0), rank),
        Some(2)
    );
    assert_eq!(
        neighbour(tile(3), Direction::Left, others(3), rank),
        Some(2)
    );
}

#[test]
fn entered_prefers_overlap_and_settles_for_the_nearest() {
    let below = rect(0, 300, 100, 100);
    assert_eq!(entered(below, Direction::Up, tiles(), |_| 0), Some(0));

    let beyond = rect(400, 0, 100, 100);
    let offset = [(7, rect(0, 200, 50, 50)), (8, rect(0, 300, 50, 50))];
    assert_eq!(entered(beyond, Direction::Left, offset, |_| 0), Some(7));
    assert_eq!(neighbour(beyond, Direction::Left, offset, |_| 0), None);
}
