use rikka_sync::Mutex;
use std::sync::{Arc, LazyLock, Weak};

use rikka_cache::Cache;
use rikka_text_catalog::{FaceId, FaceMatch, catalog};
use rikka_text_font::{Location, Synthesis, Tag};
use rustc_hash::FxHashMap;

use crate::fonts::face_instance::FaceInstance;
use crate::fonts::location::LocationId;

const OPTICAL_SIZE: Tag = Tag::new(b"opsz");
const ANY_SIZE: f32 = 0.0;
const KEPT_MATCHES: usize = 4096;
const KEPT_INSTANCES: usize = 256;
const ENTRY_COST: usize = 1;
const FEWEST_PRUNED: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct InstanceKey {
    face: FaceId,
    location: LocationId,
    synthesis: Synthesis,
}

#[derive(Default)]
struct Live {
    instances: FxHashMap<InstanceKey, Weak<FaceInstance>>,
    prune_at: usize,
}

impl Live {
    fn prune(&mut self) {
        self.instances
            .retain(|_, instance| instance.strong_count() > 0);
        self.prune_at = (self.instances.len() * 2).max(FEWEST_PRUNED);
    }
}

static BY_MATCH: LazyLock<Cache<FaceMatch, Option<InstanceKey>>> =
    LazyLock::new(|| Cache::new(KEPT_MATCHES));
static KEPT: LazyLock<Cache<InstanceKey, Arc<FaceInstance>>> =
    LazyLock::new(|| Cache::new(KEPT_INSTANCES));
static LIVE: LazyLock<Mutex<Live>> = LazyLock::new(Mutex::default);

pub(crate) fn face_instance(face_match: &FaceMatch) -> Option<Arc<FaceInstance>> {
    let key = match BY_MATCH.get(face_match) {
        Some(key) => key?,
        None => {
            let key = resolve(face_match);
            BY_MATCH.insert(*face_match, key, ENTRY_COST);
            key?
        }
    };
    if let Some(kept) = KEPT.get(&key) {
        return Some(kept);
    }
    let instance = live_instance(key)?;
    KEPT.insert(key, Arc::clone(&instance), ENTRY_COST);
    Some(instance)
}

/// Drops the font instances that no text was shaped with since the sweep before the last one and
/// that no shaped text holds.
pub fn sweep() {
    KEPT.sweep(|instance| Arc::strong_count(instance) > 1);
    LIVE.lock().prune();
}

fn resolve(face_match: &FaceMatch) -> Option<InstanceKey> {
    let catalog = catalog();
    let face = face_match.face();
    let font = catalog.font(face)?;
    let location = if catalog.face(face).is_variable() {
        font.location(
            face_match
                .variations(ANY_SIZE)
                .filter(|&(tag, _)| tag != OPTICAL_SIZE),
        )
    } else {
        Location::default()
    };
    Some(InstanceKey {
        face,
        location: LocationId::intern(location),
        synthesis: face_match.synthesis(),
    })
}

fn live_instance(key: InstanceKey) -> Option<Arc<FaceInstance>> {
    let mut live = LIVE.lock();
    if let Some(instance) = live.instances.get(&key).and_then(Weak::upgrade) {
        return Some(instance);
    }
    let catalog = catalog();
    let instance = Arc::new(FaceInstance::new(
        key.face,
        catalog.font(key.face)?,
        key.location,
        key.synthesis,
        catalog.face(key.face).is_color(),
    ));
    if live.instances.len() >= live.prune_at {
        live.prune();
    }
    live.instances.insert(key, Arc::downgrade(&instance));
    Some(instance)
}
