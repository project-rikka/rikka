use rikka_app::prelude::*;
use rikka_ui::IntoHandler;

pub(crate) fn icon_button<Marker>(
    symbol: MaterialSymbol,
    tooltip: impl Into<Label>,
    press: impl IntoHandler<(), (), Marker>,
) -> Element {
    button(icon(symbol).extent(Length::px(18.0)))
        .ghost()
        .icon_only()
        .on_press(press)
        .tooltip(tooltip.into())
        .any()
}
