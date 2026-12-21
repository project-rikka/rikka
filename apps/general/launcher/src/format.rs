use rikka_app::prelude::*;
use rikka_format::{RelativeTime, relative_time};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;

pub(crate) fn play_time(seconds: u64) -> Label {
    match seconds {
        0 => tr!("launcher.time.never-played"),
        seconds if seconds < HOUR => tr!(
            "launcher.time.minutes",
            count = &(seconds / MINUTE).max(1).to_string()
        ),
        seconds => tr!(
            "launcher.time.hours",
            count = &format!("{:.1}", seconds as f64 / HOUR as f64)
        ),
    }
}

pub(crate) fn ago(unix: i64) -> Label {
    let elapsed = (jiff::Timestamp::now().as_second() - unix)
        .max(0)
        .unsigned_abs();
    match relative_time(elapsed) {
        None => tr!("launcher.time.now"),
        Some(RelativeTime::Minutes(count)) => {
            tr!("launcher.time.minutes-ago", count = &count.to_string())
        }
        Some(RelativeTime::Hours(count)) => {
            tr!("launcher.time.hours-ago", count = &count.to_string())
        }
        Some(RelativeTime::Days(count)) => {
            tr!("launcher.time.days-ago", count = &count.to_string())
        }
    }
}

pub(crate) fn iso_ago(iso: &str) -> Option<Label> {
    iso.parse::<jiff::Timestamp>()
        .ok()
        .map(|instant| ago(instant.as_second()))
}
