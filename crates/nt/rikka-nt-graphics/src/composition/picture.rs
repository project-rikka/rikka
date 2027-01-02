use rikka_nt_motion::Way;
use rikka_nt_motion::area::{EVERYWHERE, NOWHERE, around, contains, is_empty, overlap};
use std::sync::Arc;

use super::filters::Filter;
use super::layout::Placement;
use super::surfaces::Surface;
use crate::swapchain;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Clip {
    pub(super) way: Way,
    pub(super) area: [f32; 4],
    pub(super) radii: [[f32; 2]; 4],
}

impl Clip {
    fn lets_through(&self, point: [f32; 2]) -> bool {
        let Some([x, y]) = self.way.apply_to_point(point) else {
            return false;
        };
        if !contains(self.area, [x, y]) {
            return false;
        }
        let [left, top, right, bottom] = self.area;
        let is_right = x - left > right - x;
        let is_low = y - top > bottom - y;
        let [across, down] = self.radii[usize::from(is_low) * 2 + usize::from(is_right)];
        let from_side = across - (x - left).min(right - x);
        let from_end = down - (y - top).min(bottom - y);
        let is_round = across > 0.0 && down > 0.0 && from_side > 0.0 && from_end > 0.0;
        !is_round || (from_side / across).hypot(from_end / down) <= 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Course {
    Along([f32; 2], [f32; 2]),
    Around {
        center: [f32; 2],
        radius: [f32; 2],
        origin: [f32; 2],
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Spread {
    #[default]
    Clamp,
    Repeat,
    Mirror,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Gradient {
    pub(super) course: Course,
    pub(super) spread: Spread,
    pub(super) stops: Vec<(f32, [f32; 4])>,
}

#[derive(Clone, Debug)]
pub(super) struct Bitmap {
    pub(super) surface: Arc<Surface>,
    pub(super) ignores_alpha: bool,
}

impl Bitmap {
    pub(super) fn is_opaque(&self) -> bool {
        self.ignores_alpha || self.surface.is_opaque()
    }

    pub(super) fn shows_as_it_is(&self) -> bool {
        self.is_opaque() == self.surface.is_opaque()
    }
}

#[derive(Clone, Debug)]
pub(super) enum Source {
    Surface(Bitmap),
    Picture(Arc<Picture>),
    Gradient(Arc<Gradient>),
}

#[derive(Clone, Debug)]
pub(super) struct Fill {
    pub(super) source: Source,
    pub(super) piece: Option<Piece>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Piece {
    pub(super) way: [f32; 6],
    pub(super) bounds: [f32; 4],
    pub(super) is_alone: bool,
    pub(super) is_in_texels: bool,
}

impl Piece {
    pub(super) fn onto(area: [f32; 4]) -> Self {
        Self {
            way: Way::onto(area).flattened_at([area[0], area[1]]),
            bounds: [0.0, 0.0, 1.0, 1.0],
            is_alone: false,
            is_in_texels: false,
        }
    }

    pub(super) fn in_shares(self, extent: [u32; 2]) -> Self {
        if !self.is_in_texels {
            return self;
        }
        let [across, down] = extent.map(|len| 1.0 / len.max(1) as f32);
        let [a, b, c, d, x, y] = self.way;
        let [left, top, right, bottom] = self.bounds;
        Self {
            way: [
                a * across,
                b * down,
                c * across,
                d * down,
                x * across,
                y * down,
            ],
            bounds: [left * across, top * down, right * across, bottom * down],
            is_in_texels: false,
            ..self
        }
    }
}

impl Fill {
    pub(super) fn picture(picture: Arc<Picture>, area: [f32; 4]) -> Self {
        Self {
            source: Source::Picture(picture),
            piece: Some(Piece::onto(area)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Blend {
    #[default]
    Over,
    Invert,
    Least,
}

#[derive(Clone, Debug)]
pub(super) struct Shape {
    pub(super) area: Option<[f32; 4]>,
    pub(super) way: Way,
    pub(super) color: [f32; 4],
    pub(super) paint: Option<Fill>,
    pub(super) mask: Option<Fill>,
    pub(super) is_smooth: [bool; 4],
    pub(super) is_nearest: bool,
    pub(super) clip: [f32; 4],
    pub(super) clips: Arc<[Clip]>,
    pub(super) blend: Blend,
}

impl Shape {
    pub(super) fn of(picture: Arc<Picture>, area: [f32; 4], opacity: f32) -> Self {
        Self {
            area: Some(area),
            way: Way::NONE,
            color: [opacity; 4],
            paint: Some(Fill::picture(picture, area)),
            mask: None,
            is_smooth: [false; 4],
            is_nearest: false,
            clip: EVERYWHERE,
            clips: Arc::default(),
            blend: Blend::Over,
        }
    }

    pub(super) fn area(&self) -> Option<[f32; 4]> {
        self.area.or_else(|| match &self.paint.as_ref()?.source {
            Source::Surface(bitmap) => {
                let [width, height] = bitmap.surface.extent()?;
                Some([0.0, 0.0, width as f32, height as f32])
            }
            _ => None,
        })
    }

    pub(super) fn bounds(&self) -> Option<[f32; 4]> {
        let seen = overlap(self.way.apply_to(self.area()?), self.clip);
        (!is_empty(seen)).then_some(seen)
    }

    pub(super) fn covers(&self, point: [f32; 2]) -> bool {
        let is_inside = || {
            let own = self.way.inverted()?.apply_to_point(point)?;
            Some(contains(self.area()?, own))
        };
        contains(self.clip, point)
            && self.clips.iter().all(|clip| clip.lets_through(point))
            && is_inside() == Some(true)
    }

    pub(super) fn sources(&self) -> impl Iterator<Item = &Source> {
        let fills = [&self.paint, &self.mask];
        fills.into_iter().flatten().map(|fill| &fill.source)
    }

    pub(super) fn surfaces(&self, visit: &mut dyn FnMut(&Arc<Surface>)) {
        self.sources().for_each(|source| source.surfaces(visit));
    }

    pub(super) fn seen_of_ground(&self) -> [f32; 4] {
        self.sources()
            .map(|source| match source {
                Source::Picture(picture) => picture.seen_of_ground(),
                _ => NOWHERE,
            })
            .fold(NOWHERE, around)
    }

    pub(super) fn sees_beneath(&self) -> bool {
        self.sources().any(|source| match source {
            Source::Picture(picture) => picture.sees_beneath,
            _ => false,
        })
    }
}

impl Source {
    fn surfaces(&self, visit: &mut dyn FnMut(&Arc<Surface>)) {
        match self {
            Self::Surface(bitmap) => visit(&bitmap.surface),
            Self::Picture(picture) => picture.surfaces(visit),
            Self::Gradient(_) => {}
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Part {
    pub(super) bitmap: Bitmap,
    pub(super) placement: Placement,
}

impl Part {
    pub(super) fn into_shape(self) -> Shape {
        let Placement { way, clip, opacity } = self.placement;
        Shape {
            area: None,
            way,
            color: [opacity; 4],
            paint: Some(Fill {
                source: Source::Surface(self.bitmap),
                piece: None,
            }),
            mask: None,
            is_smooth: [true; 4],
            is_nearest: false,
            clip,
            clips: Arc::default(),
            blend: Blend::Over,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Item {
    Part(Part),
    Shape(Shape),
}

impl Item {
    pub(super) fn into_shape(self) -> Shape {
        match self {
            Self::Part(part) => part.into_shape(),
            Self::Shape(shape) => shape,
        }
    }

    pub(super) fn fade(&mut self, opacity: f32) {
        match self {
            Self::Part(part) => part.placement.opacity *= opacity,
            Self::Shape(shape) => shape.color = shape.color.map(|part| part * opacity),
        }
    }
}

#[derive(Debug)]
pub(super) enum Contents {
    Shapes {
        shapes: Vec<Shape>,
        corner: [f32; 2],
        is_ground: bool,
    },
    Filter(Filter, Vec<Arc<Picture>>),
    Coverage(Vec<u8>),
    Beneath([i32; 2]),
}

#[derive(Debug)]
pub(super) struct Picture {
    pub(super) extent: [u32; 2],
    pub(super) contents: Contents,
    pub(super) sees_beneath: bool,
}

impl Picture {
    pub(super) const MOST_LEN: u32 = 8192;

    pub(super) fn ground(extent: [u32; 2], shapes: Vec<Shape>) -> Arc<Self> {
        let contents = Contents::Shapes {
            shapes,
            corner: [0.0; 2],
            is_ground: true,
        };
        Self::new(extent, contents)
    }

    pub(super) fn part(extent: [u32; 2], shapes: Vec<Shape>, corner: [f32; 2]) -> Arc<Self> {
        let contents = Contents::Shapes {
            shapes,
            corner,
            is_ground: false,
        };
        Self::new(extent, contents)
    }

    pub(super) fn new(extent: [u32; 2], contents: Contents) -> Arc<Self> {
        let sees_beneath = match &contents {
            Contents::Shapes {
                shapes, is_ground, ..
            } => !is_ground && shapes.iter().any(Shape::sees_beneath),
            Contents::Filter(_, inputs) => inputs.iter().any(|input| input.sees_beneath),
            Contents::Coverage(_) => false,
            Contents::Beneath(_) => true,
        };
        Arc::new(Self {
            extent: extent.map(|len| len.clamp(1, Self::MOST_LEN)),
            contents,
            sees_beneath,
        })
    }

    fn seen_of_ground(&self) -> [f32; 4] {
        if !self.sees_beneath {
            return NOWHERE;
        }
        match &self.contents {
            Contents::Shapes { shapes, .. } => shapes
                .iter()
                .map(Shape::seen_of_ground)
                .fold(NOWHERE, around),
            Contents::Filter(_, inputs) => inputs
                .iter()
                .map(|input| input.seen_of_ground())
                .fold(NOWHERE, around),
            Contents::Coverage(_) => NOWHERE,
            Contents::Beneath(corner) => {
                let [left, top] = corner.map(|side| side as f32);
                let [width, height] = self.extent.map(|len| len as f32);
                [left, top, left + width, top + height]
            }
        }
    }

    fn surfaces(&self, visit: &mut dyn FnMut(&Arc<Surface>)) {
        match &self.contents {
            Contents::Shapes { shapes, .. } => {
                shapes.iter().for_each(|shape| shape.surfaces(visit));
            }
            Contents::Filter(_, inputs) => {
                inputs.iter().for_each(|input| input.surfaces(visit));
            }
            Contents::Coverage(_) | Contents::Beneath(_) => {}
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Kept {
    pub(super) key: u64,
    pub(super) picture: Arc<Picture>,
}

impl super::surfaces::Surface {
    pub(super) fn extent(&self) -> Option<[u32; 2]> {
        let drawn = self.canvas.contents().map(|contents| contents.extent);
        drawn.or_else(|| swapchain::extent(self.destination()))
    }
}
