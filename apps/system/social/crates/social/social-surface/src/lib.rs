pub mod downloads;
pub mod lines;
mod navigation;
mod opener;
pub mod pictures;
mod provider;
pub mod rail;
mod rich;
mod shelf;
mod surface;
pub mod time;
pub mod toast;
mod translation;
pub mod views;

pub use navigation::{Navigation, Route};
pub use opener::{Opener, Request};
pub use provider::{Catalogs, Context, Opened, Provider};
pub use rich::rich;
pub use shelf::{Loadable, Shelf};
pub use surface::{Keeping, Room, Searching, Surface};
pub use toast::Toast;
pub use translation::{Note, Plain, Shown, Translations};

pub static CATALOGS: Catalogs = rikka_i18n::catalogs!();

use rikka_types::Color;
use rikka_ui::IconSource;
use social_kit::Service;

#[must_use]
pub fn mark(service: &Service) -> IconSource {
    service.mark.into()
}

#[must_use]
pub fn accent(service: &Service) -> Color {
    Color::hex(service.accent)
}

#[must_use]
pub fn mark_background(service: &Service) -> Color {
    Color::hex(service.mark_background)
}
