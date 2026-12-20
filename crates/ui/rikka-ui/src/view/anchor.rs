use std::hash::Hash;

use rikka_types::{Point, Rect, Size};

use crate::view::{TooltipSide, hash_of};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnchorEdge {
    #[default]
    BelowStart,
    BelowEnd,
    AboveStart,
    AboveEnd,
    BesideTop,
    BesideLeftTop,
    Center,
    Cover,
}

impl AnchorEdge {
    fn mirrored(self) -> Self {
        match self {
            Self::BelowStart => Self::AboveStart,
            Self::BelowEnd => Self::AboveEnd,
            Self::AboveStart => Self::BelowStart,
            Self::AboveEnd => Self::BelowEnd,
            Self::BesideTop => Self::BesideLeftTop,
            Self::BesideLeftTop => Self::BesideTop,
            Self::Center => Self::Center,
            Self::Cover => Self::Cover,
        }
    }

    fn sideways(self) -> bool {
        matches!(self, Self::BesideTop | Self::BesideLeftTop)
    }

    fn drops(self) -> bool {
        matches!(self, Self::BelowStart | Self::BelowEnd)
    }

    fn rises(self) -> bool {
        matches!(self, Self::AboveStart | Self::AboveEnd)
    }
}

const VIEWPORT_MARGIN: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnchorWidth {
    #[default]
    Content,
    MatchTarget,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    target: Target,
    offset: Point,
    width: AnchorWidth,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Edge { node: u64, edge: AnchorEdge },
    Point { node: Option<u64> },
}

impl Anchor {
    pub fn at(point: Point) -> Self {
        Self {
            target: Target::Point { node: None },
            offset: point,
            width: AnchorWidth::Content,
        }
    }

    pub fn within(target: impl Hash, point: Point) -> Self {
        Self {
            target: Target::Point {
                node: Some(hash_of(target)),
            },
            offset: point,
            width: AnchorWidth::Content,
        }
    }

    pub fn below(target: impl Hash) -> Self {
        Self::new(target, AnchorEdge::BelowStart)
    }

    pub fn above(target: impl Hash) -> Self {
        Self::new(target, AnchorEdge::AboveStart)
    }

    pub fn beside(target: impl Hash) -> Self {
        Self::new(target, AnchorEdge::BesideTop)
    }

    pub fn centered_on(target: impl Hash) -> Self {
        Self::new(target, AnchorEdge::Center)
    }

    pub fn covering(target: impl Hash) -> Self {
        Self::new(target, AnchorEdge::Cover)
    }

    pub fn new(target: impl Hash, edge: AnchorEdge) -> Self {
        Self {
            target: Target::Edge {
                node: hash_of(target),
                edge,
            },
            offset: Point::ZERO,
            width: AnchorWidth::Content,
        }
    }

