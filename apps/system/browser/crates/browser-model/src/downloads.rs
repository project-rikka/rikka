use std::collections::HashSet;
use std::path::{Path, PathBuf};

use browser_store::{Download, DownloadId, DownloadState, Timestamp};
use rikka_ui::Revision;

use crate::{ProfileId, ProfileKey};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DownloadKey {
    StoredDownload(DownloadId),
    Private(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DownloadPhase {
    Choosing,
    Running,
    Paused,
    Finished,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadItem {
    pub key: DownloadKey,
    pub profile: ProfileKey,
    pub web: Option<String>,
    pub url: String,
    pub path: Option<PathBuf>,
    pub name: String,
    pub mime: String,
    pub total: Option<u64>,
    pub received: u64,
    pub state: DownloadPhase,
    pub dangerous: bool,
    pub started: Timestamp,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredDownload {
    pub id: DownloadId,
    pub progress: browser_store::DownloadProgress,
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProgressUpdate {
    pub item: DownloadKey,
    pub stored: Option<StoredDownload>,
    pub finished: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DownloadActivity {
    pub running: usize,
    pub fraction: Option<f32>,
}

#[derive(Debug, Default)]
pub struct Downloads {
    items: Vec<DownloadItem>,
    loaded: HashSet<ProfileId>,
    private: u64,
    revision: Revision,
}

impl DownloadPhase {
    fn stored(self) -> DownloadState {
        match self {
            DownloadPhase::Choosing | DownloadPhase::Running | DownloadPhase::Paused => {
                DownloadState::InProgress
            }
            DownloadPhase::Finished => DownloadState::Finished,
            DownloadPhase::Failed => DownloadState::Failed,
            DownloadPhase::Cancelled => DownloadState::Cancelled,
        }
    }

    fn from_stored(state: DownloadState) -> DownloadPhase {
        match state {
            DownloadState::Finished => DownloadPhase::Finished,
            DownloadState::Cancelled => DownloadPhase::Cancelled,
            DownloadState::InProgress | DownloadState::Failed => DownloadPhase::Failed,
        }
    }

    fn from_web(download: &rikka_web::Download) -> DownloadPhase {
        match download.state {
            rikka_web::DownloadState::Running if download.path.is_none() => DownloadPhase::Choosing,
            rikka_web::DownloadState::Running => DownloadPhase::Running,
            rikka_web::DownloadState::Paused => DownloadPhase::Paused,
            rikka_web::DownloadState::Finished => DownloadPhase::Finished,
            rikka_web::DownloadState::Failed => DownloadPhase::Failed,
            rikka_web::DownloadState::Cancelled => DownloadPhase::Cancelled,
        }
    }

    pub fn ended(self) -> bool {
        matches!(
            self,
            DownloadPhase::Finished | DownloadPhase::Failed | DownloadPhase::Cancelled
        )
    }
}

impl DownloadItem {
    fn from_stored(download: Download) -> DownloadItem {
        let name = download_name(&download.path, &download.url);
        DownloadItem {
            key: DownloadKey::StoredDownload(download.id),
            profile: ProfileKey::Persistent(download.profile),
            web: None,
            name,
            url: download.url,
            path: Some(download.path).filter(|path| !path.as_os_str().is_empty()),
            mime: download.mime,
            total: download.total,
            received: download.received,
            state: DownloadPhase::from_stored(download.state),
            dangerous: false,
            started: download.started_at,
        }
    }

    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.filter(|total| *total > 0)?;
        Some((self.received as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }
}

pub fn download_name(path: &Path, url: &str) -> String {
    if let Some(name) = path.file_name() {
        return name.to_string_lossy().into_owned();
    }
    url::Url::parse(url)
        .ok()
        .and_then(|parsed| {
            parsed
                .path_segments()
                .and_then(|mut segments| segments.next_back().map(str::to_owned))
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| url.to_owned())
}

impl Downloads {
    pub fn items(&self, profile: ProfileKey) -> impl Iterator<Item = &DownloadItem> {
        self.revision.read();
        self.items
            .iter()
            .filter(move |item| item.profile == profile)
    }

    pub fn item(&self, key: DownloadKey) -> Option<&DownloadItem> {
        self.revision.read();
        self.items.iter().find(|item| item.key == key)
    }

    pub fn activity(&self, profile: ProfileKey) -> DownloadActivity {
        let running: Vec<&DownloadItem> = self
            .items(profile)
            .filter(|item| !item.state.ended())
            .collect();
        let known = running.iter().all(|item| item.fraction().is_some());
        let (received, total) = running
            .iter()
            .fold((0u64, 0u64), |(received, total), item| {
                (received + item.received, total + item.total.unwrap_or(0))
            });
        DownloadActivity {
            running: running.len(),
            fraction: (known && total > 0)
                .then(|| (received as f64 / total as f64).clamp(0.0, 1.0) as f32),
        }
    }

    pub fn needs_loading(&mut self, profile: ProfileId) -> bool {
        self.loaded.insert(profile)
    }

    pub fn knows(&self, web: &str) -> bool {
        self.items
            .iter()
            .any(|item| item.web.as_deref() == Some(web))
    }

    pub fn begin(
        &mut self,
        profile: ProfileKey,
        download: &rikka_web::Download,
        stored: Option<DownloadId>,
    ) {
        let key = match stored {
            Some(id) => DownloadKey::StoredDownload(id),
            None => {
                self.private += 1;
                DownloadKey::Private(self.private)
            }
        };
        self.items.insert(
            0,
            DownloadItem {
                key,
                profile,
                web: Some(download.id.clone()),
                url: download.uri.clone(),
                path: None,
                name: download_name(Path::new(""), &download.uri),
                mime: download.mime_type.clone(),
                total: download.total,
                received: 0,
                state: DownloadPhase::Choosing,
                dangerous: download.dangerous,
                started: Timestamp::now(),
            },
        );
        self.revision.changed();
    }

    pub fn follow(&mut self, download: &rikka_web::Download) -> Option<ProgressUpdate> {
        let item = self
            .items
            .iter_mut()
            .find(|item| item.web.as_deref() == Some(&download.id))?;
        let moved = item.path != download.path;
        if let Some(path) = &download.path {
            item.name = download_name(path, &item.url);
        }
        item.path.clone_from(&download.path);
        item.received = download.received;
        item.total = download.total.or(item.total);
        item.dangerous = download.dangerous;
        let state = DownloadPhase::from_web(download);
        let finished = state == DownloadPhase::Finished && item.state != DownloadPhase::Finished;
        item.state = state;
        if finished {
            item.total = Some(item.total.unwrap_or(item.received).max(item.received));
            item.received = item.total.unwrap_or(item.received);
        }
        self.revision.changed();
        Some(ProgressUpdate {
            item: item.key,
            stored: stored(item, moved),
            finished,
        })
    }

    pub fn interrupt(&mut self, profile: ProfileId) -> Vec<StoredDownload> {
        let interrupted: Vec<StoredDownload> = self
            .items
            .iter_mut()
            .filter(|item| item.web.is_some())
            .filter(|item| match item.profile {
                ProfileKey::Persistent(owner) => owner == profile,
                ProfileKey::Private => true,
            })
            .filter_map(|item| {
                item.web = None;
                if item.state.ended() {
                    return None;
                }
                item.state = DownloadPhase::Failed;
                stored(item, false)
            })
            .collect();
        self.revision.changed();
        interrupted
    }

    pub fn unlink(&mut self, web: &str) {
        if let Some(item) = self
            .items
            .iter_mut()
            .find(|item| item.web.as_deref() == Some(web))
        {
            item.web = None;
            self.revision.changed();
        }
    }

    pub fn merge(&mut self, stored: Vec<Download>) {
        let known: HashSet<DownloadKey> = self.items.iter().map(|item| item.key).collect();
        let fresh: Vec<DownloadItem> = stored
            .into_iter()
            .map(DownloadItem::from_stored)
            .filter(|item| !known.contains(&item.key))
            .collect();
        if fresh.is_empty() {
            return;
        }
        self.items.extend(fresh);
        self.items
            .sort_by_key(|item| std::cmp::Reverse(item.started));
        self.revision.changed();
    }

    pub fn remove(&mut self, key: DownloadKey) -> Option<DownloadItem> {
        let at = self.items.iter().position(|item| item.key == key)?;
        self.revision.changed();
        Some(self.items.remove(at))
    }

    pub fn forget(&mut self, profile: ProfileKey) {
        let before = self.items.len();
        self.items.retain(|item| item.profile != profile);
        if self.items.len() != before {
            self.revision.changed();
        }
    }

    pub fn clear_ended(&mut self, profile: ProfileKey) -> Vec<DownloadItem> {
        let (ended, remaining): (Vec<DownloadItem>, Vec<DownloadItem>) =
            std::mem::take(&mut self.items)
                .into_iter()
                .partition(|item| item.profile == profile && item.state.ended());
        self.items = remaining;
        if !ended.is_empty() {
            self.revision.changed();
        }
        ended
    }
}

fn stored(item: &DownloadItem, moved: bool) -> Option<StoredDownload> {
    let DownloadKey::StoredDownload(id) = item.key else {
        return None;
    };
    Some(StoredDownload {
        id,
        progress: browser_store::DownloadProgress {
            received: item.received,
            total: item.total,
            state: item.state.stored(),
        },
        path: item.path.clone().filter(|_| moved),
    })
}
