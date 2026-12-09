use crate::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResizeEdge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy)]
enum Side {
    Low,
    High,
}

impl ResizeEdge {
    #[must_use]
    pub fn near(bounds: Rect, at: Point, band: f32, corner: f32) -> Option<ResizeEdge> {
        let (left, right) = (at.x - bounds.min_x(), bounds.max_x() - at.x);
        let (top, bottom) = (at.y - bounds.min_y(), bounds.max_y() - at.y);
        if left < 0.0 || right < 0.0 || top < 0.0 || bottom < 0.0 {
            return None;
        }
        let x = side(left, right, band);
        let y = side(top, bottom, band);
        if x.is_none() && y.is_none() {
            return None;
        }
        let x = x.or_else(|| side(left, right, corner));
        let y = y.or_else(|| side(top, bottom, corner));
        Some(match (x, y) {
            (Some(Side::Low), Some(Side::Low)) => ResizeEdge::TopLeft,
            (Some(Side::High), Some(Side::Low)) => ResizeEdge::TopRight,
            (Some(Side::Low), Some(Side::High)) => ResizeEdge::BottomLeft,
            (Some(Side::High), Some(Side::High)) => ResizeEdge::BottomRight,
            (Some(Side::Low), None) => ResizeEdge::Left,
            (Some(Side::High), None) => ResizeEdge::Right,
            (None, Some(Side::Low)) => ResizeEdge::Top,
            (None, Some(Side::High)) => ResizeEdge::Bottom,
            (None, None) => return None,
        })
    }
}

fn side(low: f32, high: f32, reach: f32) -> Option<Side> {
    if low <= reach {
        Some(Side::Low)
    } else if high <= reach {
        Some(Side::High)
    } else {
        None
    }
}
