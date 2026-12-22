use animator_assistant::{KeysAction, KeysCopy, KeysRequest, KeysSubject};
use animator_cast::Subject;
use animator_edit::{Change, Channel, Clip, Key, KeyId, Keyed};
use animator_motion::{CutKey, FollowKey, OutsideParent};
use animator_prop::Anchor;
use animator_sheet::Lane;
use rustc_hash::FxHashSet;
use serde_json::{Value as Json, json};

use super::items::attached;
use super::liquids::liquid_key;
use super::look::{curve_of, target_json};
use super::naming::CAMERA;
use super::{Outcome, ServeError, round};
use crate::animator::Animator;

impl Animator {
    pub(super) fn work_keys(&mut self, request: &KeysRequest) -> Outcome {
        let subject = self.keyed_subject(&request.subject)?;
        let Some(subject_motion) = self.motion_of(subject) else {
            return Ok(Json::Null);
        };
        let chosen: Vec<Key> = subject_motion
            .every_key()
            .into_iter()
            .filter(|key| {
                let id = key.id();
                request.span.covers(&id.lane, id.frame)
            })
            .collect();
        let ids = || chosen.iter().map(Key::id).collect::<FxHashSet<KeyId>>();
        let change = match request.action {
            KeysAction::Delete => Change::deleting(&subject_motion, &ids()),
            KeysAction::Shift(by) => Change::shifting(&subject_motion, &ids(), by),
            KeysAction::Curve(curve) => {
                let channels: &[Channel] = match subject {
                    Subject::Camera => &Channel::OF_CAMERAS,
                    _ => &Channel::OF_VALUES,
                };
                Change::bending(chosen.clone(), channels, curve)
            }
            KeysAction::Tag(tag) => Change::tagging(chosen.clone(), tag),
        };
        self.commit(subject, change);
        self.timeline.pick(FxHashSet::default());
        self.refresh();
        Ok(json!({ "keys": chosen.len() }))
    }

    pub(super) fn copy_keys_of(&mut self, copy: &KeysCopy) -> Outcome {
        let subject = self.keyed_subject(&copy.subject)?;
        let onto = match &copy.onto {
            Some(onto) => self.keyed_subject(onto)?,
            None => subject,
        };
        let (Some(motion), Some(target)) = (self.motion_of(subject), self.motion_of(onto)) else {
            return Ok(Json::Null);
        };
        let lifted: Vec<Key> = motion
            .every_key()
            .into_iter()
            .filter(|key| {
                let id = key.id();
                copy.span.covers(&id.lane, id.frame)
            })
            .collect();
        let parted = self.is_posed_by_parts(onto);
        let foreign: Vec<String> = lifted
            .iter()
            .filter(|key| !target.accepts(key.kind(), parted))
            .map(|key| lane_json(&key.id().lane).to_string())
            .collect::<std::collections::BTreeSet<String>>()
            .into_iter()
            .collect();
        if !foreign.is_empty() {
            return Err(ServeError::ForeignKeys {
                subject: self.subject_named(onto).unwrap_or_default(),
                kinds: foreign.join(", "),
            });
        }
        let count = lifted.len();
        let keys = Clip::lifted(lifted).laid_at(copy.at);
        self.lay(onto, keys);
        Ok(json!({ "keys": count }))
    }

    fn keyed_subject(&self, whose: &KeysSubject) -> Result<Subject, ServeError> {
        match whose {
            KeysSubject::Camera => Ok(Subject::Camera),
            KeysSubject::Look => Ok(Subject::Look),
            KeysSubject::Named(name) => self.subject_called(name),
        }
    }

    pub(super) fn key_entries(&self, keys: &[Key]) -> Vec<Json> {
        keys.iter().map(|key| key_entry(self, key)).collect()
    }
}

pub(super) fn lane_json(lane: &Lane) -> Json {
    match lane {
        Lane::Look(target) => target_json(target),
        Lane::Camera => json!(CAMERA),
        lane => json!(lane.name()),
    }
}

fn key_entry(look: &Animator, key: &Key) -> Json {
    match key {
        Key::Part(key) => json!({
            "lane": key.part.name(),
            "frame": key.frame,
            "tag": key.tag.name(),
        }),
        Key::Camera(key) => json!({
            "lane": CAMERA,
            "frame": key.frame,
            "curve": curve_of(key.interpolation.rotation),
        }),
        Key::Follow(key) => json!({
            "lane": FollowKey::TRACK,
            "frame": key.frame,
            "bone": key.anchor.as_ref().map(anchor_json),
        }),
        Key::Cut(key) => json!({
            "lane": CutKey::TRACK,
            "frame": key.frame,
            "camera": key.cut.item(),
        }),
        Key::OutsideParent(key) => json!({
            "lane": key.subject.name(),
            "frame": key.frame,
            "parent": match &key.parent {
                OutsideParent::Unset => Json::Null,
                OutsideParent::Ground => json!("ground"),
                OutsideParent::Bone(anchor) => anchor_json(anchor),
            },
        }),
        Key::Look(key) => json!({
            "lane": target_json(&key.target),
            "frame": key.frame,
            "value": look.look_key_value(key),
            "curve": curve_of(key.curve),
        }),
        Key::Fluid(key) => liquid_key(key),
        Key::Wind(key) => json!({
            "lane": key.setting.id(),
            "frame": key.frame,
            "value": round(key.value),
            "curve": curve_of(key.curve),
        }),
        Key::Prop(key) => json!({
            "lane": key.setting.id(),
            "frame": key.frame,
            "value": round(key.value),
            "curve": curve_of(key.curve),
        }),
        Key::Sound(key) => json!({
            "lane": key.setting.id(),
            "frame": key.frame,
            "value": round(key.value),
            "curve": curve_of(key.curve),
        }),
        Key::Anchor(key) => json!({
            "lane": "anchor",
            "frame": key.frame,
            "attachedTo": attached(key.anchor.as_ref()),
        }),
        Key::Switch(frame) => json!({
            "lane": "switches",
            "frame": frame.frame,
            "visible": frame.visible,
            "ik": frame
                .ik
                .iter()
                .map(|(bone, on)| json!({ "bone": bone, "on": on }))
                .collect::<Vec<Json>>(),
        }),
        Key::Bone(frame) => json!({ "lane": frame.bone, "frame": frame.frame }),
        Key::Morph(frame) => json!({ "lane": frame.morph, "frame": frame.frame }),
        Key::Outfit(key) => json!({
            "lane": key.material,
            "frame": key.frame,
            "shown": key.shown,
        }),
    }
}

fn anchor_json(anchor: &Anchor) -> Json {
    json!({ "figure": anchor.figure, "bone": anchor.bone })
}
