use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Weak};

use futures_channel::oneshot;
use rikka_engine_protocol::messages::{
    CloseTab, Permissions, Request, SidePanelOpened, TabOpened, WindowOpened, from_engine, request,
    to_engine, window_opened,
};
use rikka_sync::Mutex;
use rikka_types::Size;

use crate::cdp::Cdp;
use crate::display::{Display, Notice, View, ViewId};
use crate::downloads::Download;
use crate::error::{Error, Result};
use crate::extensions::{Extension, ExtensionAction};
use crate::outbox::Outbox;
use crate::process::supervise::{Exit, Lifetime};
use crate::runtime::event::{EngineWindow, RuntimeEvent};
use crate::runtime::gate::Gate;
use crate::runtime::handle::Runtime;
use crate::runtime::requests::{Pending, RequestId};
use crate::session::core::{SessionCore, TabId};
use crate::session::script::{Evaluated, outcome};
use crate::session::{
    CloseReason, ContextMenu, Dialog, Disposition, Event, LoadRequest, NewSessionRequest,
    PermissionRequest, Popup, ScriptMessage, Session, SessionSettings, SignIn, WindowKey,
};

const PANEL_HEIGHT: f32 = 720.0;
const PANEL_WIDTH: f32 = 360.0;

struct Arrival {
    session: Session,
    opener: Option<TabId>,
    window: Option<WindowKey>,
    disposition: Disposition,
}

struct OpenWindow {
    key: Option<WindowKey>,
    kind: window_opened::Kind,
    private: bool,
    popup: Popup,
}

impl OpenWindow {
    fn disposition(&self, active: bool) -> Disposition {
        use window_opened::Kind;
        match (self.kind, self.key) {
            (Kind::Devtools, _) => Disposition::DevTools,
            (Kind::Popup | Kind::App, _) => Disposition::Popup(self.popup),
            (Kind::Unspecified | Kind::Normal, None) => Disposition::Window,
            (Kind::Unspecified | Kind::Normal, Some(_)) if active => Disposition::Tab,
            (Kind::Unspecified | Kind::Normal, Some(_)) => Disposition::BackgroundTab,
        }
    }
}

#[derive(Default)]
struct Sessions {
    requested: HashMap<u32, Weak<SessionCore>>,
    tabs: HashMap<TabId, Weak<SessionCore>>,
    windows: HashMap<i32, OpenWindow>,
    arriving: HashMap<TabId, Arrival>,
}

#[derive(Default)]
struct Replies {
    waiting: HashMap<u32, Reply>,
    closed: bool,
}

pub(crate) enum Reply {
    Cleared(oneshot::Sender<()>),
    Permissions(oneshot::Sender<Permissions>),
    Evaluated(Evaluated),
}

pub(crate) struct RuntimeCore {
    pub(crate) gate: Arc<Gate>,
    pub(crate) cdp: Arc<Cdp>,
    display: Option<Display>,
    pub(crate) outbox: Outbox<RuntimeEvent>,
    pub(crate) ephemeral: bool,
    sessions: Mutex<Sessions>,
    replies: Mutex<Replies>,
    next_request: AtomicU32,
    running: Mutex<bool>,
    pub(crate) lifetime: Arc<Lifetime>,
}

impl std::fmt::Debug for RuntimeCore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RuntimeCore")
            .field("ephemeral", &self.ephemeral)
            .finish_non_exhaustive()
    }
}

impl RuntimeCore {
    pub(crate) fn new(display: Display, ephemeral: bool) -> RuntimeCore {
        let gate = Arc::new(Gate::new(display.hub()));
        RuntimeCore {
            cdp: Arc::new(Cdp::new(&gate)),
            gate,
            display: Some(display),
            outbox: Outbox::default(),
            ephemeral,
            sessions: Mutex::default(),
            replies: Mutex::default(),
            next_request: AtomicU32::new(1),
            running: Mutex::new(true),
            lifetime: Arc::new(Lifetime::default()),
        }
    }

    pub(crate) fn ask(&self, reply: Reply, question: impl FnOnce(u32) -> to_engine::Message) {
        let request = self.next_request();
        {
            let mut replies = self.replies.lock();
            if replies.closed {
                return;
            }
            replies.waiting.insert(request, reply);
        }
        self.gate.send(question(request));
    }

