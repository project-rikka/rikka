//! Shows other programs' windows inside a rikka-ui view.
//!
//! An [`Embed`] is a small Wayland display of its own. Programs started with its environment open
//! their windows there, and [`embed_view`] draws those windows from the programs' own GPU buffers
//! and hands them the pointer, the keyboard and composed text.

mod embed;
mod error;
mod host;
mod order;
mod shared;
mod surface;

pub use embed::{Embed, EmbedBuilder, EmbeddedWindow, KeyboardLayout};
pub use error::{Error, Result};
pub use surface::{EmbedSurface, embed_view};
