use std::collections::BTreeMap;

use animator_cast::Prop;
use animator_inspector::{ScreenEditing, ScreenRow};
use animator_motion::{Mode, Part};
use animator_prop::{BuiltinModel, PropKind};
use animator_screen::{Source, SourceKind};
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_tool::Reply;
use serde_json::{Value as Json, json};

use super::camera::shot_json;
use super::{frames_json, round, rounded};
use crate::animator::Animator;

fn screen_json(row: &ScreenRow) -> Json {
    let mut shown = json!({
        "surface": row.surface,
        "shows": match row.display.source.kind() {
            SourceKind::Image => "picture",
            kind => kind.name(),
        },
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
    pub(super) fn describe_scene(&self) -> Reply {
        let transport = &self.transport;
        let handles = self.handles();
        let subject = self.subject.and_then(|subject| self.subject_named(subject));
        let frame = transport.frame();
        let figures: Vec<Json> = handles
            .into_iter()
            .filter_map(|(handle, id)| {
                let figure = self.cast.figure(id)?;
                let bounds = figure.model.bounds();
                let keyed: BTreeMap<&str, Json> = figure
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
                                    frames_json(
                                        human.parts().keys(&part).iter().map(|key| key.frame),
                                    ),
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
        let film = self.camera_motion().unwrap_or_default();
        let camera_keys = frames_json(film.keys().iter().map(|key| key.frame));
        let cuts: Vec<Json> = film
            .cuts()
            .all_keys()
            .map(|key| json!({ "frame": key.frame, "camera": key.cut.item() }))
            .collect();
        Reply::json(&json!({
            "file": self.scene_path(),
            "unsaved": self.is_modified(),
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
            "stage": self.cast.stage().map(|track| self.describe_prop(&track.prop, frame)),
            "accessories": self
                .cast
                .items_of(PropKind::Accessory)
                .map(|track| self.describe_prop(&track.prop, frame))
                .collect::<Vec<Json>>(),
            "liquids": self
                .cast
                .emitters()
                .iter()
                .map(|track| self.describe_liquid(&track.motion, frame))
                .collect::<Vec<Json>>(),
            "cameraItems": self
                .cast
                .items_of(PropKind::Camera)
                .map(|track| self.describe_prop(&track.prop, frame))
                .collect::<Vec<Json>>(),
            "camera": {
                "keys": camera_keys,
                "cuts": cuts,
                "view": shot_json(&view),
            },
            "look": self.look_summary(),
        }))
    }

    pub(super) fn describe_prop(&self, prop: &Prop, frame: u32) -> Json {
        let frame = frame as f32;
        let levels = prop.motion.levels_at(frame);
        let keyed: BTreeMap<&str, Json> = prop
            .kind
            .settings()
            .iter()
            .filter(|setting| !prop.motion.tracks().keys(setting).is_empty())
            .map(|setting| {
                let frames = prop.motion.tracks().keys(setting).iter();
                (setting.id(), frames_json(frames.map(|key| key.frame)))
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
                .map_or(Json::Null, |holder| super::items::attached(Some(holder)));
            described["attachmentKeys"] =
                frames_json(prop.motion.anchors().keys(&()).iter().map(|key| key.frame));
        }
        described
    }
}
