//! What the performance counters of Windows count, and the answers that the
//! driver of them gives.

mod processors;
mod query;

pub use processors::{Meter, PROCESSORS, Reading, Times};
pub use query::{Counter, Instance, Item, Query, names};
