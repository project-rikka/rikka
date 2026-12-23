use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Weak};
use std::time::Duration;

use futures_util::StreamExt as _;
use rikka_sync::Mutex;
use rikka_web::{Devtools, DevtoolsEvent, Dialog, Event, PageState, Session, World};
use serde_json::{Value, json};
use tokio::sync::{OnceCell, broadcast, watch};

use crate::Told;
use crate::browser::Inner;
use crate::elements::Elements;

const HEARD_EVENTS: usize = 1024;
const LOAD_PATIENCE: Duration = Duration::from_secs(20);
const QUIET_PATIENCE: Duration = Duration::from_secs(4);
const SETTLE_ROUNDS: usize = 3;
const WORLD: &str = "ade-browser";
const QUIET: &str = "new Promise(done => {
    const rest = () => { clearTimeout(timer); clearTimeout(limit); watching.disconnect(); done(0); };
    const watching = new MutationObserver(() => { clearTimeout(timer); timer = setTimeout(rest, 150); });
    let timer = setTimeout(rest, 150);
    const limit = setTimeout(rest, 2500);
    watching.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
})";

pub(crate) struct Tab {
    pub(crate) id: u64,
    pub(crate) session: Session,
    pub(crate) elements: Mutex<Elements>,
    pub(crate) seen: Mutex<Vec<String>>,
    pub(crate) picture_scale: Mutex<f64>,
    page: watch::Sender<PageState>,
    dialog: watch::Sender<Option<u64>>,
    dialogs: Mutex<Vec<Dialog>>,
    devtools: OnceCell<Arc<Devtools>>,
    pub(crate) heard: broadcast::Sender<DevtoolsEvent>,
    frames: Mutex<HashMap<String, String>>,
}

impl Tab {
    pub(crate) fn new(id: u64, session: Session) -> Tab {
        session.draw_unseen(true);
        Tab {
            id,
            page: watch::channel(session.page()).0,
            session,
            elements: Mutex::default(),
            seen: Mutex::default(),
            picture_scale: Mutex::new(1.0),
            dialog: watch::channel(None).0,
            dialogs: Mutex::default(),
            devtools: OnceCell::new(),
            heard: broadcast::channel(HEARD_EVENTS).0,
            frames: Mutex::default(),
        }
    }

    pub(crate) async fn follow(self: Arc<Tab>, browser: Weak<Inner>) {
        let Some(mut events) = self.session.events() else {
            return;
        };
        while let Some(event) = events.next().await {
            let Some(browser) = browser.upgrade() else {
                return;
            };
            match event {
                Event::Changed | Event::PageStarted(_) | Event::PageStopped { .. } => {
                    self.page.send_replace(self.session.page());
                    browser.changed();
                }
                Event::Dialog(dialog) => self.dialog_opened(dialog, &browser),
                Event::RequestWithdrawn(id) => {
                    self.dialogs.lock().retain(|dialog| dialog.id() != id);
                    self.dialogs_changed(&browser);
                }
                Event::NewSession(request) => browser.adopt(request),
                Event::Closed(_) => {
                    browser.gone(self.id);
                    return;
                }
                _ => {}
            }
        }
    }

    fn dialog_opened(&self, dialog: Dialog, browser: &Inner) {
        self.dialogs.lock().push(dialog);
        self.dialogs_changed(browser);
    }

    fn dialogs_changed(&self, browser: &Inner) {
        let open = self.dialogs.lock().len();
        self.dialog
            .send_modify(|shown| *shown = (open > 0).then(|| shown.unwrap_or(0) + 1));
        browser.changed();
    }

    pub(crate) fn page(&self) -> PageState {
        self.session.page()
    }

    pub(crate) fn dialog<T>(&self, read: impl FnOnce(&Dialog) -> T) -> Option<T> {
        self.dialogs.lock().first().map(read)
    }

    pub(crate) fn answer_dialog(
        &self,
        accept: bool,
        text: Option<String>,
        browser: &Inner,
    ) -> Told<()> {
        let dialog = {
            let mut dialogs = self.dialogs.lock();
            match dialogs.is_empty() {
                true => return Err("no dialog is open".to_owned()),
                false => dialogs.remove(0),
            }
        };
        match accept {
            true => {
                let text = text.unwrap_or_else(|| dialog.default_text.clone());
                dialog.accept(text);
            }
            false => dialog.dismiss(),
        }
        self.dialogs_changed(browser);
        Ok(())
    }

