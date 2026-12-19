use twitter_core::{
    Card, Context, Cursor, Entry, Mark, MediaKind, Quoted, TweetId, UserId, Verification,
};
use twitter_web::responses::timeline;

use crate::support::json;

#[test]
fn home_timeline_parses_entries_and_cursors() {
    let page = timeline(&json("home.json"));
    assert_eq!(page.top, Some(Cursor("TOP".to_owned())));
    assert_eq!(page.bottom, Some(Cursor("BOTTOM".to_owned())));
    let keys: Vec<String> = page.entries.iter().map(Entry::key).collect();
    assert_eq!(
        keys,
        ["tweet-100", "repost-4-150", "thread-home-conversation-400"]
    );
}

#[test]
fn tweet_text_keeps_visible_range_and_marks() {
    let page = timeline(&json("home.json"));
    let Entry::Post(post) = &page.entries[0] else {
        panic!("expected a post");
    };
    let tweet = &post.tweet;
    assert_eq!(
        tweet.text.text(),
        "Look & see #cats at example.com/x with @carol 🐈"
    );
    let marks: Vec<(&str, &Mark)> = tweet
        .text
        .spans()
        .iter()
        .map(|span| (&tweet.text.text()[span.range.clone()], &span.mark))
        .collect();
    assert_eq!(marks.len(), 3);
    assert_eq!(marks[0].0, "#cats");
    assert_eq!(
        marks[1],
        (
            "example.com/x",
            &Mark::Link {
                url: "https://example.com/x".to_owned(),
                display: "example.com/x".to_owned()
            }
        )
    );
    assert_eq!(
        marks[2],
        (
            "@carol",
            &Mark::Mention {
                handle: "carol".to_owned(),
                user: Some(UserId::new(3))
            }
        )
    );
}

#[test]
fn tweet_fields_follow_the_relay_shape() {
    let page = timeline(&json("home.json"));
    let Entry::Post(post) = &page.entries[0] else {
        panic!("expected a post");
    };
    let tweet = &post.tweet;
    assert_eq!(tweet.id, TweetId::new(100));
    assert_eq!(tweet.author.handle, "alice");
    assert_eq!(tweet.author.verification, Verification::Blue);
    assert_eq!(tweet.author.bio.text(), "Hello & welcome");
    assert_eq!(tweet.author.counts.followers, Some(1200));
    assert!(tweet.author.relationship.following);
    assert_eq!(tweet.counts.likes, 40);
    assert_eq!(tweet.counts.bookmarks, 5);
    assert_eq!(tweet.counts.views, Some(1234));
    assert!(tweet.engagement.liked);
    assert_eq!(tweet.created_at.as_millisecond(), 1_700_000_000_000);
    assert_eq!(tweet.conversation, TweetId::new(90));
    let reply = tweet.reply_to.as_ref().expect("a reply");
    assert_eq!(reply.handle, "bob");
    assert_eq!(reply.tweet, Some(TweetId::new(90)));
    assert_eq!(tweet.media.len(), 1);
    assert_eq!(tweet.media[0].kind, MediaKind::Photo);
    assert_eq!(tweet.media[0].alt.as_deref(), Some("a cat"));
    assert_eq!(tweet.edits.remaining, 5);
}

#[test]
fn reposts_unwrap_to_the_original_with_context() {
    let page = timeline(&json("home.json"));
    let Entry::Post(post) = &page.entries[1] else {
        panic!("expected a post");
    };
    let Some(Context::Reposted(by)) = &post.context else {
        panic!("expected a repost context");
    };
    assert_eq!(by.handle, "dave");
    assert_eq!(post.tweet.author.handle, "erin");
    assert_eq!(post.tweet.text.text(), "original");
    assert_eq!(post.tweet.notice.as_deref(), Some("This post is limited"));
    assert_eq!(
        post.tweet.quoted,
        Some(Quoted::Unavailable(
            "This post was deleted by the author.".to_owned()
        ))
    );
    let Some(Card::Poll(poll)) = &post.tweet.card else {
        panic!("expected a poll");
    };
    assert_eq!(poll.choices.len(), 2);
    assert_eq!(poll.total_votes(), 10);
    assert_eq!(poll.voted, Some(1));
    assert_eq!(poll.card_uri, "card://555");
}

#[test]
fn conversation_modules_become_threads() {
    let page = timeline(&json("home.json"));
    let Entry::Thread(thread) = &page.entries[2] else {
        panic!("expected a thread");
    };
    let handles: Vec<&str> = thread
        .posts
        .iter()
        .map(|post| post.tweet.author.handle.as_str())
        .collect();
    assert_eq!(handles, ["gina", "hank"]);
}
