//! Turns stiff, noisy or sliding humanoid motion into motion a person could have performed.
//!
//! Every stage works on one pose per frame and is grounded in human movement: minimum-jerk timing,
//! joint ranges and speeds, scapulohumeral rhythm, zero-moment-point balance and feet that bear
//! the body on the ground.

mod balance;
mod breath;
mod contact;
mod coordinate;
mod drag;
mod flow;
mod footing;
mod grasp;
mod ground;
mod joints;
mod measure;
mod pace;
mod recipe;
mod refine;
mod score;
mod series;
mod stagger;
mod steady;
mod strokes;
mod style;

const PARALLEL: rikka_parallel::Parallel = rikka_parallel::Parallel::new();
const FRAMES_PER_WORKER: usize = 32;
const FRAMES_PER_SECOND: f32 = rikka_mmd::FRAMES_PER_SECOND;
const HUMAN_HIPS: f32 = 0.92;
const GRAVITY: f32 = 9.81 / HUMAN_HIPS;

pub use animator_fit::Proceed;
pub use measure::{Comparison, Measures};
pub use recipe::{Dial, Preset, Recipe};
pub use refine::{Performance, Refined, Request, refine};
