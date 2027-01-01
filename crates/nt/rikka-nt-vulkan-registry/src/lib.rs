//! What the registry of Vulkan says about its commands and structures, and how
//! a program that has other handles than the driver calls it with that, be it of
//! 32 or 64 bits.
//!
//! Structures of both widths have the same members, but addresses, sizes and
//! the handles calls are dispatched by are as wide as the program is. The
//! tables name what each member is; where it lies follows from that. They are
//! written from the registry when the crate is built.

mod arena;
mod convert;
mod kind;
mod layout;
mod tables;

pub use convert::{Handles, Objects};
pub use kind::Command;
pub use layout::{Layout, Width, layouts, length_of};
pub use tables::{COMMANDS, EXTENSIONS};

/// The command of a name.
#[must_use]
pub fn command(name: &str) -> Option<&'static Command> {
    let at = COMMANDS.binary_search_by(|command| command.name.cmp(name));
    at.ok().map(|at| &COMMANDS[at])
}
