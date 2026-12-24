//! Builds and grows polygon meshes: surfaces from sections, paths and profiles, and the edits
//! that extend a mesh without disturbing the rest of it.
//!
//! Every edit takes a [`Polymesh`](rikka_polymesh::Polymesh) and element indices. Points and
//! faces that stay keep their ids and their data; what is added starts without an id.

mod chains;
mod cut;
mod deform;
mod error;
mod fill;
mod grow;
mod rework;
mod sections;
mod sheet;
mod smooth;
mod spread;
mod symmetry;

const PARALLEL: rikka_parallel::Parallel = rikka_parallel::Parallel::new();

pub use chains::{Chain, edge_loop, rims, rims_of};
pub use cut::loop_cut;
pub use deform::{Falloff, Pin, deform_rigidly, falloff_weights};
pub use error::{Error, Result};
pub use fill::{Filling, bridge, fill};
pub use grow::{Growth, Raise, extrude_faces, extrude_rim, inset_faces};
pub use rework::{NewCorner, Rework, Reworked};
pub use sections::{Frame, Ring, frames_along, loft, resampled, revolve, tube};
pub use sheet::{Cap, Sheet};
pub use smooth::{Smoothing, smooth};
pub use spread::spread_values;
pub use symmetry::{Axis, mirrored, symmetrize};
