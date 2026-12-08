mod alarm;
mod service;

use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::civil::Time;
use jiff::tz::TimeZone;
use rikka_animation::{Curve, DurationToken, Easing};
use rikka_compositor_night_light::{Coordinates, NEUTRAL_KELVIN, Reading, Schedule};
use rikka_compositor_reactor::{Reactor, Token};
use rikka_location::{Accuracy, Fix, Location, LocationWatch};
use rikka_session::night_light::{Night, Status};
use rikka_settings::session::night_light::{
    ClockTime, FROM_DEFAULT, Place, Schedule as Timing, TEMPERATURE_DEFAULT, TO_DEFAULT,
};

use crate::animation::Track;
use crate::programs::COMPOSITOR;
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
const LOCATION_ACCURACY: Accuracy = Accuracy::City;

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
pub(crate) struct NightLight {
    reactor: Reactor<Compositor>,
    preferences: Preferences,
    fix: Option<Coordinates>,
    locates: bool,
    location: Option<LocationWatch>,
    alarm: Option<ClockWatch>,
    reading: Reading,
    awaiting_location: bool,
    shown: Track,
    stepped: Instant,
    stepping: Option<Token>,
    pub(crate) status: Announced<Status>,
}

impl NightLight {
    pub(crate) fn new(reactor: &Reactor<Compositor>, seam: &mut SeamHost, locates: bool) -> Self {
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
            reactor: reactor.clone(),
            preferences: Preferences::default(),
            fix: None,
            locates,
            location: None,
            alarm,
            reading: Schedule::Off.read(Timestamp::now(), NEUTRAL_KELVIN),
            awaiting_location: false,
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
        self.watch_location();
        true
    }

    fn watch_location(&mut self) {
        let wanted = self.locates && self.preferences.timing == Timing::SunsetToSunrise;
        if !wanted {
            self.location = None;
            return;
        }
        if self.location.is_some() {
            return;
        }
        let fixes = self
            .reactor
            .mailbox(|compositor: &mut Compositor, fix: Option<Fix>| {
                compositor.night_light_located(fix);
            });
        let fixes = match fixes {
            Ok(fixes) => fixes,
            Err(error) => return tracing::warn!("night light cannot hear the location: {error}"),
        };
        self.location = Location::watch(COMPOSITOR, LOCATION_ACCURACY, move |fix| {
            let _ = fixes.send(fix);
        })
        .inspect_err(|error| tracing::info!("night light cannot locate this machine: {error}"))
        .ok();
    }

    fn located(&mut self, fix: Fix) -> Option<Place> {
        let place = Place {
            latitude: fix.latitude,
            longitude: fix.longitude,
        };
        self.fix = Some(coordinates(place));
        let remembered = self.preferences.place.map(|known| known.to_string());
        (remembered != Some(place.to_string())).then_some(place)
    }

    fn schedule(&self) -> (Schedule, bool) {
        let preferences = &self.preferences;
        let times = || Schedule::Times {
            from: time(preferences.from),
            to: time(preferences.to),
            zone: TimeZone::system(),
        };
        match preferences.timing {
            Timing::Off => (Schedule::Off, false),
            Timing::Always => (Schedule::Always, false),
            Timing::Custom => (times(), false),
            Timing::SunsetToSunrise => {
                match self.fix.or_else(|| preferences.place.map(coordinates)) {
                    Some(at) => (Schedule::Sun(at), false),
                    None => (times(), true),
                }
            }
        }
    }

    fn reread(&mut self) {
        let (schedule, awaiting) = self.schedule();
        self.awaiting_location = awaiting;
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

    fn night_light_located(&mut self, fix: Option<Fix>) {
        let Some(fix) = fix else {
            return;
        };
        let known = self.night_light.fix;
        let moved = self.night_light.located(fix);
        if let (Some(place), Some(settings)) = (moved, &self.settings) {
            settings.remember_night_light_place(place);
        }
        if known != self.night_light.fix {
            self.change_night_light(Change::Fade);
        }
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
            awaiting_location: self.night_light.awaiting_location,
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
