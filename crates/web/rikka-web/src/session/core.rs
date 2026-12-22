use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use rikka_engine_protocol::messages::{
    CloseTab, NavigationFinished, NavigationStarted, OpenTab, TabChanged, to_engine,
};
use rikka_sync::Mutex;

use crate::cdp::Cdp;
use crate::display::View;
use crate::outbox::Outbox;
use crate::runtime::core::RuntimeCore;
use crate::runtime::gate::Gate;
use crate::session::event::{CloseReason, Event};
use crate::session::navigation::Visit;
use crate::session::page::PageState;
use crate::session::saved::SavedState;
use crate::session::script::Scripts;
use crate::session::settings::SessionSettings;

pub(crate) type TabId = i32;

const EMPTY_PAGE: &str = "about:blank";

type Order = Box<dyn FnOnce(TabId) -> to_engine::Message + Send>;

enum Tab {
    Unopened,
    Opening(Vec<Order>),
    Open(TabId),
}

#[derive(Default)]
struct Loads {
    opening: Option<i64>,
    announced: bool,
    failed: bool,
}

pub(crate) struct SessionCore {
    gate: Arc<Gate>,
    runtime: Weak<RuntimeCore>,
    request: u32,
    pub(crate) view: View,
    pub(crate) outbox: Outbox<Event>,
    pub(crate) scripts: Arc<Scripts>,
    pub(crate) settings: SessionSettings,
    tab: Mutex<Tab>,
    page: Mutex<PageState>,
    saved: Mutex<SavedState>,
    loads: Mutex<Loads>,
    ended: AtomicBool,
}

impl std::fmt::Debug for SessionCore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SessionCore")
            .field("tab", &self.tab())
            .finish_non_exhaustive()
    }
}

impl SessionCore {
    pub(crate) fn new(
        gate: &Arc<Gate>,
        cdp: &Arc<Cdp>,
        runtime: Weak<RuntimeCore>,
        request: u32,
        view: View,
        settings: SessionSettings,
    ) -> SessionCore {
        SessionCore {
            gate: Arc::clone(gate),
            runtime,
            request,
            view,
            outbox: Outbox::default(),
            scripts: Scripts::new(cdp, settings.user_agent.clone()),
            settings,
            tab: Mutex::new(Tab::Unopened),
            page: Mutex::default(),
            saved: Mutex::default(),
            loads: Mutex::default(),
            ended: AtomicBool::new(false),
        }
    }

    pub(crate) fn tab(&self) -> Option<TabId> {
        match &*self.tab.lock() {
            Tab::Open(tab) => Some(*tab),
            Tab::Unopened | Tab::Opening(_) => None,
        }
    }

    pub(crate) fn page(&self) -> PageState {
        self.page.lock().clone()
    }

    pub(crate) fn saved(&self) -> SavedState {
        self.saved.lock().clone()
    }

    pub(crate) fn save(&self, saved: Vec<u8>) {
        let saved = SavedState::of_page(self.page.lock().uri.clone(), saved);
        *self.saved.lock() = saved.clone();
        self.outbox.send(Event::Saved(saved));
    }

    pub(crate) fn order(&self, order: impl FnOnce(TabId) -> to_engine::Message + Send + 'static) {
        self.open(None, Some(Box::new(order)));
    }

    pub(crate) fn restore(&self, saved: SavedState) {
        *self.saved.lock() = saved.clone();
        self.open(Some(saved), None);
    }

    pub(crate) fn ensure_open(&self) {
        self.open(None, None);
    }

    pub(crate) fn expect_tab(&self) {
        *self.tab.lock() = Tab::Opening(Vec::new());
    }

    fn open(&self, saved: Option<SavedState>, order: Option<Order>) {
        if self.has_ended() {
            return;
        }
        let mut tab = self.tab.lock();
        match &mut *tab {
            Tab::Open(id) => {
                if let Some(order) = order {
                    self.gate.send(order(*id));
                }
                return;
            }
            Tab::Opening(orders) => {
                orders.extend(order);
                return;
            }
            Tab::Unopened => {}
        }
        *tab = Tab::Opening(order.into_iter().collect());
        self.gate.send(to_engine::Message::OpenTab(OpenTab {
            request: self.request,
            window_key: self.settings.window.wire(),
            incognito: self.settings.private,
            url: String::new(),
            saved: saved
                .map(|saved| saved.as_bytes().to_vec())
                .unwrap_or_default(),
            active: !self.settings.background,
            index: self.settings.index,
            asks_navigation: self.settings.handle_load_requests,
        }));
    }

    pub(crate) fn opened(self: &Arc<SessionCore>, tab: TabId, view: u32, target: String) {
        self.view.open(view);
        let session = Arc::downgrade(self);
        self.scripts.opened(target, move || {
            if let Some(session) = session.upgrade() {
                session.follow_orders(tab);
            }
        });
    }

    fn follow_orders(&self, id: TabId) {
        let mut tab = self.tab.lock();
        if let Tab::Opening(orders) = std::mem::replace(&mut *tab, Tab::Open(id)) {
            for order in orders {
                self.gate.send(order(id));
            }
        }
    }

    pub(crate) fn change(&self, edit: impl FnOnce(&mut PageState)) {
        let changed = {
            let mut page = self.page.lock();
            let before = page.clone();
            edit(&mut page);
            *page != before
        };
        if changed {
            self.outbox.send(Event::Changed);
        }
    }

    pub(crate) fn changed(&self, changed: TabChanged) {
        let loading = self.page.lock().loading;
        self.change(|page| {
            if let Some(state) = changed.state {
                page.follow_state(state);
            }
            if let Some(security) = changed.security {
                page.follow_security(security);
            }
            if let Some(history) = changed.history {
                page.follow_history(history);
            }
        });
        if loading && !self.page.lock().loading {
            let stopped = {
                let mut loads = self.loads.lock();
                std::mem::take(&mut loads.announced).then_some(!loads.failed)
            };
            if let Some(success) = stopped {
                self.outbox.send(Event::PageStopped { success });
            }
        }
    }

    pub(crate) fn started(&self, started: NavigationStarted) {
        if started.same_document {
            return;
        }
        {
            let mut loads = self.loads.lock();
            if loads.opening.is_none() {
                loads.opening = Some(started.navigation);
                if started.url == EMPTY_PAGE {
                    return;
                }
            }
            loads.announced = true;
            loads.failed = false;
        }
        self.outbox.send(Event::PageStarted(started.url));
    }

    pub(crate) fn finished(&self, finished: NavigationFinished) {
        {
            let mut loads = self.loads.lock();
            if loads.opening == Some(finished.navigation) && finished.url == EMPTY_PAGE {
                return;
            }
            loads.failed |= finished.error != 0;
        }
        if finished.listed {
            self.outbox.send(Event::Visit(Visit::new(finished)));
        }
    }

    pub(crate) fn end(&self, reason: CloseReason) {
        if self.ended.swap(true, Ordering::AcqRel) {
            return;
        }
        self.outbox.send(Event::Closed(reason));
        self.outbox.close();
    }

    pub(crate) fn close(&self) {
        if let Some(tab) = self.tab().filter(|_| !self.has_ended()) {
            self.gate
                .send(to_engine::Message::CloseTab(CloseTab { tab, force: true }));
        }
        self.end(CloseReason::Requested);
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }
}

impl Drop for SessionCore {
    fn drop(&mut self) {
        self.close();
        if let Some(runtime) = self.runtime.upgrade() {
            runtime.forget(self.request, self.tab());
        }
    }
}
