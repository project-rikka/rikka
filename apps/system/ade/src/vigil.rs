use rikka_app::prelude::*;
use rikka_battery::Battery;
use rikka_power::{Sleep, SleepWatch, StayAwake};
use rikka_settings::seam::{Announcement, Settings};
use rikka_settings::session::power::{AWAKE_FOR_AGENTS, AWAKE_FOR_AGENTS_DEFAULT, DOMAIN};

use crate::roster::Roster;
use crate::workbench::Workbench;

pub(crate) struct Vigil {
    awake: Option<StayAwake>,
    settings: Option<Settings>,
    battery: Battery,
    _sleep: Option<SleepWatch>,
    wanted: bool,
    drained: bool,
    occupied: bool,
}

impl Vigil {
    pub(crate) fn start(sender: Sender<Shared<Workbench>>) -> Vigil {
        let who = tr!("ade.title").to_string();
        let why = tr!("ade.awake.why").to_string();
        let awake = StayAwake::start(who.clone(), why.clone())
            .inspect_err(|error| tracing::warn!("cannot keep the computer awake: {error}"))
            .ok();
        let settings = Settings::adopt(DOMAIN)
            .inspect_err(|error| tracing::warn!("cannot read power settings: {error}"))
            .ok();
        let wanted = settings
            .as_ref()
            .map_or(AWAKE_FOR_AGENTS_DEFAULT, |settings| {
                settings.read_or(AWAKE_FOR_AGENTS, AWAKE_FOR_AGENTS_DEFAULT)
            });
        let sleep = SleepWatch::start(who, why, move |sleep| {
            let sent = match sleep {
                Sleep::Going(delay) => sender.send(move |shared: &mut Shared<Workbench>| {
                    shared.get_mut().sleeping();
                    delay.release();
                }),
                Sleep::Woke => sender.send(|shared: &mut Shared<Workbench>| {
                    shared.get_mut().waking();
                }),
            };
            if sent.is_err() {
                tracing::debug!("ADE closed before hearing about sleep");
            }
        })
        .inspect_err(|error| tracing::warn!("cannot follow sleep: {error}"))
        .ok();
        let battery = Battery::start();
        let drained = battery.state().runs_low();
        Vigil {
            awake,
            settings,
            battery,
            _sleep: sleep,
            wanted,
            drained,
            occupied: false,
        }
    }

    pub(crate) fn follow(&self) {
        stream(self.battery.changes(), |roster: &mut Roster, state| {
            roster.vigil(|vigil| vigil.battery_changed(&state));
        });
        if let Some(changes) = self.settings.as_ref().and_then(Settings::changes) {
            stream(changes, |roster: &mut Roster, announcement| {
                roster.vigil(|vigil| vigil.settings_changed(announcement));
            });
        }
    }

    pub(crate) fn occupied(&mut self, occupied: bool) {
        self.occupied = occupied;
        self.settle();
    }

    fn battery_changed(&mut self, state: &rikka_battery::State) {
        self.drained = state.runs_low();
        self.settle();
    }

    fn settings_changed(&mut self, announcement: Announcement) {
        let Some(settings) = self.settings.as_mut() else {
            return;
        };
        match announcement {
            Announcement::Changed(changed) => {
                if !settings.apply_change(&changed) {
                    return;
                }
            }
            Announcement::Lagged => {
                if let Err(error) = settings.refresh() {
                    tracing::warn!("cannot reload power settings: {error}");
                }
            }
        }
        self.wanted = settings.read_or(AWAKE_FOR_AGENTS, AWAKE_FOR_AGENTS_DEFAULT);
        self.settle();
    }

    fn settle(&self) {
        if let Some(awake) = &self.awake {
            awake.hold(self.occupied && self.wanted && !self.drained);
        }
    }
}

impl std::fmt::Debug for Vigil {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vigil")
            .field("wanted", &self.wanted)
            .field("drained", &self.drained)
            .field("occupied", &self.occupied)
            .finish_non_exhaustive()
    }
}
