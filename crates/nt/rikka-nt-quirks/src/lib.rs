//! The table of quirks: what Windows does differently for programs made for an
//! older version of it. The compatibility database lists them, and every process
//! looks them up in a table that the kernel lays out from it.

mod database;
mod table;

pub use database::{Quirk, quirks};
pub use table::table;
