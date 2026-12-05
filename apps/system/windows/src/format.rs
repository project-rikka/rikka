use std::time::Duration;

use jiff::Timestamp;
use rikka_app::prelude::*;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: i64 = 24 * 60 * 60;
const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
const STEP: f64 = 1024.0;

pub(crate) fn bytes(value: u64) -> String {
    let mut scaled = value as f64;
    let mut unit = 0;
    while scaled >= STEP && unit < UNITS.len() - 1 {
        scaled /= STEP;
        unit += 1;
    }
    match unit {
        0 => format!("{scaled:.0} {}", UNITS[unit]),
        _ => format!("{scaled:.1} {}", UNITS[unit]),
    }
}

pub(crate) fn play_time(played: Duration) -> (Label, f64) {
    let seconds = played.as_secs();
    match seconds {
        0 => (tr!("windows.time.never-played"), 0.0),
        seconds if seconds < HOUR => {
            let minutes = (seconds / MINUTE).max(1);
            (
                tr!("windows.time.minutes", count = &minutes.to_string()),
                minutes as f64,
            )
        }
        seconds => {
            let hours = (seconds as f64 / HOUR as f64 * 10.0).round() / 10.0;
            (
                tr!("windows.time.hours", count = &format!("{hours:.1}")),
                hours,
            )
        }
    }
}

pub(crate) fn ago(instant: Timestamp) -> (Label, f64) {
    let elapsed = (Timestamp::now().as_second() - instant.as_second()).max(0);
    let minute = MINUTE as i64;
    let hour = HOUR as i64;
    match elapsed {
        elapsed if elapsed < minute => (tr!("windows.time.now"), 0.0),
        elapsed if elapsed < hour => (
            tr!(
                "windows.time.minutes-ago",
                count = &(elapsed / minute).to_string()
            ),
            (elapsed / minute) as f64,
        ),
        elapsed if elapsed < DAY => (
            tr!(
                "windows.time.hours-ago",
                count = &(elapsed / hour).to_string()
            ),
            (elapsed / hour) as f64,
        ),
        elapsed => (
            tr!(
                "windows.time.days-ago",
                count = &(elapsed / DAY).to_string()
            ),
            (elapsed / DAY) as f64,
        ),
    }
}

pub(crate) fn last_played(instant: Option<Timestamp>) -> (Label, f64) {
    match instant {
        Some(instant) => ago(instant),
        None => (tr!("windows.time.never-played"), 0.0),
    }
}

pub(crate) fn date(instant: Timestamp) -> String {
    instant.strftime("%Y-%m-%d").to_string()
}
