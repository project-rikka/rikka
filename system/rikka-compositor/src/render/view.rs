use rikka_compositor_geometry::{Logical, Physical, Point, Rect};
use rikka_types::{CornerRadii, Rect as SceneRect};

use super::footing::Footing;
use crate::outputs::Output;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct View {
    pub(crate) area: Rect<i32, Logical>,
    pub(crate) scale: f64,
}

impl View {
    pub(crate) fn from_output(output: &Output) -> Option<Self> {
        Some(Self {
            area: output.area()?,
            scale: output.scale().factor(),
        })
    }

    pub(crate) fn rect(self, rect: Rect<i32, Logical>) -> SceneRect {
        self.pixels(rect.to_f64())
    }

    pub(crate) fn screen(self) -> Rect<i32, Physical> {
        Rect::from_size(self.area.size.to_f64()).to_physical_edges(self.scale)
    }

    pub(crate) fn footing(self) -> Footing {
        let corner = self.area.loc.to_f64();
        Footing::new(Point::zero() - corner, self.scale).cornered(corner)
    }

    pub(crate) fn pixels(self, rect: Rect<f64, Logical>) -> SceneRect {
        self.footing().pixels(rect).into()
    }

    pub(crate) fn radii(self, radii: CornerRadii) -> CornerRadii {
        radii * self.scale as f32
    }

    pub(crate) fn line(self, width: f32) -> f32 {
        (width * self.scale as f32).floor().max(1.0)
    }

    pub(crate) fn measure(self, length: f32) -> f32 {
        (length * self.scale as f32).max(1.0)
    }
}