    fn answered(&self, request: u32) -> Option<Reply> {
        self.replies.lock().waiting.remove(&request)
    }

    fn next_request(&self) -> u32 {
        self.next_request.fetch_add(1, Ordering::Relaxed)
    }

    pub(crate) fn is_running(&self) -> bool {
        *self.running.lock()
    }

    fn display(&self) -> &Display {
        self.display
            .as_ref()
            .expect("the display lives until the runtime is dropped")
    }

    pub(crate) fn session(core: &Arc<RuntimeCore>, settings: SessionSettings) -> Result<Session> {
        if !core.is_running() {
            return Err(Error::EngineExited);
        }
        let settings = SessionSettings {
            private: settings.private || core.ephemeral,
            ..settings
        };
        let request = core.next_request();
        let session = core.new_session(core, request, settings);
        core.sessions
            .lock()
            .requested
            .insert(request, Arc::downgrade(&session));
        Ok(Session::new(session, Runtime(Arc::clone(core))))
    }

    fn new_session(
        &self,
        core: &Arc<RuntimeCore>,
        request: u32,
        settings: SessionSettings,
    ) -> Arc<SessionCore> {
        let view = self.display().view(settings.size);
        Arc::new(SessionCore::new(
            &self.gate,
            Arc::downgrade(core),
            request,
            view,
            settings,
        ))
    }

    pub(crate) fn forget(&self, request: u32, tab: Option<TabId>) {
        let mut sessions = self.sessions.lock();
        sessions.requested.remove(&request);
        if let Some(tab) = tab {
            sessions.tabs.remove(&tab);
        }
    }

    fn tab(&self, tab: TabId) -> Option<Arc<SessionCore>> {
        self.sessions.lock().tabs.get(&tab)?.upgrade()
    }

    fn viewed(&self, view: ViewId) -> Option<Arc<SessionCore>> {
        let sessions: Vec<Arc<SessionCore>> = self
            .sessions
            .lock()
            .tabs
            .values()
            .filter_map(Weak::upgrade)
            .collect();
        sessions
            .into_iter()
            .find(|session| session.view.id() == Some(view))
    }

    pub(crate) fn notice(core: &Arc<RuntimeCore>, notice: Notice) {
        match notice {
            Notice::Message(message) => core.handle(core, message),
            Notice::Fullscreen(view, fullscreen) => {
                if let Some(session) = core.viewed(view) {
                    session.view.set_fullscreen(fullscreen);
                    session.outbox.send(Event::Fullscreen(fullscreen));
                }
            }
            Notice::FocusWanted(view) => {
                if let Some(session) = core.viewed(view) {
                    session.outbox.send(Event::FocusRequested);
                }
            }
            Notice::Floating(view, size) => {
                core.outbox
                    .send(RuntimeEvent::Window(EngineWindow::new(view, size)));
            }
            Notice::Disconnected => core.disconnect(),
        }
    }

