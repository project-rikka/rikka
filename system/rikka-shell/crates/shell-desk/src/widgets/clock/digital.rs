use desk_layout::Size;
use rikka_ui::{Element, Styled, Text, TextStyled};
use rikka_widgets::{column, spacer};

use crate::widgets::card::padded;
use crate::widgets::clock::Reading;
use crate::widgets::kit::LINE;

const SMALL: Digits = Digits::new(46.0, 38.0, 16.0);
const MEDIUM: Digits = Digits::new(64.0, 56.0, 24.0);
const LARGE: Digits = Digits::new(104.0, 88.0, 34.0);
const HERO: Digits = Digits::new(176.0, 148.0, 52.0);
const HERO_DATE: f32 = 24.0;

#[derive(Clone, Copy)]
struct Digits {
    alone: f32,
    with_seconds: f32,
    seconds: f32,
}

impl Digits {
    const fn new(alone: f32, with_seconds: f32, seconds: f32) -> Digits {
        Digits {
            alone,
            with_seconds,
            seconds,
        }
    }

    fn drawn(self, reading: &Reading) -> Element {
        match reading.seconds {
            true => reading.time(self.with_seconds, self.seconds),
            false => reading.time(self.alone, 0.0),
        }
    }
}

#[must_use]
pub(crate) fn view(reading: &Reading, size: Size) -> Element {
    match size {
        Size::Small => face(reading, SMALL, Text::label),
        Size::Medium => face(reading, MEDIUM, Text::label),
        Size::Large => face(reading, LARGE, Text::subheading),
        Size::ExtraLarge => face(reading, HERO, |date| date.text_size(HERO_DATE)),
    }
}

fn face(reading: &Reading, digits: Digits, date: impl FnOnce(Text) -> Text) -> Element {
    padded(
        column! {
            reading.eyebrow();
            spacer().grow(1.0);
            digits.drawn(reading);
            reading.date(date);
        }
        .gap(LINE)
        .fill(),
    )
}
