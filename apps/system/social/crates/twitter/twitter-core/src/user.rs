use jiff::Timestamp;

use crate::id::{TweetId, UserId};
use crate::picture::Avatar;
use crate::text::Rich;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    pub id: UserId,
    pub handle: String,
    pub name: String,
    pub avatar: Option<Avatar>,
    pub banner: Option<String>,
    pub bio: Rich,
    pub location: String,
    pub website: Option<Website>,
    pub joined_at: Option<Timestamp>,
    pub counts: UserCounts,
    pub verification: Verification,
    pub affiliation: Option<Affiliation>,
    pub protected: bool,
    pub square: bool,
    pub can_dm: bool,
    pub relationship: Relationship,
    pub pinned: Vec<TweetId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Website {
    pub url: String,
    pub display: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserCounts {
    pub followers: Option<u64>,
    pub following: Option<u64>,
    pub posts: Option<u64>,
    pub media: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Verification {
    #[default]
    None,
    Blue,
    Business,
    Government,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Affiliation {
    pub label: String,
    pub badge: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Relationship {
    pub following: bool,
    pub followed_by: bool,
    pub follow_requested: bool,
    pub blocking: bool,
    pub blocked_by: bool,
    pub muting: bool,
}

impl User {
    #[must_use]
    pub fn new(id: UserId, handle: impl Into<String>, name: impl Into<String>) -> User {
        User {
            id,
            handle: handle.into(),
            name: name.into(),
            avatar: None,
            banner: None,
            bio: Rich::default(),
            location: String::new(),
            website: None,
            joined_at: None,
            counts: UserCounts::default(),
            verification: Verification::None,
            affiliation: None,
            protected: false,
            square: false,
            can_dm: false,
            relationship: Relationship::default(),
            pinned: Vec::new(),
        }
    }

    #[must_use]
    pub fn profile_url(&self) -> String {
        format!("https://x.com/{}", self.handle)
    }

    pub fn absorb(&mut self, older: &User) {
        if self.avatar.is_none() {
            self.avatar.clone_from(&older.avatar);
        }
        if self.banner.is_none() {
            self.banner.clone_from(&older.banner);
        }
        if self.bio.is_empty() {
            self.bio = older.bio.clone();
        }
        if self.location.is_empty() {
            self.location.clone_from(&older.location);
        }
        if self.website.is_none() {
            self.website.clone_from(&older.website);
        }
        if self.joined_at.is_none() {
            self.joined_at = older.joined_at;
        }
        if self.affiliation.is_none() {
            self.affiliation.clone_from(&older.affiliation);
        }
        if self.pinned.is_empty() {
            self.pinned.clone_from(&older.pinned);
        }
        let counts = &mut self.counts;
        counts.followers = counts.followers.or(older.counts.followers);
        counts.following = counts.following.or(older.counts.following);
        counts.posts = counts.posts.or(older.counts.posts);
        counts.media = counts.media.or(older.counts.media);
    }
}
