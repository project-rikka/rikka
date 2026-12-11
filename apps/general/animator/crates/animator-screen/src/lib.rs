mod display;
mod framing;
mod size;
mod slots;
mod suggest;
mod surface;
mod timing;

pub use display::{
    Display, FIT_OPTIONS, Fit, Footage, IMAGES, SOURCE_OPTIONS, Source, SourceKind, VIDEOS,
};
pub use framing::Framing;
pub use size::{LARGEST_SIDE, SMALLEST_SIDE, projected_extent, view_size};
pub use slots::Slots;
pub use suggest::SurfaceRole;
pub use surface::{Corner, FLAT_ENOUGH, Plane, Surface, Window};
pub use timing::Timing;
