use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

pub(crate) fn from_dos(value: zip::DateTime) -> Option<SystemTime> {
    if !value.is_valid() {
        return None;
    }
    let first_of_month = DateTime::new(
        i16::try_from(value.year()).ok()?,
        i8::try_from(value.month()).ok()?,
        1,
        i8::try_from(value.hour()).ok()?,
        i8::try_from(value.minute()).ok()?,
        i8::try_from(value.second()).ok()?,
        0,
    )
    .ok()?;
    let moment = first_of_month
        .checked_add(Span::new().days(i64::from(value.day()) - 1))
        .ok()?;
    let seconds = moment.to_zoned(TimeZone::UTC).ok()?.timestamp().as_second();
    Some(from_unix_seconds(seconds))
}

pub(crate) fn to_dos(time: SystemTime) -> Option<zip::DateTime> {
    let moment = Timestamp::from_second(to_unix_seconds(time))
        .ok()?
        .to_zoned(TimeZone::UTC);
    zip::DateTime::from_date_and_time(
        u16::try_from(moment.year()).ok()?,
        u8::try_from(moment.month()).ok()?,
        u8::try_from(moment.day()).ok()?,
        u8::try_from(moment.hour()).ok()?,
        u8::try_from(moment.minute()).ok()?,
        u8::try_from(moment.second()).ok()?,
    )
    .ok()
}

pub(crate) fn from_unix_seconds(seconds: i64) -> SystemTime {
    let span = Duration::from_secs(seconds.unsigned_abs());
    match seconds >= 0 {
        true => UNIX_EPOCH + span,
        false => UNIX_EPOCH - span,
    }
}

pub(crate) fn to_unix_seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_secs().cast_signed(),
        Err(before) => {
            let before = before.duration();
            -(before.as_secs().cast_signed()) - i64::from(before.subsec_nanos() > 0)
        }
    }
}
