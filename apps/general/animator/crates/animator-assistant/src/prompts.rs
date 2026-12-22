use rikka_prompt::Facts;

use crate::parse::{EXPORT_FORMATS, MOST_FRAMES, MOST_KEYS, WIDEST};
use crate::{look, vocabulary};

pub(crate) const SYSTEM: &str = include_str!("../../../prompts/system.md");

pub(crate) fn facts(facts: &mut Facts) -> rikka_prompt::Result<()> {
    facts.set("world_ports", look::world_ports());
    facts.set("material_presets", look::presets());
    facts.set("joints", vocabulary::JointTable.to_string());
    facts.set("curves", vocabulary::curves());
    facts.set("parts", vocabulary::parts());
    facts.set("presets", vocabulary::presets());
    facts.set("feels", vocabulary::knobs());
    facts.set("physics_modes", vocabulary::physics_modes());
    facts.set("wind_settings", vocabulary::wind_ranges());
    facts.set("sound_settings", vocabulary::sound_ranges());
    facts.set("fade_shapes", vocabulary::fade_shapes());
    facts.set("export_formats", EXPORT_FORMATS.join(", "));
    facts.set("most_frames", MOST_FRAMES.to_string());
    facts.set("most_keys", MOST_KEYS.to_string());
    facts.set("widest", WIDEST.to_string());
    Ok(())
}
