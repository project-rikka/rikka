use std::time::Duration;

use youtube_api::{ChannelId, Form, Rating, Target, VideoId, Watch};

use crate::support::answer;

fn rick() -> Watch {
    Watch::from_response(&answer("next"), &VideoId::new("dQw4w9WgXcQ"))
}

#[test]
fn watch_reads_details() {
    let watch = rick();
    assert_eq!(
        watch.title,
        "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)"
    );
    assert!(
        watch
            .views
            .as_deref()
            .is_some_and(|views| views.contains("1,846,784,074"))
    );
    assert_eq!(watch.date.as_deref(), Some("2009/10/24"));
    assert_eq!(watch.likes.as_deref(), Some("1954万"));
    assert_eq!(watch.rating, Rating::Indifferent);
    assert!(!watch.live);
}

#[test]
fn watch_reads_owner() {
    let owner = rick().owner.expect("an owner");
    assert_eq!(owner.channel.name, "Rick Astley");
    assert_eq!(
        owner.channel.id.as_ref().map(ChannelId::as_str),
        Some("UCuAXFkgsw1L7xaCfnd5JJOw")
    );
    assert_eq!(owner.subscribed, Some(false));
    assert!(owner.subscribers.is_some_and(|text| text.contains("457")));
    assert!(owner.channel.verified);
}

#[test]
fn description_links_resolve_targets() {
    let watch = rick();
    assert!(watch.description.text.starts_with("The official video"));
    let hashtag = watch
        .description
        .links
        .iter()
        .find_map(|link| match &link.target {
            Target::Search(query) => {
                Some((query.clone(), &watch.description.text[link.range.clone()]))
            }
            _ => None,
        })
        .expect("a hashtag");
    assert!(hashtag.0.starts_with('#'));
    assert_eq!(hashtag.0, hashtag.1.trim());
}

#[test]
fn watch_finds_comments_and_related() {
    let watch = rick();
    let comments = watch.comments.expect("comments");
    assert!(comments.token.starts_with("Eg0SC2RRdzR3OVdnWGNR"));
    assert_eq!(watch.comment_count.as_deref(), Some("246万"));
    let related = watch.related.videos().next().expect("a related video");
    assert_eq!(related.form, Form::Regular);
    assert_eq!(related.length, Some(Duration::from_secs(204)));
    assert_eq!(related.views.as_deref(), Some("2.1億"));
    assert_eq!(related.published.as_deref(), Some("17 年前"));
    assert_eq!(
        related
            .channel
            .as_ref()
            .map(|channel| channel.name.as_str()),
        Some("Rick Astley")
    );
}
