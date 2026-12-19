use rikka_types::{Rect, Size as Extent};
use serde::Serializer;

use crate::place::Frame;
use crate::widget::Size;

pub const MARGIN: f32 = 12.0;

pub const GAP: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    screen: Rect,
    room: Rect,
}

impl Spot {
    pub const CENTER: Spot = Spot { x: 0.5, y: 0.5 };

    #[must_use]
    pub fn new(x: f32, y: f32) -> Spot {
        Spot { x, y }.sanitized()
    }

    pub(super) fn sanitized(self) -> Spot {
        let unit = |value: f32| match value.is_finite() {
            true => value.clamp(0.0, 1.0),
            false => 0.5,
        };
        Spot {
            x: unit(self.x),
            y: unit(self.y),
        }
    }
}

impl Area {
    #[must_use]
    pub fn new(screen: Rect, desk: Rect) -> Area {
        let inset = MARGIN
            .min(desk.width().max(0.0) / 2.0)
            .min(desk.height().max(0.0) / 2.0);
        Area {
            screen,
            room: Rect::new(
                desk.min_x() + inset,
                desk.min_y() + inset,
                (desk.width() - inset * 2.0).max(0.0),
                (desk.height() - inset * 2.0).max(0.0),
            ),
        }
    }

    #[must_use]
    pub fn room(&self) -> Rect {
        self.room
    }

    #[must_use]
    pub fn screen(&self) -> Rect {
        self.screen
    }

    #[must_use]
    pub fn frame_rect(&self, frame: Frame) -> Rect {
        let screen = self.screen;
        let x = |share: f32| (screen.min_x() + share * screen.width()).round();
        let y = |share: f32| (screen.min_y() + share * screen.height()).round();
        let (left, top) = (x(frame.left), y(frame.top));
        Rect::new(
            left,
            top,
            x(frame.left + frame.width) - left,
            y(frame.top + frame.height) - top,
        )
    }

    #[must_use]
    pub fn frame_of(&self, rect: Rect) -> Frame {
        let screen = self.screen;
        let share = |offset: f32, whole: f32| match whole > 0.0 {
            true => offset / whole,
            false => 0.0,
        };
        Frame::new(
            share(rect.min_x() - screen.min_x(), screen.width()),
            share(rect.min_y() - screen.min_y(), screen.height()),
            share(rect.width(), screen.width()),
            share(rect.height(), screen.height()),
        )
    }

    #[must_use]
    pub fn hold(&self, rect: Rect) -> Rect {
        let screen = self.screen;
        let width = rect.width().min(screen.width());
        let height = rect.height().min(screen.height());
        Rect::new(
            rect.min_x().clamp(screen.min_x(), screen.max_x() - width),
            rect.min_y().clamp(screen.min_y(), screen.max_y() - height),
            width,
            height,
        )
    }

    #[must_use]
    pub fn place(&self, size: Size, spot: Spot) -> Rect {
        self.place_extent(size.extent(), spot)
    }

    #[must_use]
    pub fn place_extent(&self, extent: Extent, spot: Spot) -> Rect {
        let spot = spot.sanitized();
        let x = (spot.x * self.slack_x(extent.width)).round();
        let y = (spot.y * self.slack_y(extent.height)).round();
        Rect::new(
            self.room.min_x() + x,
            self.room.min_y() + y,
            extent.width,
            extent.height,
        )
    }

    #[must_use]
    pub fn spot_of(&self, rect: Rect) -> Spot {
        let along = |offset: f32, slack: f32| match slack > 0.0 {
            true => offset / slack,
            false => 0.0,
        };
        Spot::new(
            along(rect.min_x() - self.room.min_x(), self.slack_x(rect.width())),
            along(
                rect.min_y() - self.room.min_y(),
                self.slack_y(rect.height()),
            ),
        )
    }

    #[must_use]
    pub fn contain(&self, rect: Rect) -> Rect {
        let fit = |at: f32, start: f32, slack: f32| (at - start).clamp(0.0, slack) + start;
        Rect::new(
            fit(rect.min_x(), self.room.min_x(), self.slack_x(rect.width())),
            fit(rect.min_y(), self.room.min_y(), self.slack_y(rect.height())),
            rect.width(),
            rect.height(),
        )
    }

    fn slack_x(&self, width: f32) -> f32 {
        (self.room.width() - width).max(0.0)
    }

    fn slack_y(&self, height: f32) -> f32 {
        (self.room.height() - height).max(0.0)
    }
}

pub(crate) fn tidy<S: Serializer>(value: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    let millionths = (f64::from(*value) * 1e6).round();
    serializer.serialize_f64(millionths / 1e6)
}
