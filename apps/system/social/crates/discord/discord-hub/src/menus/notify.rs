use discord_core::NotifyLevel;
use rikka_app::prelude::*;

pub fn level_label(level: NotifyLevel) -> Label {
    match level {
        NotifyLevel::All => tr!("discord.menu.level-all"),
        NotifyLevel::Mentions => tr!("discord.menu.level-mentions"),
        NotifyLevel::Nothing => tr!("discord.menu.level-nothing"),
    }
}
