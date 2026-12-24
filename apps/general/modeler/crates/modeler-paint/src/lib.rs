//! Painting by hand on the surface of a model.
//!
//! An [`Easel`] holds one layer of a painting ready. A [`Brush`] leaves dabs on it that are round
//! on the surface itself, so that strokes run on over the seams of the UV map, and what the dabs
//! touch is worked out again with every other layer at once. [`Easel::finish`] answers a [`Sheet`]
//! to put into the document.

mod brush;
mod easel;
mod sheet;
mod trail;

pub use brush::{Brush, Mode, Pressure};
pub use easel::{Easel, Patch, surface};
pub use rikka_surface_paint::{Area, Spot, Surface};
pub use sheet::Sheet;
pub use trail::Trail;

/// A refusal in words, for whoever asked.
pub type Told<T> = Result<T, String>;

fn words(error: impl std::fmt::Display) -> String {
    error.to_string()
}
