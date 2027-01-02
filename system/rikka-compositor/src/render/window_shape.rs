use rikka_compositor_geometry::{Logical, Physical, Point, Rect};
use rikka_renderer::Stroke;
use rikka_theme::Corner;
use rikka_types::{Color, Rect as SceneRect, RoundedRect};

use super::edge::Edge;
use super::shadow::{Cast, Shading};
use super::tree::Placement;
use super::view::View;

const RADIUS: f32 = Corner::Window.radius();

const EDGE_WIDTH: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Contour {
    pub(crate) rounding: f32,
    pub(crate) relief: f32,
}

impl Contour {
    pub(crate) const FREE: Contour = Contour {
        rounding: 1.0,
        relief: 1.0,
    };

    pub(crate) const FRAMED: Contour = Contour {
        rounding: 1.0,
        relief: 0.0,
    };

    pub(crate) const FLUSH: Contour = Contour {
        rounding: 0.0,
        relief: 0.0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowShape {
    pub(crate) geometry: Rect<i32, Logical>,
    pub(crate) contour: Contour,
}

impl WindowShape {
    fn relief(self) -> f32 {
        self.contour.relief.clamp(0.0, 1.0)
    }

    pub(crate) fn radius(self) -> f32 {
        RADIUS * self.contour.rounding.clamp(0.0, 1.0)
    }

    pub(crate) fn place(self, placement: &Placement, drawn_at: Point<i32, Logical>) -> Shaped {
        let inset = (self.geometry.loc - drawn_at).to_f64();
        let footing = placement.footing;
        let rect = footing.pixels(Rect::new(inset, self.geometry.size.to_f64()));
        Shaped::new(self, rect, footing.zoom())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shaped {
    pub(crate) shape: WindowShape,
    pub(crate) area: RoundedRect,
    zoom: f32,
}

impl Shaped {
    pub(crate) fn new(shape: WindowShape, rect: Rect<i32, Physical>, zoom: f32) -> Self {
        Self {
            shape,
            area: RoundedRect::new(SceneRect::from(rect), shape.radius() * zoom),
            zoom,
        }
    }

    pub(crate) fn clip(&self) -> Option<RoundedRect> {
        (self.area.radii.max() > 0.0).then_some(self.area)
    }

    pub(crate) fn cast(&self, shading: &Shading, focus: f32, alpha: f32) -> Option<Cast> {
        shading.cast(self.area, self.zoom, focus, alpha * self.shape.relief())
    }

    pub(crate) fn edge(&self, colour: Color, alpha: f32, view: View) -> Option<Edge> {
        let shown = colour.scale_alpha(self.shape.relief() * alpha);
        let stretch = self.zoom / view.scale as f32;
        (shown.a > 0.0).then(|| Edge {
            shape: self.area,
            fill: Color::TRANSPARENT,
            stroke: Stroke::new((view.line(EDGE_WIDTH) * stretch).round().max(1.0), shown),
            clip: None,
        })
    }
}
