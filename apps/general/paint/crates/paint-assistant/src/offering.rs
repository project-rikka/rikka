use std::sync::Arc;

use rikka_assist::{Kit, Offering, Result};
use rikka_tool::Function;

use crate::prompts::{SYSTEM, facts};
use crate::tool::TOOLS;
use crate::tool_host::ToolHost;
use crate::tools;

pub static KIT: Kit = Kit::new("Paint")
    .about("Edits the open pictures: view and measure, adjust tone and colour, apply effects, paint, draw paths and text, select, arrange layers, transform, undo and save.")
    .instructions(SYSTEM)
    .tools(&TOOLS)
    .facts(facts)
    .declarations(tools::declarations);

pub fn offering(title: impl Into<String>) -> Result<Offering> {
    KIT.offering(title)
}

pub fn functions(host: &Arc<dyn ToolHost>) -> Result<Vec<Function>> {
    tools::declare(KIT.prepared()?, host)
}
