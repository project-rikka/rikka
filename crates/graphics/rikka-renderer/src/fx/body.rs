use rikka_types::{Point, Rect, RoundedRect};

use crate::fx::joined::Joined;
use crate::fx::sides::{Sides, TOUCH};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub joined: Option<Joined>,
    pub framed: Option<Framed>,
}

impl Body {
    pub(crate) fn is_lone(&self) -> bool {
        *self == Body::default()
    }

    pub(crate) fn shares_glass(&self, other: &Body) -> bool {
        (self.joined.is_some() && self.joined == other.joined)
            || (self.framed.is_some() && self.framed == other.framed)
    }

    pub(crate) fn inward(&self, pane: Rect, by: f32) -> Rect {
        match (self.joined, self.framed) {
            (Some(joined), _) => joined.inward(pane, by),
            (None, Some(framed)) => framed.inward(pane, by),
            (None, None) => pane,
        }
    }

    pub(crate) fn translate(self, by: Point) -> Body {
        Body {
            joined: self.joined.map(|joined| joined.translate(by)),
            framed: self.framed.map(|framed| framed.translate(by)),
        }
    }
}

impl From<Joined> for Body {
    fn from(joined: Joined) -> Body {
        Body {
            joined: Some(joined),
            framed: None,
        }
    }
}

impl From<Framed> for Body {
    fn from(framed: Framed) -> Body {
        Body {
            joined: None,
            framed: Some(framed),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framed {
    opening: Rect,
    radius: f32,
    thickness: f32,
}

impl Framed {
    #[must_use]
    pub fn new([top, right, bottom, left]: [Rect; 4], radius: f32) -> Option<Framed> {
        let (from, to) = (
            Point::new(left.max_x(), top.max_y()),
            Point::new(right.min_x(), bottom.min_y()),
        );
        if to.x <= from.x || to.y <= from.y {
            return None;
        }
        let covers = |band_from: f32, band_to: f32, from: f32, to: f32| {
            band_from <= from + TOUCH && band_to >= to - TOUCH
        };
        let closed = [top, bottom]
            .iter()
            .all(|band| covers(band.min_x(), band.max_x(), from.x, to.x))
            && [left, right]
                .iter()
                .all(|band| covers(band.min_y(), band.max_y(), from.y, to.y));
        let thickness = top
            .height()
            .min(bottom.height())
            .min(left.width())
            .min(right.width());
        closed.then(|| Framed {
            opening: Rect::new(from.x, from.y, to.x - from.x, to.y - from.y),
            radius: radius
                .max(0.0)
                .min((to.x - from.x) * 0.5)
                .min((to.y - from.y) * 0.5),
            thickness,
        })
    }

    #[must_use]
    pub fn fillets(&self) -> [(Rect, RoundedRect); 4] {
        let (opening, radius) = (self.opening, self.radius);
        let (left, top) = (opening.min_x(), opening.min_y());
        let (right, bottom) = (opening.max_x(), opening.max_y());
        [
            (left, top, 1.0, 1.0),
            (right, top, -1.0, 1.0),
            (right, bottom, -1.0, -1.0),
            (left, bottom, 1.0, -1.0),
        ]
        .map(|(x, y, across, down)| {
            let centre = Point::new(x + across * radius, y + down * radius);
            (
                Rect::new(x.min(centre.x), y.min(centre.y), radius, radius),
                RoundedRect::circle(centre, radius),
            )
        })
    }

    pub(crate) fn opening(&self) -> Rect {
        self.opening
    }

    pub(crate) fn radius(&self) -> f32 {
        self.radius
    }

    pub(crate) fn thickness(&self) -> f32 {
        self.thickness
    }

    fn inward(&self, pane: Rect, by: f32) -> Rect {
        match self.opening.inflate(TOUCH).contains_rect(&pane) {
            true => Sides::touching(pane, self.opening).stretch(pane, by),
            false => pane,
        }
    }

    fn translate(self, by: Point) -> Framed {
        Framed {
            opening: self.opening.translate(by),
            ..self
        }
    }
}
