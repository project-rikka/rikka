use rikka_compositor_geometry::{Logical, Point, Size};
use rikka_types::Rect;

use crate::order::Pane;

const SMALLEST: f64 = 0.25;

#[derive(Debug)]
pub(super) struct Fit {
    pane: Pane,
    floor: Size<i32, Logical>,
    least: Size<i32, Logical>,
    room: Pane,
    reduction: f64,
}

impl Fit {
    pub(super) fn new(pane: Pane, floor: Size<i32, Logical>) -> Fit {
        let mut fit = Fit {
            pane,
            floor,
            least: floor,
            room: pane,
            reduction: 1.0,
        };
        fit.solve();
        fit
    }

    pub(super) fn room(&self) -> Pane {
        self.room
    }

    pub(super) fn place(&mut self, pane: Pane) -> bool {
        self.pane = pane;
        self.solve()
    }

    pub(super) fn hold(&mut self, wanted: Size<i32, Logical>) -> bool {
        let least = Size::new(wanted.w.max(self.floor.w), wanted.h.max(self.floor.h));
        if self.least == least {
            return false;
        }
        self.least = least;
        self.solve()
    }

    pub(super) fn shown(&self, inside: Rect) -> Rect {
        let by = self.reduction as f32;
        Rect::new(
            inside.x() * by,
            inside.y() * by,
            inside.width() * by,
            inside.height() * by,
        )
    }

    pub(super) fn within(&self, shown: rikka_types::Point) -> Point<f64, Logical> {
        Point::new(
            f64::from(shown.x) / self.reduction,
            f64::from(shown.y) / self.reduction,
        )
    }

    fn solve(&mut self) -> bool {
        let share = |given: i32, needed: i32| f64::from(given) / f64::from(needed.max(1));
        self.reduction = share(self.pane.width, self.least.w)
            .min(share(self.pane.height, self.least.h))
            .clamp(SMALLEST, 1.0);
        let grown = |given: i32| (f64::from(given) / self.reduction).round() as i32;
        let room = Pane {
            width: grown(self.pane.width),
            height: grown(self.pane.height),
            scale: self.pane.scale * self.reduction,
        };
        std::mem::replace(&mut self.room, room) != room
    }
}
