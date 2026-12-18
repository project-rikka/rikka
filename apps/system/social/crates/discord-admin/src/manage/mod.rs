mod bar;
mod dialogs;
mod moderation;
mod prompts;

use discord_hub::chat::Chat;
use discord_hub::desk::Body;
use rikka_app::prelude::*;

pub(crate) use bar::unsaved_bar;
pub(crate) use moderation::timeout_label;

pub(crate) fn rgb_of(color: Color) -> u32 {
    let [red, green, blue, _] = color.to_rgba8();
    (u32::from(red) << 16) | (u32::from(green) << 8) | u32::from(blue)
}

pub fn overlays(chat: &Chat, stage: Body) -> Vec<Element> {
    let manage = chat.manage();
    let mut layers = Vec::new();
    if let Some(dialog) = manage.dialog().filter(|_| manage.mfa().is_none()) {
        layers.extend(dialogs::view(chat, dialog, stage));
    }
    if let Some(prompt) = manage.prompt() {
        layers.extend(prompts::prompt(prompt, stage));
    }
    if let Some(ask) = manage.mfa() {
        layers.extend(prompts::mfa(manage, ask, stage));
    }
    if let Some(alert) = manage.alert() {
        layers.extend(prompts::alert(alert, stage));
    }
    layers
}
