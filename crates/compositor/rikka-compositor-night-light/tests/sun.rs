use jiff::civil::date;
use rikka_compositor_night_light::{Coordinates, SunTimes};

use crate::at;

const TOKYO: Coordinates = Coordinates {
    latitude: 35.6895,
    longitude: 139.6917,
};
const LONDON: Coordinates = Coordinates {
    latitude: 51.5072,
    longitude: -0.1276,
};
const TROMSO: Coordinates = Coordinates {
    latitude: 69.6496,
    longitude: 18.9560,
};

const TOLERANCE_SECONDS: i64 = 180;

fn near(actual: Option<jiff::Timestamp>, expected: &str) {
    let actual = actual.expect("the sun crosses the horizon");
    let off = actual.duration_since(at(expected)).as_secs().abs();
    assert!(
        off <= TOLERANCE_SECONDS,
        "{actual} is {off} s from {expected}"
    );
}

#[test]
fn sunrise_and_sunset_match_almanac_times() {
    let tokyo = SunTimes::on(date(2024, 6, 21), TOKYO).unwrap();
    near(tokyo.sunrise, "2024-06-20T19:25:00Z");
    near(tokyo.sunset, "2024-06-21T10:00:00Z");

    let london = SunTimes::on(date(2024, 12, 21), LONDON).unwrap();
    near(london.sunrise, "2024-12-21T08:04:00Z");
    near(london.sunset, "2024-12-21T15:53:00Z");
    near(london.dawn, "2024-12-21T07:25:00Z");
    near(london.dusk, "2024-12-21T16:32:00Z");
}

#[test]
fn polar_days_and_nights_have_no_crossings() {
    let winter = SunTimes::on(date(2024, 12, 21), TROMSO).unwrap();
    assert_eq!((winter.sunrise, winter.sunset), (None, None));
    assert!(winter.dawn.is_some(), "civil twilight still comes at noon");

    let summer = SunTimes::on(date(2024, 6, 21), TROMSO).unwrap();
    assert_eq!(
        (summer.sunrise, summer.sunset, summer.dawn, summer.dusk),
        (None, None, None, None)
    );
}
