use std::collections::BTreeMap;

use rikka_app::prelude::*;
use rikka_seam::Call;
use rikka_session::agents::Opening;

use crate::agents::Agents;
use crate::presence::{self, Presence};
use crate::screen::Screen;
use crate::vigil::Vigil;
use crate::workbench::{FrameId, ProjectId, Workbench};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    shown: Option<ProjectId>,
    screen: Screen,
}

impl Frame {
    pub(crate) fn shown(&self) -> Option<ProjectId> {
        self.shown
    }

    pub(crate) fn screen(&self) -> Screen {
        self.screen
    }
}

struct Window {
    sender: Sender<Shared<Workbench>>,
    hidden: bool,
    focused: u64,
}

#[derive(Default, State)]
pub(crate) struct Roster {
    frames: Tracked<BTreeMap<FrameId, Frame>>,
    agents: Tracked<BTreeMap<ProjectId, Agents>>,
    #[untracked]
    windows: BTreeMap<FrameId, Window>,
    #[untracked]
    clock: u64,
    #[untracked]
    focused: Option<FrameId>,
    #[untracked]
    presence: Option<Presence>,
    #[untracked]
    vigil: Option<Vigil>,
}

impl Roster {
    pub(crate) fn attach(&mut self, id: FrameId, sender: Sender<Shared<Workbench>>) {
        self.clock += 1;
        self.windows.insert(
            id,
            Window {
                sender,
                hidden: false,
                focused: self.clock,
            },
        );
        self.frames.insert(
            id,
            Frame {
                shown: None,
                screen: Screen::Work,
            },
        );
    }

    pub(crate) fn frame(&self, id: FrameId) -> Option<Frame> {
        self.frames.get(&id).copied()
    }

    pub(crate) fn sender(&self, id: FrameId) -> Option<&Sender<Shared<Workbench>>> {
        self.windows.get(&id).map(|window| &window.sender)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    pub(crate) fn shown_in(&self, project: ProjectId) -> Option<FrameId> {
        self.frames
            .iter()
            .find(|(_, frame)| frame.shown == Some(project))
            .map(|(id, _)| *id)
    }

    pub(crate) fn latest_visible(&self) -> Option<FrameId> {
        self.latest(false)
    }

    pub(crate) fn hidden_frame(&self) -> Option<FrameId> {
        self.latest(true)
    }

    fn latest(&self, hidden: bool) -> Option<FrameId> {
        self.windows
            .iter()
            .filter(|(_, window)| window.hidden == hidden)
            .max_by_key(|(_, window)| window.focused)
            .map(|(id, _)| *id)
    }

    pub(crate) fn is_hidden(&self, id: FrameId) -> bool {
        self.windows.get(&id).is_some_and(|window| window.hidden)
    }

    pub(crate) fn show(&mut self, id: FrameId, project: Option<ProjectId>) -> Option<ProjectId> {
        let frame = self.frames.get_mut(&id)?;
        frame.screen = Screen::Work;
        std::mem::replace(&mut frame.shown, project)
    }

    pub(crate) fn set_screen(&mut self, id: FrameId, screen: Screen) {
        for (frame_id, frame) in self.frames.iter_mut() {
            if *frame_id == id {
                frame.screen = screen;
            } else if screen == Screen::Settings && frame.screen == Screen::Settings {
                frame.screen = Screen::Work;
            }
        }
    }

    pub(crate) fn focus(&mut self, id: FrameId) {
        self.clock += 1;
        self.focused = Some(id);
        if let Some(window) = self.windows.get_mut(&id) {
            window.focused = self.clock;
        }
        skip_view();
    }

    pub(crate) fn blur(&mut self, id: FrameId) {
        if self.focused == Some(id) {
            self.focused = None;
        }
        skip_view();
    }

    pub(crate) fn start_presence(&mut self, sender: Sender<Shared<Workbench>>) {
        if self.presence.is_none() {
            self.presence = Presence::start(sender.clone());
        }
        if self.vigil.is_none() {
            let vigil = Vigil::start(sender);
            vigil.follow();
            self.vigil = Some(vigil);
        }
    }

    pub(crate) fn vigil(&mut self, act: impl FnOnce(&mut Vigil)) {
        if let Some(vigil) = self.vigil.as_mut() {
            act(vigil);
        }
        skip_view();
    }

    pub(crate) fn serve(&mut self, call: Call) -> Vec<(Opening, Call)> {
        match self.presence.as_mut() {
            Some(presence) => presence.serve(call),
            None => {
                call.fail(rikka_seam::SeamError::Unavailable(
                    "ADE is not serving agents".into(),
                ));
                Vec::new()
            }
        }
    }

    pub(crate) fn hide(&mut self, id: FrameId) -> Option<ProjectId> {
        self.windows.get_mut(&id)?.hidden = true;
        let frame = self.frames.get_mut(&id)?;
        frame.screen = Screen::Work;
        frame.shown.take()
    }

    pub(crate) fn raise(&mut self, id: FrameId) {
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        window.hidden = false;
        request_window(WindowRequest::Raise(window.sender.window()));
    }

    pub(crate) fn activate(&mut self, id: FrameId, token: Option<String>) {
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        window.hidden = false;
        let summoned = match token {
            Some(token) => window.sender.send(move |_: &mut Shared<Workbench>| {
                request_window(WindowRequest::Activate(token));
            }),
            None => window.sender.present(),
        };
        if summoned.is_err() {
            tracing::warn!("failed to bring an ADE window forward");
        }
    }

    pub(crate) fn agents(&self, project: ProjectId) -> Option<&Agents> {
        self.agents.get(&project)
    }

    pub(crate) fn is_occupied(&self, project: ProjectId) -> bool {
        self.agents
            .get(&project)
            .is_some_and(|agents| agents.occupied)
    }

    pub(crate) fn agents_moved(&mut self, project: ProjectId, agents: Agents) {
        let idle = !agents.occupied;
        let before = self.agents.get(&project).cloned().unwrap_or_default();
        let seen = self.focused.is_some_and(|focused| {
            !self.is_hidden(focused)
                && self
                    .frames
                    .get(&focused)
                    .is_some_and(|frame| frame.shown == Some(project))
        });
        if let Some(presence) = self.presence.as_ref() {
            for moment in presence::moments(&before, &agents) {
                if !(seen && moment.agent.thread == agents.shown) {
                    presence.tell(&moment);
                }
            }
        }
        self.agents.insert(project, agents);
        self.publish();
        self.watch_over();
        if idle && self.shown_in(project).is_none() {
            act_unscoped(move |workbench: &mut Workbench| workbench.retire_later(project));
        }
        self.settle_residency();
    }

    pub(crate) fn forget_agents(&mut self, project: ProjectId) {
        self.agents.remove(&project);
        self.publish();
        self.watch_over();
    }

    fn watch_over(&mut self) {
        let occupied = self.agents.values().any(|agents| agents.occupied);
        if let Some(vigil) = self.vigil.as_mut() {
            vigil.occupied(occupied);
        }
    }

    fn publish(&mut self) {
        let board = presence::board(&self.agents);
        if let Some(presence) = self.presence.as_mut() {
            presence.publish(board);
        }
    }

    pub(crate) fn settle_residency(&self) {
        let unseen = !self.windows.is_empty() && self.windows.values().all(|window| window.hidden);
        let idle = !self.agents.values().any(|agents| agents.occupied);
        if unseen && idle {
            rikka_app::quit();
        }
    }
}

impl std::fmt::Debug for Roster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Roster")
            .field("frames", &self.windows.len())
            .field("agents", &self.agents.len())
            .finish_non_exhaustive()
    }
}
