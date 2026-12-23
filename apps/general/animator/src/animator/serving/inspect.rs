use std::collections::BTreeMap;

use animator_assistant::{Aspect, InspectRequest, MOST_KEYS};
use animator_cast::{FigureId, Subject};
use animator_edit::{Key, KeyId, Keyed};
use animator_sheet::Lane;
use rikka_model::PartSlot;
use rikka_tool::Reply;
use serde_json::{Map, Value as Json, json};

use super::{Outcome, ServeError, ToolResult};
use crate::animator::Animator;

const SOUND: &str = "sound";

fn merged(described: &mut Map<String, Json>, more: Json) {
    if let Json::Object(more) = more {
        described.extend(more);
    }
}

fn refused(subject: &str, aspect: &str) -> ServeError {
    ServeError::Refused(format!("\"{subject}\" has no `{aspect}` to read"))
}

impl Animator {
    pub(super) fn inspect(&mut self, request: &InspectRequest) -> ToolResult {
        let frame = self.frame_or_now(request.frame);
        if request.subject == SOUND && self.subject_called(SOUND).is_err() {
            return Ok(Reply::json(&self.read_sound(frame)));
        }
        let subject = self.subject_called(&request.subject)?;
        let mut described = Map::from_iter([
            ("subject".to_owned(), json!(request.subject)),
            ("frame".to_owned(), json!(frame)),
        ]);
        let aspects = match request.aspects.is_empty() {
            true => {
                merged(&mut described, self.gist_of(subject, frame));
                self.usual_aspects(subject)
            }
            false => request.aspects.clone(),
        };
        for aspect in aspects {
            self.read_aspect(&mut described, subject, &request.subject, aspect, frame)?;
        }
        Ok(Reply::json(&Json::Object(described)))
    }

    fn gist_of(&self, subject: Subject, frame: u32) -> Json {
        match subject {
            Subject::Stage | Subject::Item(_) => self
                .cast
                .prop(subject)
                .map_or(Json::Null, |track| self.describe_prop(&track.prop, frame)),
            Subject::Emitter(id) => self
                .cast
                .emitter(id)
                .map_or(Json::Null, |emitter| self.describe_liquid(emitter, frame)),
            Subject::Wind => self.read_wind(frame),
            Subject::Camera => self.read_camera(frame),
            Subject::Sound(id) => self.cast.sound_track(id).map_or(Json::Null, |track| {
                super::sound::describe_track(track, frame)
            }),
            Subject::Figure(_) | Subject::Look => Json::Null,
        }
    }

    fn usual_aspects(&self, subject: Subject) -> Vec<Aspect> {
        match subject {
            Subject::Figure(_) if self.is_posed_by_parts(subject) => vec![Aspect::Pose],
            Subject::Figure(_) => vec![Aspect::Bones, Aspect::Keys],
            Subject::Stage | Subject::Item(_) => self.prop_aspects(subject),
            Subject::Emitter(_) | Subject::Camera | Subject::Look => vec![Aspect::Keys],
            Subject::Wind | Subject::Sound(_) => Vec::new(),
        }
    }

