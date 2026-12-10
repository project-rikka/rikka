use std::sync::Arc;

use animator_cast::{Figure, LoadedFigure, LoadedProp, Prop, read_model};
use animator_document::{PlacedProp, Scene};
use animator_motion::Take;
use animator_prop::PropKind;
use rikka_model::ModelFile;
use rikka_model_gpu::Prepared;
use rikka_renderer::Uploads;

use crate::arrival::{ReadError, Rejection};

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
                    let file = record.model_file();
                    let model = read_model(&file).map_err(ReadError::from)?;
                    let LoadedFigure {
                        mut figure,
                        prepared,
                        ..
                    } = Figure::load(
                        record.name.clone(),
                        model,
                        Some(file),
                        record.cloth.clone(),
                        uploads,
                    );
                    figure.physics = record.physics;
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
                Err(error) => staged.refuse(&record.model_file(), error),
            }
        }
        if let (Some(placed), Some(handle)) = (&scene.stage, stage) {
            match joined(handle) {
                Ok(prop) => staged.stage = Some(prop),
                Err(error) => staged.refuse(&placed.model_file(), error),
            }
        }
        for (placed, handle) in scene.accessories.iter().zip(accessories) {
            match joined(handle) {
                Ok(prop) => staged.accessories.push(prop),
                Err(error) => staged.refuse(&placed.model_file(), error),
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
    fn refuse(&mut self, file: &ModelFile, error: ReadError) {
        self.refused.push(Refused {
            file: file.file_name(),
            rejection: Rejection::Unreadable(error),
        });
    }
}

fn staged_prop(
    placed: &PlacedProp,
    kind: PropKind,
    uploads: Option<&Uploads>,
) -> Result<StagedProp, ReadError> {
    let file = placed.model_file();
    let model = read_model(&file)?;
    let LoadedProp { mut prop, prepared } =
        Prop::load(kind, placed.name.clone(), model, Some(file), uploads);
    prop.motion = placed.record.motion.clone();
    prop.take = Arc::new(placed.record.take.clone());
    Ok(StagedProp { prop, prepared })
}
