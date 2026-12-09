use animator_sound::{SILENCE_DB, TrackId, decibels};
use animator_transport::Transport;
use rikka_app::prelude::*;

const CEILING_DB: f32 = 6.0;
const HOT_DB: f32 = -6.0;
const RADIUS: f32 = 2.0;
const HOT: Color = Color::rgb(0.95, 0.75, 0.25);
const CLIPPED: Color = Color::rgb(0.95, 0.3, 0.3);

pub(crate) struct Meter {
    transport: Transport,
    track: TrackId,
}

impl Meter {
    pub(crate) fn new(transport: &Transport, track: TrackId) -> Self {
        Self {
            transport: transport.clone(),
            track,
        }
    }
}

fn share(decibels: f32) -> f32 {
    ((decibels - SILENCE_DB) / (CEILING_DB - SILENCE_DB)).clamp(0.0, 1.0)
}

impl Widget for Meter {
    type State = ();

    fn paint(&self, _state: &mut (), ctx: &mut PaintCtx<'_>) {
        let palette = palette();
        let bounds = ctx.bounds();
        ctx.draw_quad(
            Quad::new(bounds)
                .radius(RADIUS)
                .fill(palette.text.scale_alpha(0.08)),
        );
        let playing = self.transport.is_playing();
        let level = match playing {
            true => self.transport.meter(self.track).level(),
            false => 0.0,
        };
        let decibels = decibels(level);
        let height = bounds.height() * share(decibels);
        if height > 0.0 {
            let colour = match decibels {
                at if at >= 0.0 => CLIPPED,
                at if at >= HOT_DB => HOT,
                _ => palette.success,
            };
            ctx.draw_quad(
                Quad::new(Rect::new(
                    bounds.x(),
                    bounds.max_y() - height,
                    bounds.width(),
                    height,
                ))
                .radius(RADIUS)
                .fill(colour),
            );
        }
        if playing {
            ctx.request_frame();
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.transport == other.transport && self.track == other.track
    }

    fn debug_name(&self) -> &'static str {
        "SoundMeter"
    }
}

impl std::fmt::Debug for Meter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Meter")
            .field("track", &self.track)
            .finish_non_exhaustive()
    }
}
