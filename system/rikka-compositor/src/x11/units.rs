use rikka_compositor_geometry::{Logical, Point, Rect, Size, nearest_edge};
use rikka_compositor_xwm::{FrameExtents, Geometry};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct XUnits(f64);

impl Default for XUnits {
    fn default() -> Self {
        Self(1.0)
    }
}

impl XUnits {
    pub(super) fn covering(scales: impl Iterator<Item = f64>) -> Option<Self> {
        scales
            .reduce(f64::max)
            .map(|largest| Self(largest.max(1.0)))
    }

    pub(crate) fn factor(self) -> f64 {
        self.0
    }

    pub(crate) fn length(self, pixels: u32) -> i32 {
        nearest_edge(f64::from(pixels) / self.0).max(1)
    }

    pub(crate) fn limits(self, least: u32, most: u32) -> (i32, i32) {
        let shortest = match self.length(least) {
            _ if least == 0 => 0,
            near if self.pixels(near) < least => near.saturating_add(1),
            near => near,
        };
        let longest = match self.length(most) {
            _ if most == 0 => 0,
            near if self.pixels(near) > most => (near - 1).max(1),
            near => near,
        };
        match longest > 0 && shortest > longest {
            true => (self.length(least), self.length(most)),
            false => (shortest, longest),
        }
    }

    pub(crate) fn size(self, geometry: Geometry) -> Size<i32, Logical> {
        Size::new(self.length(geometry.width), self.length(geometry.height))
    }

    pub(crate) fn location(self, (x, y): (i32, i32)) -> Point<f64, Logical> {
        Point::new(f64::from(x) / self.0, f64::from(y) / self.0)
    }

    pub(crate) fn rect(self, geometry: Geometry) -> Rect<i32, Logical> {
        let at = self.location((geometry.x, geometry.y));
        Rect::new(at.nearest(), self.size(geometry))
    }

    pub(crate) fn pixel(self, at: Point<f64, Logical>) -> (i32, i32) {
        at.upscale(self.0).nearest().into()
    }

    pub(super) fn geometry(
        self,
        at: Point<f64, Logical>,
        size: Size<i32, Logical>,
        standing: Option<(u32, u32)>,
    ) -> Geometry {
        let (x, y) = self.pixel(at);
        let side = |logical: i32, standing: Option<u32>| {
            let logical = logical.max(1);
            standing
                .filter(|pixels| self.length(*pixels) == logical)
                .unwrap_or_else(|| self.pixels(logical))
        };
        Geometry::new(
            x,
            y,
            side(size.w, standing.map(|(width, _)| width)),
            side(size.h, standing.map(|(_, height)| height)),
        )
    }

    pub(super) fn extents(self, extents: FrameExtents) -> FrameExtents {
        let pixels = |length: u32| match i32::try_from(length) {
            Ok(length) if length > 0 => self.pixels(length),
            _ => 0,
        };
        FrameExtents {
            left: pixels(extents.left),
            right: pixels(extents.right),
            top: pixels(extents.top),
            bottom: pixels(extents.bottom),
        }
    }

    fn pixels(self, logical: i32) -> u32 {
        nearest_edge(f64::from(logical) * self.0)
            .max(1)
            .unsigned_abs()
    }
}
