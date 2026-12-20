use std::fmt;
use std::path::{Path, PathBuf};

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use futures_util::stream::{BoxStream, StreamExt};
use rikka_seam::net::{SocketClient, socket_path_beside};
use rikka_seam::{Delivery, Reply, SeamClient, Version};
use rikka_types::Redacted;
use rikka_watch::{Change, ChangeKind, Event, Reach, Watcher};
use serde::{Deserialize, Serialize};

use crate::protocol::Protocol;

pub const PROTOCOL: Protocol = Protocol::new("rikka.agents", Version::new(1, 0));
pub const CAPABILITY: &str = PROTOCOL.capability();
pub const VERSION: Version = PROTOCOL.version();

pub const SOCKET: &str = "agents";

pub const BOARD: &str = "board";
pub const OPEN: &str = "open";

pub const CHANGED: &str = "changed";
pub const MOMENT: &str = "moment";

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AgentId {
    pub project: PathBuf,
    pub thread: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Doing {
    Working,
    Asking,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    pub id: AgentId,
    pub project: String,
    pub title: String,
    pub doing: Doing,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub agents: Vec<Agent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Happening {
    Asking,
    Finished,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moment {
    pub agent: AgentId,
    pub project: String,
    pub title: String,
    pub happening: Happening,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opening {
    pub agent: AgentId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

impl fmt::Debug for Opening {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Opening")
            .field("agent", &self.agent)
            .field("token", &Redacted::option(self.token.as_ref()))
            .finish()
    }
}

#[derive(Clone, Debug)]
pub struct AgentsClient {
    seam: SeamClient,
}

impl AgentsClient {
    #[must_use]
    pub fn new(seam: SeamClient) -> Self {
        Self { seam }
    }

    pub fn board(&self) -> Reply {
        PROTOCOL.call(&self.seam, BOARD)
    }

    pub fn open(&self, opening: &Opening) -> Reply {
        PROTOCOL.call_with(&self.seam, OPEN, opening)
    }
}

#[must_use]
pub fn socket_path() -> Option<PathBuf> {
    socket_path_beside(SOCKET)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sighting {
    Board(Board),
    Moment(Moment),
}

pub fn sightings() -> BoxStream<'static, Sighting> {
    match socket_path() {
        Some(path) => sightings_at(path),
        None => futures_util::stream::empty().boxed(),
    }
}

pub fn sightings_at(path: PathBuf) -> BoxStream<'static, Sighting> {
    let (appeared, watcher) = watch_for(&path);
    futures_util::stream::unfold(
        Following {
            path,
            appeared,
            _watcher: watcher,
            joined: None,
        },
        follow,
    )
    .boxed()
}

struct Following {
    path: PathBuf,
    appeared: UnboundedReceiver<()>,
    _watcher: Option<Watcher>,
    joined: Option<Joined>,
}

struct Joined {
    seam: SeamClient,
    deliveries: BoxStream<'static, Delivery>,
    _socket: SocketClient,
}

fn watch_for(path: &Path) -> (UnboundedReceiver<()>, Option<Watcher>) {
    let (sender, appeared) = unbounded();
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return (appeared, None);
    };
    let name = name.to_owned();
    let watcher = Watcher::spawn(move |event| {
        if let Event::Changed(Change {
            path,
            kind: ChangeKind::Created,
        }) = event
            && path.file_name() == Some(name.as_os_str())
        {
            let _ = sender.unbounded_send(());
        }
    })
    .and_then(|watcher| watcher.watch(folder, Reach::Entries).map(|()| watcher))
    .inspect_err(|error| tracing::warn!("cannot watch for {}: {error}", path.display()))
    .ok();
    (appeared, watcher)
}

async fn follow(mut following: Following) -> Option<(Sighting, Following)> {
    loop {
        let Some(joined) = following.joined.as_mut() else {
            match SocketClient::connect(&following.path) {
                Ok(socket) => {
                    let seam = socket.client();
                    let deliveries = seam.subscribe_to(CAPABILITY).boxed();
                    let board = fetch(&seam).await;
                    following.joined = Some(Joined {
                        seam,
                        deliveries,
                        _socket: socket,
                    });
                    if let Some(board) = board {
                        return Some((Sighting::Board(board), following));
                    }
                }
                Err(_) => {
                    following.appeared.next().await?;
                }
            }
            continue;
        };
        let sighting = match joined.deliveries.next().await {
            Some(Delivery::Event(event)) => match event.name() {
                CHANGED => event.decode::<Board>().ok().map(Sighting::Board),
                MOMENT => event.decode::<Moment>().ok().map(Sighting::Moment),
                _ => None,
            },
            Some(Delivery::Lagged(_)) => fetch(&joined.seam).await.map(Sighting::Board),
            None => {
                following.joined = None;
                Some(Sighting::Board(Board::default()))
            }
        };
        if let Some(sighting) = sighting {
            return Some((sighting, following));
        }
    }
}

async fn fetch(seam: &SeamClient) -> Option<Board> {
    AgentsClient::new(seam.clone())
        .board()
        .await
        .and_then(|payload| payload.decode::<Board>())
        .inspect_err(|error| tracing::debug!("cannot read the agents board: {error}"))
        .ok()
}
