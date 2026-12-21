use jiff::Timestamp;
use jiff::tz::TimeZone;
use rikka_format::RelativeTime;
use rikka_ui::tr;

const WEEK: u64 = 7;

#[must_use]
pub fn date(at: Timestamp) -> String {
    let at = at.to_zoned_datetime(TimeZone::system());
    tr!(
        "social.time.date",
        year = i64::from(at.year()),
        month = i64::from(at.month()),
        day = i64::from(at.day())
    )
    .to_string()
}

#[must_use]
pub fn moment(at: Timestamp) -> String {
    let zoned = at.to_zoned_datetime(TimeZone::system());
    format!("{} {}", date(at), zoned.strftime("%H:%M"))
}

#[must_use]
pub fn since(at: Timestamp) -> String {
    let millis = u64::try_from(at.as_millisecond()).unwrap_or_default();
    match rikka_format::time_ago(millis) {
        None => tr!("social.time.now").to_string(),
        Some(RelativeTime::Minutes(count)) => {
            tr!("social.time.minutes", count = count as i64).to_string()
        }
        Some(RelativeTime::Hours(count)) => {
            tr!("social.time.hours", count = count as i64).to_string()
        }
        Some(RelativeTime::Days(count)) if count < WEEK => {
            tr!("social.time.days", count = count as i64).to_string()
        }
        Some(RelativeTime::Days(_)) => date(at),
    }
}

#[must_use]
pub fn since_millis(at_millis: i64) -> Option<String> {
    Some(since(
        Timestamp::from_millisecond(at_millis)
            .ok()
            .filter(|_| at_millis > 0)?,
    ))
}
