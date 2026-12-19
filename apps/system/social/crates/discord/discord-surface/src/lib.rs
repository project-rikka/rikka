mod desk;
mod keys;

use std::sync::Arc;

use discord_client::Discord;
use discord_core::SavedAccount;
use discord_hub::chat::{Chat, Rendering};
use discord_hub::surface::SERVICE;
use discord_panels::voice;
use discord_preferences::Preferences;
use discord_voice::Krisp;
use rikka_account_book::Accounts;
use social_surface::{Context, Opened, Provider};

pub static PROVIDER: Provider = Provider {
    catalogs: &[
        rikka_i18n::catalogs!(),
        discord_hub::CATALOGS,
        discord_parts::CATALOGS,
        discord_conversation::CATALOGS,
        discord_admin::CATALOGS,
        discord_panels::CATALOGS,
    ],
    open,
};

fn open(context: &Context) -> Opened {
    let accounts = Accounts::<SavedAccount>::open(context.state().join(SERVICE.slug))?;
    let cache = context.cache().join(SERVICE.slug);
    let discord = Arc::new(Discord::open(cache.clone()));
    let krisp = Krisp::new(cache.join("krisp"));
    let rendering = Rendering {
        desk: desk::framed,
        call_strip: voice::call_strip,
    };
    Ok(Box::new(Chat::new(
        rendering,
        context.opener(),
        discord,
        krisp,
        accounts,
        Preferences::open(),
        context.translations(),
    )))
}
