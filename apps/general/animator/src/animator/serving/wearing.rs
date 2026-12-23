use std::sync::Arc;

use animator_assistant::{
    BoneChange, HoldChange, OutfitChange, ParentChange, ParentTo, Resting, TakeOffChange, side_name,
};
use animator_body::Side;
use animator_cast::{Prop, Subject};
use animator_cloth::PhysicsMode;
use animator_edit::{Change, Key, Keyed};
use animator_garment::{Drape, Grip, Origin};
use animator_geometry::{Filter, PosedMesh, RestPose};
use animator_hold::{Hold, HoldId, HoldTarget, Holder};
use animator_inspector::TakeOff;
use animator_motion::{Mode, OutsideParent, OutsideParentKey, ParentSubject, Take};
use animator_wardrobe::{Outfit, ShownKey, Wardrobe};
use rikka_assist_steps::unknown;
use rikka_model::PartSlot;
use rikka_model::glam::{EulerRot, Quat, Vec3};
use rikka_model::mmd::{VmdBoneFrame, VmdInterpolation};
use rikka_model::{MaterialId, Model};
use serde_json::{Value as Json, json};

use super::{Outcome, ServeError};
use crate::animator::Animator;
use crate::animator::garments::{Order, Taken, Taking};
use crate::animator::subject_motion::SubjectMotion;

const PALM_REACH: f32 = 0.06;

fn garments_in(
    subject: &str,
    wardrobe: &Wardrobe,
    outfit: &Outfit,
    parts: &[PartSlot],
    materials: &[String],
) -> Result<Vec<String>, ServeError> {
    if wardrobe.is_empty() {
        return Err(ServeError::NoWardrobe {
            subject: subject.to_owned(),
        });
    }
    let mut names: Vec<String> = Vec::new();
    for part in parts {
        let worn = wardrobe.names_in(outfit, *part);
        if worn.is_empty() {
            return Err(ServeError::NothingWorn {
                subject: subject.to_owned(),
                part: part.id(),
            });
        }
        names.extend(worn.into_iter().map(str::to_owned));
    }
    for material in materials {
        names.push(garment_called(wardrobe, material)?);
    }
    names.sort_unstable();
    names.dedup();
    Ok(names)
}

fn garment_called(wardrobe: &Wardrobe, name: &str) -> Result<String, ServeError> {
    wardrobe
        .garments()
        .iter()
        .find(|garment| garment.name == name || garment.aliases.iter().any(|alias| alias == name))
        .map(|garment| garment.name.clone())
        .ok_or_else(|| {
            ServeError::Refused(unknown(
                "material",
                name,
                wardrobe
                    .garments()
                    .iter()
                    .map(|garment| garment.name.as_str()),
            ))
        })
}

fn spot_on(model: &Model, materials: &[MaterialId], share: Vec3) -> Option<Vec3> {
    let rest = RestPose::new(model);
    let corners: Vec<Vec3> = materials
        .iter()
        .flat_map(|material| {
            let posed = PosedMesh::new(&rest, Filter::Only(*material));
            posed
                .triangles()
                .iter()
                .flat_map(|triangle| posed.corners(triangle))
                .collect::<Vec<Vec3>>()
        })
        .collect();
    let least = corners.iter().copied().reduce(Vec3::min)?;
    let most = corners.iter().copied().reduce(Vec3::max)?;
    let wanted = least + (most - least) * share;
    corners.into_iter().min_by(|one, two| {
        one.distance_squared(wanted)
            .total_cmp(&two.distance_squared(wanted))
    })
}

impl Animator {
    pub(super) fn wear(&mut self, change: &OutfitChange) -> Outcome {
        let wearer = self.subject_called(&change.wearer)?;
        let worn = self.worn(wearer).ok_or_else(|| ServeError::NoWardrobe {
            subject: change.wearer.clone(),
        })?;
        let materials = garments_in(
            &change.wearer,
            &worn.wardrobe,
            &worn.take.outfit,
            &change.parts,
            &change.materials,
        )?;
        match change.frame {
            Some(frame) => {
                let keys = ShownKey::for_materials(&materials, frame, |_| change.shown)
                    .map(Key::Outfit)
                    .collect();
                self.lay(wearer, keys);
            }
            None => self.dress(wearer, |outfit| {
                outfit.keys.retain(|material| !materials.contains(material));
                for material in &materials {
                    outfit.rest(material, change.shown);
                }
            }),
        }
        Ok(json!({ "materials": materials }))
    }