    #[must_use]
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = Point::new(x, y);
        self
    }

    #[must_use]
    pub fn match_target_width(mut self) -> Self {
        self.width = AnchorWidth::MatchTarget;
        self
    }

    pub(crate) fn target(&self) -> Option<u64> {
        match self.target {
            Target::Edge { node, .. } => Some(node),
            Target::Point { node } => node,
        }
    }

    pub(crate) fn width(&self) -> AnchorWidth {
        self.width
    }

    pub(crate) fn covers(&self) -> bool {
        matches!(
            self.target,
            Target::Edge {
                edge: AnchorEdge::Cover,
                ..
            }
        )
    }

    pub(crate) fn place(&self, target: Rect, size: Size, viewport: Size) -> Placement {
        match self.target {
            Target::Edge { edge, .. } => self.place_by(edge, target, size, viewport),
            Target::Point { .. } => at_point(target.origin + self.offset, size, viewport),
        }
    }

    fn place_by(&self, edge: AnchorEdge, target: Rect, size: Size, viewport: Size) -> Placement {
        let origin = corner(edge, target, size, self.offset);
        if self.covers() {
            return Placement {
                origin,
                max_height: None,
                rose: false,
            };
        }
        if viewport.is_empty() {
            return Placement {
                origin,
                max_height: None,
                rose: edge.rises(),
            };
        }
        if edge == AnchorEdge::Center {
            return kept_inside(origin, size, viewport, whole(viewport.height), false);
        }
        if edge.sideways() {
            let mut x = origin.x;
            if !fits(x, size.width, viewport.width) {
                let mirrored = Point::new(-self.offset.x, self.offset.y);
                let flipped = corner(edge.mirrored(), target, size, mirrored).x;
                if fits(flipped, size.width, viewport.width) {
                    x = flipped;
                }
            }
            let target = Point::new(x, origin.y);
            return kept_inside(target, size, viewport, whole(viewport.height), false);
        }

        let landing = landed(
            target.max_y() + self.offset.y,
            target.y() - self.offset.y,
            size.height,
            viewport.height,
            edge.drops(),
        );
        kept_inside(
            Point::new(origin.x, landing.start),
            size,
            viewport,
            landing.room,
            landing.before,
        )
    }

    pub(crate) fn toward(&self, target: Rect, rose: bool) -> Option<Point> {
        let offset = self.offset;
        let across = target.center().x + offset.x;
        let edge = match self.target {
            Target::Edge { edge, .. } => edge,
            Target::Point { .. } => return Some(target.origin + offset),
        };
        match edge {
            AnchorEdge::BelowStart
            | AnchorEdge::BelowEnd
            | AnchorEdge::AboveStart
            | AnchorEdge::AboveEnd => Some(match rose {
                true => Point::new(across, target.y() - offset.y),
                false => Point::new(across, target.max_y() + offset.y),
            }),
            AnchorEdge::BesideTop => {
                Some(Point::new(target.max_x() + offset.x, target.y() + offset.y))
            }
            AnchorEdge::BesideLeftTop => {
                Some(Point::new(target.x() + offset.x, target.y() + offset.y))
            }
            AnchorEdge::Center | AnchorEdge::Cover => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub(crate) origin: Point,
    pub(crate) max_height: Option<f32>,
    pub(crate) rose: bool,
}

fn kept_inside(target: Point, size: Size, viewport: Size, room: f32, rose: bool) -> Placement {
    Placement {
        origin: Point::new(
            clamp_into(target.x, size.width, viewport.width),
            clamp_into(target.y, size.height.min(room), viewport.height),
        ),
        max_height: Some(room),
        rose,
    }
}

fn whole(extent: f32) -> f32 {
    (extent - VIEWPORT_MARGIN * 2.0).max(0.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Landing {
    start: f32,
    room: f32,
    before: bool,
}

fn landed(after: f32, before: f32, extent: f32, available: f32, prefers_after: bool) -> Landing {
    if available <= 0.0 {
        return Landing {
            start: match prefers_after {
                true => after,
                false => before - extent,
            },
            room: extent,
            before: !prefers_after,
        };
    }
    let room_after = (available - after - VIEWPORT_MARGIN).max(0.0);
    let room_before = (before - VIEWPORT_MARGIN).max(0.0);
    let (preferred, other) = match prefers_after {
        true => (room_after, room_before),
        false => (room_before, room_after),
    };
    let stays = extent <= preferred || preferred >= other;
    let room = if stays { preferred } else { other };
    let lands_before = stays != prefers_after;
    Landing {
        start: match lands_before {
            true => before - extent.min(room),
            false => after,
        },
        room,
        before: lands_before,
    }
}

pub fn drop_panel(target: Rect, gap: f32, size: Size, viewport: Size) -> DropdownPlacement {
    if viewport.is_empty() {
        return DropdownPlacement::hung(
            Rect::new(target.x(), target.max_y() + gap, size.width, size.height),
            Point::new(target.center().x, target.max_y()),
        );
    }
    let landing = landed(
        target.max_y() + gap,
        target.y() - gap,
        size.height,
        viewport.height,
        true,
    );
    let edge = match landing.before {
        true => target.y(),
        false => target.max_y(),
    };
    let width = size.width.min(whole(viewport.width));
    DropdownPlacement::hung(
        Rect::new(
            clamp_into(target.x(), width, viewport.width),
            landing.start,
            width,
            size.height.min(landing.room),
        ),
        Point::new(target.center().x, edge),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropdownPlacement {
    rect: Rect,
    pivot: Point,
}

impl DropdownPlacement {
    pub(crate) fn hung(rect: Rect, from: Point) -> Self {
        Self {
            rect,
            pivot: rect.nearest(from),
        }
    }

    #[must_use]
    pub fn rect(&self) -> Rect {
        self.rect
    }

    #[must_use]
    pub fn pivot(&self) -> Point {
        self.pivot
    }
}

pub fn point_panel(at: Point, size: Size, viewport: Size) -> DropdownPlacement {
    let placed = at_point(at, size, viewport);
    let height = placed
        .max_height
        .map_or(size.height, |room| size.height.min(room));
    DropdownPlacement::hung(
        Rect::new(placed.origin.x, placed.origin.y, size.width, height),
        at,
    )
}

fn at_point(at: Point, size: Size, viewport: Size) -> Placement {
    if viewport.is_empty() {
        return Placement {
            origin: at,
            max_height: None,
            rose: false,
        };
    }
    let landing = landed(at.y, at.y, size.height, viewport.height, true);
    let leftward = at.x - size.width;
    let x = if fits(at.x, size.width, viewport.width) {
        at.x
    } else if fits(leftward, size.width, viewport.width) {
        leftward
    } else {
        clamp_into(at.x, size.width, viewport.width)
    };
    Placement {
        origin: Point::new(x, landing.start),
        max_height: Some(landing.room),
        rose: landing.before,
    }
}

pub(crate) fn tip_panel(
    side: TooltipSide,
    target: Rect,
    gap: f32,
    size: Size,
    viewport: Size,
) -> DropdownPlacement {
    let center = target.center();
    let (origin, attached) = match side {
        TooltipSide::Below | TooltipSide::Above => {
            let landing = landed(
                target.max_y() + gap,
                target.y() - gap,
                size.height,
                viewport.height,
                side == TooltipSide::Below,
            );
            let edge = match landing.before {
                true => target.y(),
                false => target.max_y(),
            };
            (
                Point::new(center.x - size.width / 2.0, landing.start),
                Point::new(center.x, edge),
            )
        }
        TooltipSide::After | TooltipSide::Before => {
            let landing = landed(
                target.max_x() + gap,
                target.x() - gap,
                size.width,
                viewport.width,
                side == TooltipSide::After,
            );
            let edge = match landing.before {
                true => target.x(),
                false => target.max_x(),
            };
            (
                Point::new(landing.start, center.y - size.height / 2.0),
                Point::new(edge, center.y),
            )
        }
    };
    let origin = match viewport.is_empty() {
        true => origin,
        false => Point::new(
            clamp_into(origin.x, size.width, viewport.width),
            clamp_into(origin.y, size.height, viewport.height),
        ),
    };
    DropdownPlacement::hung(Rect::from_origin_size(origin, size), attached)
}

pub fn side_panel(target: Rect, offset: Point, size: Size, viewport: Size) -> Rect {
    let placed = Anchor::new(0, AnchorEdge::BesideTop)
        .offset(offset.x, offset.y)
        .place(target, size, viewport);
    let height = placed
        .max_height
        .map_or(size.height, |room| size.height.min(room));
    Rect::new(placed.origin.x, placed.origin.y, size.width, height)
}

fn corner(edge: AnchorEdge, target: Rect, size: Size, offset: Point) -> Point {
    let (x, y) = match edge {
        AnchorEdge::BelowStart => (target.x(), target.max_y()),
        AnchorEdge::BelowEnd => (target.max_x() - size.width, target.max_y()),
        AnchorEdge::AboveStart => (target.x(), target.y() - size.height),
        AnchorEdge::AboveEnd => (target.max_x() - size.width, target.y() - size.height),
        AnchorEdge::BesideTop => (target.max_x(), target.y()),
        AnchorEdge::BesideLeftTop => (target.x() - size.width, target.y()),
        AnchorEdge::Center => (
            target.x() + (target.width() - size.width) / 2.0,
            target.y() + (target.height() - size.height) / 2.0,
        ),
        AnchorEdge::Cover => (target.x(), target.y()),
    };
    Point::new(x + offset.x, y + offset.y)
}

fn fits(start: f32, extent: f32, available: f32) -> bool {
    start >= 0.0 && start + extent <= available
}

fn clamp_into(start: f32, extent: f32, available: f32) -> f32 {
    if fits(start, extent, available) {
        return start;
    }
    let last = (available - extent - VIEWPORT_MARGIN).max(VIEWPORT_MARGIN);
    start.clamp(VIEWPORT_MARGIN, last)
}
