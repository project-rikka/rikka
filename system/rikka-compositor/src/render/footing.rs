use rikka_compositor_geometry::{Logical, Physical, Point, Rect, Scale, Size};
use rikka_types::{Rect as SceneRect, RoundedRect};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Footing {
    pub(crate) origin: Point<f64, Logical>,
    pub(crate) corner: Point<f64, Logical>,
    pub(crate) scale: Scale<f64>,
}

impl Footing {
    pub(crate) fn new(origin: Point<f64, Logical>, scale: impl Into<Scale<f64>>) -> Self {
        Self {
            origin,
            corner: Point::zero(),
            scale: scale.into(),
        }
    }

    pub(crate) fn cornered(self, corner: Point<f64, Logical>) -> Self {
        Self { corner, ..self }
    }

    pub(crate) fn zoom(&self) -> f32 {
        self.scale.x.min(self.scale.y) as f32
    }

    pub(crate) fn pixels(&self, area: Rect<f64, Logical>) -> Rect<i32, Physical> {
        let within = Rect::new(area.loc - self.corner, area.size);
        let mut pixels = within.to_physical_edges(self.scale);
        pixels.loc += (self.origin + self.corner).to_physical_edge(self.scale);
        pixels
    }

    pub(crate) fn shape(&self, shape: RoundedRect) -> RoundedRect {
        let rect = shape.rect;
        let area = Rect::new(
            Point::new(f64::from(rect.x()), f64::from(rect.y())),
            Size::new(f64::from(rect.width()), f64::from(rect.height())),
        );
        RoundedRect::new(
            SceneRect::from(self.pixels(area)),
            shape.radii * self.zoom(),
        )
    }
}
