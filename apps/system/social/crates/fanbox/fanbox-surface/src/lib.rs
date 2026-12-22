#![recursion_limit = "256"]

mod accounts;
mod actions;
mod brand;
mod browse;
mod desk;
mod feeds;
mod hub;
mod nav;
mod pages;
mod pictures;
mod rail;
mod rich;
mod signing;
mod surface;

use pixiv_account::Family;
use social_surface::{Context, Opened, Provider};

use crate::hub::Fanbox;

pub static PROVIDER: Provider = Provider {
    catalogs: &[rikka_i18n::catalogs!()],
    open,
};

fn open(context: &Context) -> Opened {
    let family = context.shared(|| Family::open(context.state()))?;
    Ok(Box::new(Fanbox::new(family, context.opener())))
}
