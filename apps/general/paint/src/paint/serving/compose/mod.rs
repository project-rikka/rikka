mod adjust;
mod arrange;
mod canvas;
mod draw;
mod objects;
mod select;

use std::collections::HashMap;

use paint_assistant::{Change, FloodOrder, LayerRef, Sample, Step};
use paint_document::{Area, Document, Edit, FigureId, Flood, Layer, LayerId, Source};
use rikka_image_edit::{Mask, Recipe};

use super::layers;
use crate::tab::{Composed, Refusal};

const TOLERANCE: f32 = 0.5;

pub(super) fn compose(
    document: &mut Document,
    steps: Vec<Step>,
    chosen: Option<LayerId>,
    font: &str,
) -> Result<Composed, Refusal> {
    let mut composer = Composer {
        document,
        target: chosen,
        font,
        labels: HashMap::new(),
        developing: None,
        notes: Vec::new(),
    };
    for (index, step) in steps.into_iter().enumerate() {
        let Step { op, change } = step;
        composer.step(change).map_err(|Refusal(reason)| {
            Refusal(format!(
                "step {} ({op}): {reason}. The layers then: {}",
                index + 1,
                layers::listing(layers::every_layer(&composer.document.layers()))
            ))
        })?;
    }
    composer.settle()?;
    Ok(Composed {
        notes: composer.notes,
        chosen: composer.target,
    })
}

struct Composer<'a> {
    document: &'a mut Document,
    target: Option<LayerId>,
    font: &'a str,
    labels: HashMap<String, FigureId>,
    developing: Option<(LayerId, Recipe)>,
    notes: Vec<String>,
}

fn refused(reason: impl Into<String>) -> Refusal {
    Refusal(reason.into())
}

impl Composer<'_> {
    fn step(&mut self, change: Change) -> Result<(), Refusal> {
        match change {
            Change::Adjust(step) => self.adjust(step),
            Change::Draw(step) => self.draw(step),
            Change::Select(step) => self.select(step),
            Change::Layer(step) => self.arrange(step),
            Change::Canvas(step) => self.canvas(step),
            Change::Object(step) => self.object(step),
        }
    }

    fn develop(&mut self, layer: LayerId, recipe: &Recipe) -> Result<(), Refusal> {
        if self
            .developing
            .as_ref()
            .is_some_and(|(held, _)| *held != layer)
        {
            self.settle()?;
        }
        let (_, held) = self
            .developing
            .get_or_insert_with(|| (layer, Recipe::new()));
        for step in recipe.steps() {
            held.push(step.clone());
        }
        Ok(())
    }

    fn settle(&mut self) -> Result<(), Refusal> {
        if let Some((layer, recipe)) = self.developing.take() {
            self.document.apply(&Edit::Develop { layer, recipe })?;
        }
        Ok(())
    }

    fn apply(&mut self, edit: &Edit) -> Result<(), Refusal> {
        self.settle()?;
        self.document.apply(edit)?;
        Ok(())
    }

    fn restack(&mut self, edit: &Edit) -> Result<(), Refusal> {
        self.settle()?;
        let change = self.document.apply(edit)?;
        if change.layer.is_some() {
            self.target = change.layer;
        }
        Ok(())
    }

    fn size(&self) -> (u32, u32) {
        (self.document.width(), self.document.height())
    }

    fn area(&self) -> Area {
        let (width, height) = self.size();
        Area::sized(width, height)
    }

    fn layer(&self, requested: Option<&LayerRef>) -> Result<Layer, Refusal> {
        let all_layers = self.document.layers();
        let resolved = match (requested, self.target) {
            (Some(layer_ref), _) => layers::find(&all_layers, layer_ref).map_err(Refusal)?,
            (None, Some(target)) => Layer::find(&all_layers, target)
                .ok_or_else(|| refused("the chosen layer is gone; name one with `layer`"))?,
            (None, None) => return Err(refused("no layer is chosen; name one with `layer`")),
        };
        Ok(resolved.clone())
    }

    fn paintable(&self, requested: Option<&LayerRef>) -> Result<LayerId, Refusal> {
        let layer = self.layer(requested)?;
        layers::paintable(&self.document.layers(), &layer).map_err(Refusal)?;
        Ok(layer.id)
    }

    fn selection_mask(&self) -> Result<Option<Mask>, Refusal> {
        let canvas = self.area();
        let selection = self.document.selection().clipped(canvas);
        if selection.is_empty() || selection.encloses(canvas) {
            return Ok(None);
        }
        Ok(Some(selection.mask(canvas.width, canvas.height)?))
    }

    fn flood(
        &mut self,
        order: &FloodOrder,
        sample: Sample,
        layer: Option<LayerId>,
    ) -> Result<Flood, Refusal> {
        let source = match (order.sample.unwrap_or(sample), layer) {
            (Sample::Image, _) => Source::Image,
            (Sample::Layer, Some(layer)) => Source::Layer(layer),
            (Sample::Layer, None) => Source::Layer(self.layer(None)?.id),
        };
        let (x, y) = order.at;
        let (width, height) = self.size();
        if x >= width as f32 || y >= height as f32 {
            return Err(refused(format!(
                "({x}, {y}) lies outside the {width}×{height} picture"
            )));
        }
        Ok(Flood::from_point(x, y)
            .tolerance(order.tolerance.unwrap_or(TOLERANCE))
            .mode(order.mode.unwrap_or_default())
            .source(source)
            .anti_aliased(order.antialias.unwrap_or(true)))
    }

    fn note_extent(&mut self, layer: LayerId) -> Result<(), Refusal> {
        self.settle()?;
        let extent = match self.document.layer_extent(layer)? {
            Some(area) => format!(
                "covers [{}, {}, {}, {}]",
                area.left, area.top, area.width, area.height
            ),
            None => "shows nothing on the canvas".to_owned(),
        };
        let layers = self.document.layers();
        if let Some(layer) = Layer::find(&layers, layer) {
            self.notes.push(format!(
                "Layer {} \"{}\" {extent}.",
                layer.id.index(),
                layers::shown_name(layer)
            ));
        }
        Ok(())
    }
}
