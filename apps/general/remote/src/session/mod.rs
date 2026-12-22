mod display;
mod network;
mod sound;
mod video;

use std::path::PathBuf;
use std::thread::JoinHandle;

use rikka_remote_link::Pin;
use rikka_remote_wire::{
    CursorShape, Display, EndReason, InputEvent, PointerMode, Position, Refusal, Stats, Stream,
    Viewport,
};
use rikka_ui::Feed;
use rikka_worker::{Stop, Worker};
use tokio::sync::{mpsc, watch};
use zeroize::Zeroizing;

use display::DisplayClock;

pub(crate) use video::Playing;

const THREAD: &str = "rikka-remote-viewer-link";
const DEPARTURE_THREAD: &str = "rikka-remote-viewer-departure";

#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub(crate) address: String,
    pub(crate) pin: Option<Pin>,
    pub(crate) token: Option<Vec<u8>>,
    pub(crate) device: String,
}

#[derive(Debug)]
pub(crate) enum Command {
    SignIn {
        password: Zeroizing<String>,
        remember: bool,
    },
    Viewport(Viewport),
    Input(InputEvent),
    Motion(Position),
    Travel {
        dx: f64,
        dy: f64,
    },
    PointerLock(bool),
    Keyframe,
    Upload(PathBuf),
    SignOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refused {
    pub(crate) reason: Refusal,
    pub(crate) retry_after_ms: u32,
    pub(crate) detail: String,
}

#[derive(Debug)]
pub(crate) enum Report {
    Connected {
        host: String,
        user: String,
        pin: Option<Pin>,
    },
    Password(Option<Refused>),
    TokenRefused,
    SignedIn {
        token: Option<Vec<u8>>,
    },
    Display(Display),
    Stream(Stream),
    CursorShape(CursorShape),
    Cursor(u32),
    Pointer {
        x: i32,
        y: i32,
    },
    PointerMode(PointerMode),
    Stats(Stats, Playing),
    FileSaved(String),
    FileFailed(String),
    PinChanged {
        seen: Pin,
    },
    Ended(EndReason),
    Failed(String),
}

struct Leave(watch::Sender<bool>);

impl Stop for Leave {
    fn stop(&self) {
        self.0.send_replace(true);
    }
}

pub(crate) struct Link {
    worker: Option<Worker<Leave>>,
    commands: mpsc::UnboundedSender<Command>,
    feed: Feed,
}

pub(crate) struct Departure(Worker<Leave>);

#[derive(Default)]
pub(crate) struct Departures(Vec<JoinHandle<()>>);

impl Link {
    pub(crate) fn start(
        target: Target,
        reports: impl Fn(Report) + Send + Sync + 'static,
    ) -> Result<Link, rikka_worker::Error<std::io::Error>> {
        let (commands, received) = mpsc::unbounded_channel();
        let (leave, left) = watch::channel(false);
        let clock = DisplayClock::default();
        let feed = clock.feed();
        let shown = feed.clone();
        let worker = Worker::spawn(THREAD, Leave(leave), move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let screen = network::Screen { feed, clock };
            Ok(move || network::run(runtime, target, screen, received, left, reports))
        })?;
        Ok(Link {
            worker: Some(worker),
            commands,
            feed: shown,
        })
    }

    pub(crate) fn feed(&self) -> Feed {
        self.feed.clone()
    }

    pub(crate) fn depart(&mut self) -> Option<Departure> {
        let worker = self.worker.take()?;
        worker.handle().stop();
        Some(Departure(worker))
    }

    pub(crate) fn commands(&self) -> mpsc::UnboundedSender<Command> {
        self.commands.clone()
    }

    pub(crate) fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            tracing::debug!("the connection already ended");
        }
    }
}

impl std::fmt::Debug for Link {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Link").finish_non_exhaustive()
    }
}

impl Departure {
    fn finish(self) {
        self.0.stop();
    }
}

impl Departures {
    pub(crate) fn add(&mut self, departure: Departure) {
        self.0.retain(|departing| !departing.is_finished());
        let spawned = std::thread::Builder::new()
            .name(DEPARTURE_THREAD.to_owned())
            .spawn(move || departure.finish());
        match spawned {
            Ok(departing) => self.0.push(departing),
            Err(error) => tracing::warn!("cannot finish leaving in the background: {error}"),
        }
    }
}

impl Drop for Departures {
    fn drop(&mut self) {
        for departing in self.0.drain(..) {
            if departing.join().is_err() {
                tracing::error!("a departing session panicked");
            }
        }
    }
}

impl std::fmt::Debug for Departures {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Departures")
            .field("departing", &self.0.len())
            .finish()
    }
}
