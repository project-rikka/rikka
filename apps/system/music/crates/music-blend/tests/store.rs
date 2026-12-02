use std::path::Path;
use std::sync::Arc;

use music_blend::{Blend, Store, sync};
use music_core::{Artwork, Codec, Fidelity, Isrc, Picture, Resolution};

use crate::support::{Rename, SERVICES, Shelf, link, places, settled, track};

fn jspf_path(root: &Path, name: &str) -> std::path::PathBuf {
    root.join("Playlists").join(format!("{name}.jspf"))
}

#[test]
fn synced_blend_round_trips_as_jspf() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(places(root.path()), SERVICES).unwrap();
    let spotify = Shelf::new("spotify");
    let qobuz = Shelf::new("qobuz");
    qobuz.stock(track("qobuz", "1").named("A"));
    let mut first = track("spotify", "a");
    first.isrc = Isrc::parse("USUM71703861");
    first.fidelity = Some(Fidelity::lossless(Codec::Flac, Resolution::CD));
    first.artwork = Artwork::new(vec![Picture {
        url: "https://art/a".into(),
        width: 300,
    }]);
    let mut blend = Blend::new("Across");
    blend.add(&[first, track("spotify", "b")]);
    let synced = settled(sync(&blend, &[link(&spotify), link(&qobuz)]));
    blend.absorb(&synced);

    store.save(blend.clone());
    drop(store);

    let reopened = Store::open(places(root.path()), SERVICES).unwrap();
    assert_eq!(reopened.blends(), &[Arc::new(blend.clone())]);
    let document: serde_json::Value =
        serde_json::from_slice(&std::fs::read(jspf_path(root.path(), "Across")).unwrap()).unwrap();
    let playlist = &document["playlist"];
    assert_eq!(
        playlist["identifier"],
        format!("urn:uuid:{}", blend.id()).as_str()
    );
    assert_eq!(playlist["track"][0]["title"], "A");
    assert_eq!(playlist["track"][0]["duration"], 180_000);
    assert_eq!(
        playlist["track"][0]["identifier"],
        serde_json::json!(["spotify:a", "qobuz:1"])
    );
}

#[test]
fn deleted_blend_is_never_rewritten() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(places(root.path()), SERVICES).unwrap();
    let blend = Blend::new("Gone");
    store.save(blend.clone());

    store.delete(blend.id());
    store.save(blend.clone());
    assert!(store.blends().is_empty());
    drop(store);

    assert!(!jspf_path(root.path(), "Gone").exists());
    let reopened = Store::open(places(root.path()), SERVICES).unwrap();
    assert!(reopened.blends().is_empty());
    assert!(reopened.is_deleted(blend.id()));
}

#[test]
fn partial_file_is_skipped_untouched() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(places(root.path()), SERVICES).unwrap();
    let mut blend = Blend::new("Across");
    blend.add(&[track("spotify", "a")]);
    store.save(blend.clone());
    drop(store);
    let saved = jspf_path(root.path(), "Across");
    let broken = jspf_path(root.path(), "broken");
    std::fs::write(&broken, b"not json").unwrap();

    let without_spotify = Store::open(places(root.path()), SERVICES[1..].iter().copied()).unwrap();

    assert!(without_spotify.blends().is_empty());
    assert!(saved.exists());
    assert!(broken.exists());
}
