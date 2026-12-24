mod error;
mod file;
mod outfit;
mod wardrobe;

pub use error::{Error, Result};
pub use file::OutfitFile;
pub use outfit::{Outfit, ShownKey};
pub use wardrobe::{Garment, Part, Wardrobe, undressed};
