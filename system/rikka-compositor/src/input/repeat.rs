use std::time::Duration;

use rikka_compositor_reactor::Token;
use rikka_session::shortcuts::Shortcut;

use super::KeyAction;
use crate::context::{WindowsCtx, windows_ctx};
use crate::state::Compositor;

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
        let Some(repeat) = self
            .seats
            .get(self.input.seat)
            .map(|seat| seat.keyboard().repeat())
        else {
            return;
        };
        if repeat.rate <= 0 || repeat.delay < 0 {
            return;
        }
        let token = self.core.reactor.after(
            Duration::from_millis(repeat.delay.unsigned_abs().into()),
            |compositor: &mut Compositor| windows_ctx!(compositor).shortcut_repeated(),
        );
        self.input.repeat = Some(ShortcutRepeat {
            code,
            shortcut,
            every: Duration::from_secs(1) / repeat.rate.unsigned_abs(),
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
        let Some(repeat) = &mut self.input.repeat else {
            return;
        };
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
