use std::path::{Path, PathBuf};

use animator_document::Scene;
use rikka_tool::Reply;

use super::{Answer, ServeError, ToolResult};
use crate::animator::Animator;
use crate::animator::filing::Saving;

impl Animator {
    fn replaceable(&self, discard: bool) -> Result<(), ServeError> {
        self.settled()?;
        match self.is_modified() && !discard {
            true => Err(ServeError::Unsaved),
            false => Ok(()),
        }
    }

    pub(super) fn start_new(&mut self, discard: bool) -> ToolResult {
        self.replaceable(discard)?;
        self.new_scene();
        Ok(Reply::new("An empty scene is open."))
    }

    pub(super) fn remove_figure(&mut self, name: &str) -> ToolResult {
        self.settled()?;
        let id = self.figure_called(name)?;
        self.dismiss_figure(id);
        Ok(Reply::new(format!("\"{name}\" left the scene.")))
    }

    pub(super) fn save_scene_for_tool(&mut self, path: Option<PathBuf>, answer: Answer) {
        if let Err(error) = self.settled() {
            return answer.send(Err(error));
        }
        match path.or_else(|| self.scene_path().map(Path::to_path_buf)) {
            Some(path) => self.write_scene(
                rikka_fs::with_extension(&path, Scene::EXTENSION),
                Saving::Answer(answer),
            ),
            None => answer.send(Err(ServeError::Untitled)),
        }
    }

    pub(super) fn open_scene_by_tool(&mut self, path: PathBuf, discard: bool, answer: Answer) {
        match self.replaceable(discard) {
            Ok(()) => self.open_scene_for_tool(path, answer),
            Err(error) => answer.send(Err(error)),
        }
    }

    pub(in crate::animator) fn answer_opened(&mut self, answer: Answer) {
        let scene = self.describe_scene();
        self.finish(answer, Ok(scene));
    }
}
