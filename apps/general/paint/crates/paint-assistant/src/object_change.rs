use rikka_figure::{Affine, Form, Frame, Look, Pen, Shape};
use rikka_image_edit::{FillRule, PathMark, StrokeStyle};
use rikka_types::{Color, Point};

use crate::order::{Letters, Placing};

pub(crate) const LINE_WIDTH: f32 = 4.0;

/// The fields of a drawn object that change; the others stay as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectChange {
    pub rect: Option<[f32; 4]>,
    pub angle: Option<f32>,
    pub radius: Option<f32>,
    pub fill: Option<Option<Color>>,
    pub stroke: Option<Option<Color>>,
    pub width: Option<f32>,
    pub from: Option<Point>,
    pub to: Option<Point>,
    pub letters: Letters,
    pub place: Option<Placing>,
}

impl ObjectChange {
    /// The changed form of any object but text, whose place depends on its
    /// layout; refuses fields the object does not have.
    pub fn drawn(&self, form: &Form) -> Result<Form, String> {
        match form {
            Form::Line { from, to, pen } => {
                let (from, to, pen) = self.lined(*from, *to, *pen)?;
                Ok(Form::Line { from, to, pen })
            }
            Form::Arrow { from, to, pen } => {
                let (from, to, pen) = self.lined(*from, *to, *pen)?;
                Ok(Form::Arrow { from, to, pen })
            }
            Form::Shape { shape, frame, look } => self.shaped(*shape, *frame, *look),
            Form::Path(path) => self.pathed(form, path),
            Form::Text(_) => Ok(form.clone()),
        }
    }

    pub fn refuse_for_text(&self) -> Result<(), String> {
        refuse(
            "text",
            &[
                ("rect", self.rect.is_some()),
                ("angle", self.angle.is_some()),
                ("radius", self.radius.is_some()),
                ("fill", self.fill.is_some()),
                ("stroke", self.stroke.is_some()),
                ("width", self.width.is_some()),
                ("from", self.from.is_some()),
                ("to", self.to.is_some()),
            ],
        )
    }

    fn lined(&self, from: Point, to: Point, pen: Pen) -> Result<(Point, Point, Pen), String> {
        self.refuse_letters("a line")?;
        refuse(
            "a line",
            &[
                ("rect", self.rect.is_some()),
                ("angle", self.angle.is_some()),
                ("radius", self.radius.is_some()),
                ("fill", self.fill.is_some()),
                ("stroke", self.stroke.is_some()),
            ],
        )?;
        Ok((
            self.from.unwrap_or(from),
            self.to.unwrap_or(to),
            Pen::new(
                self.letters.color.unwrap_or(pen.color),
                self.width.unwrap_or(pen.width),
            ),
        ))
    }

    fn shaped(&self, shape: Shape, frame: Frame, look: Look) -> Result<Form, String> {
        self.refuse_letters("a shape")?;
        self.refuse_ends("a shape")?;
        let angle = self.angle.unwrap_or(frame.angle);
        let frame = match self.rect {
            Some(rect) => framed(rect).rotated(angle),
            None => Frame { angle, ..frame },
        };
        let shape = match (shape, self.radius) {
            (_, None) => shape,
            (Shape::Rectangle { .. }, Some(radius)) => Shape::Rectangle { radius },
            (_, Some(_)) => return Err("only a rectangle has a `radius`".to_owned()),
        };
        let look = Look {
            fill: self.fill.unwrap_or(look.fill),
            outline: outlined(self.stroke, self.width, look.outline),
        };
        if look.fill.is_none() && look.outline.is_none() {
            return Err("a shape keeps `fill`, `stroke` or both".to_owned());
        }
        Ok(Form::Shape { shape, frame, look })
    }

    fn pathed(&self, form: &Form, path: &PathMark) -> Result<Form, String> {
        self.refuse_letters("a path")?;
        self.refuse_ends("a path")?;
        refuse("a path", &[("radius", self.radius.is_some())])?;
        let fill = path.fill();
        let fill_color = self.fill.unwrap_or(fill.map(|(color, _)| color));
        let stroke = path.stroke();
        let pen = outlined(
            self.stroke,
            self.width,
            stroke.map(|(color, style)| Pen::new(color, style.width)),
        );
        if fill_color.is_none() && pen.is_none() {
            return Err("a path keeps `fill`, `stroke` or both".to_owned());
        }
        let mut figure = PathMark::new(path.path().clone()).antialiased(path.is_antialiased());
        if let Some(color) = fill_color {
            let rule = fill.map_or(FillRule::default(), |(_, rule)| rule);
            figure = figure.filled(color, rule);
        }
        if let Some(pen) = pen {
            let style = match stroke {
                Some((_, style)) => StrokeStyle {
                    width: pen.width,
                    ..style
                },
                None => StrokeStyle::new(pen.width),
            };
            figure = figure.stroked(pen.color, style);
        }
        let restyled = Form::Path(figure);
        let bounds = form.extent();
        let resized = match self.rect {
            Some([x, y, width, height]) => {
                let scale = |to: f32, from: f32| f64::from(to / from.max(f32::EPSILON));
                Affine::translation(-f64::from(bounds.x()), -f64::from(bounds.y()))
                    .then(Affine::scale(
                        scale(width, bounds.width()),
                        scale(height, bounds.height()),
                    ))
                    .then(Affine::translation(f64::from(x), f64::from(y)))
            }
            None => Affine::IDENTITY,
        };
        let placed = restyled.mapped(resized, false);
        Ok(match self.angle {
            Some(degrees) => placed.mapped(
                Affine::about(
                    placed.extent().center(),
                    Affine::rotation(f64::from(degrees)),
                ),
                false,
            ),
            None => placed,
        })
    }

    fn refuse_letters(&self, what: &str) -> Result<(), String> {
        let letters = &self.letters;
        refuse(
            what,
            &[
                ("text", letters.text.is_some()),
                ("font", letters.font.is_some()),
                ("size", letters.size.is_some()),
                ("weight", letters.weight.is_some()),
                ("italic", letters.italic.is_some()),
                ("align", letters.align.is_some()),
                ("wrap", letters.wrap.is_some()),
                ("at", self.place.is_some()),
            ],
        )
    }

    fn refuse_ends(&self, what: &str) -> Result<(), String> {
        refuse(
            what,
            &[
                ("from", self.from.is_some()),
                ("to", self.to.is_some()),
                ("color", self.letters.color.is_some()),
            ],
        )
    }
}

pub(crate) fn framed([x, y, width, height]: [f32; 4]) -> Frame {
    Frame::from_corners(Point::new(x, y), Point::new(x + width, y + height))
}

fn outlined(stroke: Option<Option<Color>>, width: Option<f32>, held: Option<Pen>) -> Option<Pen> {
    let color = stroke.unwrap_or(held.map(|pen| pen.color))?;
    let width = width.or(held.map(|pen| pen.width)).unwrap_or(LINE_WIDTH);
    Some(Pen::new(color, width))
}

fn refuse(what: &str, fields: &[(&str, bool)]) -> Result<(), String> {
    match fields.iter().find(|(_, given)| *given) {
        Some((name, _)) => Err(format!("{what} has no `{name}`")),
        None => Ok(()),
    }
}
