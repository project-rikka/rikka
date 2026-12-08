use std::time::Duration;

use rikka_compositor_reactor::Token;
use rikka_compositor_seat::Repeat;
use rikka_session::shortcuts::Shortcut;

use super::KeyAction;
use crate::context::{WindowsCtx, windows_ctx};
use crate::state::Compositor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RepeatTiming {
    pub(crate) delay: Duration,
    pub(crate) every: Duration,
}

impl RepeatTiming {
    pub(crate) fn of(repeat: Repeat) -> Option<Self> {
        (repeat.rate > 0 && repeat.delay >= 0).then(|| Self {
            delay: Duration::from_millis(repeat.delay.unsigned_abs().into()),
            every: Duration::from_secs(1) / repeat.rate.unsigned_abs(),
        })
    }
}

#[derive(Debug)]
pub(crate) struct ShortcutRepeat {
    code: u32,
    shortcut: Shortcut,
    every: Duration,
    token: Token,
}

impl WindowsCtx<'_> {
    pub(crate) fn repeat_shortcut(&mut self, code: u32, shortcut: Shortcut) {
        self.stop_shortcut_repeat();
        if !shortcut.repeats() {
            return;
        }
        let Some(timing) = self
            .seats
            .get(self.input.seat)
            .and_then(|seat| RepeatTiming::of(seat.keyboard().repeat()))
        else {
            return;
        };
        let token = self
            .core
            .reactor
            .after(timing.delay, |compositor: &mut Compositor| {
                windows_ctx!(compositor).shortcut_repeated()
            });
        self.input.repeat = Some(ShortcutRepeat {
            code,
            shortcut,
            every: timing.every,
            token,
        });
    }

    pub(crate) fn release_shortcut_key(&mut self, code: u32) {
        if self
            .input
            .repeat
            .as_ref()
            .is_some_and(|repeat| repeat.code == code)
        {
            self.stop_shortcut_repeat();
        }
    }

    pub(crate) fn stop_shortcut_repeat(&mut self) {
        if let Some(repeat) = self.input.repeat.take() {
            self.core.reactor.remove(repeat.token);
        }
    }

    fn shortcut_repeated(&mut self) {
        let locked = self.windows.desktop.locked();
        let Some(repeat) = &mut self.input.repeat else {
            return;
        };
        if locked && !repeat.shortcut.is_hardware() {
            self.input.repeat = None;
            return;
        }
        repeat.token = self
            .core
            .reactor
            .after(repeat.every, |compositor: &mut Compositor| {
                windows_ctx!(compositor).shortcut_repeated()
            });
        self.input.actions.push(KeyAction::Run(repeat.shortcut));
        self.frames.input_arrived();
    }
}