    pub(super) fn taking_off(&self, change: &TakeOffChange) -> Result<Taking, ServeError> {
        let id = self.figure_called(&change.figure)?;
        let figure = self.cast.figure(id).ok_or(ServeError::NoFigures)?;
        let materials = garments_in(
            &change.figure,
            &figure.wardrobe,
            &figure.take.outfit,
            &change.parts,
            &change.materials,
        )?;
        let slot = match change.parts.first() {
            Some(part) => *part,
            None => PartSlot::guess(materials.iter().map(String::as_str)),
        };
        let order = Order {
            figure: id,
            materials,
            slot,
            origin: match change.copy {
                true => Origin::Copied,
                false => Origin::TakenOff,
            },
            at: self.frame_or_now(change.frame),
        };
        let drape = match change.how {
            Resting::Hang { .. } => Drape::Hang(Grip::for_slot(slot)),
            Resting::Lay { .. } => Drape::Lay,
            Resting::Drop => Drape::Drop,
        };
        self.taking(order, drape)
            .ok_or_else(|| ServeError::NoModelFile {
                figure: change.figure.clone(),
            })
    }

    pub(super) fn land_garment(
        &mut self,
        change: &TakeOffChange,
        order: Order,
        taken: Taken,
    ) -> Outcome {
        let on = |animator: &Animator, name: &str| {
            animator
                .cast
                .item_named(name)
                .map(|track| track.prop.id)
                .ok_or_else(|| {
                    ServeError::Refused(unknown(
                        "item",
                        name,
                        animator
                            .cast
                            .items()
                            .iter()
                            .map(|track| track.prop.name.as_str()),
                    ))
                })
        };
        let how = match &change.how {
            Resting::Hang { on: item } => TakeOff::HangOn(on(self, item)?),
            Resting::Lay { on: Some(item) } => TakeOff::LayOn(on(self, item)?),
            Resting::Lay { on: None } => TakeOff::LayOnFloor,
            Resting::Drop => TakeOff::Drop,
        };
        if let Some(name) = &change.name {
            self.free_name(name)?;
        }
        self.arrive_garment(order, how, taken, change.name.clone())
            .map(|item| json!({ "item": item }))
            .ok_or_else(|| ServeError::SubjectRemoved {
                name: change.figure.clone(),
            })
    }

    pub(super) fn set_parent(&mut self, change: &ParentChange) -> Outcome {
        let id = self.figure_called(&change.figure)?;
        let subject = match &change.bone {
            Some(bone) => {
                self.bone_called(&animator_assistant::BoneRef {
                    figure: change.figure.clone(),
                    bone: bone.clone(),
                })?;
                ParentSubject::Bone(bone.clone())
            }
            None => ParentSubject::Root,
        };
        let parent = match &change.to {
            ParentTo::Own => OutsideParent::Unset,
            ParentTo::Ground => OutsideParent::Ground,
            ParentTo::Bone(bone) => {
                let (holder, anchor) = self.bone_called(bone)?;
                if holder == id {
                    return Err(ServeError::OwnBone {
                        figure: change.figure.clone(),
                    });
                }
                OutsideParent::Bone(anchor)
            }
        };
        let frame = self.frame_or_now(change.frame);
        self.lay(
            Subject::Figure(id),
            vec![Key::OutsideParent(OutsideParentKey {
                subject,
                frame,
                parent,
            })],
        );
        Ok(Json::Null)
    }

    pub(super) fn grip_garment_of(&mut self, change: &HoldChange) -> Outcome {
        let (id, _) = self.human(&change.figure)?;
        let wearer_name = change.worn_by.as_ref().unwrap_or(&change.figure);
        let wearer = self.figure_called(wearer_name)?;
        let worn = self.cast.figure(wearer).ok_or(ServeError::NoFigures)?;
        if !self.physics {
            return Err(ServeError::PhysicsOff);
        }
        if worn.physics.mode != PhysicsMode::Mesh {
            return Err(ServeError::NoMesh {
                figure: wearer_name.clone(),
            });
        }
        let garment = garment_called(&worn.wardrobe, &change.garment)?;
        let materials: Vec<MaterialId> = worn.wardrobe.materials([garment.as_str()]).collect();
        let at = spot_on(&worn.model, &materials, change.at).ok_or_else(|| {
            ServeError::NothingToHold {
                garment: garment.clone(),
            }
        })?;
        let target = HoldTarget {
            figure: (wearer != id).then(|| worn.name.clone()),
            at,
            reach: change.reach.unwrap_or(PALM_REACH),
        };
        let from = self.frame_or_now(change.from);
        let mut hold = Hold::new(Holder::Hand(change.hand), target, from);
        hold.until = change.until;
        if let Some(ease) = change.ease {
            hold.ease = ease;
        }
        if hold.until.is_some_and(|until| until <= from) {
            return Err(ServeError::Refused(format!(
                "a hold from {from} ends after it, not at {}",
                hold.until.unwrap_or_default()
            )));
        }
        self.lay_hold(id, hold);
        Ok(json!({ "at": super::rounded(at) }))
    }

