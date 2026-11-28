use std::time::Duration;

use browser_store::Timestamp;
use rikka_app::prelude::*;

use crate::shell::Shell;

const SAVE: &str = "rikka-browser-save";
const ARCHIVE: &str = "rikka-browser-archive";
const SAVE_DELAY: Duration = Duration::from_secs(2);
const ARCHIVE_INTERVAL: Duration = Duration::from_secs(60);

impl Shell {
    pub(crate) fn schedule_save(&mut self) {
        after_keyed(SAVE, SAVE_DELAY, |shell: &mut Shell| {
            shell.browser.save_last_window();
        });
    }

    pub(crate) fn start_archiving(&mut self) {
        self.archive_idle();
        every_keyed(ARCHIVE, ARCHIVE_INTERVAL, |shell: &mut Shell| {
            shell.archive_idle();
        });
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
        self.close_views(closing);
        self.changed();
    }
}
