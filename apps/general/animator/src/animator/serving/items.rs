use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use animator_assistant::{HolderRef, ItemStep};
use animator_cast::{Prop, PropRole};
use animator_inspector::PropEditing;
use animator_prop::{Board, BuiltinModel, Holder, PropKind, PropLevels, PropSetting};
use rikka_model::mmd::VmdCurve;
use serde_json::{Value as Json, json};

use super::{Outcome, ServeError};
use crate::animator::Animator;
use crate::arrival::Media;

const VIEWED_FROM: f32 = 3.0;

fn placed(mut levels: PropLevels, given: &[(PropSetting, f32)]) -> PropLevels {
    for (setting, value) in given {
        levels.set(*setting, *value);
    }
    levels
}

fn is_placed(given: &[(PropSetting, f32)]) -> bool {
    given
        .iter()
        .any(|(setting, _)| !matches!(setting, PropSetting::Fov))
}

impl Animator {
    pub(super) fn change_item(
        &mut self,
        step: ItemStep,
        media: &BTreeMap<PathBuf, Media>,
    ) -> Outcome {
        match step {
            ItemStep::AddCamera { name, levels } => {
                self.free_name(&name)?;
                let viewed = self.viewing_levels();
                let standing = match is_placed(&levels) {
                    true => PropLevels {
                        fov: viewed.fov,
                        ..PropLevels::default()
                    },
                    false => viewed,
                };
                let mut camera = Prop::camera(name);
                camera.motion.levels = placed(standing, &levels);
                self.arrive_item(camera);
                Ok(Json::Null)
            }
            ItemStep::AddBoard {
                name,
                width,
                height,
                levels,
            } => {
                self.free_name(&name)?;
                let fresh = Board::default();
                let board = Board {
                    width: width.unwrap_or(fresh.width),
                    height: height.unwrap_or(fresh.height),
                };
                let standing = match is_placed(&levels) {
                    true => PropLevels::default(),
                    false => self.facing_view(VIEWED_FROM),
                };
                self.arrive_builtin(BuiltinModel::Board(board), &name, placed(standing, &levels));
                Ok(Json::Null)
            }
            ItemStep::Set {
                item,
                name,
                width,
                height,
                levels,
                frame,
                curve,
            } => {
                let role = self.item_called(&item)?;
                self.set_item(role, &item, (width, height), &levels, frame, curve)?;
                match name {
                    Some(name) => self.rename_called(role, &item, name),
                    None => Ok(Json::Null),
                }
            }
            ItemStep::Attach { item, to, frame } => self.attach_item(&item, &to, frame),
            ItemStep::Screen { item, change } => self.show_screen(&item, &change, media),
            ItemStep::Remove { item } => {
                let role = self.item_called(&item)?;
                self.replace(role.subject(), None);
                Ok(Json::Null)
            }
        }
    }

    pub(super) fn prop_in(&self, role: PropRole, name: &str) -> Result<Arc<Prop>, ServeError> {
        self.cast
            .prop(role.subject())
            .map(|track| Arc::clone(&track.prop))
            .ok_or_else(|| ServeError::SubjectRemoved {
                name: name.to_owned(),
            })
    }

    fn set_item(
        &mut self,
        role: PropRole,
        item: &str,
        (width, height): (Option<f32>, Option<f32>),
        levels: &[(PropSetting, f32)],
        frame: Option<u32>,
        curve: Option<VmdCurve>,
    ) -> Result<(), ServeError> {
        let prop = self.prop_in(role, item)?;
        if let Some((setting, _)) = levels
            .iter()
            .find(|(setting, _)| !prop.kind.settings().contains(setting))
        {
            return Err(ServeError::NoSetting {
                item: item.to_owned(),
                setting: setting.id(),
            });
        }
        if width.is_some() || height.is_some() {
            let Some(BuiltinModel::Board(board)) = prop.builtin_model() else {
                return Err(ServeError::NotBoard {
                    item: item.to_owned(),
                });
            };
            let resized = Board {
                width: width.unwrap_or(board.width),
                height: height.unwrap_or(board.height),
            };
            self.resize_board(role, resized);
        }
        self.set_values(role, levels, frame, curve);
        Ok(())
    }

    fn rename_called(&mut self, role: PropRole, item: &str, name: String) -> Outcome {
        if role == PropRole::Stage {
            return Err(ServeError::StageName);
        }
        if name != item {
            self.free_name(&name)?;
            self.rename_prop(role, &name);
        }
        Ok(Json::Null)
    }

    fn attach_item(&mut self, item: &str, to: &HolderRef, frame: Option<u32>) -> Outcome {
        let role = self.item_called(item)?;
        let PropRole::Item(id) = role else {
            return Err(ServeError::StageAttached);
        };
        let (holder, fitted) = match to {
            HolderRef::World => (None, None),
            HolderRef::Bone(bone) => (Some(Holder::Figure(self.bone_called(bone)?.1)), None),
            HolderRef::Hand { figure, side } => {
                let figure_id = self.figure_called(figure)?;
                let at = self.frame_or_now(frame);
                let (holder, levels) =
                    self.hand_placement(id, figure_id, *side, at)
                        .ok_or_else(|| ServeError::NoHand {
                            figure: figure.clone(),
                        })?;
                (Some(holder), Some(levels))
            }
            HolderRef::Item { item: on, bone } => {
                let on_role = self.item_called(on)?;
                let held = self.prop_in(on_role, on)?;
                if on_role == PropRole::Stage {
                    return Err(ServeError::StageAttached);
                }
                if let Some(bone) = bone
                    && !held.bone_names().any(|known| known == bone)
                {
                    return Err(ServeError::UnknownBone {
                        subject: on.clone(),
                        bone: bone.clone(),
                    });
                }
                (Some(Holder::item(on.clone(), bone.clone())), None)
            }
        };
        if let Some(holder) = &holder {
            self.cast.admits(id, holder)?;
        }
        self.anchor_prop(role, holder, frame);
        if let Some(levels) = fitted {
            self.set_values(role, &levels, frame, None);
        }
        Ok(Json::Null)
    }

    pub(super) fn camera_item(&self, name: &str) -> Result<(), ServeError> {
        match self.cast.item_named(name) {
            Some(track) if track.prop.kind == PropKind::Camera => Ok(()),
            Some(_) => Err(ServeError::NotCamera {
                name: name.to_owned(),
            }),
            None => Err(ServeError::Refused(rikka_assist_steps::unknown(
                "camera item",
                name,
                self.camera_names().iter().map(String::as_str),
            ))),
        }
    }
}

pub(super) fn attached(holder: Option<&Holder>) -> Json {
    holder.map_or(Json::Null, |holder| match holder {
        Holder::Figure(anchor) => json!({ "figure": anchor.figure, "bone": anchor.bone }),
        Holder::Item(anchor) => json!({ "item": anchor.item, "bone": anchor.bone }),
    })
}
