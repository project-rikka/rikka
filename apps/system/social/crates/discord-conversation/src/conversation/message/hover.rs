use std::rc::Rc;

use discord_core::MessageId;
use discord_hub::chat::Chat;
use discord_hub::conversation::overlay::{Overlay, PickerTarget, Tab};
use discord_parts::widgets::tap;
use rikka_app::prelude::*;
use rikka_ui::{Element, Handler};

const BUTTON: f32 = 32.0;

#[derive(Clone, Copy)]
pub(crate) struct Allowed {
    pub react: bool,
    pub reply: bool,
    pub edit: bool,
}

#[derive(Clone)]
pub(crate) struct Translating {
    pub label: Label,
    pub(crate) active: bool,
    pub toggle: Rc<dyn Fn()>,
}

pub(crate) fn bar(
    message: &MessageId,
    allowed: Allowed,
    translating: Option<Translating>,
) -> Element {
    let mut buttons = Vec::new();
    if allowed.react {
        let id = *message;
        buttons.push(button_of(
            MaterialSymbol::ADD_REACTION,
            palette().text_muted,
            Handler::new(move |overlay: &mut Overlay, _: Modifiers| {
                overlay.open_picker(PickerTarget::React(id), Tab::Emoji)
            }),
        ));
    }
    if allowed.reply {
        let id = *message;
        buttons.push(button_of(
            MaterialSymbol::REPLY,
            palette().text_muted,
            Handler::new(move |chat: &mut Chat, _: Modifiers| chat.reply_to(&id)),
        ));
    }
    if allowed.edit {
        let id = *message;
        buttons.push(button_of(
            MaterialSymbol::EDIT,
            palette().text_muted,
            Handler::new(move |chat: &mut Chat, _: Modifiers| chat.start_edit(&id)),
        ));
    }
    if let Some(Translating {
        label,
        active,
        toggle,
    }) = translating
    {
        let tint = match active {
            true => palette().accent,
            false => palette().text_muted,
        };
        buttons.push(
            button_of(
                MaterialSymbol::TRANSLATE,
                tint,
                Handler::new(move |_: Modifiers| toggle()),
            )
            .tooltip(label)
            .any(),
        );
    }
    let id = *message;
    buttons.push(button_of(
        MaterialSymbol::MORE_HORIZ,
        palette().text_muted,
        Handler::new(move |overlay: &mut Overlay, modifiers: Modifiers| {
            overlay.open_menu_below(id, modifiers.shift)
        }),
    ));
    container(row_of(buttons).gap(Space::HAIR))
        .padding(Inset::all(Space::HAIR))
        .background(palette().surface)
        .border(1.0, palette().outline)
        .radius(Corner::Item)
        .any()
}

fn button_of(symbol: MaterialSymbol, tint: Color, press: Handler<(Modifiers,)>) -> Element {
    tap(
        container(icon(symbol).extent(Length::px(20.0)).color(tint))
            .center()
            .size(Length::px(BUTTON), Length::px(BUTTON)),
        press,
    )
}
