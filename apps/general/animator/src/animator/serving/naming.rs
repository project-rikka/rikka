use animator_assistant::BoneRef;
use animator_cast::{FigureId, PropRole, Subject};
use animator_fluid::EmitterId;
use animator_prop::Anchor;
use rikka_assist_steps::unknown;

use super::ServeError;
use crate::animator::Animator;

pub(super) const CAMERA: &str = "camera";
pub(super) const LOOK: &str = "look";
pub(super) const WIND: &str = "wind";
pub(super) const STAGE: &str = "stage";

impl Animator {
    pub(super) fn handles(&self) -> Vec<(String, FigureId)> {
        let figures = self.cast.figures();
        rikka_assist::handles(figures.iter().map(|figure| figure.name.clone()))
            .into_iter()
            .zip(figures.iter().map(|figure| figure.id))
            .collect()
    }

    pub(super) fn figure_called(&self, name: &str) -> Result<FigureId, ServeError> {
        let handles = self.handles();
        if let Some((_, id)) = handles.iter().find(|(handle, _)| handle == name) {
            return Ok(*id);
        }
        match handles.is_empty() {
            true => Err(ServeError::NoFigures),
            false => Err(ServeError::Refused(unknown(
                "figure",
                name,
                handles.iter().map(|(handle, _)| handle.as_str()),
            ))),
        }
    }

    pub(super) fn subject_named(&self, subject: Subject) -> Option<String> {
        Some(match subject {
            Subject::Camera => CAMERA.to_owned(),
            Subject::Look => LOOK.to_owned(),
            Subject::Wind => WIND.to_owned(),
            Subject::Stage => STAGE.to_owned(),
            Subject::Figure(id) => self.handles().into_iter().find(|(_, held)| *held == id)?.0,
            Subject::Item(_) => self.cast.prop(subject)?.prop.name.clone(),
            Subject::Emitter(id) => self.cast.emitter(id)?.name.clone(),
            Subject::Sound(id) => self.cast.sound_track(id)?.name().to_owned(),
        })
    }

    pub(super) fn subject_called(&self, name: &str) -> Result<Subject, ServeError> {
        let named: Vec<(String, Subject)> = self
            .cast
            .subjects()
            .into_iter()
            .filter_map(|subject| Some((self.subject_named(subject)?, subject)))
            .collect();
        named
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, subject)| *subject)
            .ok_or_else(|| {
                ServeError::Refused(unknown(
                    "subject",
                    name,
                    named.iter().map(|(held, _)| held.as_str()),
                ))
            })
    }

    pub(super) fn item_called(&self, name: &str) -> Result<PropRole, ServeError> {
        if name == STAGE && self.cast.stage().is_some() {
            return Ok(PropRole::Stage);
        }
        if let Some(track) = self.cast.item_named(name) {
            return Ok(PropRole::Item(track.prop.id));
        }
        let held = self.cast.stage().map(|_| STAGE).into_iter().chain(
            self.cast
                .items()
                .iter()
                .map(|track| track.prop.name.as_str()),
        );
        Err(ServeError::Refused(unknown("item", name, held)))
    }

    pub(super) fn liquid_called(&self, name: &str) -> Result<EmitterId, ServeError> {
        let emitters = self.cast.emitters();
        emitters
            .iter()
            .find(|track| track.motion.name == name)
            .map(|track| track.motion.id)
            .ok_or_else(|| {
                ServeError::Refused(unknown(
                    "liquid",
                    name,
                    emitters.iter().map(|track| track.motion.name.as_str()),
                ))
            })
    }

    pub(super) fn free_name(&self, name: &str) -> Result<(), ServeError> {
        let taken =
            [CAMERA, LOOK, WIND, STAGE].contains(&name) || self.subject_called(name).is_ok();
        match taken {
            true => Err(ServeError::NameTaken {
                name: name.to_owned(),
            }),
            false => Ok(()),
        }
    }

    pub(super) fn bone_called(&self, bone: &BoneRef) -> Result<(FigureId, Anchor), ServeError> {
        let id = self.figure_called(&bone.figure)?;
        let figure = self.cast.figure(id).ok_or(ServeError::NoFigures)?;
        if figure.skeleton.find(&bone.bone).is_none() {
            return Err(ServeError::UnknownBone {
                subject: bone.figure.clone(),
                bone: bone.bone.clone(),
            });
        }
        let anchor = Anchor {
            figure: figure.name.clone(),
            bone: bone.bone.clone(),
        };
        Ok((id, anchor))
    }
}
