use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

const DOS_EPOCH_YEAR: u16 = 1980;

pub(crate) fn from_dos(value: zip::DateTime) -> Option<SystemTime> {
    if !value.is_valid() {
        return None;
    }
    from_civil(
        value.year(),
        value.month(),
        value.day(),
        value.hour(),
        value.minute(),
        value.second(),
    )
}

pub(crate) fn from_dos_fields(date: u16, time: u16) -> Option<SystemTime> {
    let day = (date & 0x1F) as u8;
    if day == 0 {
        return None;
    }
    from_civil(
        DOS_EPOCH_YEAR + (date >> 9),
        ((date >> 5) & 0x0F) as u8,
        day,
        (time >> 11) as u8,
        ((time >> 5) & 0x3F) as u8,
        ((time & 0x1F) * 2) as u8,
    )
}

fn from_civil(
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> Option<SystemTime> {
    let first_of_month = DateTime::new(
        i16::try_from(year).ok()?,
        i8::try_from(month).ok()?,
        1,
        i8::try_from(hour).ok()?,
        i8::try_from(minute).ok()?,
        i8::try_from(second).ok()?,
        0,
    )
    .ok()?;
    let moment = first_of_month
        .checked_add(Span::new().days(i64::from(day) - 1))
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
