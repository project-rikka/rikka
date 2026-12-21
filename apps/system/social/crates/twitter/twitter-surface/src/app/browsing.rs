use std::time::Duration;

use rikka_app::prelude::*;
use social_kit::AlertKind;
use twitter_client::{Feed, SearchTab, Typeahead};
use twitter_core::{Cursor, List, ListId, NotificationTab, Page, TweetId};

use super::Twitter;
use crate::feeds::{FeedKey, Loaded, Loading, Profile, fetch};
use crate::navigation::{Destination, Route};

const TYPEAHEAD: &str = "twitter-typeahead";
const TYPEAHEAD_DELAY: Duration = Duration::from_millis(180);

impl Twitter {
    pub(crate) fn go(&mut self, destination: Destination) {
        self.close_overlays();
        let route = match destination {
            Destination::Home => Route::Home(match self.here_mut().nav.top() {
                Route::Home(feed) => *feed,
                _ => Feed::ForYou,
            }),
            Destination::Explore => Route::Explore,
            Destination::Notifications => Route::Notifications(NotificationTab::All),
            Destination::Messages => Route::Messages,
            Destination::Bookmarks => Route::Bookmarks,
            Destination::Lists => Route::Lists,
            Destination::Profile => match self.me() {
                Some(me) => Route::Profile {
                    handle: me.handle.clone(),
                    tab: twitter_client::ProfileTab::Posts,
                },
                None => return,
            },
        };
        let again = self.here_mut().nav.depth() == 1 && self.here_mut().nav.top() == &route;
        self.here_mut().nav.root(route);
        if again {
            self.refresh_top();
        } else {
            self.open_top();
        }
    }

    pub(crate) fn open(&mut self, route: Route) {
        self.close_overlays();
        self.here_mut().nav.push(route);
        self.open_top();
    }

    pub(crate) fn retab(&mut self, route: Route) {
        self.here_mut().nav.retab(route);
        self.open_top();
    }

    pub(crate) fn back(&mut self) {
        self.close_overlays();
        if self.here_mut().nav.back() {
            self.open_top();
        }
    }

    pub(crate) fn open_top(&mut self) {
        let route = self.here_mut().nav.top().clone();
        match &route {
            Route::Profile { handle, .. } | Route::People { handle, .. } => {
                self.load_profile(handle.clone());
            }
            Route::List(list) | Route::ListMembers(list) => self.load_list(*list),
            Route::Notifications(_) => self.clear_notification_badge(),
            Route::Messages => self.open_chats(),
            _ => {}
        }
        if let Some(key) = self.feed_of(&route) {
            self.load(key, Loading::First);
        }
    }

    pub(crate) fn feed_of(&self, route: &Route) -> Option<FeedKey> {
        let profile = match route {
            Route::Profile { handle, .. } => match self.here().feeds.profile(handle) {
                Some(Profile::Ready(user)) => Some(user.id),
                _ => None,
            },
            _ => None,
        };
        route.feed(profile)
    }

    pub(crate) fn load(&mut self, key: FeedKey, loading: Loading) {
        let Some(client) = self.client() else {
            return;
        };
        if !self.here_mut().feeds.begin(&key, loading) {
            return;
        }
        let cursor = self.here_mut().feeds.cursor(&key, loading);
        let request_key = key.clone();
        spawn_keyed(
            ("twitter-feed", key.clone(), loading as u8),
            fetch(client, request_key, cursor),
            move |twitter: &mut Twitter, result: twitter_core::Result<Loaded>| {
                if let Err(error) = &result
                    && error.is_signed_out()
                {
                    twitter.signed_out_here();
                    return;
                }
                if matches!(loading, Loading::First | Loading::Newer)
                    && let (FeedKey::Notifications(tab), Ok(Loaded::Page(page))) = (&key, &result)
                {
                    twitter.mark_seen(*tab, page);
                }
                twitter.here_mut().feeds.landed(&key, loading, result);
            },
        );
    }

    pub(crate) fn refresh_top(&mut self) {
        let route = self.here_mut().nav.top().clone();
        if let Some(key) = self.feed_of(&route) {
            self.refresh(key);
        }
    }

    pub(crate) fn refresh(&mut self, key: FeedKey) {
        if let Some(timeline) = self.here_mut().feeds.timeline(&key) {
            timeline.place.top();
        }
        let loading = match key {
            FeedKey::Home(_) | FeedKey::Notifications(_) => Loading::Newer,
            _ => {
                self.here_mut().feeds.invalidate(&key);
                Loading::First
            }
        };
        self.load(key, loading);
    }

    pub(crate) fn retry_feed(&mut self, key: FeedKey) {
        self.here_mut().feeds.invalidate(&key);
        self.load(key, Loading::First);
    }

