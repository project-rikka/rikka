use std::ops::RangeInclusive;

use crate::key::Key;
use crate::schema::Schema;

pub const DOMAIN: &str = "rikka.notifications";

pub const DO_NOT_DISTURB: &str = "do-not-disturb";
pub const TIMEOUT: &str = "timeout";
pub const VISIBLE: &str = "visible";

pub const DO_NOT_DISTURB_DEFAULT: bool = false;
pub const TIMEOUT_DEFAULT: i64 = 5;
pub const VISIBLE_DEFAULT: i64 = 3;

pub const TIMEOUTS: RangeInclusive<i64> = 1..=300;
pub const VISIBLES: RangeInclusive<i64> = 1..=6;

#[must_use]
pub fn schema() -> Schema {
    Schema::new(DOMAIN)
        .summary("Notifications")
        .key(
            Key::bool(DO_NOT_DISTURB, DO_NOT_DISTURB_DEFAULT)
                .summary("Whether to hide notifications, except urgent ones"),
        )
        .key(
            Key::int(TIMEOUT, TIMEOUT_DEFAULT)
                .summary("Seconds a notification stays on screen when the app sets no timeout")
                .range(TIMEOUTS),
        )
        .key(
            Key::int(VISIBLE, VISIBLE_DEFAULT)
                .summary("Maximum number of notifications on screen; the rest are queued")
                .range(VISIBLES),
        )
}
