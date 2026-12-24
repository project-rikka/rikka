mod encode;
mod files;
pub(crate) mod layout;
mod pieces;
mod read;
mod salvage;
mod save;
pub(crate) mod shared;

pub use pieces::Pieces;
pub use read::{PartialDocument, Reader};
pub use salvage::{Condition, Salvaged};
pub use save::{Loaded, Overwrite};

pub(crate) use files::{MaterialsFile, PartFile};
pub(crate) use salvage::prune;

/// The media type every `.rk3d` file starts with.
pub const MEDIA_TYPE: &str = "application/vnd.rikka.model3d+zip";

/// The extension of the files, without the dot.
pub const EXTENSION: &str = "rk3d";
