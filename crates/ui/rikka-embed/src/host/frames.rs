use std::time::{Duration, Instant};

use rikka_compositor_reactor::{Timestamp, Token};
use rikka_compositor_seat::CursorImage;
use rikka_compositor_surface::{Presentation, PresentationKind, Refresh, refreshed};
use rikka_picture::Tick;

use crate::host::Host;

const UNSEEN_PERIOD: Duration = Duration::from_millis(50);

#[derive(Debug, Default)]
pub(super) struct Frames {
    unseen: Option<Token>,
    sequence: u64,
}

impl Host {
    pub(super) fn request_frame(&mut self) {
        self.shared.repaint();
        if self.frames.unseen.is_some() {
            return;
        }
        self.frames.unseen = Some(self.reactor.after(UNSEEN_PERIOD, |host: &mut Host| {
            host.frames.unseen = None;
            host.tick(Tick {
                at: Instant::now(),
                period: UNSEEN_PERIOD,
            });
        }));
    }

    pub(super) fn tick(&mut self, tick: Tick) {
        if let Some(unseen) = self.frames.unseen.take() {
            self.reactor.remove(unseen);
        }
        self.frames.sequence += 1;
        let at = Timestamp::from_instant(tick.at);
        self.surfaces
            .frame_done_for(&self.placed, at.as_monotonic());
        if let CursorImage::Surface { surface, .. } = self.input.cursor {
            self.surfaces.frame_done(surface, at.as_monotonic());
        }
        let outputs = &self.outputs;
        let output = self.output;
        self.surfaces.take_feedback_for(&self.placed).presented(
            &Presentation {
                time: at.as_monotonic(),
                refresh: Refresh::Fixed(tick.period),
                sequence: self.frames.sequence,
                flags: PresentationKind::empty(),
            },
            |client| outputs.resources(output, client),
        );
        refreshed(self, output, (at + tick.period).as_monotonic());
    }
}
