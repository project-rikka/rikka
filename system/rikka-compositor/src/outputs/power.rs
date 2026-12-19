use std::time::Instant;

use crate::context::parts;
use crate::context::{InputCtx, LockCtx};
use crate::session::Session;

impl Session {
    pub(crate) fn displays_asleep(&self) -> bool {
        self.slumber.is_asleep()
    }
}

impl InputCtx<'_> {
    pub(crate) fn wake_displays(&mut self) {
        let now = Instant::now();
        if !self.session.displays_asleep() || !self.session.slumber.may_wake(now) {
            return;
        }
        if !self.backend.wake_displays(&mut parts!(self)) {
            self.session.slumber.failed_to_wake(now);
            tracing::warn!("displays did not wake; retrying on the next input");
            return;
        }
        self.session.slumber.woke();
        self.frames.request_all();
        tracing::info!("displays woke");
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
