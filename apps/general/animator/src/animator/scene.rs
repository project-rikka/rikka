use std::sync::Arc;

use animator_cast::{Cast, FigureId, Prop, Resolution, Subject, WindTrack};
use animator_document::{
    FigureRecord, OutputSize, PlacedCamera, PlacedProp, PropRecord, Scene, SceneSettings,
};
use animator_edit::Position;
use animator_motion::Automation;
use animator_prop::PropKind;
use animator_sound::Arrangement;
use rikka_app::prelude::*;
use rustc_hash::FxHashSet;

use crate::animator::subject_motion::SubjectMotion;
use crate::animator::{Animator, TICKING};
use crate::opening::{Staged, StagedFigure, StagedProp};
use crate::wording;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark {
    history: Position,
    unrecorded: Unrecorded,
}

#[derive(Clone, Debug, PartialEq)]
struct Unrecorded {
    figures: Vec<(FigureId, Option<Automation>)>,
    settings: SceneSettings,
}

impl Animator {
    pub(crate) fn mark(&self) -> Mark {
        Mark {
            history: self.history.position(),
            unrecorded: Unrecorded {
                figures: self
                    .cast
                    .figures()
                    .iter()
                    .map(|figure| {
                        let automation = figure
                            .take
                            .human
                            .as_ref()
                            .map(|human| human.settings.clone());
                        (figure.id, automation)
                    })
                    .collect(),
                settings: self.scene_settings(),
            },
        }
    }

    pub(crate) fn arrangement(&self) -> &Arrangement {
        self.cast.sound()
    }

    pub(crate) fn replace_arrangement(&mut self, arrangement: Arrangement) {
        self.cast.set_sound(Arc::new(arrangement));
    }

    pub(crate) fn scene_settings(&self) -> SceneSettings {
        let resolution = self.output.resolution();
        SceneSettings {
            output: OutputSize {
                width: resolution.width(),
                height: resolution.height(),
            },
            physics: self.physics,
            liquid: self.pouring.settings,
            editing: self.mode,
        }
    }

    pub(crate) fn fresh_settings(&self) -> SceneSettings {
        let resolution = self.preferences.resolution();
        SceneSettings {
            output: OutputSize {
                width: resolution.width(),
                height: resolution.height(),
            },
            physics: true,
            liquid: self.preferences.liquid(),
            editing: self.mode,
        }
    }

    pub(crate) fn scene(&self) -> Scene {
        Scene {
            figures: self
                .cast
                .figures()
                .iter()
                .filter_map(|figure| {
                    let file = figure.cloth.model_file()?;
                    Some(FigureRecord {
                        name: figure.name.clone(),
                        model: file.path().to_path_buf(),
                        member: file.member().map(str::to_owned),
                        take: (*figure.take).clone(),
                        cloth: (**figure.cloth.cloth_settings()).clone(),
                        physics: figure.physics,
                    })
                })
                .collect(),
            camera: self.camera_motion().map(|camera| (*camera).clone()),
            look: (**self.look()).clone(),
            emitters: self
                .cast
                .emitters()
                .iter()
                .map(|track| (*track.motion).clone())
                .collect(),
            wind: (*self.cast.wind().motion).clone(),
            stage: self.cast.stage().and_then(|track| placed(&track.prop)),
            accessories: self
                .cast
                .items_of(PropKind::Accessory)
                .filter_map(|track| placed(&track.prop))
                .collect(),
            cameras: self
                .cast
                .items_of(PropKind::Camera)
                .map(|track| PlacedCamera {
                    name: track.prop.name.clone(),
                    record: record_of(&track.prop),
                })
                .collect(),
            sound: self.arrangement().clone(),
            reference: self.reference().video().cloned(),
            settings: self.scene_settings(),
        }
    }

    pub(super) fn clear_scene(&mut self) {
        if self.transport.is_playing() {
            self.transport.pause();
        }
        cancel(TICKING);
        let leaving: Vec<FigureId> = self.cast.figures().iter().map(|figure| figure.id).collect();
        {
            let mut stage = self.stage.lock();
            for id in leaving {
                stage.dismiss(id);
            }
            stage.release();
        }
        self.cast = Cast::default();
        self.subject = None;
        self.loading.queue.clear();
        self.loading.choices.clear();
        self.loading.members.clear();
        self.preparing.clear();
        self.controls.unfocus();
        self.timeline.pick(FxHashSet::default());
        self.film(None);
        self.install_look(Arc::default());
        self.install_reference(None);
        self.history.clear();
        self.undo_group = None;
        self.forget_modes();
        self.refinery.clear();
        self.go_to(0);
    }

    pub(super) fn adopt_settings(&mut self, settings: SceneSettings) {
        if let Some(resolution) = Resolution::new(settings.output.width, settings.output.height) {
            self.output.adopt(resolution);
        }
        self.set_physics(settings.physics);
        self.pouring.settings = settings.liquid;
        self.set_mode(settings.editing);
    }

    pub(super) fn install_scene(&mut self, scene: Scene, staged: Staged) {
        self.clear_scene();
        self.mode = scene.settings.editing;
        let Scene {
            camera,
            look,
            emitters,
            wind,
            sound,
            reference,
            settings,
            cameras,
            ..
        } = scene;
        self.film(camera.map(Arc::new));
        for StagedFigure {
            mut figure,
            prepared,
            take,
        } in staged.figures
        {
            let id = figure.id;
            figure.resheet(self.mode);
            self.stage.lock().add_figure(&figure, prepared);
            self.cast.add_figure(figure);
            self.load_cloth(id);
            self.survey(id);
            if !take.is_empty() {
                self.set_take(id, Arc::new(take));
            }
        }
        let props = staged
            .stage
            .map(|prop| (Subject::Stage, prop))
            .into_iter()
            .chain(
                staged
                    .accessories
                    .into_iter()
                    .map(|prop| (Subject::Item(prop.prop.id), prop)),
            );
        for (subject, StagedProp { prop, prepared }) in props {
            self.stage.lock().supply_prop(prop.id, prepared);
            self.put(subject, Some(SubjectMotion::Prop(Arc::new(prop))));
        }
        for PlacedCamera { name, record } in cameras {
            let mut prop = Prop::camera(name);
            prop.motion = record.motion;
            prop.take = Arc::new(record.take);
            self.put(
                Subject::Item(prop.id),
                Some(SubjectMotion::Prop(Arc::new(prop))),
            );
        }
        for mut emitter in emitters {
            emitter.id = self.cast.fresh_emitter();
            self.cast.place_emitter(Arc::new(emitter));
        }
        self.cast.set_wind(WindTrack::new(Arc::new(wind)));
        self.install_look(Arc::new(look));
        self.replace_arrangement(sound);
        self.install_reference(reference);
        self.adopt_settings(settings);
        self.history.clear();
        self.subject = None;
        self.refresh();
        self.stage.lock().reset_physics();
        self.reconcile_modes();
        let refusals: Vec<String> = staged
            .refused
            .iter()
            .map(|refused| wording::rejection(&refused.file, &refused.rejection).to_string())
            .collect();
        self.notice = (!refusals.is_empty()).then(|| Label::from(refusals.join("\n")));
    }
}

fn placed(prop: &Prop) -> Option<PlacedProp> {
    Some(PlacedProp {
        name: prop.name.clone(),
        source: prop.source.clone()?,
        record: record_of(prop),
    })
}

fn record_of(prop: &Prop) -> PropRecord {
    PropRecord {
        motion: prop.motion.clone(),
        take: (*prop.take).clone(),
    }
}
