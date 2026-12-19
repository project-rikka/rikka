use std::sync::Arc;
use std::time::Duration;

use pixiv_api::{
    Address, Comment, CommentId, Cursor, IllustId, Listing, Notification, NovelId, Page, Search,
    Source, Subject, Tag, UgoiraQuality, UserId, Visibility, Work,
};
use rikka_app::prelude::*;

use crate::feeds::{Feeds, Loading};
use crate::hub::Pixiv;
use crate::nav::{Destination, Route};

const PREFETCH: usize = 4;
const AUTOCOMPLETE: &str = "pixiv-autocomplete";
const AUTOCOMPLETE_DELAY: Duration = Duration::from_millis(180);

impl Pixiv {
    pub(crate) fn go(&mut self, destination: Destination) {
        let work = self.here().nav.top().work().unwrap_or_default();
        let Some(route) = destination.route(work, self.me_id()) else {
            return;
        };
        let again = self.here().nav.depth() == 1 && self.here().nav.top() == &route;
        self.here_mut().nav.root(route);
        if again {
            self.refresh_top();
        } else {
            self.open_top();
        }
    }

    pub(crate) fn open(&mut self, route: Route) {
        self.here_mut().viewer.close();
        self.here_mut().viewer.stop();
        self.here_mut().nav.push(route);
        self.open_top();
    }

    pub(crate) fn retab(&mut self, route: Route) {
        self.here_mut().nav.retab(route);
        self.open_top();
    }

    pub(crate) fn back(&mut self) {
        self.here_mut().viewer.close();
        self.here_mut().viewer.stop();
        if self.here_mut().nav.back() {
            self.open_top();
        }
    }

    pub(crate) fn open_address(&mut self, address: Address) {
        let route = Route::from_address(address, self.me_id());
        self.open(route);
    }

    pub(crate) fn follow_url(&mut self, url: String) {
        match Address::parse(&url) {
            Some(address) => self.open_address(address),
            None => self.opener.follow(url),
        }
    }

    pub(crate) fn open_top(&mut self) {
        let Some(me) = self.me_id() else {
            return;
        };
        let route = self.here().nav.top().clone();
        match &route {
            Route::User { user, .. } => self.load_profile(*user),
            Route::Bookmarks {
                work, visibility, ..
            } => self.load_bookmark_tags(*work, *visibility),
            Route::Discover(work) => self.load_trends(*work),
            Route::Notifications => {
                self.load_notices();
                self.clear_unread();
            }
            Route::Illust(illust) => {
                self.load_illust(*illust);
                self.play_animation(*illust);
                self.load_thread(Subject::Illust(*illust), false);
            }
            Route::Novel(novel) => {
                self.load_novel(*novel);
                self.load_text(*novel);
                self.load_thread(Subject::Novel(*novel), false);
            }
            _ => {}
        }
        if let Some(source) = route.source(me) {
            self.load(source, Loading::First);
        }
    }

    pub(crate) fn load(&mut self, source: Source, loading: Loading) {
        let Some(client) = self.client() else {
            return;
        };
        if !self.here_mut().feeds.begin(&source, loading) {
            return;
        }
        let cursor = self.here().feeds.cursor(&source, loading);
        let asked = source.clone();
        spawn_keyed(
            ("pixiv-feed", source.clone(), loading == Loading::More),
            async move { client.feed(asked, cursor).await },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Listing>| {
                if let Err(error) = &result
                    && error.is_signed_out()
                {
                    pixiv.failed(error);
                    return;
                }
                pixiv.here_mut().feeds.landed(&source, loading, result);
            },
        );
    }

    pub(crate) fn grow(&mut self, source: &Source) {
        self.load(source.clone(), Loading::More);
    }

    pub(crate) fn approach(&mut self, source: &Source, shown_end: usize, count: usize) {
        skip_view();
        if count > 0 && shown_end + PREFETCH >= count {
            self.grow(source);
        }
    }

