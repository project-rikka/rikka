//! The binary interface between Windows user mode and its kernel on x86-64, as
//! the public symbols of builds 26100 to 26300 describe it.
#![no_std]

pub mod architecture;
mod context;
pub mod csr;
pub mod entry;
mod flags;
mod guid;
pub mod layout;
pub mod memory;
mod object;
mod status;

pub use context::{Context, ExceptionRecord, FloatingState, context_flags};
pub use flags::flags_of;
pub use guid::Guid;
pub use object::{ClientId, Handle, IoStatusBlock, ObjectAttributes, UnicodeString};
pub use status::NtStatus;

/// A type that is only bytes: every bit pattern is a value and none is padding
/// whose contents matter, so user memory may be read into it.
///
/// # Safety
///
/// Implementors must be valid for every bit pattern.
pub unsafe trait Plain: Copy {}

macro_rules! plain {
    ($($type:ty),* $(,)?) => {
        $(unsafe impl Plain for $type {})*
    };
}

plain!(
    i8,
    f32,
    f64,
    u8,
    u16,
    u32,
    u64,
    usize,
    i32,
    i64,
    ClientId,
    Context,
    ExceptionRecord,
    Handle,
    IoStatusBlock,
    NtStatus,
    ObjectAttributes,
    UnicodeString,
    memory::BasicInformation,
    memory::ImageInformation,
);

unsafe impl<T: Plain, const N: usize> Plain for [T; N] {}