    pub(crate) async fn unless_held<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let mut dialog = self.dialog.subscribe();
        tokio::select! {
            done = work => Some(done),
            _ = dialog.wait_for(Option::is_some) => None,
        }
    }

    pub(crate) async fn devtools(self: &Arc<Tab>) -> Told<&Devtools> {
        self.devtools
            .get_or_try_init(|| async {
                let (devtools, mut events) = self.session.devtools().await.map_err(told)?;
                let devtools = Arc::new(devtools);
                let following = Arc::downgrade(self);
                let attached = Arc::downgrade(&devtools);
                tokio::spawn(async move {
                    while let Some(event) = events.next().await {
                        let (Some(tab), Some(devtools)) = (following.upgrade(), attached.upgrade())
                        else {
                            return;
                        };
                        tab.heard(event, &devtools).await;
                    }
                });
                for (method, params) in [
                    ("Page.enable", json!({})),
                    ("DOM.enable", json!({})),
                    (
                        "Emulation.setFocusEmulationEnabled",
                        json!({ "enabled": true }),
                    ),
                    ("Target.setAutoAttach", auto_attach()),
                ] {
                    devtools.call(method, params).await.map_err(told)?;
                }
                Ok(devtools)
            })
            .await
            .map(Arc::as_ref)
    }

    async fn heard(&self, event: DevtoolsEvent, devtools: &Devtools) {
        match event.method.as_str() {
            "Target.attachedToTarget" => {
                let child = event.params["sessionId"].as_str().unwrap_or_default();
                let frame = event.params["targetInfo"]["targetId"].as_str();
                if let Some(frame) = frame {
                    self.frames
                        .lock()
                        .insert(frame.to_owned(), child.to_owned());
                }
                for (method, params) in [
                    ("DOM.enable", json!({})),
                    ("Target.setAutoAttach", auto_attach()),
                ] {
                    if let Err(error) = devtools.call_in(child, method, params).await {
                        tracing::debug!(%error, "a frame left while it was attached");
                    }
                }
            }
            "Target.detachedFromTarget" => {
                let child = event.params["sessionId"].as_str().unwrap_or_default();
                self.frames.lock().retain(|_, session| session != child);
                self.elements.lock().forget(child);
            }
            "Page.frameNavigated" if event.params["frame"]["parentId"].is_null() => {
                self.elements.lock().forget(&event.session);
            }
            _ => {}
        }
        let _ = self.heard.send(event);
    }

    pub(crate) fn frame_session(&self, frame: &str) -> Option<String> {
        self.frames.lock().get(frame).cloned()
    }

    pub(crate) async fn call(self: &Arc<Tab>, method: &str, params: Value) -> Told<Value> {
        self.devtools()
            .await?
            .call(method, params)
            .await
            .map_err(|error| format!("{method}: {error}"))
    }

    pub(crate) async fn call_in(
        self: &Arc<Tab>,
        session: &str,
        method: &str,
        params: Value,
    ) -> Told<Value> {
        self.devtools()
            .await?
            .call_in(session, method, params)
            .await
            .map_err(|error| format!("{method}: {error}"))
    }

    pub(crate) async fn read(&self, source: &str) -> Told<Value> {
        self.session
            .evaluate(source, &World::isolated(WORLD))
            .await
            .map_err(told)
    }

    pub(crate) async fn loaded(&self) -> bool {
        let mut page = self.page.subscribe();
        tokio::time::timeout(LOAD_PATIENCE, page.wait_for(|page| !page.loading))
            .await
            .is_ok()
    }

    pub(crate) async fn settle(&self) {
        for _ in 0..SETTLE_ROUNDS {
            let quiet = tokio::time::timeout(QUIET_PATIENCE, self.read(QUIET));
            let Some(quieted) = self.unless_held(quiet).await else {
                return;
            };
            let same_document = matches!(quieted, Ok(Ok(_)));
            if self.page.borrow().loading {
                self.loaded().await;
            } else if same_document {
                return;
            }
        }
    }
}

pub(crate) fn told(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn auto_attach() -> Value {
    json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true })
}
