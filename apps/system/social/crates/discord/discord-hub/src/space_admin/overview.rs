use discord_core::{ChannelId, ChannelKind, ImageUpload, SpaceId};
use rikka_app::prelude::*;

use crate::account::LinkedAccount;
use crate::chat::Chat;
use crate::manage::{pick_icon, pick_picture};
use crate::space_admin::SpaceAdmin;

const BANNER_SIDE: u32 = 1920;
const PICTURE_LIMIT: u64 = 10 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Artwork {
    Icon,
    Banner,
    Splash,
}

pub fn channels(linked: &LinkedAccount, space: &SpaceId, voice: bool) -> Vec<(ChannelId, String)> {
    linked
        .sections(space)
        .iter()
        .flat_map(|section| section.rows.iter())
        .map(|row| row.channel)
        .filter(|channel| match voice {
            true => channel.kind.is_voice(),
            false => matches!(channel.kind, ChannelKind::Text | ChannelKind::Announcement),
        })
        .map(|channel| (channel.id, channel.name.clone()))
        .collect()
}

impl SpaceAdmin {
    pub fn set_artwork(&mut self, kind: Artwork, image: Option<ImageUpload>) {
        let mut images = (*self.images).clone();
        match kind {
            Artwork::Icon => images.icon = Some(image),
            Artwork::Banner => images.banner = Some(image),
            Artwork::Splash => images.splash = Some(image),
        }
        self.images.set(images);
        self.warned.set(false);
    }
}

impl Chat {
    pub fn pick_space_artwork(&mut self, kind: Artwork) {
        let parent = window_identifier();
        spawn_blocking(
            move || match kind {
                Artwork::Icon => pick_icon(parent),
                Artwork::Banner | Artwork::Splash => {
                    pick_picture(parent, BANNER_SIDE, PICTURE_LIMIT)
                        .map(|picked| picked.map(|(_, image)| image))
                }
            },
            move |chat: &mut Chat, picked: Result<Option<ImageUpload>, String>| match picked {
                Ok(Some(image)) => chat.space_admin_mut().set_artwork(kind, Some(image)),
                Ok(None) => {}
                Err(error_message) => chat.manage_failed(error_message),
            },
        );
    }
}
