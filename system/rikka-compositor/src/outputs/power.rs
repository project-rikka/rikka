use std::time::Instant;

use crate::context::{InputCtx, LockCtx, parts, person};
use crate::session::Session;

impl Session {
    pub(crate) fn displays_asleep(&self) -> bool {
        self.slumber.is_asleep()
    }
}

impl InputCtx<'_> {
    pub(crate) fn wake_displays(&mut self) {
        if !self.session.displays_asleep() || !self.session.slumber.may_wake(Instant::now()) {
            return;
        }
        self.relight_displays();
    }

    pub(crate) fn session_resumed(&mut self) {
        person!(self).activity();
        self.relight_displays();
    }

    pub(crate) fn relight_displays(&mut self) {
        let asleep = self.session.displays_asleep();
        if !self.backend.wake_displays(&mut parts!(self)) {
            if asleep {
                self.session.slumber.failed_to_wake(Instant::now());
                tracing::warn!("displays did not wake");
            }
            return;
        }
        self.frames.request_all();
        if asleep {
            self.session.slumber.woke();
            tracing::info!("displays woke");
        }
    }
}

impl LockCtx<'_> {
    pub(crate) fn sleep_displays(&mut self) {
        if self.session.displays_asleep() {
            return;
        }
        let slept = self.backend.sleep_displays(&mut parts!(self));
        if !slept {
            return;
        }
        self.session.slumber.fell_asleep();
        tracing::info!("displays asleep until input");
        self.confirm_lock();
    }
}
