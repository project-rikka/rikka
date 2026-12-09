use animator_sound::{Arrangement, ClipId, SoundClip, TrackId};

pub(crate) const MEDIA_LENGTH: f64 = 100.0;

pub(crate) fn clip(name: &str, start: f64, source_in: f64, length: f64) -> SoundClip {
    SoundClip::new(format!("/music/{name}.flac"), MEDIA_LENGTH)
        .with_start(start)
        .with_source(source_in, length)
}

pub(crate) fn spans(arrangement: &Arrangement, track: TrackId) -> Vec<(f64, f64, f64)> {
    arrangement
        .track(track)
        .expect("the track exists")
        .clips()
        .iter()
        .map(|clip| (clip.start(), clip.end(), clip.source_in()))
        .collect()
}

pub(crate) fn one_track() -> (Arrangement, TrackId) {
    let mut arrangement = Arrangement::default();
    let track = arrangement.add_track("Music");
    (arrangement, track)
}

pub(crate) fn placed(arrangement: &mut Arrangement, track: TrackId, clip: SoundClip) -> ClipId {
    arrangement.place_clip(track, clip).expect("the clip fits")
}
