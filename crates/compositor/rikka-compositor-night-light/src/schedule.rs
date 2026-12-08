use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};

use crate::sun::{Coordinates, Horizon, SunTimes};
use crate::temperature::NEUTRAL_KELVIN;

pub const TRANSITION: SignedDuration = SignedDuration::from_mins(30);

pub const TEMPERATURE_STEP: f64 = 20.0;

const DAYS_AROUND: std::ops::RangeInclusive<i64> = -1..=2;

#[derive(Clone, Debug, PartialEq)]
pub enum Schedule {
    Off,
    Always,
    Sun(Coordinates),
    Times {
        from: Time,
        to: Time,
        zone: TimeZone,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub kelvin: f64,
    pub night: Option<Night>,
    pub next: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Night {
    pub starts: Timestamp,
    pub ends: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Day,
    Night,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ramp {
    start: Timestamp,
    end: Timestamp,
    toward: Phase,
}

impl Phase {
    fn kelvin(self, night: f64) -> f64 {
        match self {
            Phase::Day => NEUTRAL_KELVIN,
            Phase::Night => night,
        }
    }

    fn opposite(self) -> Phase {
        match self {
            Phase::Day => Phase::Night,
            Phase::Night => Phase::Day,
        }
    }
}

impl Schedule {
    pub fn read(&self, now: Timestamp, night: f64) -> Reading {
        let night = night.min(NEUTRAL_KELVIN);
        let ramps = match self {
            Schedule::Off => return steady(Phase::Day, night),
            Schedule::Always => return steady(Phase::Night, night),
            Schedule::Sun(at) => sun_ramps(now, *at),
            Schedule::Times { from, to, zone } => time_ramps(now, *from, *to, zone),
        };
        let following = ramps.iter().find(|ramp| ramp.start > now);
        let mut reading = match ramps.iter().rev().find(|ramp| ramp.start <= now) {
            Some(ramp) if now < ramp.end => ramping(ramp, now, night),
            Some(ramp) => Reading {
                next: following.map(|ramp| ramp.start),
                ..steady(ramp.toward, night)
            },
            None => match following {
                Some(ramp) => Reading {
                    next: Some(ramp.start),
                    ..steady(ramp.toward.opposite(), night)
                },
                None => Reading {
                    next: next_day(now),
                    ..steady(self.polar(now), night)
                },
            },
        };
        reading.night = night_around(&ramps, now);
        reading
    }

    fn polar(&self, now: Timestamp) -> Phase {
        let Schedule::Sun(at) = self else {
            return Phase::Day;
        };
        let today = now.to_zoned(TimeZone::UTC).date();
        match SunTimes::on(today, *at).map(|times| times.sun) {
            Some(Horizon::Below) => Phase::Night,
            Some(Horizon::Above | Horizon::Crossed { .. }) | None => Phase::Day,
        }
    }
}

fn steady(phase: Phase, night: f64) -> Reading {
    Reading {
        kelvin: phase.kelvin(night),
        night: None,
        next: None,
    }
}

fn ramping(ramp: &Ramp, now: Timestamp, night: f64) -> Reading {
    let span = ramp.end.duration_since(ramp.start).as_secs_f64();
    let progress = (now.duration_since(ramp.start).as_secs_f64() / span).clamp(0.0, 1.0);
    let from = ramp.toward.opposite().kelvin(night);
    let to = ramp.toward.kelvin(night);
    let swing = (to - from).abs();
    let next = match swing > TEMPERATURE_STEP {
        true => {
            (now + SignedDuration::from_secs_f64(span * TEMPERATURE_STEP / swing)).min(ramp.end)
        }
        false => ramp.end,
    };
    Reading {
        kelvin: from + (to - from) * progress,
        night: None,
        next: Some(next),
    }
}

fn night_around(ramps: &[Ramp], now: Timestamp) -> Option<Night> {
    ramps
        .iter()
        .filter(|ramp| ramp.toward == Phase::Night)
        .filter_map(|evening| {
            let morning = ramps
                .iter()
                .find(|ramp| ramp.toward == Phase::Day && ramp.start >= evening.start)?;
            Some(Night {
                starts: evening.start,
                ends: morning.end,
            })
        })
        .find(|night| night.ends > now)
}

fn next_day(now: Timestamp) -> Option<Timestamp> {
    let today = now.to_zoned(TimeZone::UTC).date();
    let tomorrow = today.checked_add(1.day()).ok()?;
    Some(tomorrow.to_zoned(TimeZone::UTC).ok()?.timestamp())
}

fn dates_around(today: Date) -> impl Iterator<Item = Date> {
    DAYS_AROUND.filter_map(move |offset| today.checked_add(offset.days()).ok())
}

fn sun_ramps(now: Timestamp, at: Coordinates) -> Vec<Ramp> {
    let today = now.to_zoned(TimeZone::UTC).date();
    let mut ramps = Vec::new();
    for times in dates_around(today).filter_map(|date| SunTimes::on(date, at)) {
        if let Some(sunset) = times.sunset {
            ramps.push(Ramp {
                start: sunset,
                end: times.dusk.unwrap_or(sunset + TRANSITION),
                toward: Phase::Night,
            });
        }
        if let Some(sunrise) = times.sunrise {
            ramps.push(Ramp {
                start: times.dawn.unwrap_or(sunrise - TRANSITION),
                end: sunrise,
                toward: Phase::Day,
            });
        }
    }
    ramps.sort_by_key(|ramp| ramp.start);
    ramps
}

fn time_ramps(now: Timestamp, from: Time, to: Time, zone: &TimeZone) -> Vec<Ramp> {
    if from == to {
        return Vec::new();
    }
    let today = now.to_zoned(zone.clone()).date();
    let mut ramps = Vec::new();
    for date in dates_around(today) {
        let ends_on = match to > from {
            true => Some(date),
            false => date.checked_add(1.day()).ok(),
        };
        let starts = date.to_datetime(from).to_zoned(zone.clone());
        let ends = ends_on.map(|day| day.to_datetime(to).to_zoned(zone.clone()));
        let (Ok(starts), Some(Ok(ends))) = (starts, ends) else {
            continue;
        };
        let (starts, ends) = (starts.timestamp(), ends.timestamp());
        let fade = TRANSITION.min(ends.duration_since(starts) / 2);
        ramps.push(Ramp {
            start: starts,
            end: starts + fade,
            toward: Phase::Night,
        });
        ramps.push(Ramp {
            start: ends - fade,
            end: ends,
            toward: Phase::Day,
        });
    }
    ramps.sort_by_key(|ramp| ramp.start);
    ramps
}
