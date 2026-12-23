use rikka_text::{RowsChanged, TextPaint};
use rikka_types::{CornerRadii, Lens, Point, Rect, RoundedRect};
use smallvec::{SmallVec, smallvec};

use crate::scene::node::{Node, Shape};

const EDGE: f32 = 1.0;

const FAR: f32 = 1_000_000.0;

const EVERYWHERE: Rect = Rect::new(-FAR, -FAR, FAR * 2.0, FAR * 2.0);

pub(crate) type Steady = SmallVec<[Rect; 4]>;

#[derive(Clone, Debug)]
pub(crate) struct Outline {
    rect: Rect,
    radii: CornerRadii,
    stroke: f32,
}

impl Outline {
    pub(crate) fn of(node: &Node) -> Self {
        Self {
            rect: node.rect,
            radii: match &node.shape {
                Shape::RoundedRect { radii } | Shape::Image { radii, .. } => *radii,
                _ => CornerRadii::ZERO,
            },
            stroke: node.stroke.map_or(0.0, |stroke| stroke.width.max(0.0)),
        }
    }

    fn shape(&self) -> RoundedRect {
        RoundedRect::new(self.rect, self.radii)
    }
}

pub(crate) fn everywhere() -> Steady {
    smallvec![EVERYWHERE]
}

pub(crate) fn shared(one: &[Rect], other: &[Rect]) -> Steady {
    one.iter()
        .flat_map(|one| other.iter().filter_map(|other| one.intersection(other)))
        .collect()
}

pub(crate) fn translated(steady: Steady, by: Point) -> Steady {
    steady.into_iter().map(|rect| rect.translate(by)).collect()
}

pub(crate) fn under_clips(was: Option<RoundedRect>, now: Option<RoundedRect>) -> Steady {
    let kept = |clip: Option<RoundedRect>| match clip {
        Some(clip) => interior(clip, EDGE, 0.0),
        None => everywhere(),
    };
    shared(&kept(was), &kept(now))
}

pub(crate) fn within_outline(node: &Node, was: &Outline) -> Steady {
    let now = Outline::of(node);
    let resized = was.rect != now.rect;
    let filled_by_place = node
        .gradients
        .as_deref()
        .is_some_and(|gradients| gradients.fill.is_some());
    let steady_inside = match node.shape {
        Shape::Rect | Shape::RoundedRect { .. } => {
            !resized || !(filled_by_place || node.backdrop.is_some())
        }
        Shape::Image { rotation, .. } => !resized && rotation == 0.0,
        _ => false,
    };
    if !steady_inside {
        return Steady::new();
    }
    let inset = was.stroke.max(now.stroke) + EDGE;
    let lensed = node.lens.as_deref().copied().map_or(0.0, Lens::edge);
    shared(
        &interior(was.shape(), inset, lensed),
        &interior(now.shape(), inset, lensed),
    )
}

pub(crate) fn beside_changed_rows(
    node: &Node,
    was: &Outline,
    before: Option<&TextPaint>,
) -> Steady {
    let Shape::Text(now) = &node.shape else {
        return Steady::new();
    };
    let filled_by_place = node
        .gradients
        .as_deref()
        .is_some_and(|gradients| gradients.fill.is_some());
    if was.rect.origin != node.rect.origin || (filled_by_place && was.rect != node.rect) {
        return Steady::new();
    }
    let cut_at = match was.rect.height() == node.rect.height() {
        true => f32::INFINITY,
        false => was.rect.height().min(node.rect.height()),
    };
    let rows = match before {
        Some(before) => now.rows_changed(before),
        None => RowsChanged::Nothing,
    };
    let recut = cut_at < now.layout.height() * now.scale
        || before.is_some_and(|before| cut_at < before.layout.height() * before.scale);
    let (top, bottom) = match (rows, recut) {
        (RowsChanged::Everything, _) => return Steady::new(),
        (RowsChanged::Nothing, false) => return everywhere(),
        (RowsChanged::Nothing, true) => (cut_at, FAR),
        (RowsChanged::Between { top, bottom }, false) => (top * now.scale, bottom * now.scale),
        (RowsChanged::Between { top, .. }, true) => ((top * now.scale).min(cut_at), FAR),
    };
    let reach = now.layout.font_size() * now.scale;
    let line = match recut {
        true => now.layout.line_height() * now.scale,
        false => 0.0,
    };
    let origin = node.rect.min_y().round();
    let from = origin + top - reach - line;
    let to = origin + bottom + reach;
    [
        Rect::new(-FAR, -FAR, FAR * 2.0, from + FAR),
        Rect::new(-FAR, to, FAR * 2.0, FAR - to),
    ]
    .into_iter()
    .filter(|rect| !rect.is_empty())
    .collect()
}

fn interior(shape: RoundedRect, inset: f32, lensed: f32) -> Steady {
    shape
        .inner_bands(inset)
        .into_iter()
        .map(|band| band.inflate(-(EDGE + lensed)))
        .filter(|band| !band.is_empty())
        .collect()
}
