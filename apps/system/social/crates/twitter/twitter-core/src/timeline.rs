use std::sync::Arc;

use crate::id::{TweetId, UserId};
use crate::list::List;
use crate::notification::Notification;
use crate::trend::Trend;
use crate::tweet::{Patch, Quoted, Tweet};
use crate::user::{Relationship, User};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cursor(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post {
    pub tweet: Arc<Tweet>,
    pub context: Option<Context>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Context {
    Reposted(Arc<User>),
    Pinned,
    Social(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Post(Post),
    Thread(Thread),
    User(Arc<User>),
    Trend(Trend),
    List(Arc<List>),
    Notification(Notification),
    More(Cursor),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub key: String,
    pub posts: Vec<Post>,
    pub more: Option<Cursor>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub entries: Vec<Entry>,
    pub top: Option<Cursor>,
    pub bottom: Option<Cursor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserPatch {
    Follow(bool),
    Block(bool),
    Mute(bool),
}

impl Post {
    #[must_use]
    pub fn new(tweet: Arc<Tweet>) -> Post {
        Post {
            tweet,
            context: None,
        }
    }

    fn patch(&mut self, id: TweetId, patch: Patch) -> bool {
        patch_tweet(&mut self.tweet, id, patch)
    }

    fn patch_user(&mut self, id: UserId, patch: UserPatch) -> bool {
        let mut changed = false;
        if self.tweet.author.id == id {
            let mut tweet = (*self.tweet).clone();
            tweet.author = Arc::new(patched_user(&tweet.author, patch));
            self.tweet = Arc::new(tweet);
            changed = true;
        }
        if let Some(Context::Reposted(user)) = &mut self.context
            && user.id == id
        {
            *user = Arc::new(patched_user(user, patch));
            changed = true;
        }
        changed
    }
}

fn every<T>(items: impl Iterator<Item = T>, mut apply: impl FnMut(T) -> bool) -> bool {
    let mut changed = false;
    for item in items {
        changed |= apply(item);
    }
    changed
}

fn patch_tweet(tweet: &mut Arc<Tweet>, id: TweetId, patch: Patch) -> bool {
    if tweet.id == id {
        *tweet = Arc::new(tweet.patched(patch));
        return true;
    }
    if let Some(Quoted::Tweet(quoted)) = &tweet.quoted
        && quoted.id == id
    {
        let mut outer = (**tweet).clone();
        outer.quoted = Some(Quoted::Tweet(Arc::new(quoted.patched(patch))));
        *tweet = Arc::new(outer);
        return true;
    }
    false
}

#[must_use]
pub fn patched_user(user: &User, patch: UserPatch) -> User {
    let mut user = user.clone();
    let relationship: &mut Relationship = &mut user.relationship;
    match patch {
        UserPatch::Follow(on) => {
            if user.protected && on && !relationship.following {
                relationship.follow_requested = true;
            } else {
                if relationship.following != on
                    && let Some(followers) = user.counts.followers.as_mut()
                {
                    *followers = if on {
                        followers.saturating_add(1)
                    } else {
                        followers.saturating_sub(1)
                    };
                }
                relationship.following = on;
                relationship.follow_requested = false;
            }
        }
        UserPatch::Block(on) => {
            relationship.blocking = on;
            if on {
                relationship.following = false;
            }
        }
        UserPatch::Mute(on) => relationship.muting = on,
    }
    user
}

impl Entry {
    pub fn patch(&mut self, id: TweetId, patch: Patch) -> bool {
        match self {
            Entry::Post(post) => post.patch(id, patch),
            Entry::Thread(thread) => every(thread.posts.iter_mut(), |post| post.patch(id, patch)),
            Entry::Notification(notification) => every(notification.tweets.iter_mut(), |tweet| {
                patch_tweet(tweet, id, patch)
            }),
            Entry::User(_) | Entry::Trend(_) | Entry::List(_) | Entry::More(_) => false,
        }
    }

    pub fn patch_user(&mut self, id: UserId, patch: UserPatch) -> bool {
        match self {
            Entry::Post(post) => post.patch_user(id, patch),
            Entry::Thread(thread) => {
                every(thread.posts.iter_mut(), |post| post.patch_user(id, patch))
            }
            Entry::User(user) if user.id == id => {
                *user = Arc::new(patched_user(user, patch));
                true
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn post(&self, id: TweetId) -> Option<&Post> {
        match self {
            Entry::Post(post) => (post.tweet.id == id).then_some(post),
            Entry::Thread(thread) => thread.posts.iter().find(|post| post.tweet.id == id),
            _ => None,
        }
    }

    #[must_use]
    pub fn mentions_tweet(&self, id: TweetId) -> bool {
        self.post(id).is_some()
    }

    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Entry::Post(post) => match &post.context {
                Some(Context::Reposted(user)) => format!("repost-{}-{}", user.id, post.tweet.id),
                Some(Context::Pinned) => format!("pinned-{}", post.tweet.id),
                _ => format!("tweet-{}", post.tweet.id),
            },
            Entry::Thread(thread) => format!("thread-{}", thread.key),
            Entry::User(user) => format!("user-{}", user.id),
            Entry::Trend(trend) => format!("trend-{}", trend.name),
            Entry::List(list) => format!("list-{}", list.id),
            Entry::Notification(notification) => format!("notification-{}", notification.id),
            Entry::More(cursor) => format!("more-{}", cursor.0),
        }
    }
}

impl Page {
    #[must_use]
    pub fn post(&self, id: TweetId) -> Option<&Post> {
        self.entries.iter().find_map(|entry| entry.post(id))
    }

    pub fn patch(&mut self, id: TweetId, patch: Patch) -> bool {
        every(self.entries.iter_mut(), |entry| entry.patch(id, patch))
    }

    pub fn patch_user(&mut self, id: UserId, patch: UserPatch) -> bool {
        every(self.entries.iter_mut(), |entry| entry.patch_user(id, patch))
    }

    pub fn replace(&mut self, fresh: &Arc<Tweet>) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            let posts: Vec<&mut Post> = match entry {
                Entry::Post(post) => vec![post],
                Entry::Thread(thread) => thread.posts.iter_mut().collect(),
                _ => Vec::new(),
            };
            for post in posts {
                if post.tweet.id == fresh.id {
                    post.tweet = Arc::clone(fresh);
                    changed = true;
                } else if let Some(Quoted::Tweet(quoted)) = &post.tweet.quoted
                    && quoted.id == fresh.id
                {
                    let mut outer = (*post.tweet).clone();
                    outer.quoted = Some(Quoted::Tweet(Arc::clone(fresh)));
                    post.tweet = Arc::new(outer);
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn remove_tweet(&mut self, id: TweetId) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| match entry {
            Entry::Post(post) => post.tweet.id != id,
            _ => true,
        });
        for entry in &mut self.entries {
            if let Entry::Thread(thread) = entry {
                thread.posts.retain(|post| post.tweet.id != id);
            }
        }
        self.entries
            .retain(|entry| !matches!(entry, Entry::Thread(thread) if thread.posts.is_empty()));
        self.entries.len() != before
    }

    pub fn append(&mut self, next: Page) {
        let mut known: std::collections::HashSet<String> =
            self.entries.iter().map(Entry::key).collect();
        for entry in next.entries {
            if let Entry::Thread(more) = entry {
                self.extend_thread(more, &mut known);
            } else if known.insert(entry.key()) {
                self.entries.push(entry);
            }
        }
        self.bottom = next.bottom;
    }

    fn extend_thread(&mut self, more: Thread, known: &mut std::collections::HashSet<String>) {
        let existing = self.entries.iter_mut().find_map(|entry| match entry {
            Entry::Thread(thread) if thread.key == more.key => Some(thread),
            _ => None,
        });
        match existing {
            Some(thread) => {
                let ids: std::collections::HashSet<TweetId> =
                    thread.posts.iter().map(|post| post.tweet.id).collect();
                thread.posts.extend(
                    more.posts
                        .into_iter()
                        .filter(|post| !ids.contains(&post.tweet.id)),
                );
                thread.more = more.more;
            }
            None => {
                known.insert(format!("thread-{}", more.key));
                self.entries.push(Entry::Thread(more));
            }
        }
    }

    pub fn prepend(&mut self, newer: Page) {
        let fresh: std::collections::HashSet<String> =
            newer.entries.iter().map(Entry::key).collect();
        self.entries.retain(|entry| !fresh.contains(&entry.key()));
        let mut entries = newer.entries;
        entries.append(&mut self.entries);
        self.entries = entries;
        if newer.top.is_some() {
            self.top = newer.top;
        }
    }
}
