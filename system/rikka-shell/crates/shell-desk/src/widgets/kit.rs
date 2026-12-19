use rikka_types::Color;
use rikka_ui::{
    Align, Counting, Element, Justify, Label, Length, MaterialSymbol, Space, Styled, Text,
    TextStyled, View, motion, palette, text,
};
use rikka_widgets::{ControlSize, Slider, column, grid_of, icon, row, rule, spacer};
use shell_feeds::marks::span;

pub(crate) const LINE: f32 = 2.0;
pub(crate) const CONTENT: &str = "content";
pub(crate) const BAR: f32 = 6.0;

const TITLE_GAP: f32 = 4.0;
const GAUGE_GLYPH: f32 = 16.0;
const GAUGE_GAP: f32 = 6.0;
const ACROSS: usize = 2;
const EYEBROW_TRACKING: f32 = 0.02;
const DISPLAY_TRACKING: f32 = -0.03;

pub(super) struct Eyebrow {
    title: Label,
    tint: Option<Color>,
    trailing: Option<Element>,
    centered: bool,
}

#[must_use]
pub(crate) fn eyebrow(title: impl Into<Label>) -> Eyebrow {
    Eyebrow {
        title: title.into(),
        tint: None,
        trailing: None,
        centered: false,
    }
}

impl Eyebrow {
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

    #[must_use]
    pub(crate) fn centered(mut self) -> Eyebrow {
        self.centered = true;
        self
    }
}

impl View for Eyebrow {
    fn build(self) -> Element {
        let tint = self.tint.unwrap_or_else(|| palette().text_muted);
        let title_key = self.title.as_str().to_owned();
        let push = (!self.centered).then(|| spacer().grow(1.0).min_width(Space::SNUG.px()));
        let line = row! {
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
                push;
                trailing;
            }
        }
        .gap(TITLE_GAP)
        .align_items(Align::Center)
        .fill_width();
        match self.centered {
            true => line.justify(Justify::Center).build(),
            false => line.build(),
        }
    }
}

pub(crate) struct Gauge {
    symbol: MaterialSymbol,
    reading: Label,
    counting: Option<f32>,
    level: f32,
    tint: Option<Color>,
    aside: Option<Label>,
}

#[must_use]
pub(crate) fn gauge(symbol: MaterialSymbol, reading: impl Into<Label>, level: f32) -> Gauge {
    Gauge {
        symbol,
        reading: reading.into(),
        counting: None,
        level,
        tint: None,
        aside: None,
    }
}

impl Gauge {
    #[must_use]
    pub(crate) fn counting(mut self, value: f32) -> Gauge {
        self.counting = Some(value);
        self
    }

    #[must_use]
    pub(crate) fn tint(mut self, tint: Color) -> Gauge {
        self.tint = Some(tint);
        self
    }

    #[must_use]
    pub(crate) fn aside(mut self, aside: impl Into<Label>) -> Gauge {
        self.aside = Some(aside.into());
        self
    }
}

impl View for Gauge {
    fn build(self) -> Element {
        let tint = self.tint.unwrap_or_else(|| palette().accent);
        let reading = figures(self.reading).label().medium().no_wrap();
        let reading = match self.counting {
            Some(value) => reading.odometer(Counting::Value(f64::from(value))).build(),
            None => reading.build(),
        };
        column! {
            row! {
                icon(self.symbol).extent(Length::px(GAUGE_GLYPH)).filled().color(tint);
                reading;
                if let Some(aside) = self.aside {
                    spacer().grow(1.0).min_width(Space::TIGHT.px());
                    figures(aside)
                        .caption()
                        .muted()
                        .no_wrap()
                        .shrink(1.0)
                        .min_width(0.0);
                }
            }
            .gap(GAUGE_GAP)
            .align_items(Align::Center)
            .fill_width();
            span(0.0, self.level, tint).height(Length::px(BAR)).fill_width();
        }
        .gap(Space::TIGHT)
        .fill_width()
        .build()
    }
}

#[must_use]
pub(crate) fn section(title: impl Into<Label>) -> Element {
    row! {
        hairline();
        text(title)
            .caption()
            .semibold()
            .tracking(EYEBROW_TRACKING)
            .muted()
            .no_wrap();
        hairline();
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .build()
}

#[must_use]
pub(crate) fn paired(cells: impl IntoIterator<Item = Element>) -> Element {
    grid_of(ACROSS, cells)
        .gap(Space::NORMAL)
        .fill_width()
        .build()
}

fn hairline() -> Element {
    rule().width(Length::px(0.0)).grow(1.0).build()
}

#[must_use]
pub fn dial(
    label: impl Into<Label>,
    reading: impl Into<Label>,
    value: f32,
    slider: Slider,
) -> Element {
    column! {
        row! {
            text(label).muted().no_wrap();
            spacer().grow(1.0).min_width(Space::SNUG.px());
            figures(reading)
                .caption()
                .muted()
                .no_wrap()
                .odometer(Counting::Value(f64::from(value)));
        }
        .align_items(Align::Center)
        .fill_width();
        slider.control_size(ControlSize::Small).fill_width();
    }
    .gap(Space::HAIR)
    .fill_width()
    .build()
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
