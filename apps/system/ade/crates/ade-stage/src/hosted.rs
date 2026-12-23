use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Weak};
use std::time::Duration;

use rikka_assist::{AppLink, HostLine, Opening};
use rikka_embed::Embed;
use rikka_sync::Mutex;
use rikka_tool::ToolKitSet;

use crate::error::{Error, Result};
use crate::installed::{AgentApp, Installed};
use crate::process::Process;
use crate::stage::Embedding;

const LAUNCH_PATIENCE: Duration = Duration::from_secs(60);

const ACTIVATION_TOKEN: &str = "XDG_ACTIVATION_TOKEN";

const EXIT_THREAD: &str = "ade-app-exit";

type Watcher = Arc<dyn Fn() + Send + Sync>;

/// An app the agent has open, with the screen its windows are on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedApp {
    pub id: u64,
    pub kit: String,
    pub title: String,
    pub embed: Embed,
}

/// The apps one conversation's agent opens for itself.
///
/// Their tools are on the shelf from the start; an app starts with the first call that needs
/// it and stays until it is closed or the conversation goes.
#[derive(Clone)]
pub struct HostedApps(Arc<Inner>);

struct Inner {
    installed: Installed,
    embedding: Embedding,
    shelf: ToolKitSet,
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    open: Mutex<Open>,
    watcher: Mutex<Option<Watcher>>,
}

#[derive(Default)]
struct Open {
    last: u64,
    apps: Vec<Running>,
}

struct Running {
    _process: Process,
    shown: OpenedApp,
    link: Option<AppLink>,
    program: PathBuf,
}

/// What came of opening an app's work outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handover {
    Opened,
    /// The app holds changes that no file has yet, so nothing was opened.
    Unsaved,
}

pub(crate) struct Follower(Weak<Inner>);

impl Follower {
    pub(crate) fn is_alive(&self) -> bool {
        self.0.strong_count() > 0
    }

    pub(crate) fn restock(&self, apps: &[AgentApp]) {
        if let Some(inner) = self.0.upgrade() {
            Inner::restock(&inner, apps);
        }
    }
}

impl HostedApps {
    #[must_use]
    pub fn new(installed: Installed, embedding: Embedding) -> HostedApps {
        let inner = Arc::new(Inner {
            installed: installed.clone(),
            embedding,
            shelf: ToolKitSet::new(),
            turns: Mutex::default(),
            open: Mutex::default(),
            watcher: Mutex::default(),
        });
        installed.followed_by(Follower(Arc::downgrade(&inner)));
        HostedApps(inner)
    }

    pub(crate) fn isolated(&self) -> HostedApps {
        HostedApps::new(self.0.installed.clone(), self.0.embedding.clone())
    }

    pub(crate) fn shelf(&self) -> &ToolKitSet {
        &self.0.shelf
    }

    #[must_use]
    pub fn opened(&self) -> Vec<OpenedApp> {
        let open = self.0.open.lock();
        open.apps
            .iter()
            .map(|running| running.shown.clone())
            .collect()
    }

    /// Calls `watcher`, from any thread, whenever [`HostedApps::opened`] changed.
    pub fn watch(&self, watcher: impl Fn() + Send + Sync + 'static) {
        *self.0.watcher.lock() = Some(Arc::new(watcher));
    }

    /// Opens the files an app has open in the person's own copy of it, which `token` lets raise
    /// its window.
    pub async fn open_outside(
        &self,
        id: u64,
        token: Option<String>,
    ) -> std::result::Result<Handover, String> {
        let reached = {
            let open = self.0.open.lock();
            open.apps
                .iter()
                .find(|running| running.shown.id == id)
                .and_then(|running| {
                    let link = running.link.clone()?;
                    Some((link, running.shown.kit.clone(), running.program.clone()))
                })
        };
        let (link, kit, program) = reached.ok_or_else(|| "the app is not open".to_owned())?;
        let documents = link.documents(&kit).await?;
        if documents.unsaved {
            return Ok(Handover::Unsaved);
        }
        let mut command = Command::new(program);
        command.args(documents.files);
        if let Some(token) = token {
            command.env(ACTIVATION_TOKEN, token);
        }
        rikka_open::spawn_detached(&mut command).map_err(|error| error.to_string())?;
        Ok(Handover::Opened)
    }

