use rikka_types::{Point, Rect};
use serde::{Deserialize, Serialize};

use crate::area::{Area, Spot, tidy};
use crate::widget::{Kind, Size};

pub const LEAST_SHARE: f32 = 0.04;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Grid { size: Size, spot: Spot },
    Free(Frame),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    #[serde(serialize_with = "tidy")]
    pub left: f32,
    #[serde(serialize_with = "tidy")]
    pub top: f32,
    #[serde(serialize_with = "tidy")]
    pub width: f32,
    #[serde(serialize_with = "tidy")]
    pub height: f32,
}

impl Frame {
    pub const STRIP: Frame = Frame {
        left: 0.0,
        top: 0.78,
        width: 1.0,
        height: 0.22,
    };

    #[must_use]
    pub fn new(left: f32, top: f32, width: f32, height: f32) -> Frame {
        Frame {
            left,
            top,
            width,
            height,
        }
        .sanitized()
    }

    #[must_use]
    pub fn center(self) -> Point {
        Point::new(self.left + self.width / 2.0, self.top + self.height / 2.0)
    }

    pub(crate) fn sanitized(self) -> Frame {
        let share = |value: f32, fallback: f32| match value.is_finite() {
            true => value.clamp(LEAST_SHARE, 1.0),
            false => fallback,
        };
        let width = share(self.width, Frame::STRIP.width);
        let height = share(self.height, Frame::STRIP.height);
        let offset = |value: f32, room: f32| match value.is_finite() {
            true => value.clamp(0.0, room),
            false => 0.0,
        };
        Frame {
            left: offset(self.left, 1.0 - width),
            top: offset(self.top, 1.0 - height),
            width,
            height,
        }
    }
}

impl Place {
    #[must_use]
    pub fn rect(&self, area: &Area) -> Rect {
        match self {
            Place::Grid { size, spot } => area.place(*size, *spot),
            Place::Free(frame) => area.frame_rect(*frame),
        }
    }

    #[must_use]
    pub fn is_free(&self) -> bool {
        matches!(self, Place::Free(_))
    }

    #[must_use]
    pub fn anchor(&self) -> Point {
        match self {
            Place::Grid { spot, .. } => Point::new(spot.x, spot.y),
            Place::Free(frame) => frame.center(),
        }
    }

    #[must_use]
    pub fn room(&self, area: &Area) -> Rect {
        match self {
            Place::Grid { .. } => area.room(),
            Place::Free(_) => area.screen(),
        }
    }

    #[must_use]
    pub fn held(&self, rect: Rect, area: &Area) -> Rect {
        match self {
            Place::Grid { .. } => area.contain(rect),
            Place::Free(_) => area.hold(rect),
        }
    }

    #[must_use]
    pub fn moved_to(self, rect: Rect, area: &Area) -> Place {
        match self {
            Place::Grid { size, .. } => Place::Grid {
                size,
                spot: area.spot_of(rect),
            },
            Place::Free(_) => Place::Free(area.frame_of(rect)),
        }
    }

    pub(crate) fn sanitized(self, kind: Kind) -> Place {
        match (kind.default_place(), self) {
            (Place::Free(_), Place::Free(frame)) => Place::Free(frame.sanitized()),
            (Place::Grid { size: fallback, .. }, Place::Grid { size, spot }) => Place::Grid {
                size: match kind.fits(size) {
                    true => size,
                    false => fallback,
                },
                spot: spot.sanitized(),
            },
            (fallback, _) => fallback,
        }
    }
}
