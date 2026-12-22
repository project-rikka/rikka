use std::sync::Arc;

use rikka_assist::{Kit, Result};
use rikka_tool::Function;

use crate::prompts::{SYSTEM, facts};
use crate::tool::{GUIDES, TOOLS};
use crate::tool_host::ToolHost;
use crate::tools;

pub static KIT: Kit = Kit::new("Paint")
    .about("Edits the open pictures: view and measure, adjust tone and color, apply effects, paint, draw shapes and text, place pictures, select, arrange layers, undo and save.")
    .instructions(SYSTEM)
    .tools(&TOOLS)
    .guides(&GUIDES)
    .facts(facts)
    .declarations(tools::declarations);

pub fn functions(host: &Arc<dyn ToolHost>) -> Result<Vec<Function>> {
    tools::declare(KIT.prepared()?, host)
}