    fn handle(&self, core: &Arc<RuntimeCore>, message: from_engine::Message) {
        use from_engine::Message;
        match message {
            Message::Ready(_) => {
                self.gate.open();
                self.outbox.send(RuntimeEvent::Started);
            }
            Message::WindowOpened(opened) => self.window_opened(&opened),
            Message::WindowClosed(closed) => {
                self.sessions.lock().windows.remove(&closed.window);
            }
            Message::TabOpened(opened) => self.tab_opened(core, opened),
            Message::TabChanged(changed) => {
                let tab = changed.tab;
                if let Some(session) = self.tab(tab) {
                    session.changed(changed);
                }
                self.announce(tab);
            }
            Message::TabActivated(activated) => {
                let session = self.tab(activated.tab);
                if let Some(session) = session {
                    session.outbox.send(Event::Activated);
                }
            }
            Message::TabRefused(refused) => {
                let session = self.sessions.lock().requested.remove(&refused.request);
                if let Some(session) = session.and_then(|session| session.upgrade()) {
                    session.end(CloseReason::Page);
                }
            }
            Message::TabClosed(closed) => {
                let session = self.sessions.lock().tabs.remove(&closed.tab);
                if let Some(session) = session.and_then(|session| session.upgrade()) {
                    session.end(CloseReason::Page);
                }
            }
            Message::TabSaved(saved) => {
                if let Some(session) = self.tab(saved.tab) {
                    session.save(saved.saved);
                }
            }
            Message::NavigationStarted(started) => {
                if let Some(session) = self.tab(started.tab) {
                    session.started(started);
                }
            }
            Message::NavigationFinished(finished) => {
                if let Some(session) = self.tab(finished.tab) {
                    session.finished(finished);
                }
            }
            Message::FindResult(result) => {
                if let Some(session) = self.tab(result.tab) {
                    session.outbox.send(Event::Found(result.into()));
                }
            }
            Message::SidePanelOpened(opened) => self.side_panel_opened(core, opened),
            Message::Request(request) => self.asked(request),
            Message::RequestWithdrawn(withdrawn) => {
                if let Some(session) = self.tab(withdrawn.tab) {
                    session
                        .outbox
                        .send(Event::RequestWithdrawn(RequestId(withdrawn.request)));
                }
            }
            Message::Devtools(devtools) => self.cdp.receive(&devtools.message),
            Message::ScriptMessage(message) => {
                if let Some(session) = self.tab(message.tab)
                    && let Some(message) = ScriptMessage::new(message, &self.gate)
                {
                    session.outbox.send(Event::ScriptMessage(message));
                }
            }
            Message::Evaluated(evaluated) => {
                if let Some(Reply::Evaluated(reply)) = self.answered(evaluated.request) {
                    let _ = reply.send(outcome(evaluated));
                }
            }
            Message::Permissions(permissions) => {
                if let Some(Reply::Permissions(reply)) = self.answered(permissions.request) {
                    let _ = reply.send(permissions);
                }
            }
            Message::DataCleared(cleared) => {
                if let Some(Reply::Cleared(reply)) = self.answered(cleared.request) {
                    let _ = reply.send(());
                }
            }
            Message::DownloadChanged(changed) => {
                let session = self
                    .tab(changed.tab)
                    .map(|session| Session::new(session, Runtime(Arc::clone(core))));
                self.outbox
                    .send(RuntimeEvent::Download(Download::new(changed, session)));
            }
            Message::DownloadRemoved(removed) => {
                self.outbox
                    .send(RuntimeEvent::DownloadRemoved(removed.download));
            }
            Message::Extensions(extensions) => {
                self.outbox.send(RuntimeEvent::Extensions(
                    extensions
                        .extensions
                        .into_iter()
                        .map(Extension::from)
                        .collect(),
                ));
            }
            Message::ExtensionActions(actions) => {
                let Some(session) = self.tab(actions.tab) else {
                    return;
                };
                self.outbox.send(RuntimeEvent::ExtensionActions {
                    session: Session::new(session, Runtime(Arc::clone(core))),
                    actions: actions
                        .actions
                        .into_iter()
                        .map(ExtensionAction::from)
                        .collect(),
                });
            }
            Message::ViewOpened(_)
            | Message::ViewClosed(_)
            | Message::ViewRequested(_)
            | Message::SurfaceOpened(_)
            | Message::CursorChanged(_)
            | Message::PointerLockChanged(_)
            | Message::TextInputChanged(_)
            | Message::CaretMoved(_)
            | Message::SelectionPublished(_)
            | Message::SelectionWanted(_)
            | Message::DragStarted(_)
            | Message::DragAccepted(_) => {}
        }
    }

    fn window_opened(&self, opened: &WindowOpened) {
        self.sessions.lock().windows.insert(
            opened.window,
            OpenWindow {
                key: WindowKey::from_wire(opened.window_key),
                kind: opened.kind(),
                private: opened.incognito,
                popup: Popup {
                    width: opened.width,
                    height: opened.height,
                },
            },
        );
    }