    pub(crate) fn refresh_top(&mut self) {
        let Some(me) = self.me_id() else {
            return;
        };
        let route = self.here().nav.top().clone();
        self.here().page_place.top();
        let feeds = &mut self.here_mut().feeds;
        if let Some(source) = route.source(me) {
            feeds.invalidate(&source);
        }
        match &route {
            Route::Illust(illust) => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.illusts, illust)
            }
            Route::Novel(novel) => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.novels, novel)
            }
            Route::User { user, .. } => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.profiles, user)
            }
            Route::Discover(work) => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.trends, work)
            }
            Route::Notifications => {
                feeds.forget_detail(|feeds: &mut Feeds| &mut feeds.notices, &())
            }
            _ => {}
        }
        self.open_top();
    }

    pub(crate) fn retry_feed(&mut self, source: Source) {
        self.here_mut().feeds.invalidate(&source);
        self.load(source, Loading::First);
    }

    pub(crate) fn retry_more(&mut self, source: Source) {
        self.here_mut().feeds.retry(&source);
        self.grow(&source);
    }

    pub(crate) fn load_illust(&mut self, id: IllustId) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.illusts, &id)
        {
            return;
        }
        spawn_keyed(
            ("pixiv-illust", id.get()),
            async move { client.illust(id).await.map(Arc::new) },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Arc<pixiv_api::Illust>>| {
                let animated = result
                    .as_ref()
                    .is_ok_and(|illust| illust.kind == pixiv_api::IllustKind::Ugoira);
                let author = result.as_ref().ok().map(|illust| illust.user.id);
                pixiv.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.illusts,
                    &id,
                    result,
                );
                if animated {
                    pixiv.load_animation(id);
                }
                if let Some(user) = author {
                    pixiv.load(
                        Source::UserWorks {
                            user,
                            work: Work::Illust,
                        },
                        Loading::First,
                    );
                }
            },
        );
    }

    pub(crate) fn load_novel(&mut self, id: NovelId) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.novels, &id)
        {
            return;
        }
        spawn_keyed(
            ("pixiv-novel", id.get()),
            async move { client.novel(id).await.map(Arc::new) },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Arc<pixiv_api::Novel>>| {
                pixiv.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.novels,
                    &id,
                    result,
                );
            },
        );
    }

    pub(crate) fn load_text(&mut self, id: NovelId) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.texts, &id)
        {
            return;
        }
        spawn_keyed(
            ("pixiv-novel-text", id.get()),
            async move { client.novel_text(id).await.map(Arc::new) },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Arc<pixiv_api::NovelText>>| {
                if let Ok(text) = &result
                    && let Some(marker) = text.marker
                {
                    let page = (marker as usize).saturating_sub(1);
                    pixiv.here_mut().reading.entry(id).or_insert(page);
                }
                pixiv.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.texts,
                    &id,
                    result,
                );
            },
        );
    }

    pub(crate) fn load_profile(&mut self, user: UserId) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.profiles, &user)
        {
            return;
        }
        spawn_keyed(
            ("pixiv-profile", user.get()),
            async move { client.profile(user).await.map(Arc::new) },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Arc<pixiv_api::Profile>>| {
                pixiv.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.profiles,
                    &user,
                    result,
                );
            },
        );
    }

    pub(crate) fn load_animation(&mut self, id: IllustId) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.animations, &id)
        {
            return;
        }
        spawn_keyed(
            ("pixiv-ugoira", id.get()),
            async move {
                let ugoira = client.ugoira(id).await?;
                client
                    .animation(ugoira, UgoiraQuality::Medium)
                    .await
                    .map(Arc::new)
            },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Arc<pixiv_client::Animation>>| {
                pixiv.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.animations,
                    &id,
                    result,
                );
                pixiv.play_animation(id);
            },
        );
    }

    fn play_animation(&mut self, id: IllustId) {
        if self.here().nav.top() != &Route::Illust(id) {
            return;
        }
        let animation = self.here().feeds.animations.ready(&id).cloned();
        if let Some(animation) = animation {
            self.here_mut().viewer.play(id, animation);
        }
    }

    pub(crate) fn load_trends(&mut self, work: Work) {
        let Some(client) = self.client() else {
            return;
        };
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.trends, &work)
        {
            return;
        }
        spawn_keyed(
            ("pixiv-trends", work as u8),
            async move { client.trending(work).await.map(Arc::from) },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Arc<[pixiv_api::TrendTag]>>| {
                pixiv.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.trends,
                    &work,
                    result,
                );
            },
        );
    }

    pub(crate) fn load_bookmark_tags(&mut self, work: Work, visibility: Visibility) {
        let Some(client) = self.client() else {
            return;
        };
        let key = (work, visibility);
        if !self
            .here_mut()
            .feeds
            .begin_detail(|feeds: &mut Feeds| &mut feeds.bookmark_tags, &key)
        {
            return;
        }
        spawn_keyed(
            ("pixiv-bookmark-tags", work as u8, visibility as u8),
            async move { client.bookmark_tags(work, visibility).await.map(Arc::from) },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Arc<[pixiv_api::BookmarkTag]>>| {
                pixiv.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.bookmark_tags,
                    &key,
                    result,
                );
            },
        );
    }

    pub(crate) fn load_notices(&mut self) {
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
        let key = self.current_key().map(str::to_owned);
        spawn_keyed(
            "pixiv-notices-page",
            async move { client.notifications(None).await },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Page<Notification>>| {
                if let (Ok(page), Some(key)) = (&result, &key) {
                    pixiv.notices_landed(key, page);
                    pixiv.clear_unread();
                }
                pixiv.here_mut().feeds.land_detail(
                    |feeds: &mut Feeds| &mut feeds.notices,
                    &(),
                    result,
                );
            },
        );
    }

    pub(crate) fn more_notices(&mut self, cursor: Cursor) {
        let Some(client) = self.client() else {
            return;
        };
        spawn_keyed(
            "pixiv-notices-more",
            async move { client.notifications(Some(cursor)).await },
            |pixiv: &mut Pixiv, result: pixiv_api::Result<Page<Notification>>| match result {
                Ok(page) => pixiv.here_mut().feeds.more_notices(page),
                Err(error) => pixiv.failed(&error),
            },
        );
    }

    pub(crate) fn expand_notice(&mut self, id: pixiv_api::NotificationId) {
        let Some(client) = self.client() else {
            return;
        };
        spawn_keyed(
            ("pixiv-notice-group", id.get()),
            async move { client.notification_group(id).await },
            |pixiv: &mut Pixiv, result: pixiv_api::Result<Page<Notification>>| match result {
                Ok(page) => pixiv.here_mut().feeds.more_notices(page),
                Err(error) => pixiv.failed(&error),
            },
        );
    }

    pub(crate) fn load_thread(&mut self, subject: Subject, more: bool) {
        let Some(client) = self.client() else {
            return;
        };
        let Some(cursor) = self.here_mut().feeds.begin_thread(subject, more) else {
            return;
        };
        spawn_keyed(
            ("pixiv-comments", subject, more),
            async move { client.comments(subject, cursor).await },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Page<Comment>>| {
                pixiv.here_mut().feeds.thread_landed(subject, more, result);
            },
        );
    }

    pub(crate) fn toggle_replies(&mut self, subject: Subject, comment: CommentId) {
        let Some(client) = self.client() else {
            return;
        };
        if !self.here_mut().feeds.begin_replies(subject, comment) {
            return;
        }
        spawn_keyed(
            ("pixiv-replies", subject, comment.get()),
            async move { client.replies(subject, comment, None).await },
            move |pixiv: &mut Pixiv, result: pixiv_api::Result<Page<Comment>>| {
                pixiv
                    .here_mut()
                    .feeds
                    .replies_landed(subject, comment, result);
            },
        );
    }

    pub(crate) fn open_search(&mut self, word: String) {
        let work = match self.here().nav.top().work() {
            Some(Work::Novel) => Work::Novel,
            _ => Work::Illust,
        };
        self.here_mut().search.draft.set_text(&word);
        self.close_suggestions();
        let route = Route::Search(Search::new(word, work));
        if self.here().nav.depth() == 1
            && matches!(
                self.here().nav.top(),
                Route::Discover(_) | Route::Search(_) | Route::People(_)
            )
        {
            self.here_mut().nav.root(Route::Discover(work));
        }
        self.open(route);
    }

    pub(crate) fn submit_search(&mut self) {
        let word = self.here().search.draft.text().trim().to_owned();
        if !word.is_empty() {
            self.open_search(word);
        }
    }

    pub(crate) fn typed_search(&mut self) {
        let word = self.here().search.draft.text().trim().to_owned();
        if word.is_empty() {
            cancel(AUTOCOMPLETE);
            self.close_suggestions();
            return;
        }
        let Some(client) = self.client() else {
            return;
        };
        after_keyed(AUTOCOMPLETE, AUTOCOMPLETE_DELAY, move |_: &mut Pixiv| {
            let client = client.clone();
            let word = word.clone();
            spawn_keyed(
                AUTOCOMPLETE,
                async move { client.autocomplete(word).await },
                |pixiv: &mut Pixiv, result: pixiv_api::Result<Vec<Tag>>| match result {
                    Ok(tags) if !pixiv.here().search.draft.text().trim().is_empty() => {
                        pixiv.here_mut().search.suggestions.set(Some(tags));
                    }
                    Ok(_) => {}
                    Err(error) => tracing::debug!("pixiv autocomplete failed: {error}"),
                },
            );
        });
    }

    pub(crate) fn close_suggestions(&mut self) {
        if self.here().search.suggestions.is_some() {
            self.here_mut().search.suggestions.set(None);
        }
    }
}
