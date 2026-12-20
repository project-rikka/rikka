use rikka_settings::session::weather::{self, DOMAIN, PLACE, PLACES, TEMPERATURE_UNIT};
use rikka_weather::Place;
use shell_kit::{Shell, WallClock};

use crate::audio_tap::AudioTap;
use crate::daemons::Daemons;
use crate::osd::Osd;
use crate::places::{self, Places};
use crate::scale::Scale;
use crate::services::Services;

#[derive(Clone, Debug)]
pub struct Feeds {
    pub services: Services,
    pub places: Places,
    pub audio_tap: AudioTap,
    pub scale: Scale,
    pub wall: WallClock,
    pub osd: Osd,
}

impl Feeds {
    #[must_use]
    pub fn follow(shell: Shell, daemons: Daemons) -> (Shell, Feeds) {
        let shell = shell.settings(weather::schema());
        let place = shell.setting(DOMAIN, PLACE).and_then(Place::from_setting);
        let saved = places::saved(shell.setting(DOMAIN, PLACES).unwrap_or_default());
        let feeds = Feeds {
            services: Services::start(daemons, place, shell.seam()),
            places: Places::new(shell.seam(), saved),
            audio_tap: AudioTap::default(),
            scale: Scale::default(),
            wall: shell.wall(),
            osd: Osd::default(),
        };

        let shell = shell
            .on_setting(DOMAIN, PLACE, {
                let services = feeds.services.clone();
                move |_, place: serde_json::Value| {
                    services.weather().set_place(Place::from_setting(place));
                }
            })
            .on_setting(DOMAIN, PLACES, {
                let places = feeds.places.clone();
                move |_, saved: Vec<serde_json::Value>| places.keep(places::saved(saved))
            })
            .follow(DOMAIN, TEMPERATURE_UNIT, {
                let scale = feeds.scale.clone();
                move |_, unit: String| scale.chosen(&unit)
            });
        (shell, feeds)
    }
}
