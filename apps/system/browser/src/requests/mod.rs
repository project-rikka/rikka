mod crash;
mod dispatch;
mod menus;
mod permissions;
mod sheets;
mod signing;
mod view;

pub(crate) use permissions::prompt;
pub(crate) use view::{Mark, framed};

use std::collections::{HashMap, VecDeque};

use rikka_app::prelude::*;
use rikka_web::{ContextMenu, Dialog, PermissionRequest, RequestId};

use crate::find::Find;
use crate::requests::crash::Crash;
use crate::requests::signing::Signing;
use browser_model::TabId;

#[derive(Debug)]
pub(crate) struct ContextMenuRequest {
    pub(crate) menu: ContextMenu,
    pub(crate) opened: u64,
}

#[derive(Debug, Default)]
pub(crate) struct TabRequests {
    pub(crate) dialogs: VecDeque<Dialog>,
    pub(crate) answer: TextDocument,
    pub(crate) prompts: VecDeque<PermissionRequest>,
    pub(crate) signing: Option<Signing>,
    pub(crate) pointing: Option<ContextMenuRequest>,
    pub(crate) crash: Option<Crash>,
    pub(crate) find: Find,
}

impl TabRequests {
    pub(crate) fn awaits_answer(&self) -> bool {
        !self.dialogs.is_empty() || !self.prompts.is_empty() || self.signing.is_some()
    }

    fn holds(&self, id: RequestId) -> bool {
        self.dialogs.iter().any(|dialog| dialog.id() == id)
            || self.prompts.iter().any(|prompt| prompt.id() == id)
            || self
                .signing
                .as_ref()
                .is_some_and(|signing| signing.request.id() == id)
            || self
                .pointing
                .as_ref()
                .is_some_and(|pointing| pointing.menu.id() == id)
    }

    fn withdraw(&mut self, id: RequestId) {
        self.prompts.retain(|prompt| prompt.id() != id);
        self.signing.take_if(|signing| signing.request.id() == id);
        self.pointing.take_if(|pointing| pointing.menu.id() == id);
        let current = self.dialogs.front().is_some_and(|dialog| dialog.id() == id);
        self.dialogs.retain(|dialog| dialog.id() != id);
        if current {
            self.prepare_dialog();
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Requests {
    tabs: HashMap<TabId, TabRequests>,
    opened: u64,
    revision: Revision,
}

impl Requests {
    pub(crate) fn get(&self, tab: TabId) -> Option<&TabRequests> {
        self.revision.read();
        self.tabs.get(&tab)
    }

    pub(crate) fn edit(&mut self, tab: TabId) -> &mut TabRequests {
        self.revision.changed();
        self.tabs.entry(tab).or_default()
    }

    pub(crate) fn edit_existing(&mut self, tab: TabId) -> Option<&mut TabRequests> {
        let tab_entry = self.tabs.get_mut(&tab)?;
        self.revision.changed();
        Some(tab_entry)
    }

    pub(crate) fn quietly(&mut self, tab: TabId) -> Option<&mut TabRequests> {
        self.tabs.get_mut(&tab)
    }

    pub(crate) fn withdraw(&mut self, tab: TabId, id: RequestId) {
        if let Some(tab_requests) = self
            .tabs
            .get_mut(&tab)
            .filter(|tab_requests| tab_requests.holds(id))
        {
            tab_requests.withdraw(id);
            self.revision.changed();
        }
    }

    pub(crate) fn next_opening(&mut self) -> u64 {
        self.opened += 1;
        self.opened
    }

    pub(crate) fn release(&mut self, gone: impl Fn(TabId) -> bool) {
        let before = self.tabs.len();
        self.tabs.retain(|tab, _| !gone(*tab));
        if self.tabs.len() != before {
            self.revision.changed();
        }
    }
}
