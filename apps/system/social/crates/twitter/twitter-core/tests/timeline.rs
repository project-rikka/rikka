use std::sync::Arc;

use twitter_core::{
    Context, Cursor, Entry, Page, Patch, Quoted, Thread, TweetId, UserId, UserPatch,
};

use crate::support::{post, tweet, user};

fn page(ids: &[u64], bottom: &str) -> Page {
    Page {
        entries: ids.iter().map(|id| Entry::Post(post(*id))).collect(),
        top: None,
        bottom: Some(Cursor(bottom.to_owned())),
    }
}

fn ids(page: &Page) -> Vec<String> {
    page.entries.iter().map(Entry::key).collect()
}

#[test]
fn like_patch_counts_once() {
    let mut timeline = page(&[1, 2], "b");
    assert!(timeline.patch(TweetId::new(2), Patch::Like(true)));
    assert!(timeline.patch(TweetId::new(2), Patch::Like(true)));
    let Entry::Post(liked) = &timeline.entries[1] else {
        panic!("expected a post");
    };
    assert!(liked.tweet.engagement.liked);
    assert_eq!(liked.tweet.counts.likes, 11);
    assert!(timeline.patch(TweetId::new(2), Patch::Like(false)));
    let Entry::Post(unliked) = &timeline.entries[1] else {
        panic!("expected a post");
    };
    assert_eq!(unliked.tweet.counts.likes, 10);
}

#[test]
fn patch_reaches_quoted_tweets_and_threads() {
    let mut outer = (*tweet(1, 1)).clone();
    outer.quoted = Some(Quoted::Tweet(tweet(9, 2)));
    let mut timeline = Page {
        entries: vec![
            Entry::Post(twitter_core::Post::new(Arc::new(outer))),
            Entry::Thread(Thread {
                key: "t".to_owned(),
                posts: vec![post(9), post(10)],
                more: None,
            }),
        ],
        top: None,
        bottom: None,
    };
    assert!(timeline.patch(TweetId::new(9), Patch::Bookmark(true)));
    let Entry::Post(first) = &timeline.entries[0] else {
        panic!("expected a post");
    };
    let Some(Quoted::Tweet(quoted)) = &first.tweet.quoted else {
        panic!("expected a quote");
    };
    assert!(quoted.engagement.bookmarked);
    let Entry::Thread(thread) = &timeline.entries[1] else {
        panic!("expected a thread");
    };
    assert!(thread.posts[0].tweet.engagement.bookmarked);
}

#[test]
fn append_skips_known_entries() {
    let mut timeline = page(&[1, 2, 3], "b1");
    timeline.append(page(&[3, 4], "b2"));
    assert_eq!(ids(&timeline), ["tweet-1", "tweet-2", "tweet-3", "tweet-4"]);
    assert_eq!(timeline.bottom, Some(Cursor("b2".to_owned())));
}

#[test]
fn append_extends_threads_with_the_same_key() {
    let mut timeline = Page {
        entries: vec![Entry::Thread(Thread {
            key: "c".to_owned(),
            posts: vec![post(1)],
            more: Some(Cursor("m1".to_owned())),
        })],
        top: None,
        bottom: None,
    };
    timeline.append(Page {
        entries: vec![Entry::Thread(Thread {
            key: "c".to_owned(),
            posts: vec![post(1), post(2)],
            more: None,
        })],
        top: None,
        bottom: None,
    });
    let Entry::Thread(thread) = &timeline.entries[0] else {
        panic!("expected a thread");
    };
    assert_eq!(thread.posts.len(), 2);
    assert_eq!(thread.more, None);
    assert_eq!(timeline.entries.len(), 1);
}

#[test]
fn prepend_moves_refreshed_entries_to_top() {
    let mut timeline = page(&[2, 3], "b1");
    let mut newer = page(&[1, 2], "ignored");
    newer.top = Some(Cursor("t".to_owned()));
    timeline.prepend(newer);
    assert_eq!(ids(&timeline), ["tweet-1", "tweet-2", "tweet-3"]);
    assert_eq!(timeline.bottom, Some(Cursor("b1".to_owned())));
    assert_eq!(timeline.top, Some(Cursor("t".to_owned())));
}

#[test]
fn reposts_and_originals_keep_separate_keys() {
    let mut reposted = post(5);
    reposted.context = Some(Context::Reposted(user(7)));
    assert_ne!(Entry::Post(reposted).key(), Entry::Post(post(5)).key());
}

#[test]
fn remove_tweet_drops_empty_threads() {
    let mut timeline = Page {
        entries: vec![
            Entry::Post(post(1)),
            Entry::Thread(Thread {
                key: "t".to_owned(),
                posts: vec![post(2)],
                more: None,
            }),
        ],
        top: None,
        bottom: None,
    };
    assert!(timeline.remove_tweet(TweetId::new(2)));
    assert_eq!(ids(&timeline), ["tweet-1"]);
}

#[test]
fn follow_patch_updates_authors_and_follower_counts() {
    let mut timeline = page(&[1], "b");
    let Entry::Post(first) = &mut timeline.entries[0] else {
        panic!("expected a post");
    };
    let mut author = (*first.tweet.author).clone();
    author.counts.followers = Some(5);
    let mut tweet = (*first.tweet).clone();
    tweet.author = Arc::new(author);
    first.tweet = Arc::new(tweet);
    assert!(timeline.patch_user(UserId::new(1), UserPatch::Follow(true)));
    let Entry::Post(first) = &timeline.entries[0] else {
        panic!("expected a post");
    };
    assert!(first.tweet.author.relationship.following);
    assert_eq!(first.tweet.author.counts.followers, Some(6));
}

#[test]
fn protected_posts_repost_only_by_their_author() {
    let open = tweet(1, 7);
    let mut locked = (*tweet(2, 7)).clone();
    let mut author = (*locked.author).clone();
    author.protected = true;
    locked.author = Arc::new(author);
    let (owner, stranger) = (Some(UserId::new(7)), Some(UserId::new(8)));
    assert!(open.can_repost(stranger));
    assert!(locked.can_repost(owner));
    assert!(!locked.can_repost(stranger));
    assert!(!locked.can_repost(None));
}
