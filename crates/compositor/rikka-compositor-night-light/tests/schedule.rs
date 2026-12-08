use jiff::civil::time;
use jiff::tz::TimeZone;
use rikka_compositor_night_light::{
    Coordinates, NEUTRAL_KELVIN, Night, Schedule, TEMPERATURE_STEP, TRANSITION,
};

use crate::at;

const NIGHT: f64 = 3500.0;

fn evening_to_morning() -> Schedule {
    Schedule::Times {
        from: time(20, 0, 0, 0),
        to: time(6, 0, 0, 0),
        zone: TimeZone::UTC,
    }
}

#[test]
fn custom_times_fade_in_after_the_start_and_out_before_the_end() {
    let schedule = evening_to_morning();
    let night = Night {
        starts: at("2024-03-10T20:00:00Z"),
        ends: at("2024-03-11T06:00:00Z"),
    };
    let cases = [
        (
            "2024-03-10T12:00:00Z",
            NEUTRAL_KELVIN,
            Some("2024-03-10T20:00:00Z"),
        ),
        ("2024-03-10T20:15:00Z", (NEUTRAL_KELVIN + NIGHT) / 2.0, None),
        ("2024-03-10T23:00:00Z", NIGHT, Some("2024-03-11T05:30:00Z")),
        ("2024-03-11T05:45:00Z", (NEUTRAL_KELVIN + NIGHT) / 2.0, None),
        (
            "2024-03-11T06:00:00Z",
            NEUTRAL_KELVIN,
            Some("2024-03-11T20:00:00Z"),
        ),
    ];
    for (now, kelvin, next) in cases {
        let reading = schedule.read(at(now), NIGHT);
        assert!(
            (reading.kelvin - kelvin).abs() < 1.0e-6,
            "{now}: {} K",
            reading.kelvin
        );
        if let Some(next) = next {
            assert_eq!(reading.next, Some(at(next)), "{now}");
        }
        if at(now) < night.ends {
            assert_eq!(reading.night, Some(night), "{now}");
        }
    }
}

#[test]
fn a_fade_wakes_once_per_temperature_step() {
    let now = at("2024-03-10T20:10:00Z");
    let reading = evening_to_morning().read(now, NIGHT);
    let step = TRANSITION.as_secs_f64() * TEMPERATURE_STEP / (NEUTRAL_KELVIN - NIGHT);
    let woken = reading.next.unwrap().duration_since(now).as_secs_f64();
    assert!((woken - step).abs() < 1.0e-3, "{woken} s, not {step} s");
}

#[test]
fn equal_times_never_warm_and_fixed_modes_hold_still() {
    let never = Schedule::Times {
        from: time(7, 0, 0, 0),
        to: time(7, 0, 0, 0),
        zone: TimeZone::UTC,
    };
    let now = at("2024-03-10T07:00:00Z");
    assert_eq!(never.read(now, NIGHT).kelvin, NEUTRAL_KELVIN);
    assert_eq!(never.read(now, NIGHT).night, None);

    let always = Schedule::Always.read(now, NIGHT);
    assert_eq!((always.kelvin, always.next), (NIGHT, None));
    let off = Schedule::Off.read(now, NIGHT);
    assert_eq!((off.kelvin, off.next), (NEUTRAL_KELVIN, None));
}

#[test]
fn the_sun_schedule_follows_dusk_and_dawn() {
    let london = Schedule::Sun(Coordinates {
        latitude: 51.5072,
        longitude: -0.1276,
    });
    let noon = london.read(at("2024-12-21T12:00:00Z"), NIGHT);
    assert_eq!(noon.kelvin, NEUTRAL_KELVIN);
    let night = noon.night.expect("tonight is known");
    assert!(night.starts > at("2024-12-21T15:45:00Z") && night.starts < at("2024-12-21T16:00:00Z"));
    assert!(night.ends > at("2024-12-22T07:55:00Z") && night.ends < at("2024-12-22T08:10:00Z"));
    assert_eq!(noon.next, Some(night.starts));

    let midnight = london.read(at("2024-12-21T23:00:00Z"), NIGHT);
    assert_eq!(midnight.kelvin, NIGHT);
    assert_eq!(midnight.night, Some(night));
}

#[test]
fn polar_night_stays_warm_and_polar_day_stays_neutral() {
    let tromso = Schedule::Sun(Coordinates {
        latitude: 69.6496,
        longitude: 18.9560,
    });
    let winter = tromso.read(at("2024-12-21T11:00:00Z"), NIGHT);
    assert_eq!(winter.kelvin, NIGHT);
    let summer = tromso.read(at("2024-06-21T23:00:00Z"), NIGHT);
    assert_eq!(summer.kelvin, NEUTRAL_KELVIN);
    assert!(
        summer.next.is_some(),
        "the schedule looks again the next day"
    );
}
