use std::rc::{Rc, Weak};

use browser_devtools_ui::{Host, Placement, Preferences as DevToolsPreferences, ToolboxKey};
use browser_preferences::Preferences;

use crate::browser::Browser;
use crate::devtools::{Detached, tab_of};
use crate::shell::Shell;

pub(super) struct DevToolsHost {
    browser: Weak<Browser>,
    preferences: Rc<Preferences>,
}

impl DevToolsHost {
    pub(super) fn new(browser: Weak<Browser>, preferences: Rc<Preferences>) -> DevToolsHost {
        DevToolsHost {
            browser,
            preferences,
        }
    }

    fn to_shell(&self, key: ToolboxKey, work: impl FnOnce(&mut Shell) + Send + 'static) {
        let Some(browser) = self.browser.upgrade() else {
            return;
        };
        let window = browser.model().windows.window_of(tab_of(key));
        let Some(sender) = window.and_then(|window| browser.sender(window)) else {
            return;
        };
        if let Err(error) = sender.send(work) {
            tracing::debug!(%error, "browser window of the developer tools is gone");
        }
    }
}

impl Host for DevToolsHost {
    fn open_url(&self, key: ToolboxKey, url: &str) {
        let url = url.to_owned();
        self.to_shell(key, move |shell: &mut Shell| shell.open_aside(url));
    }

    fn close(&self, key: ToolboxKey) {
        let detached = self
            .browser
            .upgrade()
            .is_some_and(|browser| browser.devtools().close(key));
        if !detached {
            self.to_shell(key, move |shell: &mut Shell| shell.close_devtools(key));
        }
    }

    fn place(&self, key: ToolboxKey, placement: Placement) {
        match placement {
            Placement::Window => {
                self.to_shell(key, move |shell: &mut Shell| shell.detach_devtools(key));
            }
            Placement::Bottom | Placement::Right | Placement::Left => {
                if let Some(browser) = self.browser.upgrade() {
                    browser.devtools().send(key, Detached::return_home);
                }
            }
        }
    }

    fn show_profile(&self, key: ToolboxKey, gzipped: String) {
        self.to_shell(key, move |shell: &mut Shell| {
            shell.show_profile(key, gzipped)
        });
    }

    fn preferences(&self) -> DevToolsPreferences {
        self.preferences.devtools()
    }

    fn set_preferences(&self, preferences: DevToolsPreferences) {
        self.preferences.set_devtools(preferences);
    }
}
