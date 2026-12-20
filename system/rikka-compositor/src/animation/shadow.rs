use std::time::{Duration, Instant};

use rikka_animation::{Presence, tokens};
use rikka_theme::Shadows;

use super::stepper::Stepper;
use crate::render::Shading;

#[derive(Debug, Default)]
pub(crate) struct ShadowPresence {
    presence: Option<Presence>,
    style: Option<Shadows>,
    shown: bool,
    stepper: Stepper,
}

impl ShadowPresence {
    pub(crate) fn advance(&mut self, now: Instant) {
        let elapsed = self.stepper.step(now);
        self.step(elapsed);
    }

    pub(crate) fn follow(
        &mut self,
        wanted: Option<Shadows>,
        animate: bool,
    ) -> (Option<Shading>, bool) {
        self.shown = wanted.is_some();
        if wanted.is_some() {
            self.style = wanted;
        }
        let resting = match self.shown {
            true => Presence::SHOWN,
            false => Presence::HIDDEN,
        };
        match (&mut self.presence, animate) {
            (Some(_), true) => self.step(Duration::ZERO),
            (presence, _) => *presence = Some(resting),
        }
        let presence = self.presence.unwrap_or(resting);
        let running = !presence.is_resting();
        if !running && !self.shown {
            self.style = None;
        }
        let shading = self
            .style
            .filter(|_| presence.progress() > 0.0)
            .map(|style| Shading {
                style,
                shown: presence.progress(),
            });
        (shading, running)
    }

    fn step(&mut self, elapsed: Duration) {
        if let Some(presence) = &mut self.presence {
            presence.advance(self.shown, tokens::COLOR, elapsed);
        }
    }
}
