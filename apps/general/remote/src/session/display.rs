use std::sync::Arc;

use rikka_picture::{Pulse, Tick};
use rikka_sync::Mutex;
use rikka_ui::Feed;
use viewer_pacing::Latch;

#[derive(Clone, Default)]
pub(crate) struct DisplayClock(Arc<Mutex<Option<Latch>>>);

impl DisplayClock {
    pub(crate) fn feed(&self) -> Feed {
        let clock = self.clone();
        Feed::pulsing(Pulse::new(move |Tick { at, period }| {
            *clock.0.lock() = Some(Latch { at, period });
        }))
    }

    pub(crate) fn latch(&self) -> Option<Latch> {
        *self.0.lock()
    }
}
