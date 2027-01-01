//! The sound of Windows programs: the libraries `MMDevAPI.dll` and
//! `AudioSes.dll`, whose objects play and record through PipeWire without a
//! service in between.

/// Every object of sound is passed between apartments as it is, as those of
/// Windows are.
macro_rules! sound_class {
    ($class:ty: $($interface:ident),+) => {
        impl rikka_nt_com::Class for $class {
            const INTERFACES: &'static [&'static rikka_nt_com::Interface] = &[$(&$interface),+];

            fn marshaler_factory() -> Option<u64> {
                crate::library::marshaler_factory()
            }
        }
    };
}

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
mod stream;
mod text;
mod transfer;

pub use library::sound_libraries;
