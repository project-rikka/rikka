use rikka_app::prelude::*;
use rikka_web::{CloseReason, Event, NewSessionRequest, RuntimeEvent};

use crate::requests::crash::Crash;
use crate::shell::Shell;
use browser_model::{ProfileId, ProfileKey, TabId, WindowId};

const RUNTIME_FEED: &str = "rikka-browser-runtime-events";
const ALERT_FEED: &str = "rikka-browser-notification-events";

impl Shell {
    pub(crate) fn handle_request(&mut self, tab: TabId, event: Event) {
        match event {
            Event::Dialog(dialog) => self.dialog_arrived(tab, dialog),
            Event::SignIn(request) => self.sign_in_asked(tab, request),
            Event::Permission(request) => {
                let page_services = self.browser().page_services();
                let mut requests = page_services.requests_mut();
                requests.edit(tab).prompts.push_back(request);
            }
            Event::ContextMenu(menu) => self.context_menu(tab, menu),
            Event::RequestWithdrawn(id) => {
                let page_services = self.browser().page_services();
                page_services.requests_mut().withdraw(tab, id);
            }
            Event::Found(result) => self.found(tab, result),
            Event::Fullscreen(on) => self.page_fullscreen(tab, on),
            Event::Closed(CloseReason::EngineExited) => self.crashed(tab, Crash::Engine),
            Event::FocusRequested | Event::Activated => self.tab_activated(tab),
            unanswered => drop(unanswered),
        }
    }

    fn tab_activated(&mut self, tab: TabId) {
        let active = self.active_tab();
        let placed = self
            .model()
            .window(self.id())
            .is_some_and(|layout| layout.holds(tab));
        if placed && active != Some(tab) {
            self.select(tab);
        }
    }

    pub(crate) fn page_started(&mut self, tab: TabId) {
        {
            let page_services = self.browser().page_services();
            let mut requests = page_services.requests_mut();
            let Some(tab_requests) = requests.edit_existing(tab) else {
                return;
            };
            tab_requests.crash = None;
            tab_requests.pointing = None;
            tab_requests.prompts.clear();
        }
        let browser = std::rc::Rc::clone(self.browser());
        let model = browser.model();
        self.reader.retain(|tab| model.tab(tab).is_some());
    }

    pub(crate) fn listen(&mut self) {
        {
            let model = self.model();
            let gone = |tab: TabId| model.tab(tab).is_none();
            let page_services = self.browser().page_services();
            page_services.requests_mut().release(gone);
        }
        let alive = self.browser().windows();
        let window = self.id();
        let page_services = self.browser().page_services();
        for (profile, events) in page_services.subscribe_runtimes(window, &alive) {
            stream_keyed(
                (RUNTIME_FEED, profile),
                events,
                move |shell: &mut Shell, event: RuntimeEvent| shell.runtime_event(profile, event),
            );
        }
        if let Some(events) = page_services.subscribe_alerts(window, &alive) {
            stream_keyed(ALERT_FEED, events, |shell: &mut Shell, event| {
                shell.alert_event(event)
            });
        }
    }

    fn runtime_event(&mut self, profile: ProfileId, event: RuntimeEvent) {
        match event {
            RuntimeEvent::Download(download) => self.download_changed(profile, &download),
            RuntimeEvent::DownloadRemoved(id) => {
                let page_services = self.browser().page_services();
                page_services.downloads_mut().unlink(&id);
            }
            RuntimeEvent::Extensions(extensions) => {
                let scheme = self.color_scheme();
                self.browser()
                    .extensions()
                    .listed(profile, extensions, scheme);
            }
            RuntimeEvent::ExtensionActions { session, actions } => {
                if let Some(tab) = self.browser().tab_showing(&session) {
                    let scheme = self.color_scheme();
                    self.browser().extensions().act(tab, actions, scheme);
                }
            }
            RuntimeEvent::Session(request) => self.engine_opened(profile, request),
            RuntimeEvent::Window(window) => self.engine_window_opened(window),
            RuntimeEvent::Exited(exit) => {
                tracing::warn!(?exit, "web engine exited");
                self.downloads_interrupted(profile);
            }
            _ => {}
        }
    }

    fn engine_opened(&mut self, profile: ProfileId, request: NewSessionRequest) {
        let key = match request.private {
            true => ProfileKey::Private,
            false => ProfileKey::Persistent(profile),
        };
        let named = request
            .window
            .and_then(rikka_web::WindowKey::number)
            .map(|number| WindowId(u64::from(number)));
        let sender = named
            .filter(|window| *window != self.id())
            .and_then(|window| self.browser().sender(window));
        match sender {
            Some(sender) => {
                let _ = sender.send(move |shell: &mut Shell| shell.adopt_from_engine(key, request));
            }
            None => self.adopt_from_engine(key, request),
        }
    }
}
