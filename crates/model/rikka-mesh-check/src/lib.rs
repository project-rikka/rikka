//! Finds what is wrong with polygon meshes and with the way one lies over another.
//!
//! [`Faults`] lists broken spots of one mesh. A [`Shell`] tells how far points lie above or
//! below a surface, [`sunken`] finds where an outer layer dips into an inner one, [`pressed`]
//! leaves out where the inner one folds onto itself, and [`lifted`] works out how the outer layer moves to come free.

mod faults;
mod layers;
mod shell;

const PARALLEL: rikka_parallel::Parallel = rikka_parallel::Parallel::new().grain(256);

pub use faults::Faults;
pub use layers::{Contact, Poke, Sunken, lifted, pressed, sunken};
pub use shell::{Shell, Touch};
