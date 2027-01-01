//! OpenGL for Windows programs: the driver `opengl32.dll` loads, on top of the
//! OpenGL of the host.

mod buffers;
mod commands;
mod context;
mod drawable;
mod egl;
mod formats;
mod host;
mod narrow;
mod order;
mod pbuffer;
mod wgl;

pub use host::opengl_library;
