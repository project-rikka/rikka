use rikka_app::prelude::*;
use rikka_settings::session::media_keys::{
    BRIGHTNESS_STEP, BRIGHTNESS_STEP_DEFAULT, DOMAIN, STEP, VOLUME_STEP, VOLUME_STEP_DEFAULT,
};
use rikka_widgets::column;

use crate::controls::{Count, span};
use crate::domain::{Domain, domain_page};
use crate::session::Session;

pub(crate) struct MediaKeySteps {
    domain: Domain,
}

domain_page!(MediaKeySteps);

impl MediaKeySteps {
    pub(crate) fn new() -> Self {
        Self {
            domain: Domain::new(DOMAIN),
        }
    }

    pub(crate) fn watch(&mut self, session: &Session) {
        self.domain.open::<Self>(session);
    }
}

impl std::fmt::Debug for MediaKeySteps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaKeySteps").finish_non_exhaustive()
    }
}

pub(crate) fn steps_view(steps: &MediaKeySteps) -> impl View {
    let percent = |value: i64| format!("{value}%");
    section(
        tr!("settings.shortcuts.steps"),
        column! {
            Count {
                key: VOLUME_STEP,
                absent: VOLUME_STEP_DEFAULT,
                range: span(&STEP),
            }
            .field(steps, tr!("settings.shortcuts.volume-step"), percent);
            Count {
                key: BRIGHTNESS_STEP,
                absent: BRIGHTNESS_STEP_DEFAULT,
                range: span(&STEP),
            }
            .field(steps, tr!("settings.shortcuts.brightness-step"), percent);
        }
        .gap(Space::SNUG),
    )
}
