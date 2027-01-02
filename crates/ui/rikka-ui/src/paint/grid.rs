use rikka_types::{CornerRadii, Point, Rect, RoundedRect, Size};

const NOISE: f32 = 1.0 / 256.0;
const HAIRLINE: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grid {
    density: f32,
    origin: Point,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Phase {
    Aligned,
    Within { across: f32, down: f32 },
    Loose,
}

impl Grid {
    pub(crate) fn new(density: f32) -> Grid {
        Grid {
            density,
            origin: Point::ZERO,
        }
    }

    pub(crate) fn shifted(self, by: Point) -> Grid {
        Grid {
            origin: self.origin + by,
            ..self
        }
    }

    fn is_whole(self) -> bool {
        self.density.fract() == 0.0
    }

    fn cell(at: f32, origin: f32) -> Option<f32> {
        let cell = at - origin;
        let nearest = cell.round();
        ((cell - nearest).abs() <= NOISE).then_some(nearest)
    }

    fn edge(self, at: f32, origin: f32) -> f32 {
        match Grid::cell(at, origin) {
            Some(cell) => origin + nearest_pixel(cell * self.density) / self.density,
            None => at,
        }
    }

    fn side(self, start: f32, length: f32, origin: f32) -> (f32, f32) {
        let first = self.edge(start, origin);
        let line = Grid::cell(length, 0.0).filter(|length| (1.0..=HAIRLINE).contains(length));
        match line {
            Some(length) => (first, self.line(length)),
            None => (first, self.edge(start + length, origin) - first),
        }
    }

    pub(crate) fn line(self, width: f32) -> f32 {
        match self.is_whole() || width < 1.0 || Grid::cell(width, 0.0).is_none() {
            true => width,
            false => (width * self.density + NOISE).floor().max(1.0) / self.density,
        }
    }

    pub(crate) fn point(self, at: Point) -> Point {
        match self.is_whole() {
            true => at,
            false => Point::new(
                self.edge(at.x, self.origin.x),
                self.edge(at.y, self.origin.y),
            ),
        }
    }

    pub(crate) fn rect(self, rect: Rect) -> Rect {
        if self.is_whole() {
            return rect;
        }
        let (x, width) = self.side(rect.x(), rect.width(), self.origin.x);
        let (y, height) = self.side(rect.y(), rect.height(), self.origin.y);
        Rect::new(x, y, width, height)
    }

    pub(crate) fn square(self, rect: Rect) -> Rect {
        let side = Grid::cell(rect.width(), 0.0)
            .filter(|_| rect.width() == rect.height() && !rect.is_empty());
        let Some(side) = side.filter(|_| !self.is_whole()) else {
            return self.rect(rect);
        };
        let side = nearest_pixel(side * self.density).max(1.0) / self.density;
        Rect::from_origin_size(self.point(rect.origin), Size::new(side, side))
    }

    pub(crate) fn clip(self, shape: RoundedRect) -> RoundedRect {
        let square = self.square(shape.rect);
        let rect = match shape.radii == CornerRadii::ZERO {
            true => square.union(&self.rect(shape.rect)),
            false => square,
        };
        RoundedRect::new(rect, shape.radii)
    }

    pub(crate) fn shape(self, shape: RoundedRect) -> RoundedRect {
        let rect = match shape.radii == CornerRadii::ZERO {
            true => self.rect(shape.rect),
            false => self.square(shape.rect),
        };
        RoundedRect::new(rect, shape.radii)
    }

    pub(crate) fn phase(self, at: Point) -> Phase {
        if self.is_whole() {
            return Phase::Aligned;
        }
        let within = |cell: f32| {
            let pixels = cell * self.density;
            ((pixels - pixels.floor()) / NOISE).round() * NOISE % 1.0
        };
        let across = Grid::cell(at.x, self.origin.x).map(within);
        let down = Grid::cell(at.y, self.origin.y).map(within);
        match (across, down) {
            (Some(across), Some(down)) => Phase::Within { across, down },
            _ => Phase::Loose,
        }
    }
}

pub(crate) fn nearest_pixel(at: f32) -> f32 {
    (at + 0.5 + NOISE).floor()
}
