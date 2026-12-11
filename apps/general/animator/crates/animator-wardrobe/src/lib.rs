mod error;
mod file;
mod outfit;
mod slot;
mod wardrobe;

pub use error::{Error, Result};
pub use file::OutfitFile;
pub use outfit::{Outfit, ShownKey};
pub use slot::Slot;
pub use wardrobe::{Garment, Part, Wardrobe, undressed};
