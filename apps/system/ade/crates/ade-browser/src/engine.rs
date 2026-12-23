use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use futures_util::StreamExt as _;
use rikka_sync::Mutex;
use rikka_web::{
    DownloadState, Preferences, Profile, Runtime, RuntimeBuilder, RuntimeEvent, Session,
    SessionSettings,
};
use tokio::runtime::Runtime as Tokio;

use crate::Told;
use crate::browser::Inner;

const WORKERS: usize = 2;
const THREADS: &str = "ade-browser";

type Prepare = dyn Fn(RuntimeBuilder, Preferences) -> RuntimeBuilder + Send + Sync;

/// The agents' Chromium with a profile of its own, shared by every conversation and started by
/// the first page one of them opens.
#[derive(Clone)]
pub struct Engine(Arc<Shared>);

struct Shared {
    tokio: Option<Tokio>,
    folder: Option<PathBuf>,
    downloads: Option<PathBuf>,
    prepare: Box<Prepare>,
    running: Mutex<Option<Runtime>>,
    browsers: Mutex<Vec<Weak<Inner>>>,
}

impl Engine {
    /// Keeps sign-ins in `folder`; without one every start is a blank profile. Before each start
    /// `prepare` settles the builder and the preferences it runs with.
    pub fn new(
        folder: Option<PathBuf>,
        downloads: Option<PathBuf>,
        prepare: impl Fn(RuntimeBuilder, Preferences) -> RuntimeBuilder + Send + Sync + 'static,
    ) -> std::io::Result<Engine> {
        let tokio = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(WORKERS)
            .thread_name(THREADS)
            .enable_all()
            .build()?;
        Ok(Engine(Arc::new(Shared {
            tokio: Some(tokio),
            folder,
            downloads,
            prepare: Box::new(prepare),
            running: Mutex::new(None),
            browsers: Mutex::default(),
        })))
    }

    pub(crate) fn spawn<T: Send + 'static>(
        &self,
        work: impl Future<Output = T> + Send + 'static,
    ) -> Option<tokio::task::JoinHandle<T>> {
        Some(self.0.tokio.as_ref()?.spawn(work))
    }

    pub(crate) fn serves(&self, browser: &Arc<Inner>) {
        let mut browsers = self.0.browsers.lock();
        browsers.retain(|known| known.strong_count() > 0);
        browsers.push(Arc::downgrade(browser));
    }

    pub(crate) fn session(&self, settings: SessionSettings) -> Told<Session> {
        self.runtime()?
            .session(settings)
            .map_err(|error| error.to_string())
    }

    fn runtime(&self) -> Told<Runtime> {
        let mut running = self.0.running.lock();
        if let Some(runtime) = running.as_ref().filter(|runtime| runtime.is_running()) {
            return Ok(runtime.clone());
        }
        let profile = self
            .0
            .folder
            .clone()
            .map_or(Profile::Ephemeral, Profile::Persistent);
        let preferences = match &self.0.downloads {
            Some(folder) => Preferences::new().download_folder(folder),
            None => Preferences::new(),
        };
        let builder = Runtime::builder().profile(profile);
        let runtime = (self.0.prepare)(builder, preferences)
            .start()
            .map_err(|error| format!("the browser did not start: {error}"))?;
        if let Some(mut events) = runtime.events() {
            let engine = Arc::downgrade(&self.0);
            self.spawn(async move {
                while let Some(event) = events.next().await {
                    let Some(engine) = engine.upgrade() else {
                        return;
                    };
                    engine.heard(event);
                }
            });
        }
        *running = Some(runtime.clone());
        Ok(runtime)
    }
}

impl Shared {
    fn heard(&self, event: RuntimeEvent) {
        match event {
            RuntimeEvent::Session(request) => request.deny(),
            RuntimeEvent::Download(download) => {
                let Some(session) = &download.session else {
                    return;
                };
                let told = match (download.state, &download.path) {
                    (DownloadState::Finished, Some(path)) => {
                        format!("downloaded {}", path.display())
                    }
                    (DownloadState::Failed, _) => {
                        format!("the download of {} failed", download.uri)
                    }
                    _ => return,
                };
                if let Some(browser) = self.browser_of(session) {
                    browser.note(told);
                }
            }
            _ => {}
        }
    }

    fn browser_of(&self, session: &Session) -> Option<Arc<Inner>> {
        self.browsers
            .lock()
            .iter()
            .filter_map(Weak::upgrade)
            .find(|browser| browser.holds(session))
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        if let Some(tokio) = self.tokio.take() {
            tokio.shutdown_background();
        }
    }
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Engine")
            .field(
                "folder",
                &self.0.folder.as_deref().map(Path::display).is_some(),
            )
            .field("running", &self.0.running.lock().is_some())
            .finish_non_exhaustive()
    }
}
