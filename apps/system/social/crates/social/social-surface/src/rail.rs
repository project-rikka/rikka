use rikka_symbols::MaterialSymbol;
use rikka_types::Color;
use rikka_ui::text::{Label, text};
use rikka_ui::{Align, Element, Inset, Length, Space, Styled, TextStyled, View, font, palette};
use rikka_widgets::{badged, container, count_badge, icon, row};

/// How a service's rail draws its destinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Slim rows whose selected destination is drawn filled in the service's accent.
    Accented,
    /// Roomy rows whose selection shows only in the label weight.
    Plain,
}

impl Look {
    #[must_use]
    pub const fn width(self, wide: bool) -> f32 {
        match (self, wide) {
            (Look::Accented, true) => 232.0,
            (Look::Accented, false) => 76.0,
            (Look::Plain, true) => 260.0,
            (Look::Plain, false) => 88.0,
        }
    }

    #[must_use]
    pub const fn height(self) -> f32 {
        match self {
            Look::Accented => 48.0,
            Look::Plain => 52.0,
        }
    }

    const fn glyph(self) -> f32 {
        match self {
            Look::Accented => 24.0,
            Look::Plain => 26.0,
        }
    }

    const fn gap(self) -> Space {
        match self {
            Look::Accented => Space::NORMAL,
            Look::Plain => Space::LOOSE,
        }
    }
}

/// One destination row of a service's rail: icon, optional label, unread badge and tooltip.
#[derive(Debug)]
pub struct Row {
    look: Look,
    accent: Color,
    symbol: MaterialSymbol,
    label: Label,
    count: u32,
    wide: bool,
    selected: bool,
}

impl Row {
    #[must_use]
    pub fn new(look: Look, accent: Color, symbol: MaterialSymbol, label: Label) -> Self {
        Self {
            look,
            accent,
            symbol,
            label,
            count: 0,
            wide: false,
            selected: false,
        }
    }

    #[must_use]
    pub fn count(mut self, count: u32) -> Self {
        self.count = count;
        self
    }

    #[must_use]
    pub fn wide(mut self, wide: bool) -> Self {
        self.wide = wide;
        self
    }

    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    #[must_use]
    pub fn build(self) -> Element {
        let glyph = icon(self.symbol).extent(Length::px(self.look.glyph()));
        let glyph = match (self.look, self.selected) {
            (Look::Accented, true) => glyph.filled().color(self.accent),
            _ => glyph.color(palette().text),
        };
        let marked = match self.count {
            0 => glyph.any(),
            count => badged(glyph, count_badge(count).tint(self.accent)),
        };
        let height = self.look.height();
        let weight = if self.selected {
            font::BOLD
        } else {
            font::REGULAR
        };
        let title = match self.look {
            Look::Accented => text(self.label.clone()).label(),
            Look::Plain => text(self.label.clone()).heading(),
        }
        .weight(weight)
        .no_wrap();
        let body = match self.wide {
            true => row! {
                marked;
                title;
            }
            .gap(self.look.gap())
            .align_items(Align::Center)
            .padding(Inset::xy(Space::NORMAL, Space::NONE))
            .height(height)
            .fill_width()
            .any(),
            false => container(marked).center().height(height).fill_width().any(),
        };
        body.tooltip(self.label).any()
    }
}
