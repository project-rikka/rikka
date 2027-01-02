use crate::{Logical, Physical, Point, Rect, Scale, Size};

const NOISE: f64 = 1e-6;

/// The pixel edge closest to `at`. A tie always goes forward, as it does when clients size their
/// buffers, so moving a shape by whole pixels never changes how it is rounded.
#[must_use]
pub fn nearest_edge(at: f64) -> i32 {
    (at + 0.5 + NOISE).floor() as i32
}

impl<S> Point<f64, S> {
    /// The whole point closest to this one, rounded as [`nearest_edge`] does.
    #[must_use]
    pub fn nearest(self) -> Point<i32, S> {
        Point::new(nearest_edge(self.x), nearest_edge(self.y))
    }
}

impl<S> Size<f64, S> {
    /// The whole size closest to this one, rounded as [`nearest_edge`] does.
    #[must_use]
    pub fn nearest(self) -> Size<i32, S> {
        Size::new(nearest_edge(self.w), nearest_edge(self.h))
    }
}

impl Point<f64, Logical> {
    /// The pixel this point falls on when everything around it is aligned to whole pixels.
    #[must_use]
    pub fn to_physical_edge(self, scale: impl Into<Scale<f64>>) -> Point<i32, Physical> {
        let scale = scale.into();
        Point::new(
            nearest_edge(self.x * scale.x),
            nearest_edge(self.y * scale.y),
        )
    }

    /// The point where this one is shown once it is aligned to whole pixels.
    #[must_use]
    pub fn aligned(self, scale: impl Into<Scale<f64>>) -> Point<f64, Logical> {
        let scale = scale.into();
        self.to_physical_edge(scale).to_f64().to_logical(scale)
    }
}

impl Rect<f64, Logical> {
    /// The pixels this area covers inside a surface whose origin lies on a whole pixel.
    #[must_use]
    pub fn to_physical_edges(self, scale: impl Into<Scale<f64>>) -> Rect<i32, Physical> {
        let scale = scale.into();
        let start = self.loc.to_physical_edge(scale);
        let end = (self.loc + self.size).to_physical_edge(scale);
        Rect::new(start, Size::new(end.x - start.x, end.y - start.y))
    }
}
