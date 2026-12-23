use rikka_compositor_geometry::{Physical, Point, Rect, Size};
use rikka_renderer::{Blur, Body, Spread};
use rikka_types::{Frost, Lens, Rect as SceneRect, RoundedRect};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Piece {
    pub(crate) shape: RoundedRect,
    pub(crate) hollow: Option<RoundedRect>,
    pub(crate) body: Body,
}

impl Piece {
    pub(crate) fn lone(shape: RoundedRect) -> Piece {
        Piece {
            shape,
            hollow: None,
            body: Body::default(),
        }
    }

    pub(super) fn fillet(square: SceneRect, hollow: RoundedRect, body: Body) -> Piece {
        Piece {
            shape: RoundedRect::rect(square),
            hollow: Some(hollow),
            body,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Material {
    pub(crate) radius: f32,
    pub(crate) lens: Option<Lens>,
    pub(crate) frost: Option<Frost>,
}

impl Material {
    pub(crate) fn blur(&self) -> Blur {
        Blur::with_radius(self.radius).with_frost(self.frost)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pane {
    pub(crate) key: u64,
    pub(crate) piece: Piece,
    pub(crate) material: Material,
    pub(crate) alpha: f32,
    spread: Spread,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Look {
    pub(super) piece: Piece,
    pub(super) material: Material,
}

impl Pane {
    pub(crate) fn new(key: u64, piece: Piece, material: Material, alpha: f32) -> Self {
        Self {
            key,
            piece,
            material,
            alpha,
            spread: Spread::new(piece.shape, &material.blur(), material.lens, piece.body),
        }
    }

    pub(crate) fn cut_like(&self, piece: Piece, material: Material) -> bool {
        self.piece == piece && self.material == material
    }

    pub(crate) fn faded(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }
    pub(crate) fn reads(&self) -> i32 {
        self.spread.reads().ceil() as i32
    }

    pub(crate) fn geometry(&self) -> Rect<i32, Physical> {
        let rect = self.piece.shape.rect;
        let left = rect.min_x().floor() as i32;
        let top = rect.min_y().floor() as i32;
        Rect::new(
            Point::new(left, top),
            Size::new(
                rect.max_x().ceil() as i32 - left,
                rect.max_y().ceil() as i32 - top,
            ),
        )
    }

    pub(crate) fn watched(&self) -> Rect<i32, Physical> {
        self.geometry().grown(self.reads())
    }

    pub(crate) fn touched_by(
        &self,
        changed: Rect<i32, Physical>,
        stale: &mut Vec<Rect<i32, Physical>>,
        reached: &mut Vec<SceneRect>,
    ) {
        reached.clear();
        self.spread.stale_regions(changed.into(), reached);
        stale.extend(reached.iter().copied().map(Rect::covering));
    }

    pub(super) fn reshaped_from(&self, was: Look, reshaped: &mut Vec<Rect<i32, Physical>>) -> bool {
        let (now, then) = (self.piece, was.piece);
        let plain = now.body.joined.is_none() && now.body == then.body && now.hollow == then.hollow;
        if !plain || was.material != self.material {
            return false;
        }
        let Some(corners) = now.shape.changed_corners(&then.shape) else {
            return false;
        };
        let lensed = self.material.lens.map_or(0.0, Lens::edge);
        reshaped.extend(corners.map(|corner| Rect::covering(corner.inflate(lensed))));
        true
    }

    pub(super) fn look(&self) -> Look {
        Look {
            piece: self.piece,
            material: self.material,
        }
    }
}