    fn tab_opened(&self, core: &Arc<RuntimeCore>, opened: TabOpened) {
        let requested = {
            let mut sessions = self.sessions.lock();
            sessions.requested.remove(&opened.request)
        };
        let session = match (opened.request, requested.and_then(|weak| weak.upgrade())) {
            (0, _) => {
                let (window, disposition, private) = {
                    let sessions = self.sessions.lock();
                    let window = sessions.windows.get(&opened.window);
                    (
                        window.and_then(|window| window.key),
                        window.map_or(Disposition::Tab, |window| window.disposition(opened.active)),
                        window.is_some_and(|window| window.private),
                    )
                };
                let settings = SessionSettings {
                    private,
                    background: !opened.active,
                    ..SessionSettings::default()
                };
                let session = self.new_session(core, self.next_request(), settings);
                session.expect_tab();
                self.sessions.lock().arriving.insert(
                    opened.tab,
                    Arrival {
                        session: Session::new(Arc::clone(&session), Runtime(Arc::clone(core))),
                        opener: (opened.opener != 0).then_some(opened.opener),
                        window,
                        disposition,
                    },
                );
                session
            }
            (_, Some(session)) if !session.has_ended() => session,
            _ => {
                self.gate.send(to_engine::Message::CloseTab(CloseTab {
                    tab: opened.tab,
                    force: true,
                }));
                return;
            }
        };
        self.sessions
            .lock()
            .tabs
            .insert(opened.tab, Arc::downgrade(&session));
        session.opened(opened.tab, opened.view, opened.target);
    }

    fn announce(&self, tab: TabId) {
        let arrival = self.sessions.lock().arriving.remove(&tab);
        let Some(arrival) = arrival else {
            return;
        };
        let request = NewSessionRequest {
            uri: arrival.session.page().uri,
            disposition: arrival.disposition,
            window: arrival.window,
            private: arrival.session.settings().private,
            session: arrival.session,
        };
        match arrival.opener.and_then(|opener| self.tab(opener)) {
            Some(opener) => opener.outbox.send(Event::NewSession(request)),
            None => self.outbox.send(RuntimeEvent::Session(request)),
        }
    }

    fn side_panel_opened(&self, core: &Arc<RuntimeCore>, opened: SidePanelOpened) {
        let size = Size::new(PANEL_WIDTH, PANEL_HEIGHT);
        let view = View::opened_plainly(self.display().hub(), opened.view, size);
        let beside = self
            .tab(opened.tab)
            .map(|session| Session::new(session, Runtime(Arc::clone(core))));
        self.outbox.send(RuntimeEvent::Window(EngineWindow {
            extension: Some(opened.extension),
            beside,
            ..EngineWindow::new(view, size)
        }));
    }

    fn asked(&self, request: Request) {
        let pending = Pending::new(request.request, &self.gate);
        let (Some(session), Some(content)) = (self.tab(request.tab), request.content) else {
            return;
        };
        session.outbox.send(match content {
            request::Content::Navigation(navigation) => {
                Event::LoadRequest(LoadRequest::new(navigation, pending))
            }
            request::Content::Dialog(dialog) => Event::Dialog(Dialog::new(dialog, pending)),
            request::Content::SignIn(sign_in) => Event::SignIn(SignIn::new(sign_in, pending)),
            request::Content::Permission(permission) => {
                Event::Permission(PermissionRequest::new(permission, pending))
            }
            request::Content::Menu(menu) => {
                let scale = session.view.shared().state().desired.scale;
                Event::ContextMenu(ContextMenu::new(menu, scale, pending))
            }
        });
    }

    fn disconnect(&self) {
        *self.running.lock() = false;
        self.cdp.close();
        *self.replies.lock() = Replies {
            closed: true,
            ..Replies::default()
        };
        let sessions = std::mem::take(&mut *self.sessions.lock());
        for session in sessions
            .tabs
            .values()
            .chain(sessions.requested.values())
            .filter_map(Weak::upgrade)
        {
            session.end(CloseReason::EngineExited);
        }
    }

    pub(crate) fn exited(&self, exit: Exit) {
        self.disconnect();
        self.outbox.send(RuntimeEvent::Exited(exit));
        self.outbox.close();
    }
}

impl Drop for RuntimeCore {
    fn drop(&mut self) {
        let display = self.display.take();
        if let Some(display) = &display {
            display.stop();
        }
        self.lifetime.part(move || drop(display));
    }
}
