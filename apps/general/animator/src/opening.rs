use std::path::Path;
use std::sync::Arc;

use animator_cast::{Figure, LoadedFigure, LoadedProp, Prop};
use animator_document::{PlacedProp, Scene};
use animator_motion::Take;
use animator_prop::PropKind;
use rikka_model::{Import, Model, registry};
use rikka_model_gpu::Prepared;
use rikka_renderer::Uploads;

use crate::arrival::{ReadError, Rejection};
use crate::wording;

#[derive(Debug)]
pub(crate) struct StagedFigure {
    pub(crate) figure: Figure,
    pub(crate) prepared: Prepared,
    pub(crate) take: Take,
}

#[derive(Debug)]
pub(crate) struct StagedProp {
    pub(crate) prop: Prop,
    pub(crate) prepared: Prepared,
}

#[derive(Debug)]
pub(crate) struct Refused {
    pub(crate) file: String,
    pub(crate) rejection: Rejection,
}

#[derive(Debug, Default)]
pub(crate) struct Staged {
    pub(crate) figures: Vec<StagedFigure>,
    pub(crate) stage: Option<StagedProp>,
    pub(crate) accessories: Vec<StagedProp>,
    pub(crate) refused: Vec<Refused>,
}

pub(crate) fn stage(scene: &Scene, uploads: Option<&Uploads>) -> Staged {
    std::thread::scope(|scope| {
        let figures: Vec<_> = scene
            .figures
            .iter()
            .map(|record| {
                scope.spawn(move || {
                    let model = read(&record.model)?;
                    let LoadedFigure {
                        figure, prepared, ..
                    } = Figure::load(
                        record.name.clone(),
                        model,
                        Some(record.model.clone()),
                        record.cloth.clone(),
                        uploads,
                    );
                    Ok(StagedFigure {
                        figure,
                        prepared,
                        take: record.take.clone(),
                    })
                })
            })
            .collect();
        let stage = scene
            .stage
            .as_ref()
            .map(|placed| scope.spawn(move || staged_prop(placed, PropKind::Stage, uploads)));
        let accessories: Vec<_> = scene
            .accessories
            .iter()
            .map(|placed| scope.spawn(move || staged_prop(placed, PropKind::Accessory, uploads)))
            .collect();

        let mut staged = Staged::default();
        for (record, handle) in scene.figures.iter().zip(figures) {
            match joined(handle) {
                Ok(figure) => staged.figures.push(figure),
                Err(error) => staged.refuse(&record.model, error),
            }
        }
        if let (Some(placed), Some(handle)) = (&scene.stage, stage) {
            match joined(handle) {
                Ok(prop) => staged.stage = Some(prop),
                Err(error) => staged.refuse(&placed.model, error),
            }
        }
        for (placed, handle) in scene.accessories.iter().zip(accessories) {
            match joined(handle) {
                Ok(prop) => staged.accessories.push(prop),
                Err(error) => staged.refuse(&placed.model, error),
            }
        }
        staged
    })
}

fn joined<T>(handle: std::thread::ScopedJoinHandle<'_, T>) -> T {
    handle
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

impl Staged {
    fn refuse(&mut self, path: &Path, error: ReadError) {
        self.refused.push(Refused {
            file: wording::file_name(path),
            rejection: Rejection::Unreadable(error),
        });
    }
}

fn staged_prop(
    placed: &PlacedProp,
    kind: PropKind,
    uploads: Option<&Uploads>,
) -> Result<StagedProp, ReadError> {
    let model = read(&placed.model)?;
    let LoadedProp { mut prop, prepared } = Prop::load(
        kind,
        placed.name.clone(),
        model,
        Some(placed.model.clone()),
        uploads,
    );
    prop.motion = placed.record.motion.clone();
    prop.take = Arc::new(placed.record.take.clone());
    Ok(StagedProp { prop, prepared })
}

fn read(path: &Path) -> Result<Model, ReadError> {
    Ok(Import::open(path, registry()).run()?)
}
