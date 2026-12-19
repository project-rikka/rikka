use std::collections::HashMap;
use std::path::PathBuf;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::FuturesUnordered;
use futures_util::{Stream, StreamExt};
use rikka_mpris::{Art, Control, Player, PlayerId, Players, State};
use rikka_net::DiskCache;
use rikka_worker::{Observable, Stop, Worker};
use tokio::sync::mpsc;
use tokio::time::Instant;

const NAME: &str = "rikka-covers";
const COVER_WAIT: Duration = Duration::from_secs(1);
const KEPT_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Clone)]
pub struct Media(Arc<Parts>);

struct Parts {
    players: Players,
    shown: Observable<State>,
    worker: Option<Worker<Halt>>,
}

struct Halt(mpsc::UnboundedSender<()>);

impl Stop for Halt {
    fn stop(&self) {
        if self.0.send(()).is_err() {
            tracing::debug!("cover worker already stopped");
        }
    }
}

impl Media {
    pub(crate) fn start() -> Media {
        let players = Players::start();
        let shown = Observable::new(players.state());
        let (halt, halted) = mpsc::unbounded_channel();
        let worker = Worker::spawn(NAME, Halt(halt), {
            let (players, shown) = (players.clone(), shown.clone());
            move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| error.to_string())?;
                Ok(move || runtime.block_on(localise(&players, &shown, halted)))
            }
        })
        .inspect_err(|error: &rikka_worker::Error<String>| {
            tracing::warn!("failed to start cover fetching: {error}");
        })
        .ok();
        Media(Arc::new(Parts {
            players,
            shown,
            worker,
        }))
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.0.shown.get()
    }

    #[must_use]
    pub fn active(&self) -> Option<Player> {
        self.0.shown.with(|state| state.active().cloned())
    }

    pub fn changes(&self) -> impl Stream<Item = State> + Send + 'static {
        self.0.shown.changes()
    }

    #[must_use]
    pub fn observable(&self) -> Observable<State> {
        self.0.shown.clone()
    }

    pub fn control(&self, player: &PlayerId, control: Control) {
        self.0.players.control(player, control);
    }
}

impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Media")
            .field("localising", &self.0.worker.is_some())
            .finish_non_exhaustive()
    }
}

async fn localise(
    players: &Players,
    shown: &Observable<State>,
    mut halted: mpsc::UnboundedReceiver<()>,
) {
    let mut covers = Covers::open();
    let mut changes = pin!(players.changes());
    let mut heard = players.state();
    let mut fetching = FuturesUnordered::new();
    loop {
        let now = Instant::now();
        fetching.extend(covers.fetches(&heard, now).into_iter().map(Fetch::run));
        let held = covers.held_until(&heard, now);
        if held.is_none() {
            shown.update(covers.localised(&heard));
        }
        tokio::select! {
            changed = changes.next() => match changed {
                Some(state) => heard = state,
                None => return,
            },
            Some((url, local)) = fetching.next() => covers.fetched(url, local),
            () = tokio::time::sleep_until(held.unwrap_or(now)), if held.is_some() => {}
            _ = halted.recv() => return,
        }
    }
}

enum Local {
    Fetching { since: Instant },
    Stored(PathBuf),
    Missing,
}

struct Covers {
    disk: Option<DiskCache>,
    known: HashMap<String, Local>,
}

impl Covers {
    fn open() -> Covers {
        let disk = rikka_dirs::Paths::resolve()
            .map_err(|error| error.to_string())
            .and_then(|paths| {
                DiskCache::open(paths.cache_dir().join("shell").join("covers"), KEPT_FOR)
                    .map_err(|error| error.to_string())
            })
            .inspect_err(|error| tracing::warn!("cover cache unavailable: {error}"))
            .ok();
        Covers {
            disk,
            known: HashMap::new(),
        }
    }

    fn fetches(&mut self, heard: &State, now: Instant) -> Vec<Fetch> {
        self.known.retain(|url, local| {
            matches!(local, Local::Fetching { .. }) || web_arts(heard).any(|art| art == url)
        });
        let mut fetches = Vec::new();
        for url in web_arts(heard) {
            if self.known.contains_key(url) {
                continue;
            }
            let local = match &self.disk {
                None => Local::Missing,
                Some(disk) => match disk.path_for(url, "") {
                    path if path.is_file() => Local::Stored(path),
                    _ => {
                        fetches.push(Fetch {
                            disk: disk.clone(),
                            url: url.to_owned(),
                        });
                        Local::Fetching { since: now }
                    }
                },
            };
            self.known.insert(url.to_owned(), local);
        }
        fetches
    }

    fn fetched(&mut self, url: String, local: Local) {
        self.known.insert(url, local);
    }

    fn held_until(&self, heard: &State, now: Instant) -> Option<Instant> {
        web_arts(heard)
            .filter_map(|url| match self.known.get(url) {
                Some(Local::Fetching { since }) => Some(*since + COVER_WAIT),
                Some(Local::Stored(_) | Local::Missing) | None => None,
            })
            .filter(|until| *until > now)
            .min()
    }

    fn localised(&self, heard: &State) -> State {
        let mut shown = heard.clone();
        for track in shown
            .players
            .iter_mut()
            .filter_map(|player| player.track.as_mut())
        {
            if let Some(Art::Web(url)) = &track.art
                && let Some(Local::Stored(path)) = self.known.get(url)
            {
                track.art = Some(Art::File(path.clone()));
            }
        }
        shown
    }
}

fn web_arts(state: &State) -> impl Iterator<Item = &str> {
    state
        .players
        .iter()
        .filter_map(|player| match player.track.as_ref()?.art.as_ref()? {
            Art::Web(url) => Some(url.as_str()),
            Art::File(_) => None,
        })
}

struct Fetch {
    disk: DiskCache,
    url: String,
}

impl Fetch {
    async fn run(self) -> (String, Local) {
        let Fetch { disk, url } = self;
        let bytes = match rikka_net::get_bytes(url.as_str()).await {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!("failed to fetch cover: {error}");
                return (url, Local::Missing);
            }
        };
        let key = url.clone();
        let stored = tokio::task::spawn_blocking(move || {
            disk.write(&key, &bytes).map(|()| disk.path_for(&key, ""))
        })
        .await;
        let local = match stored {
            Ok(Ok(path)) => Local::Stored(path),
            Ok(Err(error)) => {
                tracing::warn!("failed to store cover: {error}");
                Local::Missing
            }
            Err(error) => {
                tracing::warn!("failed to store cover: {error}");
                Local::Missing
            }
        };
        (url, local)
    }
}
