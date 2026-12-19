use std::sync::Arc;

use jiff::Timestamp;
use twitter_core::{Counts, Edits, Engagement, Post, Rich, Tweet, TweetId, User, UserId};

pub(crate) fn user(id: u64) -> Arc<User> {
    Arc::new(User::new(
        UserId::new(id),
        format!("user{id}"),
        format!("User {id}"),
    ))
}

pub(crate) fn tweet(id: u64, author: u64) -> Arc<Tweet> {
    Arc::new(Tweet {
        id: TweetId::new(id),
        author: user(author),
        text: Rich::plain(format!("tweet {id}")),
        created_at: Timestamp::UNIX_EPOCH,
        lang: None,
        conversation: TweetId::new(id),
        reply_to: None,
        counts: Counts {
            likes: 10,
            reposts: 3,
            ..Counts::default()
        },
        engagement: Engagement::default(),
        media: Vec::new(),
        quoted: None,
        card: None,
        note: None,
        edits: Edits::default(),
        sensitive: false,
        place: None,
        notice: None,
    })
}

pub(crate) fn post(id: u64) -> Post {
    Post::new(tweet(id, 1))
}
