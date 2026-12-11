use std::sync::Arc;

use animator_cast::{Figure, LoadedFigure, LoadedProp, Prop, read_model};
use animator_document::{PlacedProp, Scene};
use animator_motion::Take;
use animator_prop::{PropKind, PropSource};
use rikka_model::ModelFile;
use rikka_model_gpu::Prepared;
use rikka_renderer::Uploads;

use crate::animator::read_garment;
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
                Err(error) => staged.refuse(record.model_file().file_name(), error),
            }
        }
        if let (Some(placed), Some(handle)) = (&scene.stage, stage) {
            match joined(handle) {
                Ok(prop) => staged.stage = Some(prop),
                Err(error) => staged.refuse(source_name(placed), error),
            }
        }
        for (placed, handle) in scene.accessories.iter().zip(accessories) {
            match joined(handle) {
                Ok(prop) => staged.accessories.push(prop),
                Err(error) => staged.refuse(source_name(placed), error),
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
    fn refuse(&mut self, file: String, error: ReadError) {
        self.refused.push(Refused {
            file,
            rejection: Rejection::Unreadable(error),
        });
    }
}

fn source_name(placed: &PlacedProp) -> String {
    placed
        .source
        .file()
        .map_or_else(|| placed.name.clone(), ModelFile::file_name)
}

fn staged_prop(
    placed: &PlacedProp,
    kind: PropKind,
    uploads: Option<&Uploads>,
) -> Result<StagedProp, ReadError> {
    let name = placed.name.clone();
    let source = Some(placed.source.clone());
    let LoadedProp { mut prop, prepared } = match &placed.source {
        PropSource::File(file) => Prop::load(kind, name, read_model(file)?, source, uploads),
        PropSource::Builtin(builtin) => Prop::load(kind, name, builtin.model(), source, uploads),
        PropSource::Garment(garment) => {
            Prop::garment(name, garment.clone(), read_garment(garment)?, uploads)
        }
    };
    prop.motion = placed.record.motion.clone();
    prop.take = Arc::new(placed.record.take.clone());
    Ok(StagedProp { prop, prepared })
}
