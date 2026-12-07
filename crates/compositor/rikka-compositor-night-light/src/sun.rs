use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

const J2000: f64 = 2_451_545.0;
const UNIX_EPOCH_JULIAN: f64 = 2_440_587.5;
const SECONDS_PER_DAY: f64 = 86_400.0;
const OBLIQUITY: f64 = 23.4397;
const PERIHELION: f64 = 102.9372;
const SUNRISE_ELEVATION: f64 = -0.833;
const CIVIL_TWILIGHT_ELEVATION: f64 = -6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coordinates {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Horizon {
    Crossed { rises: Timestamp, sets: Timestamp },
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SunTimes {
    pub dawn: Option<Timestamp>,
    pub sunrise: Option<Timestamp>,
    pub sunset: Option<Timestamp>,
    pub dusk: Option<Timestamp>,
    pub(crate) sun: Horizon,
}

impl SunTimes {
    pub fn on(date: Date, at: Coordinates) -> Option<Self> {
        let sun = horizon(date, at, SUNRISE_ELEVATION)?;
        let civil = horizon(date, at, CIVIL_TWILIGHT_ELEVATION)?;
        let (sunrise, sunset) = crossings(sun);
        let (dawn, dusk) = crossings(civil);
        Some(Self {
            dawn,
            sunrise,
            sunset,
            dusk,
            sun,
        })
    }
}

fn crossings(horizon: Horizon) -> (Option<Timestamp>, Option<Timestamp>) {
    match horizon {
        Horizon::Crossed { rises, sets } => (Some(rises), Some(sets)),
        Horizon::Above | Horizon::Below => (None, None),
    }
}

fn horizon(date: Date, at: Coordinates, elevation: f64) -> Option<Horizon> {
    let noon = date
        .at(12, 0, 0, 0)
        .to_zoned(TimeZone::UTC)
        .ok()?
        .timestamp();
    let day = (noon.as_second() as f64 / SECONDS_PER_DAY + UNIX_EPOCH_JULIAN - J2000).round();
    let mean_noon = day - at.longitude / 360.0;
    let anomaly = (357.5291 + 0.985_600_28 * mean_noon).rem_euclid(360.0);
    let radians = anomaly.to_radians();
    let center =
        1.9148 * radians.sin() + 0.0200 * (2.0 * radians).sin() + 0.0003 * (3.0 * radians).sin();
    let ecliptic = (anomaly + center + 180.0 + PERIHELION)
        .rem_euclid(360.0)
        .to_radians();
    let transit = J2000 + mean_noon + 0.0053 * radians.sin() - 0.0069 * (2.0 * ecliptic).sin();
    let declination = (ecliptic.sin() * OBLIQUITY.to_radians().sin()).asin();
    let latitude = at.latitude.to_radians();
    let hour_angle = (elevation.to_radians().sin() - latitude.sin() * declination.sin())
        / (latitude.cos() * declination.cos());
    if !hour_angle.is_finite() || hour_angle >= 1.0 {
        return Some(Horizon::Below);
    }
    if hour_angle <= -1.0 {
        return Some(Horizon::Above);
    }
    let half_day = hour_angle.acos().to_degrees() / 360.0;
    Some(Horizon::Crossed {
        rises: julian(transit - half_day)?,
        sets: julian(transit + half_day)?,
    })
}

fn julian(day: f64) -> Option<Timestamp> {
    let milliseconds = (day - UNIX_EPOCH_JULIAN) * SECONDS_PER_DAY * 1000.0;
    Timestamp::from_millisecond(milliseconds.round() as i64).ok()
}
