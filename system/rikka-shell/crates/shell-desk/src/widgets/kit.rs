use rikka_types::Color;
use rikka_ui::{
    Align, Counting, Element, Label, Length, MaterialSymbol, Space, Styled, Text, TextStyled, View,
    motion, palette, text,
};
use rikka_widgets::{icon, row, spacer};

pub(crate) const LINE: f32 = 2.0;
pub(crate) const CONTENT: &str = "content";

const GLYPH: f32 = 13.0;
const GLYPH_GAP: f32 = 4.0;
const EYEBROW_TRACKING: f32 = 0.02;
const DISPLAY_TRACKING: f32 = -0.03;

pub(super) struct Eyebrow {
    symbol: Option<MaterialSymbol>,
    title: Label,
    tint: Option<Color>,
    trailing: Option<Element>,
}

#[must_use]
pub(crate) fn eyebrow(title: impl Into<Label>) -> Eyebrow {
    Eyebrow {
        symbol: None,
        title: title.into(),
        tint: None,
        trailing: None,
    }
}

impl Eyebrow {
    #[must_use]
    pub(crate) fn symbol(mut self, symbol: MaterialSymbol) -> Eyebrow {
        self.symbol = Some(symbol);
        self
    }

    #[must_use]
    pub(crate) fn accent(self) -> Eyebrow {
        self.tint(palette().accent)
    }

    #[must_use]
    pub(crate) fn tint(mut self, tint: Color) -> Eyebrow {
        self.tint = Some(tint);
        self
    }

    #[must_use]
    pub(crate) fn trailing(self, trailing: impl Into<Label>) -> Eyebrow {
        self.beside(figures(trailing).caption().muted().no_wrap().shrink(1.0))
    }

    #[must_use]
    pub(crate) fn beside(mut self, trailing: impl View) -> Eyebrow {
        self.trailing = Some(trailing.build());
        self
    }
}

impl View for Eyebrow {
    fn build(self) -> Element {
        let tint = self.tint.unwrap_or_else(|| palette().text_muted);
        let title_key = self.title.as_str().to_owned();
        row! {
            if let Some(symbol) = self.symbol {
                icon(symbol).extent(Length::px(GLYPH)).filled().color(tint);
            }
            motion::swap(
                title_key,
                text(self.title)
                    .caption()
                    .semibold()
                    .tracking(EYEBROW_TRACKING)
                    .color(tint)
                    .no_wrap(),
            )
            .shrink(1.0);
            if let Some(trailing) = self.trailing {
                spacer().grow(1.0).min_width(Space::SNUG.px());
                trailing;
            }
        }
        .gap(GLYPH_GAP)
        .align_items(Align::Center)
        .fill_width()
        .build()
    }
}

#[must_use]
pub(super) fn figures(content: impl Into<Label>) -> Text {
    text(content).tabular()
}

#[must_use]
pub(crate) fn display(content: impl Into<Label>, size: f32) -> Text {
    text(content)
        .text_size(size)
        .light()
        .tracking(DISPLAY_TRACKING)
        .line_height(size)
        .no_wrap()
}

#[must_use]
pub(crate) fn rolled(label: impl Into<Label>, style: impl FnOnce(Text) -> Text) -> Element {
    let label = label.into();
    motion::roll(label.as_str().to_owned(), style(text(label)))
}

#[must_use]
pub(crate) fn counted(content: &str, value: f32, size: f32) -> Element {
    display(content, size)
        .odometer(Counting::Value(f64::from(value)))
        .build()
}
