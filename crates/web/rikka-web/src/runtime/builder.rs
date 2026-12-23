use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use rikka_clipboard::Clipboard;
use rikka_picture::SharedGpu;

use crate::display::Display;
use crate::error::{Error, Result};
use crate::preferences::Preferences;
use crate::process::launch::{Launch, launch};
use crate::process::locate;
use crate::process::profile::{Profile, ProfileFolder};
use crate::process::supervise::{self, Exit, Lifetime};
use crate::runtime::core::RuntimeCore;
use crate::runtime::handle::Runtime;

const GPU_PATIENCE: Duration = Duration::from_secs(5);

#[must_use]
#[derive(Debug, Default)]
pub struct RuntimeBuilder {
    profile: Profile,
    language: Option<String>,
    preferences: Preferences,
    gpu: Option<SharedGpu>,
    clipboard: Option<Clipboard>,
}

impl RuntimeBuilder {
    pub fn profile(mut self, profile: Profile) -> RuntimeBuilder {
        self.profile = profile;
        self
    }

    pub fn language(mut self, language: impl Into<String>) -> RuntimeBuilder {
        self.language = Some(language.into());
        self
    }

    pub fn preferences(mut self, preferences: Preferences) -> RuntimeBuilder {
        self.preferences = preferences;
        self
    }

    pub fn gpu(mut self, gpu: SharedGpu) -> RuntimeBuilder {
        self.gpu = Some(gpu);
        self
    }

    pub fn clipboard(mut self, clipboard: Clipboard) -> RuntimeBuilder {
        self.clipboard = Some(clipboard);
        self
    }

    pub fn start(self) -> Result<Runtime> {
        let program = locate::program()?;
        let ephemeral = self.profile.is_ephemeral();
        let folder = self.profile.prepare()?;
        let (socket, engine_socket) = rikka_engine_protocol::pair().map_err(Error::Spawn)?;
        let routed: Arc<OnceLock<Weak<RuntimeCore>>> = Arc::new(OnceLock::new());
        let notified = Arc::clone(&routed);
        let clipboard = self.session_clipboard();
        let display = Display::start(socket, clipboard, move |notice| {
            if let Some(core) = notified.get().and_then(Weak::upgrade) {
                RuntimeCore::notice(&core, notice);
            }
        })
        .map_err(Error::Spawn)?;
        let core = Arc::new(RuntimeCore::new(display, ephemeral));
        let _ = routed.set(Arc::downgrade(&core));
        let runtime = Runtime(core);
        runtime.set_preferences(&self.preferences.over(Preferences::base()));

        let launcher = Launcher {
            program,
            folder,
            language: self.language,
            socket: engine_socket,
            gpu: self.gpu,
            core: Arc::downgrade(&runtime.0),
            lifetime: Arc::clone(&runtime.0.lifetime),
        };
        let launching = std::thread::Builder::new()
            .name("rikka-web-launch".into())
            .spawn(move || launcher.run())
            .map_err(Error::Spawn)?;
        supervise::close_later(launching);
        Ok(runtime)
    }

    fn session_clipboard(&self) -> Option<Clipboard> {
        match &self.clipboard {
            Some(clipboard) => Some(clipboard.share()),
            None => Clipboard::connect()
                .inspect_err(|error| {
                    tracing::debug!(%error, "the engine has no session clipboard");
                })
                .ok(),
        }
    }
}

struct Launcher {
    program: PathBuf,
    folder: ProfileFolder,
    language: Option<String>,
    socket: OwnedFd,
    gpu: Option<SharedGpu>,
    core: Weak<RuntimeCore>,
    lifetime: Arc<Lifetime>,
}

impl Launcher {
    fn run(self) {
        let gpu = self
            .gpu
            .or_else(|| SharedGpu::wait(GPU_PATIENCE).map(Arc::unwrap_or_clone));
        if gpu.is_none() {
            tracing::info!("no GPU published, the engine renders in software");
        }
        if self.lifetime.is_abandoned() {
            self.lifetime.fail();
            return;
        }
        let launched = launch(&Launch {
            program: &self.program,
            folder: &self.folder,
            language: self.language.as_deref(),
            socket: &self.socket,
            gpu: gpu.as_ref(),
        });
        drop(self.socket);
        let core = self.core.clone();
        let watched = launched.and_then(|child| {
            supervise::watch(child, self.folder, move |exit| {
                if let Some(core) = core.upgrade() {
                    core.exited(exit);
                }
            })
            .map_err(Error::Spawn)
        });
        match watched {
            Ok(watch) => self.lifetime.watch(watch),
            Err(error) => {
                tracing::error!(%error, "failed to launch the engine");
                if let Some(core) = self.core.upgrade() {
                    core.exited(Exit::Unlaunched);
                }
                self.lifetime.fail();
            }
        }
    }
}
