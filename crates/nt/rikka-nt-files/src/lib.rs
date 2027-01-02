//! How files of Windows are kept on Linux: what the setup of Windows writes and
//! the kernel reads, and how programs lock parts of them.

mod descriptors;
mod mapped;
mod marks;
mod person;
mod range_locks;
mod traits;

pub use descriptors::{Descriptors, DescriptorsBuilder};
pub use mapped::MappedFile;
pub use marks::{MARKS, Marks, REPARSE, SECURITY, STREAM, has_any, marked};
pub use person::person_name;
pub use range_locks::{Holder, RangeLock, RangeLocks};
pub use traits::copy_traits;

/// A name without its case, by which Windows compares it.
pub fn folded(name: &str) -> String {
    name.chars().flat_map(char::to_uppercase).collect()
}

/// `FILE_ATTRIBUTE_*`.
pub mod flag {
    pub const READ_ONLY: u32 = 0x1;
    pub const HIDDEN: u32 = 0x2;
    pub const SYSTEM: u32 = 0x4;
    pub const DIRECTORY: u32 = 0x10;
    pub const ARCHIVE: u32 = 0x20;
    /// Stands for none of the others.
    pub const NORMAL: u32 = 0x80;
    pub const SPARSE: u32 = 0x200;
    pub const REPARSE_POINT: u32 = 0x400;
    const TEMPORARY: u32 = 0x100;
    const OFFLINE: u32 = 0x1000;
    const NOT_INDEXED: u32 = 0x2000;
    const PINNED: u32 = 0x8_0000;
    const UNPINNED: u32 = 0x10_0000;
    /// Those programs set as they like.
    pub const SETTABLE: u32 = READ_ONLY
        | HIDDEN
        | SYSTEM
        | ARCHIVE
        | TEMPORARY
        | OFFLINE
        | NOT_INDEXED
        | PINNED
        | UNPINNED;
}
