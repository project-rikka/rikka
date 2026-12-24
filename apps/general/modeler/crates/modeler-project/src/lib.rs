//! A model being worked on: the document, the pictures it is made after, and everything it was
//! before.
//!
//! A [`Project`] writes each version down as it is made, so that undo reaches back past the end
//! of the program. Versions form a tree, so nothing is lost by undoing and going on another way,
//! and they share whatever they have in common.

mod error;
mod journal;
mod project;
mod reference;
mod store;

pub use error::{Error, Result};
pub use journal::{Author, VersionId};
pub use project::{Entry, Project};
pub use reference::{Anchor, Reference, content_of};
