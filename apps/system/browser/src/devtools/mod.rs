mod host;
mod profile;
mod window;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::{Rc, Weak};

use browser_devtools_ui::{Host, Request, Toolbox, ToolboxKey};
use browser_preferences::Preferences;
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_ui::WindowRef;
use rikka_web::{NodeReference, Session};

use crate::browser::Browser;
use crate::model::Model;
use crate::shell::Shell;
use browser_model::TabId;

pub(crate) use window::Detached;

pub(crate) fn key_of(tab: TabId) -> ToolboxKey {
    ToolboxKey(tab.get() as u64)
}

pub(crate) fn tab_of(key: ToolboxKey) -> TabId {
    TabId::from_raw(key.0 as i64)
}

fn inspects(model: &Model, key: ToolboxKey, page: &Session) -> bool {
    model
        .tab(tab_of(key))
        .and_then(|tab_entry| tab_entry.page().view())
        == Some(page)
}

struct Detachment {
    page: Session,
    window: Sender<Detached>,
}

pub(crate) struct DevTools {
    host: Rc<host::DevToolsHost>,
    parked: RefCell<HashMap<ToolboxKey, Toolbox>>,
    detached: RefCell<HashMap<ToolboxKey, Detachment>>,
    profiles: RefCell<HashMap<TabId, String>>,
}

impl fmt::Debug for DevTools {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DevTools")
            .field("parked", &self.parked.borrow().len())
            .field("detached", &self.detached.borrow().len())
            .field("profiles", &self.profiles.borrow().len())
            .finish()
    }
}

impl DevTools {
    pub(crate) fn new(browser: Weak<Browser>, preferences: Rc<Preferences>) -> DevTools {
        DevTools {
            host: Rc::new(host::DevToolsHost::new(browser, preferences)),
            parked: RefCell::new(HashMap::new()),
            detached: RefCell::new(HashMap::new()),
            profiles: RefCell::new(HashMap::new()),
        }
    }

    pub(crate) fn host(&self) -> Rc<dyn Host> {
        self.host.clone()
    }

    fn park(&self, toolbox: Toolbox) {
        self.parked.borrow_mut().insert(toolbox.key(), toolbox);
    }

    fn unpark(&self, key: ToolboxKey) -> Option<Toolbox> {
        self.parked.borrow_mut().remove(&key)
    }

    fn detach(&self, key: ToolboxKey, page: Session, window: Sender<Detached>) {
        self.detached
            .borrow_mut()
            .insert(key, Detachment { page, window });
    }

    fn forget(&self, key: ToolboxKey, window: WindowRef) {
        let mut detached = self.detached.borrow_mut();
        if detached
            .get(&key)
            .is_some_and(|detachment| detachment.window.window() == window)
        {
            detached.remove(&key);
        }
    }

    fn is_detached(&self, key: ToolboxKey) -> bool {
        self.detached.borrow().contains_key(&key)
    }

    fn send(&self, key: ToolboxKey, work: impl FnOnce(&mut Detached) + Send + 'static) -> bool {
        let Some(window) = self
            .detached
            .borrow()
            .get(&key)
            .map(|detachment| detachment.window.clone())
        else {
            return false;
        };
        if let Err(error) = window.send(work) {
            tracing::debug!(%error, "developer tools window is gone");
            self.forget(key, window.window());
            return false;
        }
        true
    }

    fn close(&self, key: ToolboxKey) -> bool {
        self.send(key, Detached::close)
    }

    fn prune(&self, model: &Model) {
        let stale: Vec<ToolboxKey> = self
            .detached
            .borrow()
            .iter()
            .filter(|(key, detachment)| !inspects(model, **key, &detachment.page))
            .map(|(key, _)| *key)
            .collect();
        for key in stale {
            self.close(key);
        }
        self.profiles
            .borrow_mut()
            .retain(|tab, _| model.tab(*tab).is_some());
    }

    fn await_profile(&self, tab: TabId, gzipped: String) {
        self.profiles.borrow_mut().insert(tab, gzipped);
    }

    fn take_profile(&self, tab: TabId) -> Option<String> {
        self.profiles.borrow_mut().remove(&tab)
    }
}

impl Shell {
    pub(crate) fn devtools_request(&mut self, request: Request) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let inspectable = self
            .model()
            .tab(tab)
            .is_some_and(|tab_entry| tab_entry.internal.is_none());
        if inspectable {
            self.request_devtools(tab, request);
        }
    }

    pub(crate) fn inspect_node(&mut self, tab: TabId, node: NodeReference) {
        self.request_devtools(tab, Request::Inspect(node));
    }

    fn request_devtools(&mut self, tab: TabId, request: Request) {
        let Some(page) = self.view_of(tab) else {
            return;
        };
        let key = key_of(tab);
        if self.browser().devtools().is_detached(key) {
            self.browser()
                .devtools()
                .send(key, move |window: &mut Detached| window.request(request));
            return;
        }
        motion::reshape();
        self.devtools.request(key, &page, request);
    }

    pub(crate) fn sync_devtools(&mut self) {
        let window = self.id();
        let stale: Vec<ToolboxKey> = {
            let model = self.model();
            self.devtools
                .keys()
                .filter(|key| {
                    let page = self.devtools.get(*key).and_then(Toolbox::page);
                    !page.is_some_and(|page| {
                        model.windows.window_of(tab_of(*key)) == Some(window)
                            && inspects(&model, *key, page)
                    })
                })
                .collect()
        };
        for key in stale {
            self.devtools.close(key);
        }
        self.devtools.show(self.active_tab().map(key_of));
        self.browser().devtools().prune(&self.model());
    }

    pub(crate) fn close_devtools(&mut self, key: ToolboxKey) {
        motion::reshape();
        self.devtools.close(key);
    }

    pub(crate) fn detach_devtools(&mut self, key: ToolboxKey) {
        let Some(toolbox) = self.devtools.take(key) else {
            return;
        };
        let private = self.private();
        self.browser().devtools().park(toolbox);
        open_window(window::window(self.browser(), key, private));
    }

    pub(crate) fn adopt_devtools(&mut self, key: ToolboxKey) {
        let Some(toolbox) = self.browser().devtools().unpark(key) else {
            return;
        };
        motion::reshape();
        self.devtools.adopt(toolbox);
        self.sync_devtools();
    }

    pub(crate) fn release_devtools(&self, tabs: impl Iterator<Item = TabId>) {
        for tab in tabs {
            self.browser().devtools().close(key_of(tab));
        }
    }
}
