use browser_pages::{Cause, IconCandidate, Visited, best_icon, is_recorded_scheme};
use browser_store::{Picture, Transition, Visit};
use rikka_app::prelude::*;
use rikka_web::{
    CloseReason, Disposition, Event, LoadRequest, NewSessionRequest, PageState, VisitCause,
};

use crate::page::{Live, LiveIcon};
use crate::shell::Shell;
use browser_model::{Favicon, Placement, ProfileKey, TabId};

const FAVICON: &str = "rikka-browser-favicon";

enum FaviconUpdate {
    Fetch(String),
    Stored(Favicon),
    Same,
}

impl Shell {
    pub(crate) fn handle_event(&mut self, tab: TabId, event: Event) {
        match event {
            Event::Changed => {
                if let Some(page) = self.page_of(tab) {
                    self.follow(tab, &page);
                    self.follow_crash(tab, page.crashed);
                }
            }
            Event::PageStarted(_) => self.started(tab),
            Event::PageStopped { .. } => self.stopped(tab),
            Event::LoadRequest(request) => self.decide(tab, request),
            Event::NewSession(request) => self.session_opened(tab, request),
            Event::Closed(CloseReason::Page) => self.close(tab),
            Event::Saved(state) => self.state_captured(tab, &state),
            Event::Visit(visit) => self.visited(tab, visit),
            Event::ScriptMessage(message)
                if crate::translate::is_translation_message(&message.name) =>
            {
                self.handle_translation_message(tab, message);
            }
            unanswered => self.handle_request(tab, unanswered),
        }
    }

    fn page_of(&self, tab: TabId) -> Option<PageState> {
        self.view_of(tab).map(|view| view.page())
    }

    pub(crate) fn follow(&mut self, tab: TabId, page: &PageState) {
        let translated = self.browser.translations().tabs().shows_translation(tab);
        let mut model = self.browser.edit();
        let store = model.store().clone();
        let Some(tab_entry) = model.tab_mut(tab) else {
            return;
        };
        let title = (*tab_entry.meta.title).clone();
        let url = (*tab_entry.meta.url).clone();
        tab_entry.meta.follow(page);
        let moved = url != *tab_entry.meta.url || title != *tab_entry.meta.title;
        let rehosted =
            browser_pages::web_host(&url) != browser_pages::web_host(&tab_entry.meta.url);
        if let Some(profile) = tab_entry.persistent_profile()
            && is_recorded_scheme(&tab_entry.meta.url)
            && title != *tab_entry.meta.title
            && !tab_entry.meta.title.is_empty()
            && !translated
        {
            store.set_title(
                profile,
                (*tab_entry.meta.url).clone(),
                (*tab_entry.meta.title).clone(),
            );
        }
        let navigated = url != *tab_entry.meta.url;
        let shown = match (
            tab_entry.live_mut(),
            best_icon(
                &page.uri,
                page.icons.iter().map(|icon| IconCandidate {
                    url: &icon.url,
                    touch: icon.touch,
                    sizes: &icon.sizes,
                }),
                !page.loading,
            ),
        ) {
            (Some(live), Some(icon)) => match &live.icon {
                Some(live_icon) if live_icon.url == icon => match (&live_icon.favicon, navigated) {
                    (Some(favicon), true) => FaviconUpdate::Stored(favicon.clone()),
                    _ => FaviconUpdate::Same,
                },
                _ => {
                    live.icon = Some(LiveIcon {
                        url: icon.clone(),
                        favicon: None,
                    });
                    FaviconUpdate::Fetch(icon)
                }
            },
            _ => FaviconUpdate::Same,
        };
        model.remember_home(tab);
        drop(model);
        match shown {
            FaviconUpdate::Fetch(icon) => self.fetch_favicon(tab, icon),
            FaviconUpdate::Stored(favicon) => self.show_favicon(tab, favicon),
            FaviconUpdate::Same => {}
        }
        if rehosted {
            self.fit_zoom(tab);
        }
        if moved {
            self.schedule_save();
        }
    }

    fn fetch_favicon(&mut self, tab: TabId, icon: String) {
        let fetched = icon.clone();
        spawn_keyed(
            (FAVICON, tab),
            crate::favicons::fetched(fetched, self.color_scheme()),
            move |shell: &mut Shell, fetched: Option<Favicon>| {
                if let Some(favicon) = fetched {
                    shell.favicon_fetched(tab, &icon, favicon);
                }
            },
        );
    }

