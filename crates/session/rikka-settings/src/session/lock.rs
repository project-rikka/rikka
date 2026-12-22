use std::ops::RangeInclusive;

use crate::key::Key;
use crate::schema::Schema;

pub const DOMAIN: &str = "rikka.lock";

pub const IDLE: &str = "idle";
pub const BEFORE_SLEEP: &str = "before-sleep";
pub const AT_LOGIN: &str = "at-login";

pub const IDLE_DEFAULT: i64 = 10;
pub const BEFORE_SLEEP_DEFAULT: bool = true;
pub const AT_LOGIN_DEFAULT: bool = true;

pub const IDLES: RangeInclusive<i64> = 0..=240;

#[must_use]
pub fn schema() -> Schema {
    Schema::new(DOMAIN)
        .summary("Automatic screen lock")
        .key(
            Key::int(IDLE, IDLE_DEFAULT)
                .summary("Minutes of inactivity before the screen locks; 0 for never")
                .range(IDLES),
        )
        .key(
            Key::bool(BEFORE_SLEEP, BEFORE_SLEEP_DEFAULT)
                .summary("Whether to lock the screen before sleep"),
        )
        .key(
            Key::bool(AT_LOGIN, AT_LOGIN_DEFAULT)
                .summary("Whether sessions started on the console begin at the lock screen"),
        )
}
