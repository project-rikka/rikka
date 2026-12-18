mod desk;
mod keys;

use std::path::Path;
use std::sync::Arc;

use discord_client::Discord;
use discord_core::SavedAccount;
use discord_hub::chat::{Chat, Rendering};
use discord_hub::surface::SERVICE;
use discord_panels::voice;
use discord_preferences::Preferences;
use discord_voice::Krisp;
use rikka_account_book::Accounts;
use social_surface::{Opener, Translations};

pub type Catalogs = &'static [(&'static str, &'static str)];

static CATALOGS: Catalogs = rikka_i18n::catalogs!();

pub fn catalogs() -> [Catalogs; 6] {
    [
        CATALOGS,
        discord_hub::CATALOGS,
        discord_parts::CATALOGS,
        discord_conversation::CATALOGS,
        discord_admin::CATALOGS,
        discord_panels::CATALOGS,
    ]
}

pub fn open(
    state: &Path,
    cache: &Path,
    opener: Opener,
    translations: Translations,
) -> Result<Chat, rikka_account_book::Error> {
    let accounts = Accounts::<SavedAccount>::open(state.join(SERVICE.slug))?;
    let cache = cache.join(SERVICE.slug);
    let discord = Arc::new(Discord::open(cache.clone()));
    let krisp = Krisp::new(cache.join("krisp"));
    let rendering = Rendering {
        desk: desk::framed,
        call_strip: voice::call_strip,
    };
    Ok(Chat::new(
        rendering,
        opener,
        discord,
        krisp,
        accounts,
        Preferences::open(),
        translations,
    ))
}
