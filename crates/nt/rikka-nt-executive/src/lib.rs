//! What the kernel in ring 0 decides without touching the processor, so that it
//! can be tested outside of it.
#![no_std]

pub mod dump;
mod format;
mod letters;
mod page_map;
mod pool;
mod security_text;
pub mod unwind;

pub use format::{Letter, Unit, format};
pub use letters::{Capitals, CodePage, Few, Narrower, Widener};
pub use page_map::PageMap;
pub use pool::{BLOCK_ALIGNMENT, PageSource, Pool, Tag};
pub use security_text::{Mistake, write_descriptor, write_sid};
