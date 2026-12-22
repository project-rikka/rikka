use rikka_engine_protocol::messages::navigation_finished::Cause;
use rikka_engine_protocol::messages::{NavigationFinished, NavigationRequest, answer};

use crate::runtime::requests::{Pending, RequestId};
use crate::session::handle::Session;
use crate::session::settings::WindowKey;

#[derive(Debug)]
pub struct LoadRequest {
    pub uri: String,
    pub redirect: bool,
    pub user_gesture: bool,
    pending: Pending,
}

impl LoadRequest {
    pub(crate) fn new(request: NavigationRequest, pending: Pending) -> LoadRequest {
        LoadRequest {
            uri: request.url,
            redirect: request.redirect,
            user_gesture: request.user_gesture,
            pending,
        }
    }

    #[must_use]
    pub fn id(&self) -> RequestId {
        self.pending.id()
    }

    pub fn allow(self) {
        self.pending.answer(answer::Content::Navigation(true));
    }

    pub fn deny(self) {
        drop(self);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Popup {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    Tab,
    BackgroundTab,
    Window,
    Popup(Popup),
    DevTools,
}

#[derive(Debug)]
pub struct NewSessionRequest {
    pub uri: String,
    pub disposition: Disposition,
    pub window: Option<WindowKey>,
    pub private: bool,
    pub(crate) session: Session,
}

impl NewSessionRequest {
    #[must_use]
    pub fn open(self) -> Session {
        self.session
    }

    pub fn deny(self) {
        self.session.close();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VisitCause {
    Link,
    Typed,
    Reload,
    History,
    Form,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    pub uri: String,
    pub cause: VisitCause,
    pub redirects: Vec<String>,
    pub same_document: bool,
}

impl Visit {
    pub(crate) fn new(finished: NavigationFinished) -> Visit {
        Visit {
            cause: match finished.cause() {
                Cause::Other => VisitCause::Other,
                Cause::Link => VisitCause::Link,
                Cause::Typed => VisitCause::Typed,
                Cause::Reload => VisitCause::Reload,
                Cause::History => VisitCause::History,
                Cause::Form => VisitCause::Form,
            },
            uri: finished.url,
            redirects: finished.redirects,
            same_document: finished.same_document,
        }
    }
}
