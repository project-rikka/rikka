mod catalog;
mod error;

pub use ade_tools::Naming;
pub use catalog::{AGENT, Prompts, SKILL, SLEPT, naming};
pub use error::{Error, Result};
pub use rikka_prompt::{Facts, Prompt};
