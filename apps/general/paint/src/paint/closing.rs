use rikka_app::prelude::*;

use super::Paint;
use crate::tab::Tab;

pub(crate) type UnsavedPrompt = UnsavedQueue<u64>;

impl Paint {
    pub(crate) fn unsaved_prompt(&self) -> Option<&UnsavedPrompt> {
        self.unsaved_prompt.as_ref()
    }

    pub(crate) fn prompted_tab(&self) -> Option<&Tab> {
        let unsaved_prompt = self.unsaved_prompt.as_ref()?;
        self.tabs
            .iter()
            .find(|tab| tab.id() == unsaved_prompt.asking())
    }

    pub(crate) fn close(&mut self, index: usize) {
        if self.unsaved_prompt.is_some() {
            return;
        }
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        match tab.is_modified() {
            true => self.ask(UnsavedQueue::new([tab.id()], Closing::Tab)),
            false => drop(self.lift(index)),
        }
    }

    pub(crate) fn close_active(&mut self) {
        self.close(self.active);
    }

    pub(crate) fn close_tab(&mut self, tab: u64) {
        if let Some(index) = self.tabs.iter().position(|candidate| candidate.id() == tab) {
            self.close(index);
        }
    }

    pub(crate) fn ask_to_close_window(&mut self) {
        if self.unsaved_prompt.is_some() {
            return;
        }
        let modified = self
            .tabs
            .iter()
            .filter(|tab| tab.is_modified())
            .map(Tab::id);
        match UnsavedQueue::new(modified, Closing::Window) {
            Some(queue) => self.ask(Some(queue)),
            None => request_window(WindowRequest::Close),
        }
    }

    fn ask(&mut self, queue: Option<UnsavedPrompt>) {
        if let Some(index) = queue.as_ref().and_then(|queue| {
            self.tabs
                .iter()
                .position(|candidate| candidate.id() == queue.asking())
        }) {
            self.active = index;
        }
        self.unsaved_prompt = queue;
    }

    pub(crate) fn answer(&mut self, answer: Unsaved) {
        let Some(unsaved_prompt) = &mut self.unsaved_prompt else {
            return;
        };
        if unsaved_prompt.is_saving() {
            return;
        }
        let tab = unsaved_prompt.asking();
        match answer {
            Unsaved::Cancel => self.unsaved_prompt = None,
            Unsaved::Discard => {
                self.drop_tab(tab);
                self.ask_next();
            }
            Unsaved::Save => {
                unsaved_prompt.begin_saving();
                self.save_tab(tab);
            }
        }
    }

    pub(super) fn resolve_unsaved_prompt(&mut self, tab: u64, saved: bool) {
        if !self
            .unsaved_prompt
            .as_ref()
            .is_some_and(|unsaved_prompt| unsaved_prompt.awaits_save_of(tab))
        {
            return;
        }
        match saved {
            true => {
                self.drop_tab(tab);
                self.ask_next();
            }
            false => self.unsaved_prompt = None,
        }
    }

    pub(super) fn abandon_question(&mut self, tab: u64) {
        if self
            .unsaved_prompt
            .as_ref()
            .is_some_and(|unsaved_prompt| unsaved_prompt.asking() == tab)
        {
            self.unsaved_prompt = None;
        }
    }

    fn drop_tab(&mut self, tab: u64) {
        if let Some(index) = self.tabs.iter().position(|candidate| candidate.id() == tab) {
            drop(self.lift(index));
        }
    }

    fn ask_next(&mut self) {
        let Some(unsaved_prompt) = self.unsaved_prompt.take() else {
            return;
        };
        let modified = |id: u64| {
            self.tabs
                .iter()
                .any(|tab| tab.id() == id && tab.is_modified())
        };
        match unsaved_prompt.advance(modified) {
            Ok(next) => self.ask(Some(next)),
            Err(Closing::Window) => request_window(WindowRequest::Close),
            Err(Closing::Tab) => {}
        }
    }
}
