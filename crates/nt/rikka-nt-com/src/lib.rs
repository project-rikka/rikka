//! Objects of the kernel that Windows programs use through COM interfaces, and
//! the other way round.
//!
//! A program sees a pointer to a pointer to a table of functions. Each of these
//! enters the kernel, which finds its own object by the address it is given.

mod class;
mod held;
mod object;
mod result;
mod scratch;
mod text;

pub use class::{Factory, class_object};
pub use held::Held;
pub use object::{Class, Interface, Made, hand_out, make, query, sibling, this};
pub use result::{HResult, Outcome, status_of};
pub use rikka_nt_abi::Guid;
pub use rikka_nt_kernel::subsystem::Foreign;
pub use scratch::Scratch;
pub use text::{encoded, task_memory, text_at};
