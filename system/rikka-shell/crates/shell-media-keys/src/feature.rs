use rikka_settings::session::media_keys::{BRIGHTNESS_STEP, DOMAIN, VOLUME_STEP, schema};
use shell_feeds::Feeds;
use shell_kit::{Feature, Shell};

use crate::claims;
use crate::keys::Keys;

#[derive(Debug)]
pub struct MediaKeys {
    feeds: Feeds,
}

impl MediaKeys {
    #[must_use]
    pub fn new(feeds: Feeds) -> MediaKeys {
        MediaKeys { feeds }
    }
}

impl Feature for MediaKeys {
    fn install(self, shell: Shell) -> Shell {
        let shell = shell.settings(schema());
        claims::follow(&self.feeds.services, shell.seam());
        let (shell, held) = shell.hold(Keys::new(self.feeds));
        shell
            .follow(DOMAIN, VOLUME_STEP, move |host, percent: i64| {
                host.get_mut(held).set_volume_step(percent);
            })
            .follow(DOMAIN, BRIGHTNESS_STEP, move |host, percent: i64| {
                host.get_mut(held).set_brightness_step(percent);
            })
            .on_activations(move |host, activation| host.get(held).press(activation))
    }
}
