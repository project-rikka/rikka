mod analyzer;
mod dynamics;
mod scope;

pub use analyzer::{Analyzer, Bands, Channels};
pub use dynamics::{Dynamics, Sensitivity, Tuning};
pub use scope::{Scope, Signal, Sweep};

pub type Frame = [f32; 2];
