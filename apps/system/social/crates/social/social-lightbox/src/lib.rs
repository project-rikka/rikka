mod actions;
mod chrome;
mod copying;
mod face;
mod frames;
mod framing;
mod lightbox;
mod picture;
mod stage;

pub use actions::PictureActions;
pub use copying::copy_picture;
pub use frames::{Frames, Still};
pub use lightbox::{Lightbox, lightbox};
pub use picture::Picture;

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
