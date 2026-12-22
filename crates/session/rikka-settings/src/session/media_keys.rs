use std::ops::RangeInclusive;

use crate::key::Key;
use crate::schema::Schema;

pub const DOMAIN: &str = "rikka.media-keys";

pub const VOLUME_STEP: &str = "volume-step";
pub const BRIGHTNESS_STEP: &str = "brightness-step";

pub const VOLUME_STEP_DEFAULT: i64 = 5;
pub const BRIGHTNESS_STEP_DEFAULT: i64 = 5;

pub const FINE_STEP: i64 = 1;

pub const STEP: RangeInclusive<i64> = 1..=25;

#[must_use]
pub fn schema() -> Schema {
    Schema::new(DOMAIN)
        .summary("Volume and brightness key increments")
        .key(
            Key::int(VOLUME_STEP, VOLUME_STEP_DEFAULT)
                .summary("Volume change per key press, in percent")
                .range(STEP),
        )
        .key(
            Key::int(BRIGHTNESS_STEP, BRIGHTNESS_STEP_DEFAULT)
                .summary("Brightness change per key press, in percent")
                .range(STEP),
        )
}
