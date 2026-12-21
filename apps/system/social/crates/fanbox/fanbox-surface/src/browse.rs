use std::sync::Arc;

use fanbox_api::{Address, Comment, Found, Notice, Page, Post, PostId, Reading};
use fanbox_client::Feed;
use rikka_app::prelude::*;

use crate::feeds::Feeds;
use crate::hub::Fanbox;
use crate::nav::{CreatorTab, Destination, Route};

impl Fanbox {
    pub(crate) fn go(&mut self, destination: Destination) {
        let route = destination.route();
        let again = self.here().nav.depth() == 1 && self.here().nav.top() == &route;
        self.here_mut().nav.root(route);
        match again {
            true => self.refresh_top(),
            false => self.open_top(),
        }
    }

    pub(crate) fn open(&mut self, route: Route) {
        self.close_viewer();
        self.here_mut().nav.push(route);
        self.open_top();
    }

    pub(crate) fn retab(&mut self, route: Route) {
        self.here_mut().nav.retab(route);
        self.open_top();
    }

    pub(crate) fn back(&mut self) {
        self.close_viewer();
        if self.here_mut().nav.back() {
            self.open_top();
        }
    }

    pub(crate) fn follow_url(&mut self, url: String) {
        match Address::parse(&url) {
            Some(address) => self.open(Route::from_address(address)),
            None => self.opener.follow(url),
        }
    }

    pub(crate) fn open_top(&mut self) {
        let route = self.here().nav.top().clone();
        if let Some(feed) = route.feed() {
            self.load_posts(feed, false);
        }
        match route {
            Route::Creators => {
                self.load_followed();
                self.load_supported();
            }
            Route::Discover(None) => self.load_recommended(),
            Route::Discover(Some(query)) => {
                if self.here().search.text().trim() != query {
                    self.here_mut().search.set_text(&query);
                }
                self.load_found(query);
            }
            Route::Notifications => {
                self.load_notices();
                self.clear_unread();
            }
            Route::Creator { id, tab } => {
                self.load_creator(id.clone());
                if tab == CreatorTab::Plans {
                    self.load_plans(id);
                }
            }
            Route::Post { id, .. } => {
                self.load_article(id.clone());
                self.load_thread(id, false);
            }
            Route::Home | Route::Supporting => {}
        }
    }

