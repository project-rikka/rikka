use std::sync::Arc;

use jiff::Timestamp;

use crate::id::{TweetId, UserId};
use crate::media::Media;
use crate::text::Rich;
use crate::user::User;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tweet {
    pub id: TweetId,
    pub author: Arc<User>,
    pub text: Rich,
    pub created_at: Timestamp,
    pub lang: Option<String>,
    pub conversation: TweetId,
    pub reply_to: Option<ReplyTo>,
    pub counts: Counts,
    pub engagement: Engagement,
    pub media: Vec<Media>,
    pub quoted: Option<Quoted>,
    pub card: Option<Card>,
    pub note: Option<Rich>,
    pub edits: Edits,
    pub sensitive: bool,
    pub place: Option<String>,
    pub notice: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyTo {
    pub tweet: Option<TweetId>,
    pub user: Option<UserId>,
    pub handle: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub replies: u64,
    pub reposts: u64,
    pub quotes: u64,
    pub likes: u64,
    pub bookmarks: u64,
    pub views: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Engagement {
    pub liked: bool,
    pub reposted: bool,
    pub bookmarked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Quoted {
    Tweet(Arc<Tweet>),
    Unavailable(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edits {
    pub history: Vec<TweetId>,
    pub editable_until: Option<Timestamp>,
    pub remaining: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Card {
    Link(LinkCard),
    Poll(Poll),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkCard {
    pub url: String,
    pub title: String,
    pub description: String,
    pub domain: String,
    pub image: Option<String>,
    pub large: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Poll {
    pub card_uri: String,
    pub card_name: String,
    pub choices: Vec<Choice>,
    pub ends_at: Option<Timestamp>,
    pub closed: bool,
    pub voted: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub votes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Patch {
    Like(bool),
    Repost(bool),
    Bookmark(bool),
}

impl Tweet {
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://x.com/{}/status/{}", self.author.handle, self.id)
    }

    #[must_use]
    pub fn can_repost(&self, viewer: Option<UserId>) -> bool {
        !self.author.protected || viewer == Some(self.author.id)
    }

    #[must_use]
    pub fn is_edited(&self) -> bool {
        self.edits.history.len() > 1 && self.edits.history.last() == Some(&self.id)
    }

    #[must_use]
    pub fn patched(&self, patch: Patch) -> Tweet {
        let mut tweet = self.clone();
        let (state, count, on) = match patch {
            Patch::Like(on) => (&mut tweet.engagement.liked, &mut tweet.counts.likes, on),
            Patch::Repost(on) => (
                &mut tweet.engagement.reposted,
                &mut tweet.counts.reposts,
                on,
            ),
            Patch::Bookmark(on) => (
                &mut tweet.engagement.bookmarked,
                &mut tweet.counts.bookmarks,
                on,
            ),
        };
        if *state != on {
            *state = on;
            *count = if on {
                count.saturating_add(1)
            } else {
                count.saturating_sub(1)
            };
        }
        tweet
    }
}

impl Poll {
    #[must_use]
    pub fn total_votes(&self) -> u64 {
        self.choices.iter().map(|choice| choice.votes).sum()
    }
}
