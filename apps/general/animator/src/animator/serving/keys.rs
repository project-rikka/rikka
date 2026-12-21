use std::sync::Arc;

use animator_assistant::{KeysAction, KeysRequest, KeysSubject};
use animator_cast::Subject;
use animator_edit::{Change, Channel, Key, KeyId};
use animator_motion::{CutKey, FollowKey, OutsideParent, Part};
use animator_prop::{Anchor, Holder};
use rikka_tool::Reply;
use rustc_hash::FxHashSet;
use serde_json::{Value as Json, json};

use super::look::{curve_of, target_json};
use super::{ServeError, ToolResult};
use crate::animator::Animator;
use crate::animator::subject_motion::SubjectMotion;

impl Animator {
    pub(super) fn work_keys(&mut self, request: &KeysRequest) -> ToolResult {
        let (subject, subject_motion, keys) = self.keys_of(&request.subject)?;
        let chosen: Vec<Key> = keys
            .into_iter()
            .filter(|key| {
                let id = key.id();
                request.covers(&id.lane, id.frame)
            })
            .collect();
        let ids = || chosen.iter().map(Key::id).collect::<FxHashSet<KeyId>>();
        let change = match request.action {
            KeysAction::List => return Ok(listing(self, &chosen)),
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
        let count = chosen.len();
        if change.is_empty() {
            return Ok(Reply::new(match count {
                0 => "No keys matched; nothing changed.",
                _ => "The keys already match; nothing changed.",
            }));
        }
        self.commit(subject, change);
        self.timeline.pick(FxHashSet::default());
        self.refresh();
        Ok(Reply::new(match count {
            0 => "No keys matched; nothing changed.".to_owned(),
            1 => "1 key changed.".to_owned(),
            more => format!("{more} keys changed."),
        }))
    }

    fn keys_of(
        &self,
        whose: &KeysSubject,
    ) -> Result<(Subject, SubjectMotion, Vec<Key>), ServeError> {
        Ok(match whose {
            KeysSubject::Figure(name) => {
                let id = self.figure_called(name)?;
                let take = self.take_of(id);
                let keys = take
                    .human
                    .as_ref()
                    .map(|human| {
                        Part::ALL
                            .into_iter()
                            .flat_map(|part| {
                                human.parts().keys(&part).iter().cloned().map(Key::Part)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                (
                    Subject::Figure(id),
                    SubjectMotion::Take(Arc::clone(&take)),
                    keys,
                )
            }
            KeysSubject::Camera => {
                let film = self.camera_motion().unwrap_or_default();
                let keys = film
                    .keys()
                    .iter()
                    .copied()
                    .map(Key::Camera)
                    .chain(film.follows().all_keys().cloned().map(Key::Follow))
                    .chain(film.cuts().all_keys().cloned().map(Key::Cut))
                    .collect();
                (Subject::Camera, SubjectMotion::Camera(film), keys)
            }
            KeysSubject::Look => {
                let motion = std::sync::Arc::clone(self.look());
                let keys = motion.tracks().all_keys().cloned().map(Key::Look).collect();
                (Subject::Look, SubjectMotion::Look(motion), keys)
            }
        })
    }
}

fn listing(look: &Animator, chosen: &[Key]) -> Reply {
    let mut sorted: Vec<&Key> = chosen.iter().collect();
    sorted.sort_by_key(|key| key.frame());
    let entries: Vec<Json> = sorted.into_iter().map(|key| key_entry(look, key)).collect();
    Reply::json(&json!({ "keys": entries }))
}

fn key_entry(look: &Animator, key: &Key) -> Json {
    match key {
        Key::Part(key) => json!({
            "lane": key.part.name(),
            "frame": key.frame,
            "tag": key.tag.name(),
        }),
        Key::Camera(key) => json!({
            "lane": "camera",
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
            "lane": "outsideParent",
            "subject": key.subject.name(),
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
        Key::Fluid(key) => json!({
            "lane": key.setting.id(),
            "frame": key.frame,
            "curve": curve_of(key.curve),
        }),
        Key::Wind(key) => json!({
            "lane": key.setting.id(),
            "frame": key.frame,
            "value": key.value,
            "curve": curve_of(key.curve),
        }),
        Key::Prop(key) => json!({
            "lane": key.setting.id(),
            "frame": key.frame,
            "value": key.value,
            "curve": curve_of(key.curve),
        }),
        Key::Sound(key) => json!({
            "lane": key.setting.id(),
            "frame": key.frame,
            "value": key.value,
            "curve": curve_of(key.curve),
        }),
        Key::Anchor(key) => json!({
            "lane": "anchor",
            "frame": key.frame,
            "attachedTo": key.anchor.as_ref().map(holder_json),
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
            "lane": "outfit",
            "material": key.material,
            "frame": key.frame,
            "shown": key.shown,
        }),
    }
}

fn anchor_json(anchor: &Anchor) -> Json {
    json!({ "figure": anchor.figure, "bone": anchor.bone })
}

pub(super) fn holder_json(holder: &Holder) -> Json {
    match holder {
        Holder::Figure(anchor) => anchor_json(anchor),
        Holder::Item(anchor) => json!({ "item": anchor.item, "bone": anchor.bone }),
    }
}
