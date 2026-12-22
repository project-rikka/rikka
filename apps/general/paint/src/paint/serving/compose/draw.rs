use paint_assistant::{DrawStep, Drawing, Letters, Placing, Sample, TextOrder};
use paint_document::{AddMethod, Edit, Figure, FigureEdit, FigureId, Layer, LayerId};
use rikka_figure::{Form, Lettering, Measure};
use rikka_image_edit::{Anchor, Gradient, Marks, Recipe, Step};
use rikka_types::{Color, Rect};

use super::{Composer, Refusal};
use crate::paint::serving::objects;

impl Composer<'_> {
    pub(super) fn draw(&mut self, step: DrawStep) -> Result<(), Refusal> {
        let layer = self.paintable(step.layer.as_ref())?;
        match step.drawing {
            Drawing::Object(form) => self.place(layer, vec![form], AddMethod::Draw, step.label),
            Drawing::Text(order) => {
                let lettering = self.lettered(order)?;
                self.place(
                    layer,
                    vec![Form::Text(lettering)],
                    AddMethod::Draw,
                    step.label,
                )
            }
            Drawing::Marks(marks) => self.paint(layer, Marks::new(marks)),
            Drawing::Strokes(strokes) => self.paint(layer, Marks::new(strokes)),
            Drawing::Gradient(gradient) => self.paint::<Gradient>(layer, gradient),
            Drawing::Bucket { flood, color } => {
                self.settle()?;
                let flood = self.flood(&flood, Sample::Layer, Some(layer))?;
                self.apply(&Edit::Bucket {
                    layer,
                    flood,
                    color,
                })
            }
            Drawing::Fill(color) => self.apply(&Edit::Fill { layer, color }),
            Drawing::Erase(background) => self.apply(&Edit::Erase { layer, background }),
        }
    }

    fn paint<T>(&mut self, layer: LayerId, ink: T) -> Result<(), Refusal>
    where
        rikka_image_edit::Operation: From<T>,
    {
        let step = Step::new(rikka_image_edit::Operation::from(ink));
        let step = match self.selection_mask()? {
            Some(mask) => step.masked(mask),
            None => step,
        };
        self.develop(layer, &Recipe::new().then(step))
    }

    pub(super) fn place(
        &mut self,
        layer: LayerId,
        forms: Vec<Form>,
        by: AddMethod,
        label: Option<String>,
    ) -> Result<(), Refusal> {
        let ids = self.document.figure_ids();
        let figures: Vec<Figure> = forms
            .into_iter()
            .map(|form| Figure::new(ids.next(), form))
            .collect();
        let made: Vec<FigureId> = figures.iter().map(|figure| figure.id).collect();
        self.apply(&Edit::Figures {
            layer,
            change: FigureEdit::Add { figures, by },
        })?;
        if let (Some(label), Some(first)) = (label, made.first()) {
            self.labels.insert(label, *first);
        }
        self.describe(&made);
        Ok(())
    }

    fn lettered(&self, order: TextOrder) -> Result<Lettering, Refusal> {
        let base = Lettering {
            font: self.font.to_owned(),
            color: Color::BLACK,
            ..Lettering::default()
        };
        self.relettered(&base, &order.letters, Some(order.place))
    }

    pub(super) fn relettered(
        &self,
        held: &Lettering,
        letters: &Letters,
        place: Option<Placing>,
    ) -> Result<Lettering, Refusal> {
        let mut lettering = held.clone();
        if let Some(font) = &letters.font {
            rikka_assist_fonts::check(font).map_err(Refusal)?;
            lettering.font.clone_from(font);
        }
        if let Some(text) = &letters.text {
            lettering.text.clone_from(text);
        }
        lettering.size = letters.size.unwrap_or(held.size);
        lettering.weight = letters.weight.unwrap_or(held.weight);
        lettering.italic = letters.italic.unwrap_or(held.italic);
        lettering.align = letters.align.unwrap_or(held.align);
        lettering.antialias = letters.antialias.unwrap_or(held.antialias);
        lettering.color = letters.color.unwrap_or(held.color);
        lettering.wrap_width = letters.wrap.unwrap_or(held.wrap_width);
        if let Some(place) = place {
            lettering.origin = (0, 0);
            let measured = self.document.measure_text(&lettering)?;
            lettering.origin = origin(place, &measured);
        }
        Ok(lettering)
    }

    pub(super) fn describe(&mut self, ids: &[FigureId]) {
        let layers = self.document.layers();
        for id in ids {
            let Some(figure) = Layer::holding(&layers, *id)
                .and_then(|layer| layer.figures.iter().find(|figure| figure.id == *id))
            else {
                continue;
            };
            let ink = match &figure.form {
                Form::Text(lettering) => self
                    .document
                    .measure_text(lettering)
                    .ok()
                    .and_then(|measured| measured.ink)
                    .map(|ink| format!("; ink {}", objects::area(ink)))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            self.notes
                .push(format!("Object {}{ink}.", objects::describe(figure)));
        }
    }
}

fn origin(place: Placing, measured: &Measure) -> (i32, i32) {
    let bounds: Rect = measured.ink.unwrap_or(measured.layout);
    let (left, top) = match place {
        Placing::At { point, anchor } => {
            let (across, down) = fractions(anchor);
            (
                point.0 - across * bounds.width(),
                point.1 - down * bounds.height(),
            )
        }
        Placing::Inside { rect, anchor } => {
            let (across, down) = fractions(anchor);
            (
                rect[0] + across * (rect[2] - bounds.width()),
                rect[1] + down * (rect[3] - bounds.height()),
            )
        }
    };
    (
        (left - bounds.x()).round() as i32,
        (top - bounds.y()).round() as i32,
    )
}

fn fractions(anchor: Anchor) -> (f32, f32) {
    match anchor {
        Anchor::TopLeft => (0.0, 0.0),
        Anchor::Top => (0.5, 0.0),
        Anchor::TopRight => (1.0, 0.0),
        Anchor::Left => (0.0, 0.5),
        Anchor::Center => (0.5, 0.5),
        Anchor::Right => (1.0, 0.5),
        Anchor::BottomLeft => (0.0, 1.0),
        Anchor::Bottom => (0.5, 1.0),
        Anchor::BottomRight => (1.0, 1.0),
    }
}
