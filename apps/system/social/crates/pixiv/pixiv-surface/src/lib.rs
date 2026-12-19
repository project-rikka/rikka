mod accounts;
mod actions;
mod brand;
mod browse;
mod desk;
mod feeds;
mod format;
mod hub;
mod nav;
mod pages;
mod pictures;
mod preferences;
mod rail;
mod rich;
mod signing;
mod surface;
mod tiles;
mod viewer;

use pixiv_account::Family;
use social_surface::{Context, Opened, Provider};

use crate::hub::Pixiv;
use crate::preferences::Preferences;

pub static PROVIDER: Provider = Provider {
    catalogs: &[rikka_i18n::catalogs!()],
    open,
};

fn open(context: &Context) -> Opened {
    let family = context.shared(|| Family::open(context.state()))?;
    Ok(Box::new(Pixiv::new(
        family,
        Preferences::open(context.state()),
        context.opener(),
    )))
}
