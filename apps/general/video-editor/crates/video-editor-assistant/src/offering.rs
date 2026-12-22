use std::sync::Arc;

use rikka_assist::{Kit, Result};
use rikka_tool::Function;

use crate::prompts::{SYSTEM, facts};
use crate::tool::{GUIDES, TOOLS};
use crate::tool_host::ToolHost;
use crate::tools;

pub static KIT: Kit = Kit::new("VideoEditor")
    .about("Edits the open video project: read the timeline, analyse footage (shots, loudness, silence, beats), view frames, cut, trim, lay out clips, add titles, captions, effects, keyframes, transitions and sound levels, undo, save and export.")
    .instructions(SYSTEM)
    .tools(&TOOLS)
    .guides(&GUIDES)
    .facts(facts)
    .declarations(tools::declarations);

pub fn functions(host: &Arc<dyn ToolHost>) -> Result<Vec<Function>> {
    tools::declare(KIT.prepared()?, host)
}
