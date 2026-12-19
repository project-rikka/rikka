use std::time::Duration;

use youtube_api::VideoId;
use youtube_sponsorblock::{Action, Category, Error, Segments};

const ANSWER: &str = r#"[
  {"videoID": "other", "segments": [{"category": "sponsor", "actionType": "skip", "segment": [1.0, 9.0], "UUID": "x"}]},
  {"videoID": "dQw4w9WgXcQ", "segments": [
    {"category": "intro", "actionType": "skip", "segment": [40.0, 50.5], "UUID": "b"},
    {"category": "sponsor", "actionType": "skip", "segment": [10.0, 20.0], "UUID": "a"},
    {"category": "poi_highlight", "actionType": "poi", "segment": [90.0, 90.0], "UUID": "c"},
    {"category": "chapter", "actionType": "chapter", "segment": [0.0, 5.0], "UUID": "d"}
  ]}
]"#;

fn segments() -> Segments {
    Segments::from_answer(&VideoId::new("dQw4w9WgXcQ"), ANSWER.as_bytes())
        .expect("a readable answer")
}

#[test]
fn answer_keeps_only_this_video_in_order() {
    let segments = segments();
    let ids: Vec<&str> = segments
        .all()
        .iter()
        .map(|segment| segment.id.as_str())
        .collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert_eq!(
        segments.highlight().map(|segment| segment.action),
        Some(Action::Highlight)
    );
}

#[test]
fn skippable_follows_enabled_categories() {
    let segments = segments();
    let inside = Duration::from_secs(12);
    let found = segments.skippable_at(inside, |_| true).expect("a segment");
    assert_eq!(found.category, Category::Sponsor);
    assert!(
        segments
            .skippable_at(inside, |category| category != Category::Sponsor)
            .is_none()
    );
    assert!(
        segments
            .skippable_at(Duration::from_millis(19_800), |_| true)
            .is_none()
    );
}

#[test]
fn unreadable_answer_is_an_error() {
    assert!(matches!(
        Segments::from_answer(&VideoId::new("a"), b"not json"),
        Err(Error::Unreadable(_))
    ));
}
