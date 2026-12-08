use std::rc::Rc;

use browser_devtools_ui::{Dock, Request, ToolboxKey};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_web::Session;

use crate::browser::Browser;
use crate::devtools::tab_of;
use crate::shell::Shell;
use crate::sidebar::titled;

const WIDTH: f32 = 960.0;
const HEIGHT: f32 = 640.0;
const NARROWEST: f32 = 420.0;
const SHORTEST: f32 = 280.0;

#[derive(State)]
pub(crate) struct Detached {
    #[untracked]
    browser: Rc<Browser>,
    #[untracked]
    key: ToolboxKey,
    #[untracked]
    window: Sender<Detached>,
    #[untracked]
    page: Option<Session>,
    #[state]
    dock: Dock,
}

impl std::fmt::Debug for Detached {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Detached")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

pub(super) fn window(browser: &Rc<Browser>, key: ToolboxKey, private: bool) -> Window<Detached> {
    let browser = Rc::clone(browser);
    let window = Window::new(
        move |sender: Sender<Detached>| Detached::new(browser, key, sender),
        view,
    )
    .title(tr!("browser.devtools.title"))
    .title_from(Detached::title)
    .size(WIDTH, HEIGHT)
    .min_size(NARROWEST, SHORTEST)
    .on_start(Detached::start)
    .on_close_request(Detached::close);
    let window =
        crate::keys::devtools_chords().fold(window, |window, (modifiers, key, request)| {
            window.on_chord(key, modifiers, move |detached: &mut Detached| {
                detached.request(request)
            })
        });
    match private {
        true => window.theme(|_| Some(crate::page_theme::private_theme())),
        false => window,
    }
}

fn view(detached: &Detached) -> Element {
    browser_devtools_ui::detached(&detached.dock)
}

impl Detached {
    fn new(browser: Rc<Browser>, key: ToolboxKey, window: Sender<Detached>) -> Detached {
        let dock = Dock::new(browser.devtools().host());
        Detached {
            browser,
            key,
            window,
            page: None,
            dock,
        }
    }

    fn start(&mut self) {
        let Some(toolbox) = self.browser.devtools().unpark(self.key) else {
            request_window(WindowRequest::Close);
            return;
        };
        let Some(page) = toolbox.page().cloned() else {
            request_window(WindowRequest::Close);
            return;
        };
        self.browser
            .devtools()
            .detach(self.key, page.clone(), self.window.clone());
        self.page = Some(page);
        self.dock.adopt(toolbox);
        self.dock.show(Some(self.key));
    }

    fn title(&self) -> String {
        let model = self.browser.model();
        let page = model
            .tab(tab_of(self.key))
            .map(|tab_entry| titled(&tab_entry.meta.title, &tab_entry.meta.url))
            .unwrap_or_default();
        tr!("browser.devtools.window-title", title = &page).to_string()
    }

    pub(super) fn request(&mut self, request: Request) {
        let Some(page) = self.page.clone() else {
            return;
        };
        self.dock.request(self.key, &page, request);
        if !self.dock.contains(self.key) {
            self.leave();
        }
    }

    pub(super) fn close(&mut self) {
        self.dock.close(self.key);
        self.leave();
    }

    pub(super) fn return_home(&mut self) {
        let key = self.key;
        let home = self
            .browser
            .model()
            .windows
            .window_of(tab_of(key))
            .and_then(|window| self.browser.sender(window));
        let Some(home) = home else {
            self.close();
            return;
        };
        if let Some(toolbox) = self.dock.take(key) {
            self.browser.devtools().park(toolbox);
            if let Err(error) = home.send(move |shell: &mut Shell| shell.adopt_devtools(key)) {
                tracing::debug!(%error, "browser window of the developer tools is gone");
                drop(self.browser.devtools().unpark(key));
            }
        }
        self.leave();
    }

    fn leave(&mut self) {
        self.browser
            .devtools()
            .forget(self.key, self.window.window());
        request_window(WindowRequest::Close);
    }
}

impl Drop for Detached {
    fn drop(&mut self) {
        self.browser
            .devtools()
            .forget(self.key, self.window.window());
    }
}
