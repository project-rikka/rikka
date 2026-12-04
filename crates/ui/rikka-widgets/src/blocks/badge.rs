use rikka_types::Color;
use rikka_ui::text::{Label, TextStyled, text};
use rikka_ui::{
    Align, Corner, Element, IconSource, Inset, Length, Space, Style, Styled, View, palette,
};

use crate::blocks::container::container;
use crate::blocks::flex::row_of;
use crate::media::icon::icon;

pub(crate) const TONE: f32 = 0.14;
pub(crate) const PADDING_X: f32 = 6.0;
pub(crate) const PADDING_Y: f32 = 1.0;
const GLYPH: f32 = 12.0;
const COUNT_HEIGHT: f32 = 16.0;
const COUNT_TEXT: f32 = 11.0;
const MOST: u32 = 99;

#[must_use]
pub struct Badge {
    label: Label,
    symbol: Option<IconSource>,
    tint: Option<Color>,
    style: Style,
}

pub fn badge(label: impl Into<Label>) -> Badge {
    Badge {
        label: label.into(),
        symbol: None,
        tint: None,
        style: Style::default(),
    }
}

impl Badge {
    pub fn symbol(mut self, symbol: impl Into<IconSource>) -> Self {
        self.symbol = Some(symbol.into());
        self
    }

    pub fn tint(mut self, tint: Color) -> Self {
        self.tint = Some(tint);
        self
    }
}

impl View for Badge {
    fn build(self) -> Element {
        let tint = self.tint.unwrap_or_else(|| palette().text_muted);
        let mut pieces = Vec::with_capacity(2);
        if let Some(symbol) = self.symbol {
            pieces.push(icon(symbol).extent(Length::px(GLYPH)).color(tint).build());
        }
        pieces.push(
            text(self.label.clone())
                .caption()
                .semibold()
                .color(tint)
                .no_wrap()
                .build(),
        );
        container(row_of(pieces).gap(Space::TIGHT).align_items(Align::Center))
            .padding(Inset::xy(PADDING_X, PADDING_Y))
            .background(tint.with_alpha(TONE))
            .radius(Corner::Item)
            .styled(self.style)
            .build()
    }
}

impl std::fmt::Debug for Badge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Badge")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl Styled for Badge {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

#[must_use]
pub struct CountBadge {
    count: u32,
    tint: Option<Color>,
    style: Style,
}

pub fn count_badge(count: u32) -> CountBadge {
    CountBadge {
        count,
        tint: None,
        style: Style::default(),
    }
}

impl CountBadge {
    pub fn tint(mut self, tint: Color) -> Self {
        self.tint = Some(tint);
        self
    }
}

impl View for CountBadge {
    fn build(self) -> Element {
        let palette = palette();
        let (fill, ink) = match self.tint {
            Some(tint) => (tint, palette.on_accent),
            None => (palette.danger, palette.on_danger),
        };
        let shown = match self.count {
            0..=MOST => self.count.to_string(),
            _ => format!("{MOST}+"),
        };
        container(
            text(shown)
                .text_size(Length::px(COUNT_TEXT))
                .bold()
                .no_wrap()
                .color(ink),
        )
        .center()
        .padding(Inset::xy(Space::TIGHT, Space::NONE))
        .background(fill)
        .radius(COUNT_HEIGHT / 2.0)
        .min_width(COUNT_HEIGHT)
        .height(COUNT_HEIGHT)
        .styled(self.style)
        .build()
    }
}

impl std::fmt::Debug for CountBadge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CountBadge")
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

impl Styled for CountBadge {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}
