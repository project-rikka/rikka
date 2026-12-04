use rikka_proton_cache::{BlobArea, Cache, SINGLETON_ID, Table, Wired};
use serde::{Deserialize, Serialize};

use crate::client::DriveClient;
use crate::events::{EventAction, EventBatch};
use crate::identifier::{LinkId, ThumbnailId, VolumeId};
use crate::link::Link;
use crate::share::Share;
use crate::volume::Volume;

const VOLUMES: Table<Vec<Wired<Volume>>> = Table::new("drive.volumes");
const SHARES: Table<Wired<Share>> = Table::new("drive.shares");
const LINKS: Table<CachedLink> = Table::new("drive.links");
const CHILDREN: Table<Vec<LinkId>> = Table::new("drive.children");
const THUMBNAILS: BlobArea = BlobArea::new("drive.thumbnails", 64 * 1024 * 1024);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedLink {
    volume: VolumeId,
    link: Wired<Link>,
}

impl DriveClient {
    #[must_use]
    pub fn with_cache(mut self, cache: Cache) -> DriveClient {
        self.account = self.account.with_cache(cache);
        self
    }

    #[must_use]
    pub fn cache(&self) -> Option<&Cache> {
        self.account.cache()
    }

    pub fn apply_events(&self, batch: &EventBatch) {
        self.invalidate_for_events(batch.needs_refresh(), batch.events());
    }

    pub fn forget_cached(&self) {
        if let Some(cache) = self.cache() {
            let mut batch = cache.batch();
            batch
                .clear(&VOLUMES)
                .clear(&SHARES)
                .clear(&LINKS)
                .clear(&CHILDREN);
            batch.commit();
        }
    }

    pub(crate) fn cache_volumes(&self, volumes: &[Wired<Volume>]) {
        if let Some(cache) = self.cache() {
            cache.put(&VOLUMES, SINGLETON_ID, volumes.to_vec());
        }
    }

    pub(crate) fn cache_share(&self, share: &Wired<Share>) {
        if let Some(cache) = self.cache() {
            cache.put(&SHARES, share.id().as_str(), share.clone());
        }
    }

    pub(crate) fn cache_links(&self, volume: &VolumeId, links: &[Wired<Link>]) {
        let Some(cache) = self.cache() else {
            return;
        };
        let mut batch = cache.batch();
        for link in links {
            batch.put(
                &LINKS,
                link.id().as_str(),
                CachedLink {
                    volume: volume.clone(),
                    link: link.clone(),
                },
            );
        }
        batch.commit();
    }

    pub(crate) fn cache_children(&self, folder: &LinkId, children: &[LinkId]) {
        if let Some(cache) = self.cache() {
            cache.put(&CHILDREN, folder.as_str(), children.to_vec());
        }
    }

    pub(crate) fn stored_thumbnail(&self, id: &ThumbnailId) -> Option<Vec<u8>> {
        self.cache()?.blob(&THUMBNAILS, id.as_str())
    }

    pub(crate) fn cache_thumbnail(&self, id: &ThumbnailId, sealed: &[u8]) {
        if let Some(cache) = self.cache() {
            cache.put_blob(&THUMBNAILS, id.as_str(), sealed);
        }
    }

    fn invalidate_for_events(&self, refresh: bool, events: &[crate::events::DriveEvent]) {
        let Some(cache) = self.cache() else {
            return;
        };
        if refresh {
            self.forget_cached();
            return;
        }

        let mut batch = cache.batch();
        for event in events {
            let link = event.link();
            let moves_link = event.action() != EventAction::UpdateMetadata;
            if moves_link {
                if let Some(cached) = cache.get(&LINKS, link.id().as_str())
                    && let Some(parent) = cached.link.parent_id()
                {
                    batch.remove(&CHILDREN, parent.as_str());
                }
                if let Some(parent) = link.parent_id() {
                    batch.remove(&CHILDREN, parent.as_str());
                }
            }
            if event.action() == EventAction::Delete {
                batch.remove(&CHILDREN, link.id().as_str());
            }
            batch.remove(&LINKS, link.id().as_str());
        }
        batch.commit();
    }
}
