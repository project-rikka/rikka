mod analog;
mod dial;
mod digital;
mod zone;

use desk_layout::{Clock, Face, Size};
use jiff::{Timestamp, Zoned};
use rikka_ui::{Align, Counting, Element, Inset, Label, Styled, Text, TextStyled, View, palette};
use rikka_widgets::row;
use shell_feeds::{NameLength, dates, weekday};
use shell_kit::{Period, WallClock};
use zone::Resolved;
pub(crate) use zone::{Offset, city, offset};

use crate::widgets::kit::{Eyebrow, display, eyebrow, rolled};
use crate::widgets::sources::Sources;

const DESCENT: f32 = 0.2;

pub(crate) struct Reading {
    wall: WallClock,
    resolved: Resolved,
    at: Timestamp,
    zoned: Zoned,
    seconds: bool,
}

#[must_use]
pub(crate) fn view(clock: &Clock, size: Size, sources: &Sources) -> Element {
    let resolved = Resolved::resolve(clock.zone.as_deref());
    if matches!(resolved, Resolved::Pending) {
        return Element::empty();
    }
    let ticking = match clock.seconds && clock.face == Face::Digital {
        true => Period::Second,
        false => Period::Minute,
    };
    let wall = sources.feeds.wall.clone();
    let at = wall.now(ticking);
    let reading = Reading {
        wall,
        zoned: at.to_zoned(resolved.time_zone()),
        resolved,
        at,
        seconds: clock.seconds,
    };
    match clock.face {
        Face::Digital => digital::view(&reading, size),
        Face::Analog => analog::view(&reading, size),
    }
}

impl Reading {
    fn headline(&self) -> Label {
        match self.resolved.city() {
            Some(city) => Label::from(city),
            None => weekday(self.zoned.weekday(), NameLength::Long),
        }
    }

    fn eyebrow(&self) -> Eyebrow {
        eyebrow(self.headline()).accent()
    }

    fn footnote(&self) -> Label {
        match self.resolved.relative(self.at) {
            Some(relative) => relative,
            None => dates::day_month(self.zoned.date()),
        }
    }

    fn time(&self, size: f32, seconds: f32) -> Element {
        let hours = dates::time(self.zoned.hour(), self.zoned.minute());
        let shown = (self.seconds && seconds > 0.0).then(|| format!(":{:02}", self.zoned.second()));
        row! {
            display(hours, size).odometer(Counting::Up);
            if let Some(shown) = shown {
                display(shown, seconds)
                    .color(palette().text_muted)
                    .odometer(Counting::Up)
                    .margin(Inset::exact(0.0, 0.0, (size - seconds) * DESCENT, 0.0));
            }
        }
        .align_items(Align::End)
        .build()
    }

    fn date(&self, style: impl FnOnce(Text) -> Text) -> Element {
        rolled(self.footnote(), |date| style(date.muted().no_wrap()))
    }
}
