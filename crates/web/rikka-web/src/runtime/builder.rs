use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use rikka_clipboard::Clipboard;
use rikka_gecko_protocol::Target;
use rikka_picture::SharedGpu;

use crate::display::{self, Display};
use crate::error::{Error, Result};
use crate::preferences::{Locales, Preferences};
use crate::process::launch::{Endpoints, launch};
use crate::process::locate;
use crate::process::profile::{Profile, ProfileFolder};
use crate::process::supervise::{self, Exit, Lifetime};
use crate::restyle::Restyler;
use crate::runtime::core::RuntimeCore;
use crate::runtime::dispatch::LISTENED;
use crate::runtime::handle::Runtime;
use crate::wire::{Link, reader, writer};

const GPU_PATIENCE: Duration = Duration::from_secs(5);

#[must_use]
#[derive(Debug, Default)]
pub struct RuntimeBuilder {
    profile: Profile,
    locales: Locales,
    preferences: Preferences,
    restyler: Option<Restyler>,
    gpu: Option<SharedGpu>,
    clipboard: Option<Clipboard>,
}

impl RuntimeBuilder {
    pub fn profile(mut self, profile: Profile) -> RuntimeBuilder {
        self.profile = profile;
        self
    }

    pub fn locales(mut self, locales: Locales) -> RuntimeBuilder {
        self.locales = locales;
        self
    }

    pub fn preferences(mut self, preferences: Preferences) -> RuntimeBuilder {
        self.preferences = preferences;
        self
    }

    pub fn restyler(mut self, restyler: Option<Restyler>) -> RuntimeBuilder {
        self.restyler = restyler;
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
        let (channel, engine_channel) = UnixStream::pair().map_err(Error::Spawn)?;
        let (display_socket, engine_display) = display::pair().map_err(Error::Spawn)?;
        let routed: Arc<OnceLock<Weak<RuntimeCore>>> = Arc::new(OnceLock::new());
        let notified = Arc::clone(&routed);
        let display = Display::start(display_socket, self.session_clipboard(), move |event| {
            if let Some(core) = notified.get().and_then(Weak::upgrade) {
                core.display_event(event);
            }
        })
        .map_err(Error::Display)?;

        let reading = channel.try_clone().map_err(Error::Spawn)?;
        let writing = channel.try_clone().map_err(Error::Spawn)?;
        let (outgoing, writer) = writer::spawn(writing).map_err(Error::Spawn)?;
        let link = Arc::new(Link::new(channel, outgoing));
        let core = Arc::new(RuntimeCore::new(Arc::clone(&link), display, ephemeral));
        let _ = routed.set(Arc::downgrade(&core));
        core.adopt_thread(writer);

        link.listen(Target::Runtime, LISTENED);
        let mut preferences = self.preferences.with_toolkit_scrolling();
        if ephemeral {
            preferences = preferences.set("browser.privatebrowsing.autostart", true);
        }
        link.send(Target::Runtime, &preferences.defaults());
        if !self.locales.is_empty() {
            link.send(Target::Runtime, &self.locales.wire());
        }
        if let Some(restyler) = &self.restyler {
            link.send(Target::Runtime, &Restyler::wire(Some(restyler)));
        }

        let weak_core = Arc::downgrade(&core);
        let ended = Arc::downgrade(&core);
        let reader = reader::spawn(
            reading,
            move |message| {
                if let Some(core) = weak_core.upgrade() {
                    RuntimeCore::handle_message(&core, message);
                }
            },
            move |reason| {
                if let Some(core) = ended.upgrade() {
                    core.disconnected(&reason);
                }
            },
        )
        .map_err(Error::Spawn)?;
        core.adopt_thread(reader);

        let launcher = Launcher {
            program,
            folder,
            endpoints: Endpoints {
                channel: engine_channel.into(),
                display: engine_display,
            },
            gpu: self.gpu,
            core: Arc::downgrade(&core),
            lifetime: Arc::clone(&core.lifetime),
        };
        let launching = std::thread::Builder::new()
            .name("rikka-gecko-launch".into())
            .spawn(move || launcher.run())
            .map_err(Error::Spawn)?;
        supervise::close_later(launching);
        Ok(Runtime(core))
    }

    fn session_clipboard(&self) -> Option<Clipboard> {
        match &self.clipboard {
            Some(clipboard) => Some(clipboard.share()),
            None => Clipboard::connect()
                .inspect_err(|error| {
                    tracing::debug!(%error, "engine display has no session clipboard");
                })
                .ok(),
        }
    }
}

struct Launcher {
    program: PathBuf,
    folder: ProfileFolder,
    endpoints: Endpoints,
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
        if let Some(core) = self.core.upgrade() {
            core.set_gpu(gpu.clone());
        }
        if self.lifetime.is_abandoned() {
            drop(self.endpoints);
            self.lifetime.fail();
            return;
        }
        let launched = launch(
            &self.program,
            self.folder.path(),
            &self.endpoints,
            gpu.as_ref(),
        );
        drop(self.endpoints);
        let child = match launched {
            Ok(child) => child,
            Err(error) => {
                tracing::error!(%error, "failed to launch the engine");
                unlaunched(&self.core, &self.lifetime);
                return;
            }
        };
        let watched = self.core.clone();
        match supervise::watch(child, self.folder, move |exit| {
            if let Some(core) = watched.upgrade() {
                core.exited(exit);
            }
        }) {
            Ok(watch) => self.lifetime.watch(watch),
            Err(error) => {
                tracing::error!(%error, "failed to watch the engine");
                unlaunched(&self.core, &self.lifetime);
            }
        }
    }
}

fn unlaunched(core: &Weak<RuntimeCore>, lifetime: &Lifetime) {
    if let Some(core) = core.upgrade() {
        core.exited(Exit::Unlaunched);
    }
    lifetime.fail();
}
