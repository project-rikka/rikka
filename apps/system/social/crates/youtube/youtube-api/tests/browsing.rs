use std::time::Duration;

use youtube_api::{
    ChannelId, ChannelPage, Endpoint, Entry, Form, Item, Page, PlaylistId, PlaylistPage, Results,
    ShortsSequence, TabKind,
};

use crate::support::answer;

#[test]
fn search_reads_videos_and_filters() {
    let results = Results::from_response(&answer("search"));
    let first = results.page.videos().next().expect("a video");
    assert_eq!(first.id.as_str(), "rFZHOHl-L8A");
    assert_eq!(first.form, Form::Live);
    assert!(first.length.is_none());
    let channel = first.channel.as_ref().expect("a channel");
    assert_eq!(channel.name, "Lofi Girl");
    assert_eq!(
        channel.id.as_ref().map(ChannelId::as_str),
        Some("UCSJ4gkVC6NrvII8umztf0Ow")
    );
    assert!(channel.verified);
    let videos = results
        .filters
        .iter()
        .flat_map(|group| &group.options)
        .find(|option| option.params.as_deref() == Some("EgIQAQ%3D%3D"));
    assert!(videos.is_some());
}

#[test]
fn search_skips_promotions() {
    let results = Results::from_response(&answer("search"));
    assert!(results.page.videos().all(|video| !video.title.is_empty()));
}

#[test]
fn channel_reads_header_tabs_and_shelves() {
    let id = ChannelId::new("UCuAXFkgsw1L7xaCfnd5JJOw");
    let page = ChannelPage::from_response(&answer("channel"), &id);
    assert_eq!(page.header.name, "Rick Astley");
    assert_eq!(page.header.handle.as_deref(), Some("@RickAstleyYT"));
    assert!(
        page.header
            .subscribers
            .as_deref()
            .is_some_and(|text| text.contains("457"))
    );
    assert!(page.header.verified);
    assert!(!page.header.avatar.is_empty());
    assert!(!page.header.banner.is_empty());
    let kinds: Vec<TabKind> = page.tabs.iter().map(|tab| tab.kind).collect();
    for kind in [
        TabKind::Home,
        TabKind::Videos,
        TabKind::Shorts,
        TabKind::Live,
        TabKind::Playlists,
    ] {
        assert!(kinds.contains(&kind), "{kind:?} is missing from {kinds:?}");
    }
    assert!(
        page.tabs
            .iter()
            .any(|tab| tab.kind == TabKind::Home && tab.selected)
    );
    let shelves = page
        .content
        .entries
        .iter()
        .filter(|entry| matches!(entry, Entry::Shelf(shelf) if !shelf.items.is_empty()))
        .count();
    assert!(shelves > 0);
}

#[test]
fn playlist_reads_owner_details_and_videos() {
    let id = PlaylistId::new("PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI");
    let page = PlaylistPage::from_response(&answer("playlist"), &id);
    assert_eq!(page.title, "人気のミュージック ビデオ");
    let owner = page.owner.expect("an owner");
    assert_eq!(
        owner.id.as_ref().map(ChannelId::as_str),
        Some("UC-9-kyTW8ZkZNDHQJ6FgpwQ")
    );
    assert!(page.details.iter().any(|detail| detail.contains("182")));
    let video = page.videos.videos().next().expect("a video");
    assert!(video.length.is_some_and(|length| length > Duration::ZERO));
    assert!(!video.title.is_empty());
}

#[test]
fn shorts_sequence_lists_unique_videos() {
    let sequence = ShortsSequence::from_response(&answer("seq"));
    assert_eq!(sequence.videos.len(), 8);
    assert_eq!(sequence.videos[0].as_str(), "lK_nvrdNVJA");
    assert!(sequence.continuation.is_some());
}

#[test]
fn page_keeps_continuation_endpoint() {
    let page = Page::from_response(&answer("next"), Endpoint::Next);
    if let Some(continuation) = page.continuation {
        assert_eq!(continuation.endpoint, Endpoint::Next);
    }
    let first = page
        .entries
        .iter()
        .find_map(|entry| match entry {
            Entry::Item(Item::Video(video)) => Some(video),
            _ => None,
        })
        .expect("a related video");
    assert_eq!(first.id.as_str(), "yPYZpwSpKmA");
}
