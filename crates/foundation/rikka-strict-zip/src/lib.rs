//! A ZIP reader and writer that accept exactly one spelling of an archive.
//!
//! ZIP states every fact twice, so two readers can see different contents in one file. This
//! crate only reads archives whose entries lie back to back in directory order, whose headers
//! agree in every field, and which use no extra field, comment, encryption or ZIP64 record.

mod archive;
mod error;
mod name;
mod packed;
mod record;
mod salvage;
mod source;
mod writer;

pub use archive::{Archive, Limits};
pub use error::{Error, Result};
pub use packed::Packed;
pub use record::{Entry, Method};
pub use salvage::{Recovered, salvage};
pub use source::Source;
pub use writer::Writer;

/// The name of the first entry, which holds the archive's media type.
pub const MEDIA_TYPE_ENTRY: &str = "mimetype";
