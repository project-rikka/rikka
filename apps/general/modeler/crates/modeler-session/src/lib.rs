//! Editing the mesh of one part by hand: what is picked, and the operations on it.
//!
//! A [`Session`] runs every [`Operation`] from the mesh as it was before, so that dragging a
//! handle and changing the values of the last operation afterwards are the same thing. A
//! [`Layout`] shows a UV map of the mesh as a second, flat mesh, so that picking and moving work
//! alike in both [`Ground`]s.

mod extrude;
mod lay;
mod layout;
mod modal;
mod operation;
mod pick;
mod session;
mod transform;

pub use lay::{Along, Lay};
pub use layout::Layout;
pub use modal::{Hold, Kind, Manner, Modal, Readout};
pub use operation::{Delete, Mark, Merge, Operation};
pub use pick::{Area, Sight};
pub use rikka_mesh_build::{Falloff, Filling};
pub use session::{Ground, Session};
pub use transform::{Reach, Transform};

/// A refusal in words, for whoever asked.
pub type Told<T> = Result<T, String>;

fn words(error: impl std::fmt::Display) -> String {
    error.to_string()
}
