use std::sync::Arc;

use rikka_app::prelude::*;
use twitter_client::Relation;
use twitter_core::{ListId, Patch, Poll, Post, Tweet, TweetId, User, UserPatch};

use super::Twitter;
use crate::navigation::Route;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Confirm {
    Delete(TweetId),
    Block(Arc<User>),
    Unfollow(Arc<User>),
}

impl Twitter {
    pub(crate) fn close_overlays(&mut self) {
        if self.here_mut().confirm.is_some() {
            self.here_mut().confirm.set(None);
        }
        self.close_suggestions();
        self.here_mut().gallery.close();
    }

    pub(crate) fn ask(&mut self, confirm: Confirm) {
        self.here_mut().confirm.set(Some(confirm));
    }

    pub(crate) fn answer(&mut self, accepted: bool) {
        let Some(confirm) = self.here_mut().confirm.as_ref().cloned() else {
            return;
        };
        self.here_mut().confirm.set(None);
        if !accepted {
            return;
        }
        match confirm {
            Confirm::Delete(tweet) => self.delete(tweet),
            Confirm::Block(user) => self.relate(&user, Relation::Block),
            Confirm::Unfollow(user) => self.relate(&user, Relation::Unfollow),
        }
    }

    pub(crate) fn like(&mut self, tweet: TweetId, liked: bool) {
        self.engage(tweet, Patch::Like(liked));
    }

    pub(crate) fn repost(&mut self, tweet: TweetId, reposted: bool) {
        self.engage(tweet, Patch::Repost(reposted));
    }

    pub(crate) fn bookmark(&mut self, tweet: TweetId, bookmarked: bool) {
        self.engage(tweet, Patch::Bookmark(bookmarked));
        self.show_toast(if bookmarked {
            tr!("twitter.toast.bookmarked").to_string()
        } else {
            tr!("twitter.toast.unbookmarked").to_string()
        });
        self.here_mut()
            .feeds
            .invalidate(&crate::feeds::FeedKey::Bookmarks);
    }

    fn engage(&mut self, tweet: TweetId, patch: Patch) {
        let Some(client) = self.client() else {
            return;
        };
        self.here_mut().feeds.patch(tweet, patch);
        let undo = match patch {
            Patch::Like(on) => Patch::Like(!on),
            Patch::Repost(on) => Patch::Repost(!on),
            Patch::Bookmark(on) => Patch::Bookmark(!on),
        };
        spawn(
            async move {
                match patch {
                    Patch::Like(on) => client.like(tweet, on).await,
                    Patch::Repost(on) => client.repost(tweet, on).await,
                    Patch::Bookmark(on) => client.bookmark(tweet, on).await,
                }
            },
            move |twitter: &mut Twitter, result: twitter_core::Result<()>| {
                if let Err(error) = result {
                    twitter.here_mut().feeds.patch(tweet, undo);
                    twitter.failed(&error);
                }
            },
        );
    }

    fn delete(&mut self, tweet: TweetId) {
        let Some(client) = self.client() else {
            return;
        };
        spawn(
            async move { client.delete(tweet).await },
            move |twitter: &mut Twitter, result: twitter_core::Result<()>| match result {
                Ok(()) => {
                    twitter.here_mut().feeds.remove_tweet(tweet);
                    if twitter.here_mut().nav.top() == &Route::Tweet(tweet) {
                        twitter.back();
                    }
                    twitter.show_toast(tr!("twitter.toast.deleted").to_string());
                }
                Err(error) => twitter.failed(&error),
            },
        );
    }

    pub(crate) fn pin(&mut self, tweet: TweetId, pinned: bool) {
        let Some(client) = self.client() else {
            return;
        };
        spawn(
            async move { client.pin(tweet, pinned).await },
            move |twitter: &mut Twitter, result: twitter_core::Result<()>| match result {
                Ok(()) => {
                    if let Some(me) = twitter.me().cloned() {
                        twitter.here_mut().feeds.refresh_profile(&me.handle);
                    }
                    twitter.show_toast(if pinned {
                        tr!("twitter.toast.pinned").to_string()
                    } else {
                        tr!("twitter.toast.unpinned").to_string()
                    });
                }
                Err(error) => twitter.failed(&error),
            },
        );
    }

