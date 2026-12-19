use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use rikka_app::prelude::*;
use rikka_format::RelativeTime;

const TEN_THOUSAND: u64 = 10_000;
const HUNDRED_MILLION: u64 = 100_000_000;
const WEEK: u64 = 7;

pub(crate) fn count(value: u64) -> String {
    let language = rikka_i18n::current_locale().language().to_owned();
    if !matches!(language.as_str(), "zh" | "ja") {
        return rikka_format::format_count(value);
    }
    match value {
        0..TEN_THOUSAND => value.to_string(),
        TEN_THOUSAND..HUNDRED_MILLION => format!("{:.1}万", value as f64 / TEN_THOUSAND as f64),
        _ => format!("{:.1}亿", value as f64 / HUNDRED_MILLION as f64),
    }
    .replace(".0", "")
}

pub(crate) fn length(duration: Duration) -> String {
    rikka_format::format_duration(duration)
}

fn date(at: Timestamp) -> String {
    let at = at.to_zoned_datetime(TimeZone::system());
    tr!(
        "bilibili.time.date",
        year = i64::from(at.year()),
        month = i64::from(at.month()),
        day = i64::from(at.day())
    )
    .to_string()
}

pub(crate) fn since(seconds: i64) -> String {
    let Ok(at) = Timestamp::from_second(seconds) else {
        return String::new();
    };
    let millis = u64::try_from(at.as_millisecond()).unwrap_or_default();
    match rikka_format::time_ago(millis) {
        None => tr!("bilibili.time.now").to_string(),
        Some(RelativeTime::Minutes(count)) => {
            tr!("bilibili.time.minutes", count = count as i64).to_string()
        }
        Some(RelativeTime::Hours(count)) => {
            tr!("bilibili.time.hours", count = count as i64).to_string()
        }
        Some(RelativeTime::Days(count)) if count < WEEK => {
            tr!("bilibili.time.days", count = count as i64).to_string()
        }
        Some(RelativeTime::Days(_)) => date(at),
    }
}

pub(crate) fn byline(views: u64, published: Option<i64>) -> String {
    let views = tr!("bilibili.video.views", count = count(views).as_str()).to_string();
    match published {
        Some(at) => format!("{views} · {}", since(at)),
        None => views,
    }
}
