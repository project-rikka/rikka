use paint_assistant::{ObjectChange, ObjectRef, ObjectStep};
use paint_document::{
    AddMethod, Edit, Figure, FigureChange, FigureEdit, FigureId, Layer, LayerId, LayerKind,
};
use rikka_figure::{Affine, Form};
use rikka_types::Point;

use super::super::layers::every_layer;
use super::{Composer, Refusal, refused};

impl Composer<'_> {
    pub(super) fn object(&mut self, step: ObjectStep) -> Result<(), Refusal> {
        match step {
            ObjectStep::Move { objects, offset } => {
                let (layer, figures) = self.resolve(&objects)?;
                let moved = figures
                    .iter()
                    .map(|figure| figure.with(figure.form.moved(offset)))
                    .collect();
                self.change(layer, moved, FigureChange::Move)
            }
            ObjectStep::Rotate {
                objects,
                degrees,
                around,
            } => {
                let (layer, figures) = self.resolve(&objects)?;
                let center = around.unwrap_or_else(|| {
                    figures
                        .iter()
                        .map(|figure| figure.form.extent())
                        .reduce(|whole, one| whole.union(&one))
                        .map_or(Point::ZERO, |whole| whole.center())
                });
                let map = Affine::about(center, Affine::rotation(f64::from(degrees)));
                let turned = figures
                    .iter()
                    .map(|figure| figure.with(figure.form.mapped(map, false)))
                    .collect();
                self.change(layer, turned, FigureChange::Rotate)
            }
            ObjectStep::Set { object, change } => {
                let (layer, figures) = self.resolve(std::slice::from_ref(&object))?;
                let changed = figures
                    .iter()
                    .map(|figure| Ok(figure.with(self.reformed(&figure.form, &change)?)))
                    .collect::<Result<Vec<Figure>, Refusal>>()?;
                self.change(layer, changed, FigureChange::Restyle)
            }
            ObjectStep::Delete { objects } => {
                let (layer, figures) = self.resolve(&objects)?;
                self.apply(&Edit::Figures {
                    layer,
                    change: FigureEdit::Remove(figures.iter().map(|figure| figure.id).collect()),
                })
            }
            ObjectStep::Stack { objects, to } => {
                let (layer, figures) = self.resolve(&objects)?;
                self.apply(&Edit::Figures {
                    layer,
                    change: FigureEdit::Stack {
                        figures: figures.iter().map(|figure| figure.id).collect(),
                        to,
                    },
                })
            }
            ObjectStep::Duplicate {
                objects,
                offset,
                label,
            } => {
                let (layer, figures) = self.resolve(&objects)?;
                let forms = figures
                    .iter()
                    .map(|figure| figure.form.moved(offset))
                    .collect();
                self.place(layer, forms, AddMethod::Duplicate, label)
            }
            ObjectStep::Rasterize { layer } => {
                let layer = self.layer(layer.as_ref())?;
                if layer.kind != LayerKind::Pixel || layer.figures.is_empty() {
                    return Err(refused(format!(
                        "layer {} holds no objects",
                        layer.id.index()
                    )));
                }
                self.apply(&Edit::Figures {
                    layer: layer.id,
                    change: FigureEdit::Rasterize,
                })
            }
        }
    }

    fn reformed(&self, form: &Form, change: &ObjectChange) -> Result<Form, Refusal> {
        match form {
            Form::Text(lettering) => {
                change.refuse_for_text().map_err(Refusal)?;
                Ok(Form::Text(self.relettered(
                    lettering,
                    &change.letters,
                    change.place,
                )?))
            }
            form => change.drawn(form).map_err(Refusal),
        }
    }

    fn change(
        &mut self,
        layer: LayerId,
        figures: Vec<Figure>,
        by: FigureChange,
    ) -> Result<(), Refusal> {
        let ids: Vec<FigureId> = figures.iter().map(|figure| figure.id).collect();
        self.apply(&Edit::Figures {
            layer,
            change: FigureEdit::Change { figures, by },
        })?;
        self.describe(&ids);
        Ok(())
    }

    fn resolve(&self, objects: &[ObjectRef]) -> Result<(LayerId, Vec<Figure>), Refusal> {
        let layers = self.document.layers();
        let mut ids = Vec::with_capacity(objects.len());
        let mut layer: Option<&Layer> = None;
        for object in objects {
            let id = match object {
                ObjectRef::Id(id) => FigureId(*id),
                ObjectRef::Label(label) => *self.labels.get(label).ok_or_else(|| {
                    refused(format!(
                        "no earlier step of this call made an object `as` \"{label}\""
                    ))
                })?,
            };
            let holder = Layer::holding(&layers, id).ok_or_else(|| {
                refused(format!(
                    "there is no object {}; the objects are {}",
                    id.0,
                    every_id(&layers)
                ))
            })?;
            match layer {
                Some(other) if other.id != holder.id => {
                    return Err(refused(format!(
                        "the objects of one step share a layer; {} is on layer {}, not {}",
                        id.0,
                        holder.id.index(),
                        other.id.index()
                    )));
                }
                _ => layer = Some(holder),
            }
            ids.push(id);
        }
        let layer = layer.ok_or_else(|| refused("no objects were named"))?;
        let figures = layer
            .figures
            .iter()
            .filter(|figure| ids.contains(&figure.id))
            .cloned()
            .collect();
        Ok((layer.id, figures))
    }
}

fn every_id(layers: &[Layer]) -> String {
    let ids: Vec<String> = every_layer(layers)
        .into_iter()
        .flat_map(|layer| layer.figures.iter())
        .map(|figure| figure.id.0.to_string())
        .collect();
    match ids.is_empty() {
        true => "none".to_owned(),
        false => ids.join(", "),
    }
}
