use std::time::Duration;

use rikka_capture::presentation_clock;

pub(crate) fn micros(at: Duration) -> i64 {
    at.as_micros().min(i64::MAX as u128) as i64
}

pub(crate) fn now_us() -> i64 {
    micros(presentation_clock())
}
