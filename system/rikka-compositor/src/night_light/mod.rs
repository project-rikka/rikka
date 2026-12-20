mod alarm;
mod service;

use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::civil::Time;
use jiff::tz::TimeZone;
use rikka_animation::{Curve, DurationToken, Easing};
use rikka_compositor_night_light::{Coordinates, NEUTRAL_KELVIN, Reading, Schedule};
use rikka_compositor_reactor::{Reactor, Token};
use rikka_session::night_light::{Night, Status, SunPlace};
use rikka_settings::session::night_light::{
    ClockTime, FROM_DEFAULT, Place, Schedule as Timing, TEMPERATURE_DEFAULT, TO_DEFAULT,
};
use rikka_tzdata::Tzdata;

use crate::animation::Track;
use crate::session::{Announced, SeamHost};
use crate::settings::describe;
use crate::state::Compositor;
use alarm::ClockWatch;
use service::NightLightService;

const FADE: Curve = Curve::Tween {
    easing: Easing::Standard,
    duration: DurationToken::ExtraLong4,
};
const FADE_FRAME: Duration = Duration::from_micros(16_667);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Preferences {
    pub(crate) timing: Timing,
    pub(crate) night: f64,
    pub(crate) from: ClockTime,
    pub(crate) to: ClockTime,
    pub(crate) place: Option<Place>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            timing: Timing::default(),
            night: TEMPERATURE_DEFAULT as f64,
            from: FROM_DEFAULT,
            to: TO_DEFAULT,
            place: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Fade,
    Follow,
}

#[derive(Debug)]
struct ZoneCity {
    zone: String,
    city: Option<Coordinates>,
}

#[derive(Debug)]
pub(crate) struct NightLight {
    preferences: Preferences,
    zone_city: Option<ZoneCity>,
    alarm: Option<ClockWatch>,
    reading: Reading,
    sun: SunPlace,
    shown: Track,
    stepped: Instant,
    stepping: Option<Token>,
    pub(crate) status: Announced<Status>,
}

impl NightLight {
    pub(crate) fn new(reactor: &Reactor<Compositor>, seam: &mut SeamHost) -> Self {
        let mut status = Announced::new(rikka_session::night_light::CHANGED);
        if let Some(context) =
            seam.register(rikka_session::night_light::CAPABILITY, NightLightService)
        {
            status.attach(context.publisher().clone());
        }
        let alarm = ClockWatch::new(reactor, Compositor::night_light_alarm)
            .inspect_err(|error| tracing::warn!("night light cannot follow the clock: {error}"))
            .ok();
        Self {
            preferences: Preferences::default(),
            zone_city: None,
            alarm,
            reading: Schedule::Off.read(Timestamp::now(), NEUTRAL_KELVIN),
            sun: SunPlace::default(),
            shown: Track::new(NEUTRAL_KELVIN as f32, FADE),
            stepped: Instant::now(),
            stepping: None,
            status,
        }
    }

    fn follow(&mut self, preferences: Preferences) -> bool {
        if self.preferences == preferences {
            return false;
        }
        self.preferences = preferences;
        true
    }

    fn sun(&mut self) -> (Option<Coordinates>, SunPlace) {
        if let Some(place) = self.preferences.place {
            return (Some(coordinates(place)), SunPlace::Chosen);
        }
        let Some(zone) = TimeZone::system().iana_name().map(str::to_owned) else {
            return (None, SunPlace::Unknown);
        };
        if self
            .zone_city
            .as_ref()
            .is_none_or(|known| known.zone != zone)
        {
            let city = Tzdata::find()
                .and_then(|tzdata| tzdata.zone(&zone))
                .map(|found| Coordinates {
                    latitude: found.latitude,
                    longitude: found.longitude,
                });
            self.zone_city = Some(ZoneCity {
                zone: zone.clone(),
                city,
            });
        }
        match self.zone_city.as_ref().and_then(|known| known.city) {
            Some(city) => (Some(city), SunPlace::Zone(zone)),
            None => (None, SunPlace::Unknown),
        }
    }

