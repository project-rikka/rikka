use std::sync::Arc;

use animator_fluid::Emitter;
use animator_look::Look;
use animator_motion::{CameraMotion, PartKey, Take};
use animator_prop::PropMotion;
use animator_sound::{SoundAutomation, SoundTrack};
use animator_track::Tracks;
use animator_wind::WindMotion;
use rustc_hash::FxHashSet;

use crate::keys::{Key, KeyId, Laned};

pub trait Keyed {
    fn every_key(&self) -> Vec<Key>;

    fn gather_keys(&self, ids: &FxHashSet<KeyId>) -> Vec<Key>;

    fn remove_keys(&mut self, ids: &FxHashSet<KeyId>);

    fn insert_keys(&mut self, keys: &[Key]);
}

fn gather<K: Laned>(tracks: &Tracks<K>, ids: &FxHashSet<KeyId>, keys: &mut Vec<Key>) {
    let mut found: Vec<&K> = ids
        .iter()
        .filter_map(|id| tracks.key(K::id_in(&id.lane)?, id.frame))
        .collect();
    found.sort_by(|one, two| (one.id(), one.frame()).cmp(&(two.id(), two.frame())));
    keys.extend(found.into_iter().cloned().map(K::into_key));
}

fn every<K: Laned>(tracks: &Tracks<K>) -> impl Iterator<Item = Key> + '_ {
    tracks.all_keys().cloned().map(K::into_key)
}

fn remove<K: Laned>(tracks: &mut Tracks<K>, ids: &FxHashSet<KeyId>) {
    for id in ids {
        if let Some(at) = K::id_in(&id.lane) {
            tracks.remove(at, id.frame);
        }
    }
}

fn laid<K: Laned>(keys: &[Key]) -> impl Iterator<Item = K> + '_ {
    keys.iter().filter_map(K::from_key).cloned()
}

macro_rules! keyed_tracks {
    ($($motion:ty;)+) => {
        $(impl Keyed for $motion {
            fn every_key(&self) -> Vec<Key> {
                every(self.tracks()).collect()
            }

            fn gather_keys(&self, ids: &FxHashSet<KeyId>) -> Vec<Key> {
                let mut keys = Vec::new();
                gather(self.tracks(), ids, &mut keys);
                keys
            }

            fn remove_keys(&mut self, ids: &FxHashSet<KeyId>) {
                remove(self.tracks_mut(), ids);
            }

            fn insert_keys(&mut self, keys: &[Key]) {
                let tracks = self.tracks_mut();
                for key in laid(keys) {
                    tracks.insert(key);
                }
            }
        })+
    };
}

keyed_tracks! {
    Look;
    Emitter;
    WindMotion;
    SoundAutomation;
}

impl Keyed for CameraMotion {
    fn every_key(&self) -> Vec<Key> {
        every(self.tracks())
            .chain(every(self.follows()))
            .chain(every(self.cuts()))
            .collect()
    }

    fn gather_keys(&self, ids: &FxHashSet<KeyId>) -> Vec<Key> {
        let mut keys = Vec::new();
        gather(self.tracks(), ids, &mut keys);
        gather(self.follows(), ids, &mut keys);
        gather(self.cuts(), ids, &mut keys);
        keys
    }

    fn remove_keys(&mut self, ids: &FxHashSet<KeyId>) {
        remove(self.tracks_mut(), ids);
        remove(self.follows_mut(), ids);
        remove(self.cuts_mut(), ids);
    }

    fn insert_keys(&mut self, keys: &[Key]) {
        for key in laid(keys) {
            self.tracks_mut().insert(key);
        }
        for key in laid(keys) {
            self.follows_mut().insert(key);
        }
        for key in laid(keys) {
            self.cuts_mut().insert(key);
        }
    }
}

impl Keyed for PropMotion {
    fn every_key(&self) -> Vec<Key> {
        every(self.tracks()).chain(every(self.anchors())).collect()
    }

    fn gather_keys(&self, ids: &FxHashSet<KeyId>) -> Vec<Key> {
        let mut keys = Vec::new();
        gather(self.tracks(), ids, &mut keys);
        gather(self.anchors(), ids, &mut keys);
        keys
    }

    fn remove_keys(&mut self, ids: &FxHashSet<KeyId>) {
        remove(self.tracks_mut(), ids);
        remove(self.anchors_mut(), ids);
    }

    fn insert_keys(&mut self, keys: &[Key]) {
        for key in laid(keys) {
            self.tracks_mut().insert(key);
        }
        for key in laid(keys) {
            self.anchors_mut().insert(key);
        }
    }
}

impl Keyed for SoundTrack {
    fn every_key(&self) -> Vec<Key> {
        self.automation().every_key()
    }

    fn gather_keys(&self, ids: &FxHashSet<KeyId>) -> Vec<Key> {
        self.automation().gather_keys(ids)
    }

    fn remove_keys(&mut self, ids: &FxHashSet<KeyId>) {
        self.automation_mut().remove_keys(ids);
    }

    fn insert_keys(&mut self, keys: &[Key]) {
        self.automation_mut().insert_keys(keys);
    }
}

impl Keyed for Take {
    fn every_key(&self) -> Vec<Key> {
        self.human
            .iter()
            .flat_map(|human| every(human.parts()))
            .chain(every(&self.bones))
            .chain(every(&self.morphs))
            .chain(every(&self.switches))
            .chain(every(&self.outside_parents))
            .chain(every(&self.outfit.keys))
            .collect()
    }

    fn gather_keys(&self, ids: &FxHashSet<KeyId>) -> Vec<Key> {
        let mut keys = Vec::new();
        gather(&self.bones, ids, &mut keys);
        gather(&self.switches, ids, &mut keys);
        gather(&self.outside_parents, ids, &mut keys);
        gather(&self.morphs, ids, &mut keys);
        gather(&self.outfit.keys, ids, &mut keys);
        if let Some(human) = &self.human {
            gather(human.parts(), ids, &mut keys);
        }
        keys
    }

    fn remove_keys(&mut self, ids: &FxHashSet<KeyId>) {
        remove(&mut self.bones, ids);
        remove(&mut self.switches, ids);
        remove(&mut self.outside_parents, ids);
        remove(&mut self.morphs, ids);
        remove(&mut self.outfit.keys, ids);
        if let Some(human) = &mut self.human {
            for id in ids {
                if let Some(part) = PartKey::id_in(&id.lane) {
                    human.remove(*part, id.frame);
                }
            }
        }
    }

    fn insert_keys(&mut self, keys: &[Key]) {
        for key in laid(keys) {
            self.bones.insert(key);
        }
        for key in laid(keys) {
            self.switches.insert(key);
        }
        for key in laid(keys) {
            self.outside_parents.insert(key);
        }
        for key in laid(keys) {
            self.morphs.insert(key);
        }
        for key in laid(keys) {
            self.outfit.keys.insert(key);
        }
        for key in laid::<PartKey>(keys) {
            self.human.get_or_insert_default().insert(key);
        }
    }
}

impl<T: Keyed + Clone> Keyed for Arc<T> {
    fn every_key(&self) -> Vec<Key> {
        self.as_ref().every_key()
    }

    fn gather_keys(&self, ids: &FxHashSet<KeyId>) -> Vec<Key> {
        self.as_ref().gather_keys(ids)
    }

    fn remove_keys(&mut self, ids: &FxHashSet<KeyId>) {
        Arc::make_mut(self).remove_keys(ids);
    }

    fn insert_keys(&mut self, keys: &[Key]) {
        Arc::make_mut(self).insert_keys(keys);
    }
}