    fn favicon_fetched(&mut self, tab: TabId, icon: &str, favicon: Favicon) {
        {
            let mut model = self.browser.edit();
            let Some(live_icon) = model
                .tab_mut(tab)
                .and_then(|tab_entry| tab_entry.live_mut())
                .and_then(|live| live.icon.as_mut())
                .filter(|live_icon| live_icon.url == icon)
            else {
                return;
            };
            live_icon.favicon = Some(favicon.clone());
        }
        self.show_favicon(tab, favicon);
    }

    fn show_favicon(&mut self, tab: TabId, favicon: Favicon) {
        let mut model = self.browser.edit();
        let store = model.store().clone();
        let Some(tab_entry) = model.tab_mut(tab) else {
            return;
        };
        let page = (*tab_entry.meta.url).clone();
        if tab_entry.persistent_profile().is_some() && is_recorded_scheme(&page) {
            match Picture::new(favicon.width, favicon.height, favicon.rgba.to_vec()) {
                Ok(picture) => store.set_favicon(page, picture),
                Err(error) => tracing::debug!(%error, "failed to store favicon"),
            }
        }
        if tab_entry.meta.favicon.as_ref() != Some(&favicon) {
            tab_entry.meta.favicon.set(Some(favicon));
        }
        model.remember_home(tab);
    }

    fn started(&mut self, tab: TabId) {
        self.page_started(tab);
        self.reader_started(tab);
        self.translation_started(tab);
    }

    fn stopped(&mut self, tab: TabId) {
        self.probe_reader(tab);
        self.capture_state(tab);
    }

    fn visited(&mut self, tab: TabId, visit: rikka_web::Visit) {
        if self.page_of(tab).is_some_and(|page| !page.loading) {
            self.capture_state(tab);
        }
        let found = match visit.cause {
            VisitCause::Typed => Transition::Typed,
            VisitCause::Reload => Transition::Reload,
            VisitCause::History => Transition::BackForward,
            VisitCause::Form => Transition::Form,
            VisitCause::Link | VisitCause::Other => Transition::Link,
        };
        let chain = match visit.redirects.is_empty() {
            true => vec![visit.uri],
            false => visit.redirects,
        };
        let mut model = self.browser.edit();
        let store = model.store().clone();
        let Some(tab_entry) = model.tab_mut(tab) else {
            return;
        };
        let visited = tab_entry.visit_tracker.visited(&chain, Some(found));
        if let Some(profile) = tab_entry.persistent_profile() {
            for Visited { url, transition } in visited {
                store.record_visit(profile, Visit::new(url, transition));
            }
        }
    }

    fn decide(&mut self, tab: TabId, request: LoadRequest) {
        if !self.peeks(tab, &request) {
            request.allow();
            return;
        }
        let uri = request.uri.clone();
        request.deny();
        self.peek_from(tab, uri);
    }

    fn session_opened(&mut self, opener: TabId, request: NewSessionRequest) {
        let Some(key) = self.model().tab(opener).map(|tab_entry| tab_entry.profile) else {
            request.deny();
            return;
        };
        let (uri, disposition) = (request.uri.clone(), request.disposition);
        let live = self.dressed(key, request);
        if let Some(live) = self.route_new_window(opener, key, live, &uri, disposition) {
            self.adopt(Placement::After(opener), live, uri, disposition);
        }
    }

    pub(crate) fn adopt_from_engine(&mut self, key: ProfileKey, request: NewSessionRequest) {
        let (uri, disposition) = (request.uri.clone(), request.disposition);
        let live = self.dressed(key, request);
        match disposition {
            Disposition::Tab | Disposition::BackgroundTab if !self.little() => {
                self.adopt(Placement::Top, live, uri, disposition);
            }
            _ => self.open_apart(key, live, uri, disposition),
        }
    }

    fn dressed(&self, key: ProfileKey, request: NewSessionRequest) -> Live {
        if request.disposition == Disposition::DevTools {
            return Live::untouched(request.open());
        }
        let live = Live::adopt(request.open());
        self.browser.dress(key, &live.view);
        live
    }

    pub(crate) fn adopt(
        &mut self,
        placement: Placement,
        live: Live,
        uri: String,
        disposition: Disposition,
    ) {
        let focus = disposition != Disposition::BackgroundTab;
        let adopted = {
            let mut model = self.browser.edit();
            let tab = model.adopt_tab(self.id, live, uri, placement, focus);
            if let Some(tab_entry) = tab.and_then(|tab| model.tab_mut(tab)) {
                tab_entry.visit_tracker.set_cause(Cause::Link);
            }
            tab
        };
        if adopted.is_some() {
            self.changed();
        }
    }
}
