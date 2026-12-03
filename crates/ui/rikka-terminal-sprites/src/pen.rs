use rikka_types::{Color, Point, Rect};
use rikka_vector::{Canvas, FillRule, Paint, Path, Result, Stroke, Transform};

const CELL_HEIGHT_PER_STROKE: f32 = 17.0;

const HEAVY: f32 = 2.0;

const INK: Paint<'static> = Paint::Solid(Color::WHITE);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    width: u32,
    height: u32,
    alpha: Vec<u8>,
}

impl Coverage {
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    #[must_use]
    pub fn alpha(&self) -> &[u8] {
        &self.alpha
    }
}

pub(crate) struct Pen {
    canvas: Canvas,
    rects: Path,
    width: u32,
    height: u32,
}

impl Pen {
    pub(crate) fn new(width: u32, height: u32) -> Pen {
        let mut canvas = Canvas::new();
        canvas.begin(width, height);
        Pen {
            canvas,
            rects: Path::new(),
            width,
            height,
        }
    }

    pub(crate) fn width(&self) -> f32 {
        self.width as f32
    }

    pub(crate) fn height(&self) -> f32 {
        self.height as f32
    }

    pub(crate) fn light(&self) -> f32 {
        (self.height() / CELL_HEIGHT_PER_STROKE).round().max(1.0)
    }

    pub(crate) fn heavy(&self) -> f32 {
        self.light() * HEAVY
    }

    pub(crate) fn rect(&mut self, left: f32, top: f32, right: f32, bottom: f32) {
        if right > left && bottom > top {
            self.rects
                .add_rect(Rect::new(left, top, right - left, bottom - top));
        }
    }

    pub(crate) fn polygon(&mut self, corners: &[Point]) -> Result<()> {
        let mut path = Path::new();
        let Some((first, rest)) = corners.split_first() else {
            return Ok(());
        };
        path.move_to(*first);
        for corner in rest {
            path.line_to(*corner);
        }
        path.close();
        self.fill(&path)
    }

    pub(crate) fn fill(&mut self, path: &Path) -> Result<()> {
        self.canvas
            .fill(path, &Transform::IDENTITY, FillRule::NonZero, &INK)
    }

    pub(crate) fn stroke(&mut self, path: &Path, width: f32) -> Result<()> {
        self.canvas
            .stroke(path, &Transform::IDENTITY, &Stroke::new(width), &INK)
    }

    pub(crate) fn shade(&mut self, alpha: f32) -> Result<()> {
        let mut whole = Path::new();
        whole.add_rect(Rect::new(0.0, 0.0, self.width(), self.height()));
        self.canvas.fill(
            &whole,
            &Transform::IDENTITY,
            FillRule::NonZero,
            &Paint::Solid(Color::WHITE.with_alpha(alpha)),
        )
    }

    pub(crate) fn finish(mut self) -> Result<Coverage> {
        if !self.rects.is_empty() {
            let rects = std::mem::take(&mut self.rects);
            self.fill(&rects)?;
        }
        let alpha = self
            .canvas
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[3])
            .collect();
        Ok(Coverage {
            width: self.width,
            height: self.height,
            alpha,
        })
    }
}
