use std::collections::BTreeMap;

use animator_cast::{Mode, Prop, Subject};
use animator_inspector::{ScreenEditing, ScreenRow};
use animator_motion::Part;
use animator_prop::{BuiltinModel, PropKind};
use animator_screen::Source;
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_tool::Reply;
use serde_json::{Value as Json, json};

use super::{round, rounded};
use crate::animator::Animator;

fn screen_json(row: &ScreenRow) -> Json {
    let mut shown = json!({
        "surface": row.surface,
        "shows": row.display.source.kind().name(),
    });
    match &row.display.source {
        Source::Off | Source::Mirror => {}
        Source::Camera(name) => shown["camera"] = json!(name),
        Source::Video(footage) => {
            shown["file"] = json!(footage.path);
            shown["startFrame"] = json!((footage.timing.start * FRAMES_PER_SECOND).round());
            shown["speed"] = json!(round(footage.timing.speed));
            shown["loop"] = json!(footage.timing.looping);
        }
        Source::Image(path) => shown["file"] = json!(path),
    }
    shown
}

impl Animator {
    pub(crate) fn describe_scene(&self) -> Reply {
        let transport = &self.transport;
        let handles = self.handles();
        let subject = match self.subject {
            Some(Subject::Figure(id)) => handles
                .iter()
                .find(|(_, candidate)| *candidate == id)
                .map_or(Json::Null, |(handle, _)| Json::from(handle.as_str())),
            Some(Subject::Camera) => Json::from("camera"),
            Some(Subject::Look) => Json::from("look"),
            Some(Subject::Emitter(_)) => Json::from("liquid"),
            Some(Subject::Wind) => Json::from("wind"),
            Some(Subject::Sound(id)) => self
                .cast
                .sound_track(id)
                .map_or(Json::Null, |track| Json::from(track.name())),
            Some(Subject::Stage) => Json::from("stage"),
            Some(subject @ Subject::Item(_)) => self
                .cast
                .prop(subject)
                .map_or(Json::Null, |track| Json::from(track.prop.name.as_str())),
            None => Json::Null,
        };
        let figures: Vec<Json> = handles
            .into_iter()
            .filter_map(|(handle, id)| {
                let figure = self.cast.figure(id)?;
                let bounds = figure.model.bounds();
                let keyed: BTreeMap<&str, Vec<u32>> = figure
                    .take
                    .human
                    .as_ref()
                    .map(|human| {
                        Part::ALL
                            .into_iter()
                            .filter(|part| !human.parts().keys(part).is_empty())
                            .map(|part| {
                                (
                                    part.name(),
                                    human
                                        .parts()
                                        .keys(&part)
                                        .iter()
                                        .map(|key| key.frame)
                                        .collect(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(json!({
                    "name": handle,
                    "humanoid": figure.is_human(),
                    "height": round(bounds.max.y - bounds.min.y),
                    "keyed": keyed,
                    "otherBoneKeys": figure.take.bones.all_keys().count(),
                }))
            })
            .collect();
        let view = self.stage.lock().current_shot();
        let orbit = view.orbit();
        let target = view.target();
        let film = self.camera_motion().unwrap_or_default();
        let camera_keys: Vec<u32> = film.keys().iter().map(|key| key.frame).collect();
        let cuts: Vec<Json> = film
            .cuts()
            .all_keys()
            .map(|key| json!({ "frame": key.frame, "camera": key.cut.item() }))
            .collect();
        Reply::json(&json!({
            "frame": transport.frame(),
            "fps": FRAMES_PER_SECOND,
            "lastFrame": transport.last_frame(),
            "playing": transport.is_playing(),
            "subject": subject,
            "mode": match self.mode {
                Mode::Easy => "easy",
                Mode::Detail => "detail",
            },
            "physics": self.physics,
            "output": {
                "width": self.output.resolution().width(),
                "height": self.output.resolution().height(),
            },
            "sound": self.cast.sound().tracks().iter().map(|track| json!({
                "name": track.name(),
                "clips": track.clips().len(),
                "muted": track.is_muted(),
                "solo": track.is_solo(),
                "spatial": track.placement().is_spatial(),
                "seconds": round(track.end() as f32),
            })).collect::<Vec<_>>(),
            "figures": figures,
            "stage": self.cast.stage().map(|track| self.describe_prop(&track.prop)),
            "accessories": self
                .cast
                .items_of(PropKind::Accessory)
                .map(|track| self.describe_prop(&track.prop))
                .collect::<Vec<Json>>(),
            "cameraItems": self
                .cast
                .items_of(PropKind::Camera)
                .map(|track| self.describe_prop(&track.prop))
                .collect::<Vec<Json>>(),
            "camera": {
                "keys": camera_keys,
                "cuts": cuts,
                "view": {
                    "target": rounded(target),
                    "yaw": round(orbit.yaw),
                    "elevation": round(orbit.elevation),
                    "distance": round(orbit.distance),
                    "roll": round(orbit.roll),
                    "fov": round(orbit.fov),
                },
            },
            "look": self.look_summary(),
        }))
    }

    fn describe_prop(&self, prop: &Prop) -> Json {
        let frame = self.transport.frame() as f32;
        let levels = prop.motion.levels_at(frame);
        let keyed: BTreeMap<&str, Vec<u32>> = prop
            .kind
            .settings()
            .iter()
            .filter(|setting| !prop.motion.tracks().keys(setting).is_empty())
            .map(|setting| {
                let frames = prop.motion.tracks().keys(setting).iter();
                (setting.id(), frames.map(|key| key.frame).collect())
            })
            .collect();
        let mut described = json!({
            "name": prop.name,
            "position": rounded(levels.position()),
            "rotation": [round(levels.pitch), round(levels.yaw), round(levels.roll)],
            "keyed": keyed,
        });
        match prop.kind {
            PropKind::Camera => described["fov"] = json!(round(levels.fov)),
            PropKind::Stage | PropKind::Accessory => {
                described["scale"] = json!(round(levels.scale));
                described["visible"] = json!(levels.visible);
                described["boneKeys"] = json!(prop.take.bones.all_keys().count());
                described["morphKeys"] = json!(prop.take.morphs.all_keys().count());
            }
        }
        if let Some(BuiltinModel::Board(board)) = prop.builtin_model() {
            described["board"] = json!({
                "width": round(board.width),
                "height": round(board.height),
            });
        }
        if let Some(garment) = prop.garment_source() {
            described["garment"] = json!({
                "mode": match garment.drape {
                    animator_garment::Drape::Hang(_) => "hang",
                    animator_garment::Drape::Lay => "lay",
                    animator_garment::Drape::Drop => "drop",
                },
                "copy": garment.origin == animator_garment::Origin::Copied,
                "hangPoint": garment.hang.map(rounded),
            });
        }
        let screens = ScreenEditing::screens_of(self, prop.role());
        if !screens.is_empty() {
            described["screens"] = screens.iter().map(screen_json).collect();
        }
        if prop.kind.attaches() {
            described["attachedTo"] = prop
                .motion
                .anchor_at(frame)
                .map_or(Json::Null, super::keys::holder_json);
            described["attachmentKeys"] = prop
                .motion
                .anchors()
                .keys(&())
                .iter()
                .map(|key| key.frame)
                .collect();
        }
        described
    }
}