    /// Closes an app's windows as the person would, so that it can still ask to save; an app
    /// without a window ends at once.
    pub fn close(&self, id: u64) {
        let Some(app) = self.opened().into_iter().find(|app| app.id == id) else {
            return;
        };
        let windows = app.embed.windows();
        if windows.is_empty() {
            self.0.ended(id);
        }
        for window in windows {
            app.embed.close_window(window.id);
        }
    }
}

impl std::fmt::Debug for HostedApps {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HostedApps")
            .field("opened", &self.opened())
            .finish_non_exhaustive()
    }
}

impl Inner {
    fn restock(inner: &Arc<Inner>, apps: &[AgentApp]) {
        inner.shelf.replace(apps.iter().map(|app| {
            let opener = Arc::downgrade(inner);
            let opened = app.clone();
            app.manifest().toolkit(&Opening::new(move || {
                let opener = opener.clone();
                let app = opened.clone();
                async move {
                    match opener.upgrade() {
                        Some(inner) => tokio::spawn(inner.reach(app))
                            .await
                            .map_err(|error| error.to_string())?,
                        None => Err("this conversation has ended".to_owned()),
                    }
                }
            }))
        }));
    }

    async fn reach(self: Arc<Inner>, app: AgentApp) -> Result<AppLink, String> {
        let kit = app.manifest().kit().to_owned();
        let title = app.manifest().title().to_owned();
        let turn = Arc::clone(self.turns.lock().entry(kit.clone()).or_default());
        let _turn = turn.lock().await;
        if let Some(link) = self.live(&kit) {
            return Ok(link);
        }
        let launching = Arc::clone(&self);
        let (id, line) = tokio::task::spawn_blocking(move || launching.launch(&app))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        let answered = match tokio::time::timeout(LAUNCH_PATIENCE, line.answered()).await {
            Ok(Ok(link)) => Ok(link),
            Ok(Err(reason)) => Err(format!("{title} ended before it was ready: {reason}")),
            Err(_) => Err(format!(
                "{title} did not open within {} seconds",
                LAUNCH_PATIENCE.as_secs()
            )),
        };
        match &answered {
            Ok(link) => self.answered(id, link),
            Err(_) => self.ended(id),
        }
        answered
    }

    fn live(&self, kit: &str) -> Option<AppLink> {
        let open = self.open.lock();
        open.apps
            .iter()
            .find(|running| running.shown.kit == kit)?
            .link
            .clone()
            .filter(|link| !link.is_closed())
    }

    fn launch(self: &Arc<Inner>, app: &AgentApp) -> Result<(u64, HostLine)> {
        let embed = self.embedding.start()?;
        let observing = Arc::downgrade(self);
        embed.observe(move || {
            if let Some(inner) = observing.upgrade() {
                inner.changed();
            }
        });
        let failed = |source| Error::Launch {
            program: app.program().display().to_string(),
            source,
        };
        let (process, mut child, line) = Process::start(app.program(), &embed).map_err(failed)?;
        let (id, replaced) = {
            let mut open = self.open.lock();
            open.last += 1;
            let id = open.last;
            let replaced: Vec<Running> = open
                .apps
                .extract_if(.., |running| running.shown.kit == app.manifest().kit())
                .collect();
            open.apps.push(Running {
                shown: OpenedApp {
                    id,
                    kit: app.manifest().kit().to_owned(),
                    title: app.manifest().title().to_owned(),
                    embed,
                },
                link: None,
                _process: process,
                program: app.program().clone(),
            });
            (id, replaced)
        };
        drop(replaced);
        let waiting = Arc::downgrade(self);
        std::thread::Builder::new()
            .name(EXIT_THREAD.to_owned())
            .spawn(move || {
                if let Err(error) = child.wait() {
                    tracing::warn!(%error, "lost track of an agent's app");
                }
                if let Some(inner) = waiting.upgrade() {
                    inner.ended(id);
                }
            })
            .map_err(failed)?;
        self.changed();
        Ok((id, line))
    }

    fn answered(&self, id: u64, link: &AppLink) {
        let mut open = self.open.lock();
        if let Some(running) = open.apps.iter_mut().find(|running| running.shown.id == id) {
            running.link = Some(link.clone());
        }
    }

    fn ended(&self, id: u64) {
        let gone: Vec<Running> = {
            let mut open = self.open.lock();
            open.apps
                .extract_if(.., |running| running.shown.id == id)
                .collect()
        };
        if gone.is_empty() {
            return;
        }
        drop(gone);
        self.changed();
    }

    fn changed(&self) {
        let watcher = self.watcher.lock().clone();
        if let Some(watcher) = watcher {
            watcher();
        }
    }
}