    pub(crate) fn refresh_top(&mut self) {
        let route = self.here().nav.top().clone();
        self.here().page_place.top();
        let feeds = &mut self.here_mut().feeds;
        if let Some(feed) = route.feed() {
            feeds.invalidate(&feed);
        }
        match &route {
            Route::Creators => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.followed, &());
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.supported, &());
            }
            Route::Discover(None) => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.recommended, &())
            }
            Route::Discover(Some(query)) => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.found, query)
            }
            Route::Notifications => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.notices, &())
            }
            Route::Creator { id, .. } => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.creators, id);
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.plans, id);
            }
            Route::Post { id, .. } => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.articles, id);
                feeds.forget_thread(id);
            }
            Route::Home | Route::Supporting => {}
        }
        self.open_top();
    }

    pub(crate) fn load_posts(&mut self, feed: Feed, more: bool) {
        let Some(client) = self.client() else {
            return;
        };
        let Some(cursor) = self.here_mut().feeds.begin_posts(&feed, more) else {
            return;
        };
        let asked = feed.clone();
        spawn_keyed(
            ("fanbox-posts", feed.clone(), more),
            async move { client.posts(asked, cursor).await },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<Page<Post>>| {
                if let Err(error) = &result
                    && error.is_signed_out()
                {
                    fanbox.failed(error);
                }
                fanbox.here_mut().feeds.posts_landed(&feed, more, result);
            },
        );
    }

    pub(crate) fn retry_posts(&mut self, feed: Feed) {
        self.here_mut().feeds.invalidate(&feed);
        self.load_posts(feed, false);
    }

    pub(crate) fn load_article(&mut self, id: PostId) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.articles, &id)
        {
            return;
        }
        let asked = id.clone();
        spawn_keyed(
            ("fanbox-article", id.0.clone()),
            async move { client.article(asked).await.map(Arc::new) },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<Arc<fanbox_api::Article>>| {
                fanbox.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.articles,
                    &id,
                    result,
                );
            },
        );
    }

    pub(crate) fn load_thread(&mut self, id: PostId, more: bool) {
        let Some(client) = self.client() else {
            return;
        };
        let Some(cursor) = self.here_mut().feeds.begin_thread(&id, more) else {
            return;
        };
        let asked = id.clone();
        spawn_keyed(
            ("fanbox-comments", id.0.clone(), more),
            async move { client.comments(asked, cursor).await },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<Page<Comment>>| {
                fanbox.here_mut().feeds.thread_landed(&id, more, result);
            },
        );
    }

    pub(crate) fn load_creator(&mut self, id: String) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.creators, &id)
        {
            return;
        }
        let asked = id.clone();
        spawn_keyed(
            ("fanbox-creator", id.clone()),
            async move { client.creator(asked).await.map(Arc::new) },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<Arc<fanbox_api::Creator>>| {
                fanbox.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.creators,
                    &id,
                    result,
                );
            },
        );
    }

    pub(crate) fn load_plans(&mut self, id: String) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.plans, &id)
        {
            return;
        }
        let asked = id.clone();
        spawn_keyed(
            ("fanbox-plans", id.clone()),
            async move { client.plans(asked).await.map(Arc::from) },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<Arc<[fanbox_api::Plan]>>| {
                fanbox.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.plans,
                    &id,
                    result,
                );
            },
        );
    }

    fn load_followed(&mut self) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.followed, &())
        {
            return;
        }
        spawn_keyed(
            "fanbox-followed",
            async move { client.followed_creators().await.map(Arc::from) },
            |fanbox: &mut Fanbox, result: fanbox_api::Result<Arc<[fanbox_api::Creator]>>| {
                fanbox.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.followed,
                    &(),
                    result,
                );
            },
        );
    }

    fn load_supported(&mut self) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.supported, &())
        {
            return;
        }
        spawn_keyed(
            "fanbox-supported",
            async move { client.supported_plans().await.map(Arc::from) },
            |fanbox: &mut Fanbox, result: fanbox_api::Result<Arc<[fanbox_api::Plan]>>| {
                fanbox.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.supported,
                    &(),
                    result,
                );
            },
        );
    }

    fn load_recommended(&mut self) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.recommended, &())
        {
            return;
        }
        spawn_keyed(
            "fanbox-recommended",
            async move { client.recommended_creators().await.map(Arc::from) },
            |fanbox: &mut Fanbox, result: fanbox_api::Result<Arc<[fanbox_api::Creator]>>| {
                fanbox.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.recommended,
                    &(),
                    result,
                );
            },
        );
    }

    fn load_found(&mut self, query: String) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.found, &query)
        {
            return;
        }
        let asked = query.clone();
        spawn_keyed(
            ("fanbox-found", query.clone()),
            async move { client.search_creators(asked, 0).await.map(Arc::new) },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<Arc<Found>>| {
                fanbox.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.found,
                    &query,
                    result,
                );
            },
        );
    }

    fn load_notices(&mut self) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.notices, &())
        {
            return;
        }
        spawn_keyed(
            "fanbox-notices-page",
            async move { client.notices(1, Reading::MarkRead).await },
            |fanbox: &mut Fanbox, result: fanbox_api::Result<Page<Notice>>| {
                fanbox.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.notices,
                    &(),
                    result,
                );
            },
        );
    }

    pub(crate) fn submit_search(&mut self) {
        let query = self.here().search.text().trim().to_owned();
        let route = Route::Discover((!query.is_empty()).then_some(query));
        self.retab(route);
    }

    pub(crate) fn more_comments(&mut self, id: PostId) {
        self.load_thread(id, true);
    }

    pub(crate) fn grow(&mut self, feed: Feed) {
        self.load_posts(feed, true);
    }

    pub(crate) fn close_viewer(&mut self) {
        if self.here().viewing.is_some() {
            self.here_mut().viewing.set(None);
        }
    }
}
