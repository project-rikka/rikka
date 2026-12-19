use discord_hub::chat::Chat;
use discord_hub::settings::Section;
use rikka_app::prelude::*;

pub(crate) fn bind(frame: Container) -> Container {
    frame
        .on_command(Command::Preferences, |chat: &mut Chat| {
            chat.open_settings(Section::default());
        })
        .on_chord(Key::ArrowUp, Modifiers::ALT, |chat: &mut Chat| {
            chat.step_channel(-1);
        })
        .on_chord(Key::ArrowDown, Modifiers::ALT, |chat: &mut Chat| {
            chat.step_channel(1);
        })
        .on_chord(
            Key::Char('m'),
            Modifiers::CONTROL | Modifiers::SHIFT,
            Chat::toggle_mute,
        )
        .on_chord(
            Key::Char('d'),
            Modifiers::CONTROL | Modifiers::SHIFT,
            Chat::toggle_deafen,
        )
        .on_chord(Key::Escape, Modifiers::NONE, Chat::escape)
}