    pub(crate) fn relate(&mut self, user: &Arc<User>, relation: Relation) {
        let Some(client) = self.client() else {
            return;
        };
        let patch = match relation {
            Relation::Follow => UserPatch::Follow(true),
            Relation::Unfollow => UserPatch::Follow(false),
            Relation::Block => UserPatch::Block(true),
            Relation::Unblock => UserPatch::Block(false),
            Relation::Mute => UserPatch::Mute(true),
            Relation::Unmute => UserPatch::Mute(false),
        };
        let undo = match patch {
            UserPatch::Follow(on) => UserPatch::Follow(!on),
            UserPatch::Block(on) => UserPatch::Block(!on),
            UserPatch::Mute(on) => UserPatch::Mute(!on),
        };
        let id = user.id;
        let handle = user.handle.clone();
        self.here_mut().feeds.patch_user(id, patch);
        spawn(
            async move { client.relate(id, relation).await },
            move |twitter: &mut Twitter, result: twitter_core::Result<()>| match result {
                Ok(()) => {
                    let message = match relation {
                        Relation::Block => {
                            Some(tr!("twitter.toast.blocked", handle = handle.as_str()))
                        }
                        Relation::Unblock => {
                            Some(tr!("twitter.toast.unblocked", handle = handle.as_str()))
                        }
                        Relation::Mute => {
                            Some(tr!("twitter.toast.muted", handle = handle.as_str()))
                        }
                        Relation::Unmute => {
                            Some(tr!("twitter.toast.unmuted", handle = handle.as_str()))
                        }
                        Relation::Follow | Relation::Unfollow => None,
                    };
                    if let Some(message) = message {
                        twitter.show_toast(message.to_string());
                    }
                }
                Err(error) => {
                    twitter.here_mut().feeds.patch_user(id, undo);
                    twitter.failed(&error);
                }
            },
        );
    }

    pub(crate) fn follow(&mut self, user: &Arc<User>) {
        if user.relationship.following || user.relationship.follow_requested {
            self.ask(Confirm::Unfollow(Arc::clone(user)));
        } else {
            self.relate(user, Relation::Follow);
        }
    }

    pub(crate) fn vote(&mut self, tweet: TweetId, poll: Poll, choice: usize) {
        let Some(client) = self.client() else {
            return;
        };
        spawn(
            async move {
                client.vote(poll, tweet, choice).await?;
                client.tweet(tweet).await
            },
            |twitter: &mut Twitter, result: twitter_core::Result<Post>| match result {
                Ok(post) => twitter.here_mut().feeds.replace(&post.tweet),
                Err(error) => twitter.failed(&error),
            },
        );
    }

    pub(crate) fn subscribe_list(&mut self, list: ListId, subscribed: bool) {
        let Some(client) = self.client() else {
            return;
        };
        spawn(
            async move {
                client.subscribe_list(list, subscribed).await?;
                client.list(list).await
            },
            |twitter: &mut Twitter, result: twitter_core::Result<twitter_core::List>| match result {
                Ok(list) => {
                    twitter.here_mut().feeds.list_landed(list);
                    twitter
                        .here_mut()
                        .feeds
                        .invalidate(&crate::feeds::FeedKey::OwnLists);
                }
                Err(error) => twitter.failed(&error),
            },
        );
    }

    pub(crate) fn copy_link(&mut self, tweet: &Arc<Tweet>) {
        rikka_ui::clipboard::set_text(&tweet.url());
        self.show_toast(tr!("twitter.toast.copied").to_string());
    }

    pub(crate) fn follow_url(&mut self, url: String) {
        match crate::navigation::Link::parse(&url) {
            Some(link) => self.follow_link(link),
            None => self.opener.follow(url),
        }
    }
}
