use std::time::Duration;

use youtube_api::{ChannelId, ChannelRef, Form, Video, VideoId};
use youtube_library::{Library, interleave};

fn video(id: &str, channel: &str, length: u64) -> Video {
    let mut video = Video::bare(VideoId::new(id), Form::Regular);
    video.title = format!("title {id}");
    video.length = Some(Duration::from_secs(length));
    video.channel = Some(ChannelRef {
        id: Some(ChannelId::new(channel)),
        name: channel.to_owned(),
        avatar: Default::default(),
        verified: false,
    });
    video
}

#[test]
fn history_moves_rewatched_to_front_and_survives_reopening() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut library = Library::open(folder.path());
    library.watched(&video("a", "one", 600), Duration::from_secs(30));
    library.watched(&video("b", "two", 600), Duration::from_secs(0));
    library.watched(&video("a", "one", 600), Duration::from_secs(90));
    library.searched("lofi");
    library.searched("rust");
    library.searched("lofi");
    library.save().expect("saved");

    let reopened = Library::open(folder.path());
    let ids: Vec<&str> = reopened
        .history()
        .iter()
        .map(|watched| watched.video.id.as_str())
        .collect();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(reopened.searches(), ["lofi", "rust"]);
    assert_eq!(
        reopened.resume_at(&VideoId::new("a")),
        Some(Duration::from_secs(90))
    );
}

#[test]
fn resume_skips_finished_and_barely_started() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut library = Library::open(folder.path());
    library.watched(&video("done", "one", 100), Duration::from_secs(99));
    library.watched(&video("fresh", "one", 100), Duration::from_secs(3));
    assert!(library.resume_at(&VideoId::new("done")).is_none());
    assert!(library.resume_at(&VideoId::new("fresh")).is_none());
}

#[test]
fn seeds_take_one_video_per_channel() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut library = Library::open(folder.path());
    for (id, channel) in [("a", "one"), ("b", "one"), ("c", "two")] {
        library.watched(&video(id, channel, 300), Duration::ZERO);
    }
    let seeds: Vec<String> = library.seeds().iter().map(ToString::to_string).collect();
    assert_eq!(seeds, ["c", "b"]);
}

#[test]
fn interleave_alternates_and_drops_watched_and_crowded_channels() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut library = Library::open(folder.path());
    library.watched(&video("seen", "x", 300), Duration::ZERO);
    let first = vec![
        video("a1", "a", 1),
        video("seen", "x", 1),
        video("a2", "a", 1),
        video("a3", "a", 1),
    ];
    let second = vec![
        video("b1", "b", 1),
        video("a1", "a", 1),
        video("b2", "b", 1),
    ];
    let mixed: Vec<String> = interleave(vec![first, second], &library, 2)
        .iter()
        .map(|video| video.id.to_string())
        .collect();
    assert_eq!(mixed, ["a1", "b1", "a2", "b2"]);
}
