use std::time::Duration;

use rikka_compositor_reactor::Token;
use rikka_compositor_seat::{Keystroke, Repeat};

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
pub(crate) struct BindingRepeat {
    action: KeyAction,
    every: Duration,
    token: Token,
}

impl WindowsCtx<'_> {
    pub(super) fn repeat_binding(&mut self, keystroke: &Keystroke, action: KeyAction) {
        let Some(timing) = self
            .seats
            .get(keystroke.seat)
            .and_then(|seat| RepeatTiming::of(seat.keyboard().repeat()))
        else {
            return;
        };
        let token = self.arm_binding_repeat(timing.delay);
        self.input.repeating = Some(BindingRepeat {
            action,
            every: timing.every,
            token,
        });
    }

    pub(super) fn stop_binding_repeat(&mut self) {
        if let Some(repeating) = self.input.repeating.take() {
            self.core.reactor.remove(repeating.token);
        }
    }

    fn arm_binding_repeat(&mut self, after: Duration) -> Token {
        self.core
            .reactor
            .after(after, |compositor: &mut Compositor| {
                windows_ctx!(compositor).binding_repeated();
            })
    }

    fn binding_repeated(&mut self) {
        if self.windows.desktop.locked() {
            self.input.repeating = None;
            return;
        }
        let Some((action, every)) = self
            .input
            .repeating
            .as_ref()
            .map(|repeating| (repeating.action, repeating.every))
        else {
            return;
        };
        self.input.actions.push(action);
        self.frames.input_arrived();
        let token = self.arm_binding_repeat(every);
        if let Some(repeating) = &mut self.input.repeating {
            repeating.token = token;
        }
    }
}
