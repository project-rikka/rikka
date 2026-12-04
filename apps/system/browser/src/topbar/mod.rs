mod address;
mod navigation;

pub(crate) use address::{Address, FIELD};

use rikka_app::prelude::*;

use crate::menus::main_items;
use crate::shell::Shell;
use crate::widgets::glyph_menu;

const ADDRESS: f32 = 760.0;

pub(crate) fn caption_bar(shell: &Shell) -> Option<CaptionBar> {
    let private = shell.private();
    Some(
        caption()
            .leading(component(|shell: &Shell| shell, navigation::view))
            .fill(
                container(
                    component(|shell: &Shell| shell, address::view)
                        .max_width(ADDRESS)
                        .fill_width(),
                )
                .center()
                .fill_width(),
            )
            .trailing(
                row_of([
                    component(|shell: &Shell| shell, crate::split::button).any(),
                    component(|shell: &Shell| shell, crate::downloads::button).any(),
                    glyph_menu(MaterialSymbol::MORE_VERT, 18.0, move || main_items(private))
                        .align_end()
                        .any(),
                ])
                .gap(Space::HAIR)
                .align_items(Align::Center),
            )
            .into(),
    )
}
