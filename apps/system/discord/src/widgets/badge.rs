use rikka_app::prelude::*;

pub(crate) fn live_badge() -> Badge {
    badge(tr!("discord.voice.live")).tint(palette().danger)
}