    fn mark_seen(&mut self, tab: NotificationTab, page: &Page) {
        if let Some(key) = self.current_key().map(str::to_owned) {
            self.notices_read(&key, |kind| match tab {
                NotificationTab::All => true,
                NotificationTab::Mentions => matches!(kind, AlertKind::Mention | AlertKind::Reply),
                NotificationTab::Verified => false,
            });
        }
        if let (Some(client), Some(cursor)) = (self.client(), page.top.clone()) {
            super::surface::report_seen(client, tab, cursor);
        }
    }

    pub(crate) fn expand_thread(&mut self, key: FeedKey, cursor: Cursor) {
        let (Some(client), FeedKey::Conversation(focal)) = (self.client(), key.clone()) else {
            return;
        };
        spawn_keyed(
            ("twitter-expand", cursor.0.clone()),
            async move {
                client
                    .conversation(focal, Some(cursor), twitter_client::Ranking::Relevance)
                    .await
            },
            move |twitter: &mut Twitter,
                  result: twitter_core::Result<twitter_client::Conversation>| {
                match result {
                    Ok(conversation) => twitter.here_mut().feeds.expand(&key, conversation.page),
                    Err(error) => twitter.failed(&error),
                }
            },
        );
    }

    pub(crate) fn load_profile(&mut self, handle: String) {
        let Some(client) = self.client() else {
            return;
        };
        if !self.here_mut().feeds.begin_profile(&handle) {
            return;
        }
        let asked = handle.clone();
        spawn_keyed(
            ("twitter-profile", handle.to_lowercase()),
            async move { client.profile(asked).await },
            move |twitter: &mut Twitter,
                  result: twitter_core::Result<std::sync::Arc<twitter_core::User>>| {
                if let Err(error) = &result
                    && error.is_signed_out()
                {
                    twitter.signed_out_here();
                    return;
                }
                twitter.here_mut().feeds.profile_landed(&handle, result);
                twitter.open_top();
            },
        );
    }

    pub(crate) fn retry_profile(&mut self, handle: String) {
        self.here_mut().feeds.refresh_profile(&handle);
        self.load_profile(handle);
    }

    pub(crate) fn load_list(&mut self, list: ListId) {
        let Some(client) = self.client() else {
            return;
        };
        if self.here_mut().feeds.list(list).is_some() {
            return;
        }
        spawn_keyed(
            ("twitter-list", list.get()),
            async move { client.list(list).await },
            |twitter: &mut Twitter, result: twitter_core::Result<List>| match result {
                Ok(list) => twitter.here_mut().feeds.list_landed(list),
                Err(error) => twitter.failed(&error),
            },
        );
    }

    pub(crate) fn open_tweet(&mut self, tweet: TweetId) {
        self.open(Route::Tweet(tweet));
    }

    pub(crate) fn open_profile(&mut self, handle: String) {
        self.open(Route::Profile {
            handle,
            tab: twitter_client::ProfileTab::Posts,
        });
    }

    pub(crate) fn open_user_lists(&mut self, handle: String) {
        self.open(Route::UserLists(handle));
    }

    pub(crate) fn submit_search(&mut self) {
        let query = self.here_mut().search.draft.text().trim().to_owned();
        if query.is_empty() {
            return;
        }
        self.here_mut().search.suggestions.set(None);
        self.open_search(query);
    }

    pub(crate) fn open_search(&mut self, query: String) {
        self.here_mut().search.draft.set_text(&query);
        if self.here_mut().nav.depth() == 1
            && matches!(
                self.here_mut().nav.top(),
                Route::Explore | Route::Search { .. }
            )
        {
            self.here_mut().nav.root(Route::Explore);
        }
        self.open(Route::Search {
            query,
            tab: SearchTab::Top,
        });
    }

    pub(crate) fn typed_search(&mut self) {
        let query = self.here_mut().search.draft.text().trim().to_owned();
        if query.is_empty() {
            cancel(TYPEAHEAD);
            self.here_mut().search.suggestions.set(None);
            return;
        }
        let Some(client) = self.client() else {
            return;
        };
        after_keyed(TYPEAHEAD, TYPEAHEAD_DELAY, move |_: &mut Twitter| {
            let client = client.clone();
            let query = query.clone();
            spawn_keyed(
                TYPEAHEAD,
                async move { client.typeahead(query).await },
                |twitter: &mut Twitter, result: twitter_core::Result<Typeahead>| match result {
                    Ok(found) if !twitter.here_mut().search.draft.text().trim().is_empty() => {
                        twitter.here_mut().search.suggestions.set(Some(found));
                    }
                    Ok(_) => {}
                    Err(error) => tracing::debug!("typeahead failed: {error}"),
                },
            );
        });
    }

    pub(crate) fn close_suggestions(&mut self) {
        if self.here_mut().search.suggestions.is_some() {
            self.here_mut().search.suggestions.set(None);
        }
    }
}
