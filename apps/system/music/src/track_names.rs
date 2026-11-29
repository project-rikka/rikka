use std::collections::HashMap;
use std::sync::Arc;

use music_core::Track;
use rikka_ui::hash_of;

pub(crate) fn track_names(tracks: &[Track]) -> Arc<[u64]> {
    let mut seen: HashMap<(&str, &str), usize> = HashMap::with_capacity(tracks.len());
    tracks
        .iter()
        .map(|track| {
            let earlier = seen
                .entry((track.service.slug, track.id.as_str()))
                .or_default();
            let name = hash_of((track.service.slug, &track.id, *earlier));
            *earlier += 1;
            name
        })
        .collect()
}
