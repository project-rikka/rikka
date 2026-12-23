use std::any::Any;
use std::fmt::Debug;
use std::process::Command;
use std::sync::Arc;

use rikka_agent::{Function, ToolKitSet};
use rikka_prompt::{Facts, Prompt};

use crate::error::Result;

pub trait Machine: Any + Debug + Send + Sync {
    fn tool(&self, prompt: &Prompt, facts: &Facts) -> Result<Function>;

    fn toolkit_sets(&self) -> Vec<ToolKitSet> {
        Vec::new()
    }

    fn isolated(&self) -> Arc<dyn Machine>;

    fn enter(&self) -> Box<dyn Entry>;
}

pub trait Entry: Send + Sync {
    fn apply(&self, command: &mut Command);

    fn unavailable(&self) -> Option<&str>;

    fn news(&self) -> Option<String>;
}
