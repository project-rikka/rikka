mod app;
mod brand;
mod chats;
mod composer;
mod desk;
mod feeds;
mod format;
mod gallery;
mod navigation;
mod pages;
mod pictures;
mod posts;
mod rail;
mod sidebar;
mod signing;

use rikka_account_book::Accounts;
use social_surface::{Context, Opened, Provider};
use twitter_core::SavedAccount;

use crate::app::Twitter;

const FOLDER: &str = "twitter";

pub static PROVIDER: Provider = Provider {
    catalogs: &[rikka_i18n::catalogs!()],
    open,
};

fn open(context: &Context) -> Opened {
    let accounts = Accounts::<SavedAccount>::open(context.state().join(FOLDER))?;
    Ok(Box::new(Twitter::new(
        accounts,
        context.opener(),
        context.translations(),
    )))
}
