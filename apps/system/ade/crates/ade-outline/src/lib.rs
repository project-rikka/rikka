//! Lays an answer out as the pieces a conversation shows: what was said, the calls that stand on
//! their own, and the runs of calls that fold into one line.

mod outline;
mod run;

pub use outline::{Detail, Outline, Piece};
pub use run::{CallAt, Run};
