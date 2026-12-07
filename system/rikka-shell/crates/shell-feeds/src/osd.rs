use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_sync::Mutex;
use rikka_worker::{Broadcast, Subscription};

pub const SHOWN_FOR: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Gauge {
    Volume,
    Microphone,
    Brightness(String),
    KeyboardLight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Transport {
    PlayPause,
    Pause,
    Stop,
    Next,
    Previous,
    Forward,
    Backward,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Readout {
    Gauge(Gauge),
    Transport(Transport),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub output: Option<String>,
    pub readout: Readout,
}

impl KeyPress {
    #[must_use]
    pub fn shows_on(&self, output: &str) -> bool {
        self.output
            .as_deref()
            .is_none_or(|pressed| pressed == output)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Osd(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    presses: Broadcast<KeyPress>,
    recent: Mutex<Vec<(Gauge, Instant)>>,
}

impl Osd {
    pub fn press(&self, press: KeyPress) {
        if let Readout::Gauge(gauge) = &press.readout {
            let now = Instant::now();
            let mut recent = self.0.recent.lock();
            recent.retain(|(held, at)| held != gauge && now.duration_since(*at) < SHOWN_FOR);
            recent.push((gauge.clone(), now));
        }
        self.0.presses.send(&press);
    }

    #[must_use]
    pub fn presses(&self) -> Subscription<KeyPress> {
        self.0.presses.subscribe()
    }

    #[must_use]
    pub fn pressed_lately(&self, gauge: &Gauge) -> bool {
        self.0
            .recent
            .lock()
            .iter()
            .any(|(held, at)| held == gauge && at.elapsed() < SHOWN_FOR)
    }
}
