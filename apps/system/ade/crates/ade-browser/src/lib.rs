mod act;
mod browser;
mod elements;
mod engine;
mod keys;
mod kit;
mod look;
mod order;
mod script;
mod tab;

pub use browser::{Browser, ShownDialog, ShownTab, Steering};
pub use engine::Engine;
pub use kit::{KIT, order};
pub use order::{After, Look, MouseButton, Order, Step, Target};

pub(crate) type Told<T> = Result<T, String>;
