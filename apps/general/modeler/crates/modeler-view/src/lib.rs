//! Pictures of a model: shaded as it will look, or colored to show how it is built.
//!
//! A [`Subject`] says what is looked at. [`Staged`] holds it ready for the GPU, and a [`Stage`]
//! draws it into any frame, in a window or through a [`Studio`] into pixels. [`Shot`] maps
//! places of the model to pixels and back, for grids and for comparing with a reference.

mod aids;
mod board;
mod checker;
mod compare;
mod layout;
mod shot;
mod stage;
mod staged;
mod studio;
mod subject;
mod workpiece;

const PARALLEL: rikka_parallel::Parallel = rikka_parallel::Parallel::new();

pub use aids::{hang, rule};
pub use board::{Backdrop, Board, Piece};
pub use compare::{Comparison, Span, compare, silhouette};
pub use layout::layout;
pub use shot::Shot;
pub use stage::Stage;
pub use staged::Staged;
pub use studio::{Picture, Studio};
pub use subject::{Mode, Subject};
pub use workpiece::{Bench, Shade, Workpiece};

/// A refusal in words.
pub type Told<T> = Result<T, String>;

pub(crate) fn words(error: impl std::fmt::Display) -> String {
    error.to_string()
}
