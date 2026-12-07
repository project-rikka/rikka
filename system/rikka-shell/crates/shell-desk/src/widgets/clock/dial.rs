use std::f32::consts::TAU;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use rikka_types::{Color, Point};
use rikka_ui::{Element, Layout, Length, PaintCtx, View, Widget, motion};
use shell_kit::{Period, WallClock};

const TICK_OUTER: f32 = 0.96;
const TICK_INNER: f32 = 0.88;
const QUARTER_INNER: f32 = 0.82;
const TICK_WIDTH: f32 = 0.022;
const TICK_ALPHA: f32 = 0.4;
const QUARTER_ALPHA: f32 = 0.85;
const HUB: f32 = 0.1;
const PIN: f32 = 0.05;

const HOUR: Hand = Hand {
    reach: 0.5,
    tail: 0.0,
    width: 0.032,
};
const MINUTE: Hand = Hand {
    reach: 0.78,
    tail: 0.0,
    width: 0.02,
};
const SECOND: Hand = Hand {
    reach: 0.86,
    tail: 0.16,
    width: 0.008,
};

#[derive(Clone, Copy)]
struct Hand {
    reach: f32,
    tail: f32,
    width: f32,
}

#[derive(Debug)]
pub(crate) struct Dial {
    wall: WallClock,
    zone: Option<Arc<TimeZone>>,
    seconds: bool,
    diameter: f32,
}

#[derive(Debug, Default)]
pub(crate) struct Hands {
    aimed: Option<[f32; 3]>,
}

#[must_use]
pub(super) fn dial(
    wall: WallClock,
    zone: Option<Arc<TimeZone>>,
    seconds: bool,
    diameter: f32,
) -> Dial {
    Dial {
        wall,
        zone,
        seconds,
        diameter,
    }
}

impl Widget for Dial {
    type State = Hands;

    fn layout(&self) -> Layout {
        Layout::row()
            .size(Length::px(self.diameter), Length::px(self.diameter))
            .fixed()
    }

    fn paint(&self, hands: &mut Hands, ctx: &mut PaintCtx<'_>) {
        let palette = ctx.palette();
        let ink = ctx.env().text_color;
        let bounds = ctx.bounds();
        let center = bounds.center();
        let radius = bounds.width().min(bounds.height()) / 2.0;
        draw_ticks(ctx, center, radius, ink);

        let zoned = Timestamp::now().to_zoned(self.zone());
        let second = f32::from(zoned.second());
        let minute = f32::from(zoned.minute())
            + match self.seconds {
                true => second / 60.0,
                false => 0.0,
            };
        let hour = f32::from(zoned.hour() % 12) + minute / 60.0;
        let aimed = [hour / 12.0 * TAU, minute / 60.0 * TAU, second / 60.0 * TAU];
        let before = hands.aimed.replace(aimed);
        let mut turned = [0.0; 3];
        for (index, angle) in aimed.iter().enumerate() {
            if before.is_some_and(|before| before[index] > *angle) {
                ctx.shift(("hand", index), -TAU);
            }
            turned[index] = ctx.animate_curve(("hand", index), *angle, motion::GLIDE);
        }

        draw_hand(ctx, center, radius, HOUR, turned[0], ink);
        draw_hand(ctx, center, radius, MINUTE, turned[1], ink);
        if self.seconds {
            draw_hand(ctx, center, radius, SECOND, turned[2], palette.accent);
        }
        ctx.draw_circle(center, radius * HUB, ink);
        if self.seconds {
            ctx.draw_circle(center, radius * PIN, palette.accent);
        }
        self.wall.painting(match self.seconds {
            true => Period::Second,
            false => Period::Minute,
        });
    }

    fn same(&self, other: &Self) -> bool {
        let zone = match (&self.zone, &other.zone) {
            (Some(mine), Some(theirs)) => Arc::ptr_eq(mine, theirs) || mine == theirs,
            (None, None) => true,
            _ => false,
        };
        zone && self.seconds == other.seconds && self.diameter == other.diameter
    }
}

impl Dial {
    fn zone(&self) -> TimeZone {
        self.zone
            .as_deref()
            .cloned()
            .unwrap_or_else(TimeZone::system)
    }
}

fn draw_ticks(ctx: &mut PaintCtx<'_>, center: Point, radius: f32, ink: Color) {
    let width = (radius * TICK_WIDTH * 2.0).max(1.0);
    for hour in 0..12 {
        let (inner, alpha) = match hour % 3 == 0 {
            true => (QUARTER_INNER, QUARTER_ALPHA),
            false => (TICK_INNER, TICK_ALPHA),
        };
        let (sin, cos) = (hour as f32 / 12.0 * TAU).sin_cos();
        let toward = |reach: f32| Point::new(center.x + sin * reach, center.y - cos * reach);
        let outer = radius * TICK_OUTER - width / 2.0;
        ctx.draw_segment(
            toward(radius * inner),
            toward(outer),
            width,
            ink.scale_alpha(alpha),
        );
    }
}

fn draw_hand(
    ctx: &mut PaintCtx<'_>,
    center: Point,
    radius: f32,
    hand: Hand,
    angle: f32,
    color: Color,
) {
    let (sin, cos) = angle.sin_cos();
    let along = |reach: f32| Point::new(center.x + sin * reach, center.y - cos * reach);
    let width = (radius * 2.0 * hand.width).max(1.5);
    ctx.draw_segment(
        along(-radius * hand.tail),
        along(radius * hand.reach),
        width,
        color,
    );
}

impl View for Dial {
    fn build(self) -> Element {
        Element::new(self)
    }
}