    pub(super) fn let_go(&mut self, figure: &str, hand: Side, frame: Option<u32>) -> Outcome {
        let id = self.figure_called(figure)?;
        let frame = self.frame_or_now(frame);
        let held: Vec<HoldId> = self
            .take_of(id)
            .holds
            .holding(frame)
            .filter(|(_, hold)| hold.hand() == Some(hand))
            .map(|(hold, _)| hold)
            .collect();
        if held.is_empty() {
            return Err(ServeError::NotHolding {
                figure: figure.to_owned(),
                hand: side_name(hand),
                frame,
            });
        }
        self.update::<Take>(Subject::Figure(id), |take| {
            for hold in held {
                take.holds.release(hold, frame);
            }
        });
        Ok(Json::Null)
    }

    pub(super) fn key_bones(&mut self, change: BoneChange) -> Outcome {
        let subject = self.subject_called(&change.subject)?;
        let take = match subject {
            Subject::Figure(id) => {
                let figure = self.cast.figure(id).ok_or(ServeError::NoFigures)?;
                for key in &change.keys {
                    let bone = figure.skeleton.named(&key.bone).ok_or_else(|| {
                        ServeError::UnknownBone {
                            subject: change.subject.clone(),
                            bone: key.bone.clone(),
                        }
                    })?;
                    if figure.keys_as_muscle(bone.node, self.mode()) {
                        return Err(ServeError::KeyedByParts {
                            name: change.subject.clone(),
                            bone: key.bone.clone(),
                        });
                    }
                }
                Arc::clone(&figure.take)
            }
            _ => {
                let prop = &self
                    .cast
                    .prop(subject)
                    .ok_or_else(|| ServeError::UnknownBone {
                        subject: change.subject.clone(),
                        bone: change
                            .keys
                            .first()
                            .map_or_else(String::new, |key| key.bone.clone()),
                    })?
                    .prop;
                for key in &change.keys {
                    if !prop.bone_names().any(|bone| bone == key.bone) {
                        return Err(ServeError::UnknownBone {
                            subject: change.subject.clone(),
                            bone: key.bone.clone(),
                        });
                    }
                }
                Arc::clone(&prop.take)
            }
        };
        let fresh = self.fresh_curves().bone();
        let keys = change
            .keys
            .into_iter()
            .map(|key| {
                let (translation, rotation) = take
                    .bones
                    .value_at(&key.bone, key.frame as f32)
                    .unwrap_or((Vec3::ZERO, Quat::IDENTITY));
                let standing = take.bones.key(&key.bone, key.frame);
                Key::Bone(VmdBoneFrame {
                    frame: key.frame,
                    translation: key.offset.unwrap_or(translation),
                    rotation: key.turn.map_or(rotation, |turn| {
                        Quat::from_euler(
                            EulerRot::YXZ,
                            turn.y.to_radians(),
                            turn.x.to_radians(),
                            turn.z.to_radians(),
                        )
                    }),
                    interpolation: match key.curve {
                        Some(curve) => VmdInterpolation {
                            x: curve,
                            y: curve,
                            z: curve,
                            rotation: curve,
                        },
                        None => standing.map_or(fresh, |standing| standing.interpolation),
                    },
                    physics_off: standing.is_some_and(|standing| standing.physics_off),
                    bone: key.bone,
                })
            })
            .collect();
        self.lay(subject, keys);
        Ok(Json::Null)
    }

    pub(super) fn clear_keys(&mut self, name: &str) -> Outcome {
        let subject = self.subject_called(name)?;
        let Some(motion) = self.motion_of(subject) else {
            return Ok(Json::Null);
        };
        let ids = motion.every_key().iter().map(Key::id).collect();
        self.commit(subject, Change::deleting(&motion, &ids));
        match motion {
            SubjectMotion::Take(take) if !take.holds.is_empty() => {
                self.update::<Take>(subject, |take| take.holds = Default::default());
            }
            SubjectMotion::Prop(prop) if !prop.take.holds.is_empty() => {
                self.update::<Prop>(subject, |prop| {
                    Arc::make_mut(&mut prop.take).holds = Default::default();
                });
            }
            _ => {}
        }
        Ok(Json::Null)
    }

    pub(super) fn is_posed_by_parts(&self, subject: Subject) -> bool {
        match subject {
            Subject::Figure(id) => {
                self.mode() == Mode::Easy
                    && self
                        .cast
                        .figure(id)
                        .is_some_and(animator_cast::Figure::is_human)
            }
            _ => false,
        }
    }
}
