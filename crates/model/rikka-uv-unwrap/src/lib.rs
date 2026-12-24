//! Lays the surface of a polygon mesh out flat.
//!
//! [`charts`] parts the faces along seams, [`flatten`] spreads each chart with little stretch,
//! [`pack`] places the charts in the unit square, and [`Quality`] tells how good the map is.
//! [`unfold`] does the first two at once and can find the seams by itself, and [`lay_out`] makes a
//! whole map with it. [`relax`], [`straighten`], [`stitch`] and [`even_out`] tend a map that is
//! there already.

mod arrange;
mod charts;
mod flatten;
mod lay;
mod pack;
mod quality;
mod seams;

const PARALLEL: rikka_parallel::Parallel = rikka_parallel::Parallel::new();

pub use arrange::{NoGrid, density, even_out, stitch, straighten};
pub use charts::{Chart, charts};
pub use flatten::{Pins, Unflattenable, flatten, relax};
pub use lay::{Laying, lay_out};
pub use pack::{Packing, pack};
pub use quality::{Quality, stretches};
pub use seams::{FOLD, cut_between, cut_folds, seam_through, unfold};
