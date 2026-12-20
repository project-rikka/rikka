use std::fmt;
use std::sync::Arc;
use std::time::Duration;

pub trait ClockSource: Send + Sync + 'static {
    fn read(&self) -> ClockReading;
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClockReading {
    pub position: Duration,
    pub lap: u64,
    pub rate: f64,
}

#[derive(Clone)]
pub struct MediaClock(Arc<dyn ClockSource>);

impl MediaClock {
    #[must_use]
    pub fn new(source: impl ClockSource) -> MediaClock {
        MediaClock(Arc::new(source))
    }

    #[must_use]
    pub fn read(&self) -> ClockReading {
        self.0.read()
    }
}

impl PartialEq for MediaClock {
    fn eq(&self, other: &MediaClock) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for MediaClock {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("MediaClock")
            .field(&self.read())
            .finish()
    }
}
