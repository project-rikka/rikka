use std::cmp::Reverse;

use rikka_compositor_geometry::{Direction, Logical, Rect};

#[derive(Debug, Clone, Copy)]
struct Bearing {
    gap: i32,
    overlap: i32,
}

impl Bearing {
    fn of(from: Rect<i32, Logical>, to: Rect<i32, Logical>, direction: Direction) -> Option<Self> {
        let horizontal = |rect: Rect<i32, Logical>| (rect.loc.x, rect.loc.x + rect.size.w);
        let vertical = |rect: Rect<i32, Logical>| (rect.loc.y, rect.loc.y + rect.size.h);
        let gap = match direction {
            Direction::Left => horizontal(from).0 - horizontal(to).1,
            Direction::Right => horizontal(to).0 - horizontal(from).1,
            Direction::Up => vertical(from).0 - vertical(to).1,
            Direction::Down => vertical(to).0 - vertical(from).1,
        };
        let (across_from, across_to) = match direction.is_horizontal() {
            true => (vertical(from), vertical(to)),
            false => (horizontal(from), horizontal(to)),
        };
        let overlap = across_from.1.min(across_to.1) - across_from.0.max(across_to.0);
        (gap >= 0).then_some(Self { gap, overlap })
    }

    fn separation(self) -> i32 {
        (-self.overlap).max(0)
    }
}

pub fn neighbour<T: Copy>(
    from: Rect<i32, Logical>,
    direction: Direction,
    candidates: impl IntoIterator<Item = (T, Rect<i32, Logical>)>,
    rank: impl Fn(T) -> usize,
) -> Option<T> {
    bearings(from, direction, candidates)
        .filter(|(_, bearing)| bearing.overlap > 0)
        .min_by_key(|(candidate, bearing)| {
            (bearing.gap, rank(*candidate), Reverse(bearing.overlap))
        })
        .map(|(candidate, _)| candidate)
}

pub fn entered<T: Copy>(
    from: Rect<i32, Logical>,
    direction: Direction,
    candidates: impl IntoIterator<Item = (T, Rect<i32, Logical>)>,
    rank: impl Fn(T) -> usize,
) -> Option<T> {
    bearings(from, direction, candidates)
        .min_by_key(|(candidate, bearing)| {
            (
                bearing.overlap <= 0,
                bearing.gap,
                bearing.separation(),
                rank(*candidate),
                Reverse(bearing.overlap),
            )
        })
        .map(|(candidate, _)| candidate)
}

fn bearings<T>(
    from: Rect<i32, Logical>,
    direction: Direction,
    candidates: impl IntoIterator<Item = (T, Rect<i32, Logical>)>,
) -> impl Iterator<Item = (T, Bearing)> {
    candidates.into_iter().filter_map(move |(candidate, rect)| {
        Bearing::of(from, rect, direction).map(|bearing| (candidate, bearing))
    })
}
