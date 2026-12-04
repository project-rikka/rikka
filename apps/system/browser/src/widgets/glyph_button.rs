use rikka_app::prelude::*;

pub(crate) fn glyph_button(symbol: MaterialSymbol, side: f32) -> Button {
    button(icon(symbol).extent(Length::px(side)))
        .ghost()
        .icon_only()
        .small()
        .focusless()
}

pub(crate) fn glyph_menu(
    symbol: MaterialSymbol,
    side: f32,
    items: impl Fn() -> Vec<MenuItem> + 'static,
) -> MenuButton {
    menu_button(icon(symbol).extent(Length::px(side)), items)
        .ghost()
        .icon_only()
        .small()
        .focusless()
}
