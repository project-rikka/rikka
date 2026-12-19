use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};
use youtube_api::{ChannelId, Video, VideoId};

const FORMAT: JsonFormat = JsonFormat::new("rikka-youtube-library");
const FILE: &str = "library.json";
const UNREADABLE_FILE: &str = "library.unreadable.json";
const HISTORY_LIMIT: usize = 2000;
const SEARCH_LIMIT: usize = 50;
const SEEDS: usize = 6;
const FINISHED_SHARE: f64 = 0.95;
const RESUME_LEAST: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watched {
    pub video: Video,
    pub at: u64,
    pub position: Duration,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    history: Vec<Watched>,
    searches: Vec<String>,
}

#[derive(Debug)]
pub struct Library {
    file: PathBuf,
    stored: Stored,
}

impl Library {
    #[must_use]
    pub fn open(folder: &Path) -> Library {
        let file = folder.join(FILE);
        let stored = match FORMAT.load(&file) {
            Ok(stored) => stored,
            Err(rikka_file_format::Error::Read { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                Stored::default()
            }
            Err(error) => {
                let aside = folder.join(UNREADABLE_FILE);
                tracing::warn!(
                    "failed to read the YouTube library, keeping it as {}: {error}",
                    aside.display()
                );
                if let Err(error) = std::fs::rename(&file, &aside) {
                    tracing::warn!("failed to keep the unreadable YouTube library: {error}");
                }
                Stored::default()
            }
        };
        Library { file, stored }
    }

    pub fn save(&self) -> Result<(), rikka_file_format::Error> {
        FORMAT.save(&self.file, &self.stored)
    }

    #[must_use]
    pub fn history(&self) -> &[Watched] {
        &self.stored.history
    }

    pub fn watched(&mut self, video: &Video, position: Duration) {
        let mut kept = self
            .stored
            .history
            .iter()
            .position(|watched| watched.video.id == video.id)
            .map(|at| self.stored.history.remove(at));
        let mut video = video.clone();
        if let Some(previous) = kept.take()
            && video.title.is_empty()
        {
            video = previous.video;
        }
        self.stored.history.insert(
            0,
            Watched {
                video,
                at: now(),
                position,
            },
        );
        self.stored.history.truncate(HISTORY_LIMIT);
    }

    #[must_use]
    pub fn resume_at(&self, id: &VideoId) -> Option<Duration> {
        let watched = self
            .stored
            .history
            .iter()
            .find(|watched| &watched.video.id == id)?;
        let length = watched.video.length?;
        let finished = watched.position.as_secs_f64() >= length.as_secs_f64() * FINISHED_SHARE;
        (!finished && watched.position >= RESUME_LEAST).then_some(watched.position)
    }

    pub fn forget(&mut self, id: &VideoId) {
        self.stored
            .history
            .retain(|watched| &watched.video.id != id);
    }

    pub fn clear_history(&mut self) {
        self.stored.history.clear();
    }

    #[must_use]
    pub fn searches(&self) -> &[String] {
        &self.stored.searches
    }

    pub fn searched(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        self.stored.searches.retain(|known| known != query);
        self.stored.searches.insert(0, query.to_owned());
        self.stored.searches.truncate(SEARCH_LIMIT);
    }

    pub fn forget_search(&mut self, query: &str) {
        self.stored.searches.retain(|known| known != query);
    }

    pub fn clear_searches(&mut self) {
        self.stored.searches.clear();
    }

    #[must_use]
    pub fn seeds(&self) -> Vec<VideoId> {
        let mut channels: HashSet<Option<&ChannelId>> = HashSet::new();
        self.stored
            .history
            .iter()
            .map(|watched| &watched.video)
            .filter(|video| !video.is_short())
            .filter(|video| {
                channels.insert(
                    video
                        .channel
                        .as_ref()
                        .and_then(|channel| channel.id.as_ref()),
                )
            })
            .take(SEEDS)
            .map(|video| video.id.clone())
            .collect()
    }

    #[must_use]
    pub fn has_watched(&self, id: &VideoId) -> bool {
        self.stored
            .history
            .iter()
            .any(|watched| &watched.video.id == id)
    }
}

#[must_use]
pub fn interleave(lists: Vec<Vec<Video>>, library: &Library, per_channel: usize) -> Vec<Video> {
    let mut seen: HashSet<VideoId> = HashSet::new();
    let mut per: HashMap<Option<ChannelId>, usize> = HashMap::new();
    let mut lists: Vec<std::vec::IntoIter<Video>> = lists.into_iter().map(Vec::into_iter).collect();
    let mut out = Vec::new();
    loop {
        let mut any = false;
        for list in &mut lists {
            for video in list.by_ref() {
                any = true;
                if video.is_short()
                    || library.has_watched(&video.id)
                    || !seen.insert(video.id.clone())
                {
                    continue;
                }
                let channel = video
                    .channel
                    .as_ref()
                    .and_then(|channel| channel.id.clone());
                let count = per.entry(channel).or_default();
                if *count >= per_channel {
                    continue;
                }
                *count += 1;
                out.push(video);
                break;
            }
        }
        if !any {
            return out;
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}
