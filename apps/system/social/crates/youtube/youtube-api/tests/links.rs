use std::time::Duration;

use youtube_api::{ChannelId, PlaylistId, Target, VideoId};

fn video(id: &str, at: Option<u64>) -> Option<Target> {
    Some(Target::Video {
        id: VideoId::new(id),
        at: at.map(Duration::from_secs),
    })
}

#[test]
fn youtube_addresses_become_targets() {
    let cases = [
        (
            "https://www.youtube.com/watch?v=abc123",
            video("abc123", None),
        ),
        ("https://youtu.be/abc123?t=42", video("abc123", Some(42))),
        (
            "https://m.youtube.com/watch?v=abc123&t=90s",
            video("abc123", Some(90)),
        ),
        (
            "https://music.youtube.com/watch?v=abc123",
            video("abc123", None),
        ),
        ("https://www.youtube.com/live/abc123", video("abc123", None)),
        (
            "https://www.youtube.com/embed/abc123",
            video("abc123", None),
        ),
        (
            "https://www.youtube.com/shorts/short1",
            Some(Target::Short(VideoId::new("short1"))),
        ),
        (
            "https://www.youtube.com/playlist?list=PL123",
            Some(Target::Playlist(PlaylistId::new("PL123"))),
        ),
        (
            "https://www.youtube.com/channel/UC123",
            Some(Target::Channel(ChannelId::new("UC123"))),
        ),
        (
            "https://www.youtube.com/results?search_query=rust+lang",
            Some(Target::Search("rust lang".to_owned())),
        ),
        ("https://www.youtube.com/watch", None),
        ("https://www.youtube.com/feed/trending", None),
        ("https://x.com/rikka/status/1", None),
        ("not a url", None),
    ];
    for (url, expected) in cases {
        assert_eq!(Target::from_url(url), expected, "{url}");
    }
}
