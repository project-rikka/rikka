use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use animator_sound::{Arrangement, Poses, SoundClip};
use animator_transport::{Decoded, MIX_RATE, Media, MediaCache, Mixer, probe};
use rikka_audio_decode::Sound;
use rikka_model_core::glam::Mat4;

use crate::support::{constant, write_wav};

const ONE_SECOND_MONO: usize = 48_000 * 4;

fn resident(cache: &MediaCache, path: &Path) -> bool {
    matches!(cache.decoded(path), Decoded::Ready(_))
}

fn held(paths: &[&PathBuf]) -> BTreeSet<PathBuf> {
    paths.iter().map(|path| (*path).clone()).collect()
}

fn live<'a>(paths: &[&'a PathBuf]) -> BTreeSet<&'a Path> {
    paths.iter().map(|path| path.as_path()).collect()
}

#[test]
fn media_only_history_holds_stays_within_budget_least_recent_first() {
    let folder = tempfile::tempdir().expect("a folder");
    let [first, second, third] = ["first", "second", "third"].map(|name| {
        write_wav(
            folder.path(),
            &format!("{name}.wav"),
            48_000,
            1,
            &constant(48_000, 1, 0.5),
        )
    });
    let cache = MediaCache::new(ONE_SECOND_MONO * 3 / 2).expect("a cache");
    cache.wait(&first).expect("decoded");
    cache.keep(&live(&[&first]), &held(&[]));
    cache.wait(&second).expect("decoded");
    cache.keep(&live(&[&second]), &held(&[&first]));
    assert!(
        resident(&cache, &first),
        "history keeps a removed clip's media"
    );
    cache.wait(&third).expect("decoded");
    cache.keep(&live(&[&third]), &held(&[&first, &second]));
    assert!(
        resident(&cache, &third),
        "live media never counts against the budget"
    );
    assert!(
        resident(&cache, &second),
        "the more recently used one stays"
    );
    assert!(
        !resident(&cache, &first),
        "the least recently used one leaves"
    );
    cache.keep(&live(&[&third]), &held(&[]));
    assert!(
        !resident(&cache, &second),
        "media nothing references leaves"
    );
    cache.keep(&live(&[&first, &third]), &held(&[]));
    let returned = cache.wait(&first).expect("a returning clip decodes again");
    assert_eq!(returned.channels(), 1);
}

#[test]
fn media_arriving_before_its_arrangement_sounds_at_once() {
    let path = PathBuf::from("/media/tone.wav");
    let media = Media::from_sound(Sound::from_samples(constant(48_000, 1, 0.5), 1, MIX_RATE))
        .expect("media");
    let mut arrangement = Arrangement::default();
    let track = arrangement.add_track("Music");
    arrangement
        .place_clip(track, SoundClip::new(&path, 1.0))
        .expect("the clip fits");
    let mut mixer = Mixer::new(None);
    mixer.set_arrangement(Arc::new(Arrangement::default()));
    mixer.add_media(&path, Arc::new(media));
    mixer.set_arrangement(Arc::new(arrangement));
    let mut out = vec![0.0; 2 * 4_800];
    mixer.render(0, &Poses::new(0.0, Mat4::IDENTITY), &mut out);
    assert!(out[2 * 2_400].abs() > 0.1, "{}", out[2 * 2_400]);
}

#[test]
fn probe_reports_length_and_format() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = write_wav(
        folder.path(),
        "half.wav",
        24_000,
        2,
        &constant(12_000, 2, 0.25),
    );
    let found = probe(&path).expect("a probe");
    assert!((found.length - 0.5).abs() < 1e-9, "{found:?}");
    assert_eq!(found.channels, 2);
    assert_eq!(found.sample_rate, 24_000);
    assert!(probe(&folder.path().join("missing.wav")).is_err());
}

#[test]
fn media_cache_decodes_at_mix_rate() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = write_wav(
        folder.path(),
        "tone.wav",
        24_000,
        1,
        &constant(24_000, 1, 0.5),
    );
    let cache = MediaCache::new(ONE_SECOND_MONO).expect("a cache");
    let media = cache.wait(&path).expect("decoded media");
    assert_eq!(media.channels(), 1);
    assert!(
        media.frames().abs_diff(MIX_RATE as usize) <= 2,
        "{}",
        media.frames()
    );
    let middle = media.samples()[media.frames() / 2];
    assert!((middle - 0.5).abs() < 1e-3, "{middle}");
    assert!(cache.wait(&folder.path().join("missing.wav")).is_err());
}
