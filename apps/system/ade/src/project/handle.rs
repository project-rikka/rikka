use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::PathBuf;

use ade_watch::Sink;
use rikka_app::prelude::*;

use crate::project::state::Project;
use crate::setup::Setup;
use crate::workbench::{Core, ProjectId, Projects, Workbench};

#[derive(Clone)]
pub(crate) struct ProjectHandle {
    sender: Sender<Shared<Workbench>>,
    id: ProjectId,
}

impl ProjectHandle {
    pub(crate) fn new(sender: Sender<Shared<Workbench>>, id: ProjectId) -> ProjectHandle {
        ProjectHandle { sender, id }
    }

    pub(crate) fn say(&self, act: impl FnOnce(&mut Project) + Send + 'static) {
        self.reach(move |project: &mut Project| {
            act(project);
            project.settle();
        });
    }

    pub(crate) fn reach(&self, act: impl FnOnce(&mut Project) + Send + 'static) {
        let id = self.id;
        let _sent = self.sender.send_to(move |_: &mut Projects| {
            let act = Cell::new(Some(act));
            act_keyed(id, Projects::project_of, move |project: &mut Project| {
                if let Some(act) = act.take() {
                    act(project);
                }
            });
        });
    }

    pub(crate) fn say_with_setup(
        &self,
        act: impl FnOnce(&mut Project, &mut Setup) + Send + 'static,
    ) {
        let id = self.id;
        let _sent = self.sender.send_to(move |_: &mut Projects| {
            let act = Cell::new(Some(act));
            act_keyed(id, Projects::project_of, move |core: &mut Core| {
                if let Some(act) = act.take() {
                    core.work(id, act);
                }
            });
        });
    }

    pub(crate) fn sink(
        &self,
        stirred: impl Fn(&mut Project, BTreeSet<PathBuf>) + Clone + Send + Sync + 'static,
    ) -> Sink {
        let handle = self.clone();
        std::sync::Arc::new(move |folders| {
            let stirred = stirred.clone();
            handle.say(move |project| stirred(project, folders));
        })
    }
}

impl std::fmt::Debug for ProjectHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectHandle")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}
