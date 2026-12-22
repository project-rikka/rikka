use paint_document::Area;
use rikka_app::prelude::*;
use rikka_effects_forms::{form_sheet, labelled};
use rikka_figure::Affine;
use rikka_image_edit::{Recipe, Reposition, Resampling};

use super::form::{self, Scale, Unit};
use super::{Context, Dialog, Kind, Outcome, tune};

const DEGREES: Scale = Scale::new(-180.0..=180.0).decimals(1).unit(Unit::Degrees);

#[derive(Debug)]
pub(crate) struct TransformLayer {
    pivot: Point,
    right: f32,
    down: f32,
    width: f32,
    height: f32,
    linked: bool,
    degrees: f32,
    resampling: Resampling,
}

impl TransformLayer {
    pub(crate) fn from_context(context: &Context<'_>) -> TransformLayer {
        TransformLayer {
            pivot: Area::sized(context.facts.width, context.facts.height).center(),
            right: 0.0,
            down: 0.0,
            width: 100.0,
            height: 100.0,
            linked: true,
            degrees: 0.0,
            resampling: Resampling::Bicubic,
        }
    }

    pub(crate) fn center_on(&mut self, extent: Area) {
        self.pivot = extent.center();
    }

    fn set_width(&mut self, percent: f32) {
        if self.linked {
            self.height *= percent / self.width;
        }
        self.width = percent;
    }

    fn set_height(&mut self, percent: f32) {
        if self.linked {
            self.width *= percent / self.height;
        }
        self.height = percent;
    }

    fn map(&self) -> Affine {
        Affine::arranged(
            self.pivot,
            (self.width / 100.0, self.height / 100.0),
            self.degrees,
            Point::new(self.right, self.down),
        )
    }
}

impl Dialog for TransformLayer {
    fn title(&self) -> Label {
        Kind::TransformLayer.name()
    }

    fn form(&self, _context: &Context<'_>) -> Element {
        form_sheet(vec![
            labelled(
                tr!("paint.transform_layer.right"),
                form::shift(
                    self.right,
                    tune(|layer: &mut TransformLayer, right: f32| layer.right = right),
                ),
            ),
            labelled(
                tr!("paint.transform_layer.down"),
                form::shift(
                    self.down,
                    tune(|layer: &mut TransformLayer, down: f32| layer.down = down),
                ),
            ),
            labelled(
                tr!("paint.resize.width"),
                form::percent(self.width, tune(TransformLayer::set_width)),
            ),
            labelled(
                tr!("paint.resize.height"),
                form::percent(self.height, tune(TransformLayer::set_height)),
            ),
            form::toggle(
                tr!("paint.resize.linked"),
                self.linked,
                tune(|layer: &mut TransformLayer, linked: bool| layer.linked = linked),
            ),
            labelled(
                tr!("paint.rotate.angle"),
                form::sliding(
                    self.degrees,
                    &DEGREES,
                    tune(|layer: &mut TransformLayer, degrees: f32| layer.degrees = degrees),
                ),
            ),
            labelled(
                tr!("paint.resize.resampling"),
                form::resampling(
                    self.resampling,
                    tune(|layer: &mut TransformLayer, at: usize| {
                        layer.resampling = Resampling::ALL[at];
                    }),
                ),
            ),
        ])
    }

    fn outcome(&self, _context: &Context<'_>) -> Option<Outcome> {
        let map = self.map();
        (map != Affine::IDENTITY).then(|| {
            Outcome::Develop(
                Recipe::new().then(Reposition::new(map.rows()).resampling(self.resampling)),
            )
        })
    }

    fn develops(&self) -> bool {
        true
    }

    fn stays_in_selection(&self) -> bool {
        false
    }
}
