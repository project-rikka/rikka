use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use rikka_app::prelude::*;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

pub(crate) fn excerpt(text: &str, limit: usize) -> String {
    let mut cut = text
        .char_indices()
        .nth(limit)
        .map_or(text.len(), |(at, _)| at);
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    if cut == text.len() {
        text.to_owned()
    } else {
        format!("{}…", text[..cut].trim_end())
    }
}

pub(crate) fn count(value: u64) -> String {
    match value {
        0..=9_999 => value.to_string(),
        10_000..=999_999 => compact(value, 1_000, "K"),
        1_000_000..=999_999_999 => compact(value, 1_000_000, "M"),
        _ => compact(value, 1_000_000_000, "B"),
    }
}

fn compact(value: u64, unit: u64, suffix: &str) -> String {
    let tenths = value * 10 / unit;
    if tenths % 10 == 0 || tenths >= 1000 {
        format!("{}{suffix}", tenths / 10)
    } else {
        format!("{}.{}{suffix}", tenths / 10, tenths % 10)
    }
}

pub(crate) fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn zoned(at: Timestamp) -> ZonedDateTime {
    at.to_zoned_datetime(TimeZone::system())
}

pub(crate) fn since(at: Timestamp) -> String {
    let apart = Timestamp::now().as_second() - at.as_second();
    match apart {
        _ if apart < MINUTE => tr!("twitter.time.seconds", count = apart.max(0)).to_string(),
        _ if apart < HOUR => tr!("twitter.time.minutes", count = apart / MINUTE).to_string(),
        _ if apart < DAY => tr!("twitter.time.hours", count = apart / HOUR).to_string(),
        _ => {
            let at = zoned(at);
            if at.year() == ZonedDateTime::now().year() {
                tr!(
                    "twitter.time.day",
                    month = i64::from(at.month()),
                    day = i64::from(at.day())
                )
                .to_string()
            } else {
                date(&at)
            }
        }
    }
}

pub(crate) fn date(at: &ZonedDateTime) -> String {
    tr!(
        "twitter.time.date",
        year = i64::from(at.year()),
        month = i64::from(at.month()),
        day = i64::from(at.day())
    )
    .to_string()
}

pub(crate) fn moment(at: Timestamp) -> String {
    let at = zoned(at);
    format!("{} · {}", at.strftime("%H:%M"), date(&at))
}

pub(crate) fn month_year(at: Timestamp) -> String {
    let at = zoned(at);
    tr!(
        "twitter.time.month-year",
        year = i64::from(at.year()),
        month = i64::from(at.month())
    )
    .to_string()
}

pub(crate) fn remaining(until: Timestamp) -> String {
    let left = until.as_second() - Timestamp::now().as_second();
    match left {
        _ if left <= 0 => tr!("twitter.poll.final").to_string(),
        _ if left < HOUR => {
            tr!("twitter.poll.minutes-left", count = (left / MINUTE).max(1)).to_string()
        }
        _ if left < DAY => tr!("twitter.poll.hours-left", count = left / HOUR).to_string(),
        _ => tr!("twitter.poll.days-left", count = left / DAY).to_string(),
    }
}
