use std::time::Duration;

use browser_store::Timestamp;
use rikka_app::prelude::*;
use rikka_web::SavedState;

use crate::shell::Shell;
use browser_model::TabId;

const SAVE: &str = "rikka-browser-save";
const WATCH: &str = "rikka-browser-watch";
const SAVE_DELAY: Duration = Duration::from_secs(2);
const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(60);

impl Shell {
    pub(crate) fn schedule_save(&mut self) {
        self.browser.mark_session_dirty();
        after_keyed(SAVE, SAVE_DELAY, |shell: &mut Shell| {
            shell.browser.save_session();
        });
    }

    pub(crate) fn start_autosave(&mut self) {
        self.archive_idle();
        every_keyed(WATCH, AUTOSAVE_INTERVAL, |shell: &mut Shell| {
            shell.autosave()
        });
    }

    fn autosave(&mut self) {
        if let Some((tab, _)) = &self.shown {
            self.capture_state(*tab);
        }
        self.archive_idle();
        self.browser.save_session();
    }

    pub(crate) fn archive_idle(&mut self) {
        let Some(idle) = self.browser.preferences().archive_after().idle() else {
            return;
        };
        let before = Timestamp::now().saturating_sub(idle);
        let closing = self.browser.edit().archive_idle(self.id, before);
        if closing.is_empty() {
            return;
        }
        self.save_sessions(closing);
        self.changed();
    }

    pub(crate) fn capture_state(&self, tab: TabId) {
        if let Some(view) = self.view_of(tab) {
            view.save();
        }
    }

    pub(crate) fn state_captured(&mut self, tab: TabId, state: &SavedState) {
        let changed = self
            .browser
            .edit()
            .tab_mut(tab)
            .filter(|tab_entry| tab_entry.persistent_profile().is_some() && !state.is_empty())
            .is_some_and(|tab_entry| tab_entry.capture(state.uri().to_owned(), state.bytes()));
        if changed {
            self.browser.mark_session_dirty();
        }
    }
}
