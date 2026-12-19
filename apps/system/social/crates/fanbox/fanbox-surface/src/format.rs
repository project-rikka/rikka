use jiff::Timestamp;
use jiff::tz::TimeZone;
use rikka_app::prelude::*;
use rikka_format::RelativeTime;

const WEEK: u64 = 7;

pub(crate) fn date(at: Timestamp) -> String {
    let at = at.to_zoned_datetime(TimeZone::system());
    tr!(
        "fanbox.time.date",
        year = i64::from(at.year()),
        month = i64::from(at.month()),
        day = i64::from(at.day())
    )
    .to_string()
}

pub(crate) fn since(at: Timestamp) -> String {
    let millis = u64::try_from(at.as_millisecond()).unwrap_or_default();
    match rikka_format::time_ago(millis) {
        None => tr!("fanbox.time.now").to_string(),
        Some(RelativeTime::Minutes(count)) => {
            tr!("fanbox.time.minutes", count = count as i64).to_string()
        }
        Some(RelativeTime::Hours(count)) => {
            tr!("fanbox.time.hours", count = count as i64).to_string()
        }
        Some(RelativeTime::Days(count)) if count < WEEK => {
            tr!("fanbox.time.days", count = count as i64).to_string()
        }
        Some(RelativeTime::Days(_)) => date(at),
    }
}
