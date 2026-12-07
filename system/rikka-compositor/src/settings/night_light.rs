use rikka_settings::Schema;
use rikka_settings::seam::Settings;
use rikka_settings::session::night_light::{
    self, ClockTime, FROM, LOCATION, Place, SCHEDULE, TEMPERATURE, TEMPERATURES, TO,
};

use crate::night_light::Preferences;

pub(crate) use rikka_settings::session::night_light::DOMAIN;

pub(crate) fn schema() -> Schema {
    night_light::schema()
}

pub(crate) fn preferences(settings: &Settings) -> Preferences {
    let declared = Preferences::default();
    let clock = |key: &str, fallback: ClockTime| {
        settings
            .read::<String>(key)
            .and_then(|text| ClockTime::parse(&text))
            .unwrap_or(fallback)
    };
    Preferences {
        timing: settings.choice(SCHEDULE),
        night: settings
            .read::<i64>(TEMPERATURE)
            .map_or(declared.night, |kelvin| {
                kelvin.clamp(*TEMPERATURES.start(), *TEMPERATURES.end()) as f64
            }),
        from: clock(FROM, declared.from),
        to: clock(TO, declared.to),
        place: settings
            .read::<String>(LOCATION)
            .and_then(|text| Place::parse(&text)),
    }
}
