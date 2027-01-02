use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use rikka_clipboard::Clipboard;
use rikka_compositor_types::OutputScale;
use rikka_picture::SharedGpu;

use crate::error::{Error, Result};
use crate::host::{Host, Setup};
use crate::order::{Order, Pane};
use crate::shared::Shared;

const GPU_PATIENCE: Duration = Duration::from_secs(5);
const UNPLACED: Pane = Pane {
    width: 1280,
    height: 800,
    scale: OutputScale::ONE,
};
const THREAD_NAME: &str = "rikka-embed";
const FOREIGN_VARIABLES: [&str; 4] = [
    "WAYLAND_SOCKET",
    "DISPLAY",
    "XDG_ACTIVATION_TOKEN",
    "DESKTOP_STARTUP_ID",
];

/// The XKB names of the keyboard the person types on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyboardLayout {
    pub layout: String,
    pub variant: String,
    pub model: String,
    pub options: Option<String>,
}

/// A window a program opened on an [`Embed`], the front one last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedWindow {
    pub id: u64,
    pub title: String,
}

#[must_use]
#[derive(Debug, Default)]
pub struct EmbedBuilder {
    keyboard: KeyboardLayout,
    clipboard: Option<Clipboard>,
    gpu: Option<SharedGpu>,
    least: (u32, u32),
}

impl EmbedBuilder {
    pub fn keyboard(mut self, keyboard: KeyboardLayout) -> EmbedBuilder {
        self.keyboard = keyboard;
        self
    }

    /// Shares the session's clipboard with the embedded programs.
    pub fn clipboard(mut self, clipboard: Clipboard) -> EmbedBuilder {
        self.clipboard = Some(clipboard);
        self
    }

    /// The GPU that draws the view; without it, the one the application published.
    pub fn gpu(mut self, gpu: SharedGpu) -> EmbedBuilder {
        self.gpu = Some(gpu);
        self
    }

    /// The room windows get at least; a smaller view shows them reduced.
    pub fn at_least(mut self, width: u32, height: u32) -> EmbedBuilder {
        self.least = (width, height);
        self
    }

    pub fn start(self) -> Result<Embed> {
        let shared = Shared::new(UNPLACED);
        let setup = Setup {
            pane: UNPLACED,
            least: self.least,
            keyboard: self.keyboard,
            clipboard: self.clipboard,
            gpu: self
                .gpu
                .or_else(|| SharedGpu::wait(GPU_PATIENCE).map(Arc::unwrap_or_clone)),
        };
        let (ready, started) = mpsc::channel();
        let hosted = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name(THREAD_NAME.to_owned())
            .spawn(move || Host::run(setup, hosted, &ready))?;
        let socket = started.recv().map_err(|_| Error::Stopped)??;
        Ok(Embed(Arc::new(Running {
            shared,
            socket,
            thread: Some(thread),
        })))
    }
}

/// A Wayland display whose windows [`embed_view`](crate::embed_view) shows.
///
/// Clones share the display; it closes with the last of them.
#[derive(Clone, Debug)]
pub struct Embed(Arc<Running>);

#[derive(Debug)]
struct Running {
    shared: Arc<Shared>,
    socket: PathBuf,
    thread: Option<JoinHandle<()>>,
}

impl PartialEq for Embed {
    fn eq(&self, other: &Embed) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Embed {}

impl Embed {
    pub fn builder() -> EmbedBuilder {
        EmbedBuilder::default()
    }

    #[must_use]
    pub fn socket(&self) -> &Path {
        &self.0.socket
    }

    /// Makes `command` open its windows on this display.
    pub fn host(&self, command: &mut Command) {
        for variable in FOREIGN_VARIABLES {
            command.env_remove(variable);
        }
        command.env("WAYLAND_DISPLAY", &self.0.socket);
    }

    #[must_use]
    pub fn windows(&self) -> Vec<EmbeddedWindow> {
        self.0.shared.windows()
    }

    /// Calls `observer` from the display's thread whenever [`Embed::windows`] changed.
    pub fn observe(&self, observer: impl Fn() + Send + Sync + 'static) {
        self.0.shared.observe(observer);
    }

    /// Asks a window to close, as its close button does.
    pub fn close_window(&self, id: u64) {
        self.0.shared.order(Order::CloseWindow(id));
    }

    pub(crate) fn shared(&self) -> &Arc<Shared> {
        &self.0.shared
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shared.order(Order::Stop);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the embedded display panicked");
        }
    }
}
