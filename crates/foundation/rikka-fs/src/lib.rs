mod extension;
mod identity;
mod modified;
mod permissions;
mod relocate;
mod rename;
mod replace;
mod staged;
mod symlinks;

pub use extension::with_extension;
pub use identity::is_same_file;
pub use modified::set_modified;
pub use relocate::{Catalog, Relocation, locate, relative_path};
pub use rename::rename_new;
pub use replace::{Replace, replace};
pub use staged::Staged;
pub use symlinks::resolve_symlinks;
