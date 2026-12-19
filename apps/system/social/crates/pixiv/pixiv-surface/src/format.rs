use jiff::Timestamp;
use jiff::tz::TimeZone;
use rikka_app::prelude::*;
use rikka_format::RelativeTime;

const WEEK: u64 = 7;

pub(crate) fn date(at: Timestamp) -> String {
    let at = at.to_zoned_datetime(TimeZone::system());
    tr!(
        "pixiv.time.date",
        year = i64::from(at.year()),
        month = i64::from(at.month()),
        day = i64::from(at.day())
    )
    .to_string()
}

pub(crate) fn moment(at: Timestamp) -> String {
    let zoned = at.to_zoned_datetime(TimeZone::system());
    format!("{} {}", date(at), zoned.strftime("%H:%M"))
}

pub(crate) fn since(at: Timestamp) -> String {
    let millis = u64::try_from(at.as_millisecond()).unwrap_or_default();
    match rikka_format::time_ago(millis) {
        None => tr!("pixiv.time.now").to_string(),
        Some(RelativeTime::Minutes(count)) => {
            tr!("pixiv.time.minutes", count = count as i64).to_string()
        }
        Some(RelativeTime::Hours(count)) => {
            tr!("pixiv.time.hours", count = count as i64).to_string()
        }
        Some(RelativeTime::Days(count)) if count < WEEK => {
            tr!("pixiv.time.days", count = count as i64).to_string()
        }
        Some(RelativeTime::Days(_)) => date(at),
    }
}
