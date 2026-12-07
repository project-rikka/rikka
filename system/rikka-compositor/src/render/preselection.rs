use rikka_compositor_desktop::WindowId;
use rikka_compositor_geometry::Direction;
use rikka_renderer::Stroke;
use rikka_types::{Color, Rect as SceneRect, RoundedRect};

use super::edge::Edge;
use super::view::View;

const INSET: f32 = 6.0;
const WIDTH: f32 = 2.0;
const FILL_ALPHA: f32 = 0.24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Preselected {
    pub(crate) window: WindowId,
    pub(crate) direction: Direction,
    pub(crate) colour: Color,
}

impl Preselected {
    pub(super) fn key(self) -> (WindowId, Direction) {
        (self.window, self.direction)
    }

    pub(super) fn edge(self, window: RoundedRect, alpha: f32, view: View) -> Edge {
        let colour = self.colour.scale_alpha(alpha);
        Edge {
            shape: half(window, self.direction, view.measure(INSET)),
            fill: colour.scale_alpha(FILL_ALPHA),
            stroke: Stroke::new(view.measure(WIDTH).round(), colour),
            clip: None,
        }
    }
}

fn half(window: RoundedRect, direction: Direction, inset: f32) -> RoundedRect {
    let rect = window.rect;
    let (x, y) = (rect.x(), rect.y());
    let (width, height) = (rect.width(), rect.height());
    let half = match direction {
        Direction::Left => SceneRect::new(x, y, width / 2.0, height),
        Direction::Right => SceneRect::new(x + width / 2.0, y, width / 2.0, height),
        Direction::Up => SceneRect::new(x, y, width, height / 2.0),
        Direction::Down => SceneRect::new(x, y + height / 2.0, width, height / 2.0),
    };
    let inset = inset
        .min(half.width() / 2.0)
        .min(half.height() / 2.0)
        .max(0.0);
    RoundedRect::new(half.inflate(-inset), (window.radii.max() - inset).max(0.0))
}
