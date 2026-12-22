use std::collections::HashMap;

use rikka_app::prelude::*;
use rikka_mpris::{Command, Commands, Playback, Publisher};
use social_kit::Service;
use social_playback::NowPlaying;

use crate::social::Social;

const PROGRAM: &str = "rikka-social";
const COMMANDS: &str = "social-mpris-commands";

pub(crate) type Broadcasts = HashMap<&'static str, Broadcast>;

#[derive(Debug)]
pub(crate) enum Broadcast {
    Opening,
    Open(Publisher),
    Unavailable,
}

impl Social {
    pub(crate) fn playback_changed(&mut self, slug: &'static str) {
        skip_view();
        let Some(surface) = self.surface(slug) else {
            return;
        };
        let service = surface.service();
        match (self.broadcasts.get(slug), surface.now_playing()) {
            (Some(Broadcast::Open(publisher)), NowPlaying::Clip(clip)) => {
                publisher.show(clip.playback());
            }
            (Some(Broadcast::Open(publisher)), NowPlaying::Nothing) => {
                publisher.show(Playback::default());
            }
            (None, NowPlaying::Clip(_)) => self.open_broadcast(service),
            (Some(Broadcast::Open(_)), NowPlaying::Arriving)
            | (Some(Broadcast::Opening | Broadcast::Unavailable), _)
            | (None, NowPlaying::Arriving | NowPlaying::Nothing) => {}
        }
    }

    fn open_broadcast(&mut self, service: &'static Service) {
        let slug = service.slug;
        self.broadcasts.insert(slug, Broadcast::Opening);
        spawn_blocking(
            move || {
                Publisher::builder(format!("{PROGRAM}-{slug}"))
                    .identity(service.name)
                    .desktop_entry(PROGRAM)
                    .serve()
            },
            move |social: &mut Social, served: rikka_mpris::Result<(Publisher, Commands)>| {
                social.broadcast_opened(slug, served);
            },
        );
    }

    fn broadcast_opened(
        &mut self,
        slug: &'static str,
        served: rikka_mpris::Result<(Publisher, Commands)>,
    ) {
        let broadcast = match served {
            Ok((publisher, commands)) => {
                stream_keyed(
                    (COMMANDS, slug),
                    commands,
                    move |social: &mut Social, command: Command| social.steer(slug, &command),
                );
                Broadcast::Open(publisher)
            }
            Err(error) => {
                tracing::warn!("failed to publish MPRIS player for {slug}: {error}");
                Broadcast::Unavailable
            }
        };
        self.broadcasts.insert(slug, broadcast);
        self.playback_changed(slug);
    }

    fn steer(&mut self, slug: &'static str, command: &Command) {
        let Some(surface) = self.surface_mut(slug) else {
            return;
        };
        if let Some(order) = surface.now_playing().order(command) {
            surface.steer(order);
        }
        self.opener.playback_changed(slug);
    }
}
