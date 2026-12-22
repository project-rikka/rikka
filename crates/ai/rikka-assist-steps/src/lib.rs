//! Edit calls as lists of steps: one table of operations gives a tool its
//! schema, reads what a model sent and words every refusal.

mod fields;
pub mod kind;
mod near;
mod op;
mod steps;

pub use fields::{Fields, absolute, color, point, triple};
pub use near::unknown;
pub use op::{Field, Op};
pub use steps::{change_name, schema, steps};

pub type Parsed<T> = Result<T, String>;
