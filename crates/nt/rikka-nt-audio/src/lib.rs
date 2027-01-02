//! The sound of Windows programs: the libraries `MMDevAPI.dll` and
//! `AudioSes.dll`, whose objects play and record through PipeWire without a
//! service in between.

mod activation;
mod client;
mod clock;
mod device;
mod endpoint;
mod engine;
mod events;
mod format;
mod library;
mod loudness;
mod path;
mod property;
mod result;
mod session;
mod shell;
mod stream;
mod text;
mod transfer;

pub use library::sound_libraries;
