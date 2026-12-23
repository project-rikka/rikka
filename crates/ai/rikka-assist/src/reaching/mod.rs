mod calling;
mod connection;
mod gist;
mod link;
mod watch;

use rikka_sync::{Mutex, MutexGuard};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use rikka_mcp::Client;
use rikka_mcp::protocol::Tool;
use rikka_tool::ToolKit;
use rikka_watch::Watcher;
use serde_json::Value;
use tokio::runtime::Runtime;

use crate::catalog::gist_paths;
use crate::manifest::Manifest;

pub use calling::Opening;
pub(crate) use calling::{declaration, function};
pub use connection::Connection;
pub use link::AppLink;

#[derive(Clone, Debug, Default)]
pub struct Apps {
    catalogue: Arc<Catalogue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    kit: String,
    title: String,
    about: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsedTool {
    app: String,
    tool: String,
    gist: Vec<String>,
}

#[derive(Default)]
struct Catalogue {
    state: Mutex<CatalogueState>,
    watcher: Mutex<Option<Watcher>>,
    runtime: Mutex<Option<Runtime>>,
}

#[derive(Debug, Default)]
struct CatalogueState {
    reaching: HashSet<PathBuf>,
    running: Vec<Running>,
    used_tools: HashMap<String, UsedTool>,
    connections: Vec<Weak<connection::Wanted>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Described {
    app: App,
    instructions: String,
    tools: Vec<Tool>,
}

#[derive(Debug)]
struct Running {
    path: PathBuf,
    kit: ToolKit,
    described: Described,
}

impl Apps {
    #[must_use]
    pub fn watch() -> Apps {
        let apps = Apps::default();
        watch::start(&apps.catalogue);
        apps
    }

    #[must_use]
    pub fn running(&self) -> Vec<App> {
        self.catalogue
            .state()
            .running_apps()
            .into_iter()
            .map(|running| running.described.app.clone())
            .collect()
    }

    #[must_use]
    pub fn mentioned(&self, mentions: &[String]) -> Vec<App> {
        let running = self.running();
        let mut pointed: Vec<App> = Vec::new();
        for mention in mentions {
            if let Some(app) = running.iter().find(|app| app.answers_to(mention))
                && !pointed.contains(app)
            {
                pointed.push(app.clone());
            }
        }
        pointed
    }

    /// Lets [`Apps::used_tool`] name the tools of an app that is not running.
    pub fn learn(&self, manifest: &Manifest) {
        self.catalogue
            .state()
            .name_tools(manifest.title(), &manifest.tools);
    }

    #[must_use]
    pub fn used_tool(&self, tool: &str) -> Option<UsedTool> {
        self.catalogue.state().used_tools.get(tool).cloned()
    }

    #[must_use]
    pub fn connection(&self) -> Connection {
        Connection::new(&self.catalogue)
    }
}

impl App {
    #[must_use]
    pub fn new(kit: impl Into<String>, title: impl Into<String>, about: impl Into<String>) -> App {
        App {
            kit: kit.into(),
            title: title.into(),
            about: about.into(),
        }
    }

    #[must_use]
    pub fn kit(&self) -> &str {
        &self.kit
    }

    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    #[must_use]
    pub fn about(&self) -> &str {
        &self.about
    }

    #[must_use]
    pub fn answers_to(&self, mention: &str) -> bool {
        let named = mention.trim_end_matches(|letter: char| !letter.is_alphanumeric());
        !named.is_empty() && (self.kit.eq_ignore_ascii_case(named) || self.title == named)
    }
}

impl UsedTool {
    #[must_use]
    pub fn app(&self) -> &str {
        &self.app
    }

    #[must_use]
    pub fn tool(&self) -> &str {
        &self.tool
    }

    #[must_use]
    pub fn gist(&self, input: &Value) -> Option<String> {
        gist::gist(&self.gist, input)
    }
}

impl Catalogue {
    fn state(&self) -> MutexGuard<'_, CatalogueState> {
        self.state.lock()
    }

    fn begins_reaching(&self, path: &Path) -> bool {
        let mut state = self.state();
        let known = state.running.iter().any(|running| running.path == path);
        !known && state.reaching.insert(path.to_path_buf())
    }

    fn arrived(&self, path: &Path, described: Described, client: &Client) {
        let mut state = self.state();
        state.reaching.remove(path);
        let known = state.running.iter().position(|known| known.path == path);
        if known.is_some_and(|at| state.running[at].described == described) {
            return;
        }
        state.name_tools(&described.app.title, &described.tools);
        let running = Running {
            path: path.to_path_buf(),
            kit: calling::kit(&described, client),
            described,
        };
        match known {
            Some(at) => state.running[at] = running,
            None => state.running.push(running),
        }
        state.restock();
    }

    fn left(&self, path: &Path) {
        let mut state = self.state();
        state.reaching.remove(path);
        state.running.retain(|running| running.path != path);
        state.restock();
    }
}

impl Drop for Catalogue {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.lock().take() {
            runtime.shutdown_background();
        }
    }
}

impl std::fmt::Debug for Catalogue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Catalogue")
            .field("state", &*self.state.lock())
            .finish_non_exhaustive()
    }
}

impl CatalogueState {
    fn name_tools(&mut self, app: &str, tools: &[Tool]) {
        for tool in tools {
            self.used_tools.insert(
                tool.name.clone(),
                UsedTool {
                    app: app.to_owned(),
                    tool: tool.title.clone().unwrap_or_else(|| tool.name.clone()),
                    gist: gist_paths(tool),
                },
            );
        }
    }

    fn running_apps(&self) -> Vec<&Running> {
        let mut running_apps: Vec<&Running> = Vec::new();
        for running in &self.running {
            if running.kit.functions().is_empty() {
                continue;
            }
            if running_apps
                .iter()
                .any(|earlier| earlier.kit.name().eq_ignore_ascii_case(running.kit.name()))
            {
                tracing::debug!("{} is offered twice, keeping the first", running.kit.name());
                continue;
            }
            running_apps.push(running);
        }
        running_apps
    }

    fn running_kits(&self) -> Vec<ToolKit> {
        self.running_apps()
            .into_iter()
            .map(|running| running.kit.clone())
            .collect()
    }

    fn restock(&mut self) {
        self.connections.retain(|wanted| wanted.strong_count() > 0);
        let kits = self.running_kits();
        for wanted in self.connections.iter().filter_map(Weak::upgrade) {
            wanted.restock(&kits);
        }
    }
}
