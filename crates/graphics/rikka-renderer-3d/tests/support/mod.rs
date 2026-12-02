mod capture;
mod scene;

pub(crate) use capture::{SIZE, read, viewport};
pub(crate) use scene::{ambient_frame, flat, quad, renderer};
