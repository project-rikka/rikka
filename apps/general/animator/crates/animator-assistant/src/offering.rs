use std::sync::Arc;

use rikka_assist::{Kit, Offering, Result};
use rikka_tool::Function;

use crate::prompts::{SYSTEM, facts};
use crate::tool::TOOLS;
use crate::tool_host::ToolHost;
use crate::tools;

pub static KIT: Kit = Kit::new("Animator")
    .about("Physics-driven character animation of PMX, VRM, FBX and glTF figures: the open scene's figures, poses and motion keys, cloth and hair, wind, camera, look, sound tracks, timeline and renders.")
    .instructions(SYSTEM)
    .tools(&TOOLS)
    .facts(facts)
    .declarations(tools::declarations);

pub fn offering(title: impl Into<String>) -> Result<Offering> {
    KIT.offering(title)
}

pub fn functions(tool_host: &Arc<dyn ToolHost>) -> Result<Vec<Function>> {
    tools::declare(KIT.prepared()?, tool_host)
}
