//! Makes the finished meshes of an `.rk3d` document from their cages and modifiers.
//!
//! [`rebuild`] brings every part of a document up to date and leaves alone what still fits;
//! [`build`] answers the finished shape of a cage that is being edited, without touching the
//! document.

mod build;
mod groups;
mod operand;
mod rebuild;
mod stack;

pub use build::{Built, build};
pub use rebuild::{Rebuilt, is_outdated, rebuild};
pub use rikka_mesh_modifiers::{Origins, StackCache};

use rikka_rk3d::{Key, PartRef};

/// Names the bone on the other side of the figure, for a part and one of its joints as its mesh
/// names it.
pub type Partner<'a> = dyn Fn(&PartRef, &str) -> Option<String> + 'a;

/// What a modifier could not do as asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub part: PartRef,
    pub modifier: Key,
    pub reason: String,
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "modifier {} of {}: {}",
            self.modifier, self.part, self.reason
        )
    }
}
