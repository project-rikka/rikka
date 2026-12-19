use rikka_types::{Point, Rect, ResizeEdge, Size};

pub const EDGES: [ResizeEdge; 8] = [
    ResizeEdge::Left,
    ResizeEdge::Right,
    ResizeEdge::Top,
    ResizeEdge::Bottom,
    ResizeEdge::TopLeft,
    ResizeEdge::TopRight,
    ResizeEdge::BottomLeft,
    ResizeEdge::BottomRight,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Start,
    Finish,
}

pub(crate) fn horizontal(edge: ResizeEdge) -> Option<End> {
    match edge {
        ResizeEdge::Left | ResizeEdge::TopLeft | ResizeEdge::BottomLeft => Some(End::Start),
        ResizeEdge::Right | ResizeEdge::TopRight | ResizeEdge::BottomRight => Some(End::Finish),
        ResizeEdge::Top | ResizeEdge::Bottom => None,
    }
}

pub(crate) fn vertical(edge: ResizeEdge) -> Option<End> {
    match edge {
        ResizeEdge::Top | ResizeEdge::TopLeft | ResizeEdge::TopRight => Some(End::Start),
        ResizeEdge::Bottom | ResizeEdge::BottomLeft | ResizeEdge::BottomRight => Some(End::Finish),
        ResizeEdge::Left | ResizeEdge::Right => None,
    }
}

#[must_use]
pub fn handle(edge: ResizeEdge, rect: Rect) -> Point {
    let along = |end: Option<End>, start: f32, finish: f32| match end {
        Some(End::Start) => start,
        Some(End::Finish) => finish,
        None => (start + finish) / 2.0,
    };
    Point::new(
        along(horizontal(edge), rect.min_x(), rect.max_x()),
        along(vertical(edge), rect.min_y(), rect.max_y()),
    )
}

#[must_use]
pub fn stretch(edge: ResizeEdge, rect: Rect, by: Point, least: Size, within: Rect) -> Rect {
    let (mut left, mut right) = (rect.min_x(), rect.max_x());
    let (mut top, mut bottom) = (rect.min_y(), rect.max_y());
    match horizontal(edge) {
        Some(End::Start) => left = between(left + by.x, within.min_x(), right - least.width),
        Some(End::Finish) => right = between(right + by.x, left + least.width, within.max_x()),
        None => {}
    }
    match vertical(edge) {
        Some(End::Start) => top = between(top + by.y, within.min_y(), bottom - least.height),
        Some(End::Finish) => bottom = between(bottom + by.y, top + least.height, within.max_y()),
        None => {}
    }
    Rect::new(left, top, right - left, bottom - top)
}

fn between(value: f32, least: f32, most: f32) -> f32 {
    value.max(least).min(most)
}
