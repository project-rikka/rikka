use rikka_file_view::FileView;

use crate::project::file::TabId;
use crate::project::tab::Tab;

use super::Project;

impl Project {
    pub(in crate::project) fn file_view(&mut self, tab: TabId) -> Option<&mut FileView> {
        self.workspaces
            .nested_mut()
            .values_mut()
            .find_map(|workspace| workspace.viewer_mut().file_view(tab))
    }

    pub(super) fn pause_unseen(&mut self) {
        let is_playing = self
            .workspaces
            .values()
            .any(|workspace| workspace.viewer().is_playing());
        if !is_playing {
            return;
        }
        let on_stage = (*self.visible && *self.tab == Tab::Files).then(|| self.shown_root());
        for (root, workspace) in self.workspaces.nested_mut() {
            workspace
                .viewer_mut()
                .pause_unseen(on_stage.as_ref() == Some(root));
        }
    }
}
