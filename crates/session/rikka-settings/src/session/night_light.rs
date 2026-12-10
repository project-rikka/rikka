use std::fmt;
use std::ops::RangeInclusive;

use rikka_types::Choice;

use crate::key::Key;
use crate::role::Role;
use crate::schema::Schema;
use crate::value::Value;

pub const DOMAIN: &str = "rikka.night-light";

pub const SCHEDULE: &str = "schedule";
pub const TEMPERATURE: &str = "temperature";
pub const FROM: &str = "from";
pub const TO: &str = "to";
pub const LOCATION: &str = "location";

pub const TEMPERATURES: RangeInclusive<i64> = 1700..=6500;
pub const TEMPERATURE_DEFAULT: i64 = 4000;
pub const TEMPERATURE_STEP: i64 = 100;
pub const FROM_DEFAULT: ClockTime = ClockTime {
    hour: 20,
    minute: 0,
};
pub const TO_DEFAULT: ClockTime = ClockTime { hour: 6, minute: 0 };

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Schedule {
    #[default]
    Off,
    SunsetToSunrise,
    Custom,
    Always,
}

impl Choice for Schedule {
    const ALL: &'static [Schedule] = &[
        Schedule::Off,
        Schedule::SunsetToSunrise,
        Schedule::Custom,
        Schedule::Always,
    ];

    fn slug(self) -> &'static str {
        match self {
            Schedule::Off => "off",
            Schedule::SunsetToSunrise => "sunset-to-sunrise",
            Schedule::Custom => "custom",
            Schedule::Always => "always",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClockTime {
    pub hour: u8,
    pub minute: u8,
}

impl ClockTime {
    pub const MINUTES_PER_DAY: u32 = 24 * 60;

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (hour, minute) = text.trim().split_once(':')?;
        let (hour, minute): (u8, u8) = (hour.parse().ok()?, minute.parse().ok()?);
        (hour < 24 && minute < 60).then_some(Self { hour, minute })
    }

    #[must_use]
    pub fn from_minutes(minutes: u32) -> Self {
        let minutes = minutes % Self::MINUTES_PER_DAY;
        Self {
            hour: (minutes / 60) as u8,
            minute: (minutes % 60) as u8,
        }
    }

    #[must_use]
    pub fn minutes(self) -> u32 {
        u32::from(self.hour) * 60 + u32::from(self.minute)
    }
}

impl fmt::Display for ClockTime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:02}:{:02}", self.hour, self.minute)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
}

impl Place {
    const LATITUDES: RangeInclusive<f64> = -90.0..=90.0;
    const LONGITUDES: RangeInclusive<f64> = -180.0..=180.0;

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (latitude, longitude) = text.split_once(',')?;
        let place = Self {
            latitude: latitude.trim().parse().ok()?,
            longitude: longitude.trim().parse().ok()?,
        };
        (Self::LATITUDES.contains(&place.latitude) && Self::LONGITUDES.contains(&place.longitude))
            .then_some(place)
    }
}

impl fmt::Display for Place {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:.2},{:.2}", self.latitude, self.longitude)
    }
}

#[must_use]
pub fn schema() -> Schema {
    Schema::new(DOMAIN)
        .summary("When the displays warm their colour at night, and how warm they get")
        .key(Key::choice::<Schedule>(SCHEDULE).summary(
            "When night light is on: off, from sunset to sunrise, between custom times, or always",
        ))
        .key(
            Key::int(TEMPERATURE, TEMPERATURE_DEFAULT)
                .summary("Colour temperature at night in kelvin; lower is warmer")
                .range(TEMPERATURES),
        )
        .key(clock(
            FROM,
            FROM_DEFAULT,
            "When night light begins with custom times (`HH:MM`)",
        ))
        .key(clock(
            TO,
            TO_DEFAULT,
            "When night light ends with custom times (`HH:MM`)",
        ))
        .key(
            Key::string(LOCATION, "")
                .summary(
                    "The last known location, for sunset and sunrise times (`latitude,longitude`)",
                )
                .role(Role::State)
                .checked_with(|value| match value {
                    Value::String(text) if text.is_empty() || Place::parse(text).is_some() => {
                        Ok(())
                    }
                    _ => Err("expected `latitude,longitude` in degrees".to_owned()),
                }),
        )
}

fn clock(name: &str, default: ClockTime, summary: &str) -> Key {
    Key::string(name, default.to_string())
        .summary(summary)
        .checked_with(|value| match value {
            Value::String(text) if ClockTime::parse(text).is_some() => Ok(()),
            _ => Err("expected a time of day as `HH:MM`".to_owned()),
        })
}