    fn schedule(&mut self) -> Schedule {
        let (at, sun) = self.sun();
        self.sun = sun;
        let preferences = &self.preferences;
        let times = || Schedule::Times {
            from: time(preferences.from),
            to: time(preferences.to),
            zone: TimeZone::system(),
        };
        match preferences.timing {
            Timing::Off => Schedule::Off,
            Timing::Always => Schedule::Always,
            Timing::Custom => times(),
            Timing::SunsetToSunrise => at.map_or_else(times, Schedule::Sun),
        }
    }

    fn reread(&mut self) {
        let schedule = self.schedule();
        self.reading = schedule.read(Timestamp::now(), self.preferences.night);
        if let Some(alarm) = &self.alarm {
            alarm.set(self.reading.next);
        }
    }

    fn retarget(&mut self, change: Change) {
        let target = self.reading.kelvin as f32;
        match change {
            Change::Follow if self.shown.is_resting() => self.shown.snap(target),
            Change::Fade | Change::Follow => self.shown.aim(target, FADE),
        }
        self.stepped = Instant::now();
    }

    fn step(&mut self) -> bool {
        let now = Instant::now();
        self.shown.step(now.saturating_duration_since(self.stepped));
        self.stepped = now;
        !self.shown.is_resting()
    }
}

impl Compositor {
    pub(crate) fn start_night_light(&mut self) {
        let preferences = self.night_light_preferences();
        self.night_light.follow(preferences);
        self.change_night_light(Change::Fade);
    }

    pub(crate) fn follow_night_light(&mut self) {
        let preferences = self.night_light_preferences();
        if self.night_light.follow(preferences) {
            self.change_night_light(Change::Fade);
        }
    }

    fn night_light_preferences(&self) -> Preferences {
        self.settings
            .as_ref()
            .map(|settings| settings.night_light())
            .unwrap_or_default()
    }

    fn night_light_alarm(&mut self) {
        if let Some(alarm) = &self.night_light.alarm {
            alarm.acknowledge();
        }
        self.change_night_light(Change::Follow);
    }

    fn change_night_light(&mut self, change: Change) {
        self.night_light.reread();
        self.night_light.retarget(change);
        self.show_night_light();
        self.announce_night_light();
    }

    fn show_night_light(&mut self) {
        let fading = self.night_light.step();
        self.backend.warm(f64::from(self.night_light.shown.value()));
        if let Some(token) = self.night_light.stepping.take() {
            self.core.reactor.remove(token);
        }
        if fading {
            let token = self
                .core
                .reactor
                .after(FADE_FRAME, Compositor::show_night_light);
            self.night_light.stepping = Some(token);
        }
    }

    pub(crate) fn announce_night_light(&mut self) {
        let untinted = describe(self.outputs.enabled())
            .iter()
            .filter(|display| !self.backend.warms(display.id()))
            .map(|display| display.identity().label().to_owned())
            .collect();
        let reading = &self.night_light.reading;
        self.night_light.status.publish(Status {
            kelvin: reading.kelvin.round() as u32,
            night: reading.night.map(|night| Night {
                starts: night.starts.as_second(),
                ends: night.ends.as_second(),
            }),
            sun: self.night_light.sun.clone(),
            untinted,
        });
    }
}

fn time(clock: ClockTime) -> Time {
    let (hour, minute) = (clock.hour as i8, clock.minute as i8);
    Time::new(hour, minute, 0, 0).unwrap_or_else(|error| {
        tracing::warn!("night light reads {clock} as midnight: {error}");
        Time::midnight()
    })
}

fn coordinates(place: Place) -> Coordinates {
    Coordinates {
        latitude: place.latitude,
        longitude: place.longitude,
    }
}
