use std::time::{Duration, Instant};

use rikka_seam::{Call, EventInfo, Manifest, Method, MethodInfo, Publisher, Service};
use rikka_session::display_power::{CAPABILITY, CHANGED, DisplayPower, SLEEP, STATE, VERSION};

use super::announced::Announced;
use crate::context::lock_ctx;
use crate::state::Compositor;

const WAKE_RETRY_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub(crate) struct Slumber {
    power: Announced<DisplayPower>,
    failed_wake: Option<Instant>,
}

impl Slumber {
    pub(crate) fn new() -> Self {
        Self {
            power: Announced::new(CHANGED),
            failed_wake: None,
        }
    }

    pub(crate) fn attach(&mut self, publisher: Publisher) {
        self.power.attach(publisher);
    }

    pub(crate) fn is_asleep(&self) -> bool {
        *self.power.current() == DisplayPower::Asleep
    }

    pub(crate) fn may_wake(&self, now: Instant) -> bool {
        self.failed_wake
            .is_none_or(|failed| now.duration_since(failed) >= WAKE_RETRY_INTERVAL)
    }

    pub(crate) fn fell_asleep(&mut self) {
        self.failed_wake = None;
        self.power.publish(DisplayPower::Asleep);
    }

    pub(crate) fn woke(&mut self) {
        self.failed_wake = None;
        self.power.publish(DisplayPower::Awake);
    }

    pub(crate) fn failed_to_wake(&mut self, now: Instant) {
        self.failed_wake = Some(now);
    }
}

#[derive(Debug)]
pub(crate) struct DisplayPowerService;

impl Service<Compositor> for DisplayPowerService {
    fn manifest(&self) -> Manifest {
        Manifest::new(CAPABILITY, VERSION)
            .summary("Display power")
            .method(MethodInfo::new(STATE).summary("Whether the displays are awake or asleep"))
            .method(
                MethodInfo::new(SLEEP)
                    .summary("Turn every display off until the person next touches an input"),
            )
            .event(
                EventInfo::new(CHANGED)
                    .summary("The displays woke or went to sleep")
                    .latest(),
            )
    }

    fn call(&mut self, compositor: &mut Compositor, method: Method, call: Call) {
        match &*method {
            STATE => compositor.session.slumber.power.answer(call),
            SLEEP => {
                lock_ctx!(compositor).sleep_displays();
                call.done();
            }
            _ => call.unknown_method(),
        }
    }
}