    fn prop_aspects(&self, subject: Subject) -> Vec<Aspect> {
        let Some(track) = self.cast.prop(subject) else {
            return Vec::new();
        };
        let prop = &track.prop;
        let dresses = prop.garment_source().is_none() && prop.wardrobe.garments().len() > 1;
        [
            prop.bone_names().next().map(|_| Aspect::Bones),
            dresses.then_some(Aspect::Outfit),
            Some(Aspect::Keys),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn read_aspect(
        &mut self,
        described: &mut Map<String, Json>,
        subject: Subject,
        name: &str,
        aspect: Aspect,
        frame: u32,
    ) -> Result<(), ServeError> {
        let figure = || match subject {
            Subject::Figure(id) => Some(id),
            _ => None,
        };
        match aspect {
            Aspect::Pose => {
                figure().ok_or_else(|| refused(name, "pose"))?;
                merged(described, self.read_figure(name, frame)?);
            }
            Aspect::Cloth => {
                figure().ok_or_else(|| refused(name, "cloth"))?;
                described.insert("cloth".to_owned(), self.read_cloth(name)?);
            }
            Aspect::Bones => {
                described.insert("bones".to_owned(), self.read_bones(subject, name)?);
            }
            Aspect::Outfit => {
                described.insert("outfit".to_owned(), self.read_outfit(subject, name, frame)?);
            }
            Aspect::Holds => {
                let id = figure().ok_or_else(|| refused(name, "holds"))?;
                described.insert("holds".to_owned(), self.read_holds(id));
            }
            Aspect::Keys => merged(described, self.read_keys(subject, frame)),
        }
        Ok(())
    }

    fn read_bones(&self, subject: Subject, name: &str) -> Outcome {
        Ok(match subject {
            Subject::Figure(id) => {
                let figure = self.cast.figure(id).ok_or(ServeError::NoFigures)?;
                figure
                    .skeleton
                    .bones()
                    .iter()
                    .map(|bone| bone.name.as_str())
                    .collect()
            }
            _ => self
                .cast
                .prop(subject)
                .ok_or_else(|| refused(name, "bones"))?
                .prop
                .bone_names()
                .collect(),
        })
    }

    fn read_outfit(&self, subject: Subject, name: &str, frame: u32) -> Outcome {
        let worn = match subject {
            Subject::Figure(_) | Subject::Stage | Subject::Item(_) => self.worn(subject),
            _ => None,
        }
        .ok_or_else(|| refused(name, "outfit"))?;
        let outfit = &worn.take.outfit;
        Ok(worn
            .wardrobe
            .parts(outfit)
            .iter()
            .map(|part| {
                let named = |wanted: &dyn Fn(&str) -> bool| -> Vec<&str> {
                    part.garments
                        .iter()
                        .map(|garment| garment.name.as_str())
                        .filter(|name| wanted(name))
                        .collect()
                };
                let mut described = json!({
                    "part": PartSlot::id(part.slot),
                    "materials": named(&|_| true),
                });
                for (state, names) in [
                    (
                        "hidden",
                        named(&|name| !outfit.is_shown(name, frame as f32)),
                    ),
                    ("keyed", named(&|name| outfit.is_keyed(name))),
                ] {
                    if !names.is_empty() {
                        described[state] = json!(names);
                    }
                }
                described
            })
            .collect())
    }

    fn read_holds(&self, id: FigureId) -> Json {
        self.take_of(id)
            .holds
            .iter()
            .map(|hold| {
                json!({
                    "hand": hold.hand().map(animator_assistant::side_name),
                    "worn_by": hold.target.figure,
                    "at": super::rounded(hold.target.at),
                    "reach": super::round(hold.target.reach),
                    "from": hold.from,
                    "until": hold.until,
                    "ease": hold.ease,
                })
            })
            .collect()
    }

    fn read_keys(&self, subject: Subject, frame: u32) -> Json {
        let mut keys: Vec<Key> = self
            .motion_of(subject)
            .map(|motion| motion.every_key())
            .unwrap_or_default();
        keys.sort_by_key(Key::frame);
        if keys.len() <= MOST_KEYS {
            return json!({ "keys": self.key_entries(&keys) });
        }
        let mut lanes: BTreeMap<Lane, (usize, u32, u32)> = BTreeMap::new();
        for key in &keys {
            let KeyId { lane, frame } = key.id();
            let (count, _, last) = lanes.entry(lane).or_insert((0, frame, frame));
            *count += 1;
            *last = frame;
        }
        let from = keys.partition_point(|key| key.frame() < frame);
        let shown = &keys[from..keys.len().min(from + MOST_KEYS)];
        json!({
            "lanes": lanes
                .into_iter()
                .map(|(lane, (count, first, last))| json!({
                    "lane": super::keys::lane_json(&lane),
                    "keys": count,
                    "first": first,
                    "last": last,
                }))
                .collect::<Vec<Json>>(),
            "keys": self.key_entries(shown),
            "more": keys.len() - from - shown.len(),
        })
    }
}
