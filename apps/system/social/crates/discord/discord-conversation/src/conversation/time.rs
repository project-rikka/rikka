use discord_hub::conversation::time::{clock, zoned};

pub(crate) fn short_clock(millis: i64) -> String {
    zoned(millis).map(|at| clock(&at)).unwrap_or_default()
}

pub(crate) fn day_of(millis: i64) -> Option<jiff::civil::Date> {
    zoned(millis).map(|at| at.date())
}
