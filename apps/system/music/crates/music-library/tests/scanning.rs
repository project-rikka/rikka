use std::time::Duration;

use lofty::tag::ItemKey;
use music_library::Songs;

use crate::support::{self, CD, Fixture};

#[test]
fn changed_and_deleted_files_detected() {
    let fixture = Fixture::new();
    let first = support::song(
        &fixture.path("A/01.flac"),
        CD,
        &support::tagged("Before", "Artist", "Album"),
    );
    let second = support::song(
        &fixture.path("A/02.flac"),
        CD,
        &support::tagged("Doomed", "Artist", "Album"),
    );
    let library = fixture.open();
    support::scan(&library);
    let id = library.songs(Songs::default()).unwrap()[0].id;

    support::song(&first, CD, &support::tagged("After", "Artist", "Album"));
    std::fs::File::options()
        .write(true)
        .open(&first)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(2))
        .unwrap();
    std::fs::remove_file(&second).unwrap();
    support::scan(&library);

    let songs = library.songs(Songs::default()).unwrap();
    assert_eq!(songs.len(), 1);
    assert_eq!(songs[0].title, "After");
    assert_eq!(songs[0].id, id);
}

#[test]
fn symlinks_neither_loop_nor_duplicate() {
    let fixture = Fixture::new();
    support::song(
        &fixture.path("Real/01.flac"),
        CD,
        &[(ItemKey::TrackTitle, "Only once")],
    );
    std::os::unix::fs::symlink(fixture.path("Real"), fixture.path("Alias")).unwrap();
    std::os::unix::fs::symlink(&fixture.music, fixture.path("Real/Loop")).unwrap();
    let library = fixture.open();
    support::scan(&library);

    let songs = library.songs(Songs::default()).unwrap();
    assert_eq!(songs.len(), 1);
    assert_eq!(songs[0].title, "Only once");
}
