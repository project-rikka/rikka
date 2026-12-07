use rikka_compositor_desktop::WindowId;
use rikka_renderer::Stroke;
use rikka_types::{Color, CornerRadii, RoundedRect};

use super::edge::Edge;
use super::view::View;

const WIDTH: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Outline {
    pub(crate) window: WindowId,
    pub(crate) colour: Color,
}

impl Outline {
    pub(super) fn edge(self, around: RoundedRect, alpha: f32, view: View) -> Edge {
        let width = view.measure(WIDTH).round();
        Edge {
            shape: surrounding(around, width),
            fill: Color::TRANSPARENT,
            stroke: Stroke::new(width, self.colour.scale_alpha(alpha)),
            clip: None,
        }
    }
}

fn surrounding(around: RoundedRect, width: f32) -> RoundedRect {
    let grown = |radius: f32| match radius > 0.0 {
        true => radius + width,
        false => 0.0,
    };
    let radii = around.radii;
    RoundedRect::new(
        around.rect.inflate(width),
        CornerRadii::new(
            grown(radii.top_left),
            grown(radii.top_right),
            grown(radii.bottom_right),
            grown(radii.bottom_left),
        ),
    )
}
