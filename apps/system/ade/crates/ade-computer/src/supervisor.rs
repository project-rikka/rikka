use std::path::Path;
use std::time::{Duration, Instant};

use rikka_capture::Screen;
use rikka_worker::{EventFd, EventNotifier, event_fd};

use crate::error::{Error, Result, capture};

const IDLE_GRACE: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Activity {
    Busy,
    Idle,
}

pub(crate) trait Supervised: Send + 'static {
    fn observe(&self, windows: bool) -> Option<Activity>;

    fn expire(&self) -> bool;

    fn lose(&self) -> bool;
}

#[derive(Debug)]
pub(crate) struct Supervisor {
    alarm: EventNotifier,
}

impl Supervisor {
    pub(crate) fn start(socket: &Path, supervised: impl Supervised) -> Result<Supervisor> {
        let screen = Screen::connect_to(socket).map_err(capture)?;
        let (alarm, wake) = event_fd()?;
        std::thread::Builder::new()
            .name("rikka-computer-idle".into())
            .spawn(move || supervise(screen, &wake, &supervised))
            .map_err(Error::Spawn)?;
        Ok(Supervisor { alarm })
    }

    pub(crate) fn alarm(&self) -> EventNotifier {
        self.alarm.clone()
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        if let Err(error) = self.alarm.notify() {
            tracing::debug!(%error, "failed to wake the machine's supervisor");
        }
    }
}

fn supervise(mut screen: Screen, wake: &EventFd, supervised: &impl Supervised) {
    let mut idle_since = None;
    loop {
        let deadline = match supervised.observe(!screen.windows().is_empty()) {
            None => return,
            Some(Activity::Busy) => {
                idle_since = None;
                None
            }
            Some(Activity::Idle) => Some(*idle_since.get_or_insert_with(Instant::now) + IDLE_GRACE),
        };
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            if supervised.expire() {
                return;
            }
            idle_since = None;
            continue;
        }

        let waited = screen.dispatch_with(|fd| {
            wake.wait_readable(
                fd,
                deadline.map(|deadline| deadline.saturating_duration_since(Instant::now())),
            )
        });
        wake.drain();
        if let Err(error) = waited {
            if supervised.lose() {
                tracing::warn!(%error, "lost the machine's screen");
            }
            return;
        }
    }
}
