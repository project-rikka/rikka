//! How what programs show moves and where it lies: animations by keyframes,
//! formulas and forces, spaces, and paths. All of it is computed from what the
//! program handed over, without a system behind it.

pub mod area;
mod bonds;
mod easing;
mod expression;
mod functions;
mod glide;
pub mod keyframes;
mod natural;
mod outline;
mod playhead;
mod quantity;
pub mod segments;
mod space;
mod way;

pub use bonds::Bonds;
pub use expression::{Formula, Reference};
pub use glide::{Glide, Pace};
pub use natural::Force;
pub use outline::Outline;
pub use playhead::{Orders, Playhead};
pub use quantity::{Channels, Kind, Quantity};
pub use space::Space;
pub use way::Way;
