//! What a document looks like when it is worn and posed.
//!
//! [`Bones`] knows where every bone rests, [`posed`] bakes a pose into a copy of a document, and
//! [`worn`] lists the surfaces an outfit shows. [`sections`] measures them slice by slice.

mod bones;
mod measure;
mod pose;
mod worn;

const PARALLEL: rikka_parallel::Parallel = rikka_parallel::Parallel::new();

pub use bones::{BoneSpot, Bones};
pub use measure::{Loop, Section, sections};
pub use pose::{Stance, posed, rotation, turned};
pub use worn::{Surface, swinging, worn};
