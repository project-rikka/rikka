mod confirm;
mod menu;
mod pins;
mod threads;
mod topic;

use discord_hub::chat::Chat;
use discord_hub::conversation::overlay::Shown;
use rikka_app::prelude::*;
use rikka_ui::Element;

use crate::conversation::emoji;

pub fn view(chat: &Chat) -> Element {
    let overlay = chat.conversation().overlay();
    let shown = match overlay.shown() {
        Some(shown) => shown.clone(),
        None => return spacer().size(Length::px(0.0), Length::px(0.0)).any(),
    };
    let layer = match &shown {
        Shown::Menu {
            message,
            anchor,
            shift,
            picture,
        } => menu::view(chat, message, anchor, *shift, picture.as_ref()),
        Shown::Picker {
            picker_target,
            tab,
            anchor,
        } => Some(emoji::picker(chat, picker_target, *tab, anchor)),
        Shown::Pins => Some(pins::view(chat)),
        Shown::Threads => Some(threads::view(chat)),
        Shown::Topic => topic::view(chat),
        Shown::NewThread { from } => Some(threads::naming(chat, from.as_ref())),
        Shown::Viewer(_) => None,
        Shown::Delete(message) => confirm::view(chat, message),
    };
    match layer {
        Some(layer) => column_of([layer])
            .size(Length::px(0.0), Length::px(0.0))
            .any(),
        None => spacer().size(Length::px(0.0), Length::px(0.0)).any(),
    }
}
