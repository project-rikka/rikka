use std::path::{Path, PathBuf};

use animator_assistant::ExportRequest;
use animator_cast::Subject;
use animator_document::Scene;
use rikka_tool::Reply;
use serde_json::json;

use crate::animator::Animator;
use crate::animator::filing::Saving;
use crate::animator::motion_export::{Exported, Target, Written};
use crate::animator::serving::{ReplySender, ServeError};

const NAMED: [(&str, Subject); 4] = [
    ("camera", Subject::Camera),
    ("look", Subject::Look),
    ("wind", Subject::Wind),
    ("stage", Subject::Stage),
];
const SCENE: &str = "scene";

impl Animator {
    pub(super) fn save_scene_for_tool(&mut self, path: Option<PathBuf>, reply: ReplySender) {
        if !self.can_file() {
            let _ = reply.send(Err(ServeError::Busy));
            return;
        }
        match path.or_else(|| self.scene_path().map(Path::to_path_buf)) {
            Some(path) => self.write_scene(
                rikka_fs::with_extension(&path, Scene::EXTENSION),
                Saving::Answer(reply),
            ),
            None => {
                let _ = reply.send(Err(ServeError::Untitled));
            }
        }
    }

    pub(super) fn open_scene_by_tool(&mut self, path: PathBuf, discard: bool, reply: ReplySender) {
        if !self.can_file() {
            let _ = reply.send(Err(ServeError::Busy));
            return;
        }
        if self.is_modified() && !discard {
            let _ = reply.send(Err(ServeError::Unsaved));
            return;
        }
        self.open_scene_for_tool(path, reply);
    }

    pub(super) fn export_motion_for_tool(&mut self, request: ExportRequest, reply: ReplySender) {
        let target = match self.target_called(&request.subject) {
            Ok(target) => target,
            Err(error) => {
                let _ = reply.send(Err(error));
                return;
            }
        };
        let Some(format) = Exported::named(&request.format) else {
            let _ = reply.send(Err(ServeError::UnknownFormat {
                format: request.format,
            }));
            return;
        };
        if let Err(refusal) = self.refusal(target, format, &request.format, &request.subject) {
            let _ = reply.send(Err(refusal));
            return;
        }
        self.write_motion(
            target,
            format,
            request.meshes,
            request.path,
            move |animator: &mut Animator, written: Result<Written, ServeError>| {
                let _ = reply.send(written.map(|written| {
                    if let Some(folder) = written.path.parent() {
                        animator.folder = Some(folder.to_path_buf());
                    }
                    Reply::json(&json!({
                        "written": written.path,
                        "notes": written.warnings,
                    }))
                }));
            },
        );
    }

    pub(crate) fn describe_saved(&self, path: &Path) -> Reply {
        Reply::json(&json!({ "saved": path }))
    }

    fn refusal(
        &self,
        target: Target,
        format: Exported,
        named_format: &str,
        named_subject: &str,
    ) -> Result<(), ServeError> {
        if target == Target::Scene && format == Exported::Rikka {
            return Err(ServeError::SceneAsMotion);
        }
        let kind = self.piece_kind(target).ok_or(ServeError::NothingToExport)?;
        format
            .holds(kind)
            .map_err(|reason| ServeError::UnsupportedFormat {
                format: named_format.to_owned(),
                subject: named_subject.to_owned(),
                reason,
            })
    }

    fn target_called(&self, name: &str) -> Result<Target, ServeError> {
        if name == SCENE && self.can_export_motion() {
            return Ok(Target::Scene);
        }
        self.subject_called(name).map(Target::Subject)
    }

    fn subject_called(&self, name: &str) -> Result<Subject, ServeError> {
        if let Some((_, subject)) = NAMED.iter().find(|(named, _)| *named == name) {
            return Ok(*subject);
        }
        if let Some((_, id)) = self
            .handles()
            .into_iter()
            .find(|(handle, _)| handle == name)
        {
            return Ok(Subject::Figure(id));
        }
        let accessory = self
            .cast
            .accessories()
            .iter()
            .find(|track| track.prop.name == name)
            .map(|track| Subject::Accessory(track.prop.id));
        let emitter = self
            .cast
            .emitters()
            .iter()
            .find(|track| track.motion.name == name)
            .map(|track| Subject::Emitter(track.motion.id));
        let sound = self
            .cast
            .sound()
            .tracks()
            .iter()
            .find(|track| track.name() == name)
            .map(|track| Subject::Sound(track.id()));
        accessory
            .or(emitter)
            .or(sound)
            .ok_or_else(|| ServeError::UnknownSubject {
                name: name.to_owned(),
                subjects: self
                    .exportable_subjects()
                    .into_iter()
                    .filter_map(|subject| self.subject_handle(subject))
                    .chain(self.can_export_motion().then(|| SCENE.to_owned()))
                    .map(|handle| format!("\"{handle}\""))
                    .collect::<Vec<String>>()
                    .join(", "),
            })
    }

    fn subject_handle(&self, subject: Subject) -> Option<String> {
        if let Some((named, _)) = NAMED.iter().find(|(_, held)| *held == subject) {
            return Some((*named).to_owned());
        }
        match subject {
            Subject::Figure(id) => self
                .handles()
                .into_iter()
                .find(|(_, held)| *held == id)
                .map(|(handle, _)| handle),
            Subject::Accessory(_) => self.cast.prop(subject).map(|track| track.prop.name.clone()),
            Subject::Emitter(id) => self.cast.emitter(id).map(|emitter| emitter.name.clone()),
            Subject::Sound(id) => self
                .cast
                .sound_track(id)
                .map(|track| track.name().to_owned()),
            Subject::Camera | Subject::Look | Subject::Wind | Subject::Stage => None,
        }
    }
}
