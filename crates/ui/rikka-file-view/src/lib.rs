//! Shows a picture, movie, sound or 3D model file inside any program's window.
//!
//! A [`FileView`] is one open file. Its host keeps it in its state, reaches it through a
//! `scope_keyed` lens of its own, starts it once with [`FileView::start`] inside that scope and
//! places [`FileView::stage`], [`FileView::controls`] and [`FileView::detail`]. Everything a view
//! reads is tracked, so playback and zooming rebuild only what shows them.

mod badge;
mod canvas;
mod figure;
mod movie;
mod music;
mod picture;
mod player;
mod prose;
mod readout;
mod sound;
mod transport;
mod view;
mod wording;

pub use prose::{Prose, linked_file};
pub use readout::{description, readout, tool};
pub use view::{FileView, Start};
pub use wording::unreadable;

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
