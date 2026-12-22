mod accounts;
mod actions;
mod brand;
mod cards;
mod controls;
mod danmaku;
mod desk;
mod downloads;
mod feeds;
mod hub;
mod keys;
mod nav;
mod now_playing;
mod pages;
mod pictures;
mod playback;
mod player;
mod preferences;
mod rail;
mod signing;
mod streams;
mod surface;
mod translation;
mod wording;

use bilibili_client::Bilibili;
use social_surface::{Context, Opened, Provider};

use crate::hub::Bili;
use crate::preferences::Preferences;

pub static PROVIDER: Provider = Provider {
    catalogs: &[rikka_i18n::catalogs!()],
    open,
};

fn open(context: &Context) -> Opened {
    let service = Bilibili::open(context.state())?;
    Ok(Box::new(Bili::new(
        service,
        Preferences::open(context.state()),
        context.opener(),
        context.translations(),
    )))
}
