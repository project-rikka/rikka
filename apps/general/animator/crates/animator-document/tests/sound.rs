use std::path::Path;

use animator_document::Motion;
use animator_sound::{Arrangement, SoundClip, SoundTrack};

fn track_in(folder: &Path) -> SoundTrack {
    let mut arrangement = Arrangement::default();
    let track = arrangement.add_track("Music");
    arrangement
        .place_clip(
            track,
            SoundClip::new(folder.join("sounds/song.flac"), 60.0).with_start(1.5),
        )
        .expect("the clip fits");
    (**arrangement.track(track).expect("track")).clone()
}

#[test]
fn sound_motion_media_follows_the_file() {
    let parent = tempfile::tempdir().expect("a folder");
    let first = parent.path().join("first");
    std::fs::create_dir_all(&first).expect("creates");
    let track = track_in(&first);
    let path = first.join(format!("music.{}", Motion::EXTENSION));
    Motion::Sound(Box::new(track.clone()))
        .save(&path)
        .expect("saves");
    let text = std::fs::read_to_string(&path).expect("reads");
    assert!(text.contains("\"kind\": \"sound\""), "{text}");
    assert!(text.contains("\"media\": \"sounds/song.flac\""), "{text}");
    assert_eq!(
        Motion::load(&path).ok(),
        Some(Motion::Sound(Box::new(track)))
    );
    let moved = parent.path().join("moved");
    std::fs::rename(&first, &moved).expect("moves the folder");
    let Ok(Motion::Sound(loaded)) =
        Motion::load(moved.join(format!("music.{}", Motion::EXTENSION)))
    else {
        panic!("the moved motion loads as sound");
    };
    assert_eq!(
        loaded.clips()[0].media(),
        moved.join("sounds/song.flac"),
        "media resolves beside the moved file"
    );
}
