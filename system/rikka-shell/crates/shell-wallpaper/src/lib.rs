use std::path::{Path, PathBuf};

use rikka_widgets::ImageFit;
use shell_kit::appearance;

use crate::library::Library;

mod backdrop;
mod entry;
mod error;
mod kind;
mod library;
mod library_watcher;
mod loader;
mod luminance;
mod material;
mod media;
mod shelf;
pub mod stage;
mod thumbnails;

pub use backdrop::{Backdrop, CROSSING, CROSSING_CURVE, Decision, ShownOn};
use library_watcher::LibraryWatcher;
pub use loader::{cover_of, load, shared};
pub use luminance::Luminance;
pub use material::MaterialTheme;
pub use media::{Media, Picture};
use shelf::Shelf;

pub const FIT: ImageFit = ImageFit::Cover;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    Theme,
    File(PathBuf),
}

impl Choice {
    #[must_use]
    pub fn of(id: Option<&str>) -> Choice {
        id.and_then(file_of).map_or(Choice::Theme, Choice::File)
    }

    #[must_use]
    pub fn of_setting(value: String) -> Choice {
        Choice::of(appearance::wallpaper_id(value).as_deref())
    }

    #[must_use]
    pub fn file(&self) -> Option<&Path> {
        match self {
            Choice::Theme => None,
            Choice::File(path) => Some(path),
        }
    }
}

#[must_use]
pub fn file_of(id: &str) -> Option<PathBuf> {
    let entry = Library::session().ok()?.at_id(id)?;
    Some(entry.path().to_path_buf())
}
