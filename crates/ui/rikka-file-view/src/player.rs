use std::fmt::Debug;
use std::time::Duration;

use rikka_ui::{cancel, every_keyed};

use crate::view::FileView;

const TICKING: &str = "file-view.ticking";

#[derive(Debug)]
pub(crate) struct Ticker {
    period: Duration,
    running: bool,
}

impl Ticker {
    pub(crate) const fn new(period: Duration) -> Self {
        Self {
            period,
            running: false,
        }
    }

    pub(crate) fn start(&mut self) {
        if std::mem::replace(&mut self.running, true) {
            return;
        }
        every_keyed(TICKING, self.period, |view: &mut FileView| view.tick());
    }

    pub(crate) fn stop(&mut self) {
        self.running = false;
        cancel(TICKING);
    }

    pub(crate) fn stop_all() {
        cancel(TICKING);
    }
}

pub(crate) trait Player: Debug {
    fn volume(&self) -> Option<f32>;
    fn set_volume(&self, volume: f32);
    fn is_playing(&self) -> bool;
    fn position(&self) -> Duration;
    fn duration(&self) -> Option<Duration>;
    fn is_dead(&self) -> bool;

    fn play_pause(&self);
    fn seek(&self, position: Duration);

    fn skip(&self, seconds: f32) {
        let position = Duration::from_secs_f32((self.position().as_secs_f32() + seconds).max(0.0));
        self.seek(match self.duration() {
            Some(duration) => position.min(duration),
            None => position,
        });
    }

    fn nudge_volume(&self, step: f32) {
        if let Some(volume) = self.volume() {
            self.set_volume(volume + step);
        }
    }
}
