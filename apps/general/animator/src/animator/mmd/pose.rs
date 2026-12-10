use animator_inspector::MorphEditing;
use std::path::PathBuf;
use std::sync::Arc;

use animator_cast::{Mode, Subject};
use animator_stage::Local;
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, Filter};
use rikka_model::CoordinateSystem;
use rikka_model::mmd::{Vpd, VpdBone, VpdMorph};

use crate::animator::Animator;
use crate::wording;

const EXTENSION: &str = "vpd";
const UNIT: f32 = 1.0;
const NOTICED: f32 = 1e-4;

fn filter() -> Filter {
    Filter::named(tr!("animator.mmd.pose.files").to_string()).pattern(format!("*.{EXTENSION}"))
}

impl Animator {
    pub(crate) fn can_pose(&self) -> bool {
        matches!(self.subject, Some(Subject::Figure(_))) && !self.transport.is_playing()
    }

    pub(crate) fn choose_pose(&self) {
        let chooser = Chooser::open(tr!("animator.mmd.pose.load_title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.add.accept").to_string())
            .filter(filter());
        self.run_chooser(chooser, |animator, paths| {
            if let Some(path) = paths.into_iter().next() {
                animator.read_pose(path);
            }
        });
    }

    fn read_pose(&mut self, path: PathBuf) {
        spawn_blocking(
            move || {
                let bytes = std::fs::read(&path)
                    .map_err(|error| wording::pose_unreadable(&path, &error.to_string()))?;
                Vpd::read(&bytes, CoordinateSystem::CANONICAL, UNIT)
                    .map_err(|error| wording::pose_unreadable(&path, &error.to_string()))
            },
            |animator: &mut Animator, read: Result<Vpd, Label>| match read {
                Ok(pose) => animator.apply_pose(&pose),
                Err(notice) => animator.notice = Some(notice),
            },
        );
    }

    fn apply_pose(&mut self, pose: &Vpd) {
        let Some(Subject::Figure(id)) = self.subject else {
            return;
        };
        if self.mode == Mode::Easy {
            self.set_mode(Mode::Detail);
        }
        let Some(figure) = self.cast.figure(id) else {
            return;
        };
        let skeleton = Arc::clone(&figure.skeleton);
        let held: Vec<(usize, Local)> = pose
            .bones
            .iter()
            .filter_map(|bone| {
                let index = skeleton.find(&bone.name)?;
                skeleton.bone(index).filter(|found| found.editable())?;
                Some((
                    index,
                    Local {
                        translation: bone.translation,
                        rotation: bone.rotation,
                    },
                ))
            })
            .collect();
        self.hold_bones(id, held);
        if !pose.morphs.is_empty() {
            self.express(|faces, weights| {
                for morph in &pose.morphs {
                    if let Some(name) = faces.resolve(&morph.name) {
                        weights.set(name, morph.weight.clamp(0.0, 1.0));
                    }
                }
            });
        }
    }

    pub(crate) fn save_pose(&self) {
        let Some(Subject::Figure(id)) = self.subject else {
            return;
        };
        let Some(figure) = self.cast.figure(id) else {
            return;
        };
        let chosen = self.timeline.chosen_bones(&figure.skeleton);
        let bones: Vec<usize> = match chosen.is_empty() {
            true => (0..figure.skeleton.bones().len())
                .filter(|index| {
                    figure
                        .skeleton
                        .bone(*index)
                        .is_some_and(|bone| bone.editable())
                })
                .collect(),
            false => chosen,
        };
        let frame = self.transport.frame();
        let bones: Vec<VpdBone> = {
            let stage = self.stage.lock();
            bones
                .into_iter()
                .filter_map(|index| {
                    let bone = figure.skeleton.bone(index)?;
                    let local = stage.local_at(id, frame, &figure.take, index, &bone.name);
                    Some(VpdBone {
                        name: bone.name.clone(),
                        translation: local.translation,
                        rotation: local.rotation,
                    })
                })
                .collect()
        };
        let pose = Vpd {
            model: figure.name.clone(),
            bones,
            morphs: self
                .morphs_now()
                .map(|(weights, _)| {
                    weights
                        .iter()
                        .filter(|(_, weight)| weight.abs() > NOTICED)
                        .map(|(name, weight)| VpdMorph {
                            name: name.to_owned(),
                            weight,
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        let bytes = pose.to_bytes(CoordinateSystem::CANONICAL, UNIT);
        let chooser = Chooser::save(tr!("animator.mmd.pose.save_title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.mmd.pose.save").to_string())
            .current_name(format!("{}.{EXTENSION}", figure.name))
            .filter(filter());
        self.run_chooser(chooser, move |_, paths| {
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let path = rikka_fs::with_extension(&path, EXTENSION);
            let bytes = bytes.clone();
            spawn_blocking(
                move || {
                    rikka_fs::replace(&path, &bytes)
                        .map_err(|error| wording::pose_unwritable(&path, &error.to_string()))
                },
                |animator: &mut Animator, written: Result<(), Label>| {
                    if let Err(notice) = written {
                        animator.notice = Some(notice);
                    }
                },
            );
        });
    }
}
