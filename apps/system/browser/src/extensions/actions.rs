use rikka_app::prelude::*;

use crate::extensions::service::ShownAction;
use crate::shell::Shell;
use crate::widgets::favicon;
use browser_model::TabId;

const SIDE: f32 = 28.0;
const RESTING: f32 = 0.5;

fn button_of(tab: TabId, action: &ShownAction) -> Element {
    let extension = action.extension.clone();
    let glyph = favicon(action.icon.as_ref(), MaterialSymbol::EXTENSION, SIDE);
    let glyph = match action.enabled {
        true => glyph,
        false => glyph.opacity(RESTING),
    };
    container(glyph)
        .center()
        .radius(Corner::Control)
        .size(Length::px(SIDE), Length::px(SIDE))
        .focusless()
        .on_press(move |shell: &mut Shell| {
            if let Some(view) = shell.view_of(tab) {
                view.click_extension(extension.clone());
            }
        })
        .tooltip(action.title.clone())
        .build()
        .keyed(("rikka-browser-extension-action", action.extension.clone()))
        .transition(pop())
}

pub(crate) fn actions(shell: &Shell, tab: TabId) -> Option<Element> {
    let actions = shell.browser().extensions().actions(tab);
    if actions.is_empty() {
        return None;
    }
    Some(
        row_of(actions.iter().map(|action| button_of(tab, action)))
            .gap(Space::HAIR)
            .align_items(Align::Center)
            .padding(Inset::edges(0.0, 0.0, 0.0, Space::TIGHT))
            .shrink(0.0)
            .any(),
    )
}
