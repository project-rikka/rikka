//! Works out the paintings of `.rk3d` materials.
//!
//! [`Canvas`] gathers every face that shows a material, [`Canvas::bake`] runs the nodes of its
//! [`Paint`](rikka_rk3d::Paint) over them in a compute shader and answers the images, and
//! [`digest`] tells whether images are still up to date. A [`Drawing`] keeps all of that ready while
//! someone draws on one of the images, a [`Surface`] finds the place they point at, and [`carry`]
//! moves what was drawn when the UV map changes.

mod bake;
mod canvas;
mod carry;
mod drawing;
mod error;
mod form;
mod margin;
mod program;
mod sample;
mod surface;
mod texels;

pub use bake::{Images, Painted};
pub use canvas::{Canvas, digest};
pub use carry::carry;
pub use drawing::{Area, Drawing, Near};
pub use error::{Error, Result};
pub use surface::{Spot, Surface};

const PARALLEL: rikka_parallel::Parallel = rikka_parallel::Parallel::new().grain(256);
