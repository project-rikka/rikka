mod canvas;
mod columns;
mod demo;
mod inks;
mod lines;
mod radial;

use desk_layout::Visualizer;
use desk_layout::visualizer::{Backing, Origin, Style};
use rikka_types::{Color, Point, Rect};
use rikka_ui::{Element, PaintCtx, Styled, motion};
use rikka_widgets::container;
use shell_feeds::{Cover as Art, cover};

use crate::widgets::Mode;
use crate::widgets::card::INSET;
use crate::widgets::sources::Sources;
use crate::widgets::visualizer::canvas::{Cover, canvas};
use crate::widgets::visualizer::inks::Inks;
use crate::widgets::visualizer::radial::Center;

#[derive(Clone, Copy)]
struct Look {
    thickness: f32,
    roundness: f32,
    glow: f32,
    fill: f32,
    peaks: f32,
    hub: f32,
    origin: Origin,
}

struct Plot<'a> {
    rect: Rect,
    values: &'a [f32],
    peaks: Option<&'a [f32]>,
    inks: &'a Inks,
    look: Look,
    center: Option<Center<'a>>,
}

const HALOS: [(f32, f32); 2] = [(6.0, 0.2), (14.0, 0.08)];

impl Plot<'_> {
    fn place(&self, index: usize) -> f32 {
        index as f32 / self.values.len().saturating_sub(1).max(1) as f32
    }
}

fn halo(ctx: &mut PaintCtx<'_>, (from, to): (Point, Point), width: f32, glow: f32, color: Color) {
    for (widen, alpha) in HALOS {
        ctx.draw_segment(
            from,
            to,
            width + widen * glow,
            color.scale_alpha(alpha * glow),
        );
    }
}

#[must_use]
pub(crate) fn view(visualizer: &Visualizer, sources: &Sources, mode: Mode) -> Element {
    let cover = (visualizer.style == Style::Radial && visualizer.art)
        .then(|| sources.player.get())
        .flatten()
        .and_then(|player| match cover(player.track.as_ref()) {
            Art::Picture(source) => Some(Cover {
                source,
                spinning: player.is_playing(),
            }),
            Art::Blank => None,
        });
    let drawn = canvas(
        visualizer.clone(),
        sources.audio_capture.tap(),
        cover,
        mode == Mode::Shown,
    )
    .fill();
    let framed = match visualizer.backing {
        Backing::Card => container(drawn).padding(INSET),
        Backing::Bare => container(drawn),
    };
    let shape = (
        visualizer.style,
        visualizer.backing,
        visualizer.origin,
        visualizer.channels,
    );
    motion::swap(shape, framed.fill())
}
