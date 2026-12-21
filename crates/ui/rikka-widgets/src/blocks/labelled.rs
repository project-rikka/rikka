use rikka_ui::text::{Label, TextStyled, text};
use rikka_ui::{Align, Element, IconSource, Length, Space, View, palette};

use crate::blocks::flex::{Flex, row_of};
use crate::media::icon::icon;

const LABEL_GLYPH: f32 = 18.0;
const STAT_GLYPH: f32 = 15.0;

pub fn labelled(symbol: impl Into<IconSource>, label: impl Into<Label>) -> Flex {
    row_of([
        icon(symbol).extent(Length::px(LABEL_GLYPH)).build(),
        text(label).no_wrap().build(),
    ])
    .gap(Space::SNUG)
    .align_items(Align::Center)
}

pub fn stat(symbol: impl Into<IconSource>, value: impl Into<Label>) -> Flex {
    row_of([
        icon(symbol)
            .extent(Length::px(STAT_GLYPH))
            .color(palette().text_muted)
            .build(),
        text(value).caption().muted().no_wrap().build(),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
}

pub fn heading(title: impl Into<Label>) -> Element {
    text(title).heading().bold().build()
}
