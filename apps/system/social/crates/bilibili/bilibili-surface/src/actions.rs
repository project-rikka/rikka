use std::sync::Arc;
use std::time::Duration;

use bilibili_api::{
    Address, Aid, Bvid, ChatPage, Comment, CommentPage, CommentSort, Dynamic, Folder, FolderId,
    Listing, LiveRoom, Mid, NoticeKind, NoticePage, Relation, ReplyPage, RoomId, Rpid, SearchKind,
    SearchOrder, Source, Space, Thread, VideoDetail,
};
use rikka_app::prelude::*;

use crate::feeds::Loading;
use crate::hub::{Bili, Coining, Filing, Replying};
use crate::nav::{Destination, Route};

const FEED: &str = "bilibili-feed";
const DETAIL: &str = "bilibili-detail";
const SUGGEST: &str = "bilibili-suggest";
const SUGGEST_ANSWER: &str = "bilibili-suggest-answer";
const SUGGEST_PAUSE: Duration = Duration::from_millis(250);
const NEAR_END: usize = 4;
const MOST_COINS: u32 = 2;

impl Bili {
    pub(crate) fn go_to(&mut self, destination: Destination) {
        if destination.needs_account() && !self.is_signed_in() {
            self.ask_sign_in();
            return;
        }
        let route = destination.route();
        if self.here().nav.depth() == 1 && self.here().nav.top().destination() == Some(destination)
        {
            self.refresh_top();
            return;
        }
        self.here_mut().nav.root(route);
        self.open_top();
    }

    pub(crate) fn go(&mut self, route: Route) {
        if route.needs_account() && !self.is_signed_in() {
            self.ask_sign_in();
            return;
        }
        self.here_mut().nav.push(route);
        self.open_top();
    }

    pub(crate) fn retab(&mut self, route: Route) {
        self.here_mut().nav.retab(route);
        self.open_top();
    }

    pub(crate) fn back(&mut self) {
        if self.here_mut().nav.back() {
            self.open_top();
        } else {
            skip_view();
        }
    }

    pub(crate) fn refresh_top(&mut self) {
        let route = self.here().nav.top().clone();
        if let Some(source) = route.source() {
            self.here_mut().feeds.forget(&source);
        }
        match &route {
            Route::Video { bvid, .. } => {
                self.here_mut().feeds.videos.forget(bvid);
                self.here_mut().feeds.relations.remove(bvid);
                self.here_mut()
                    .feeds
                    .reset_discussion(Thread::video(bvid.to_aid()));
            }
            Route::User { mid, .. } => self.here_mut().feeds.spaces.forget(mid),
            Route::Dynamic(id) => self.here_mut().feeds.dynamics.forget(id),
            Route::Room(room) => self.here_mut().feeds.rooms.forget(room),
            Route::Notices(kind) => self.here_mut().feeds.forget_notices(*kind),
            Route::Messages | Route::Chat(_) => self.refresh_inbox(),
            Route::Favorites(_) => self.here_mut().feeds.folders = None,
            _ => {}
        }
        self.here_mut().feeds.changed();
        self.open_top();
    }

    pub(crate) fn open_top(&mut self) {
        self.here_mut().description_open.set(false);
        self.here_mut().suggestions.set(None);
        let route = self.here().nav.top().clone();
        if let Some(source) = route.source() {
            self.load_feed(source, Loading::First);
        }
        match route {
            Route::Video { bvid, part } => self.open_video(bvid, part),
            Route::User { mid, .. } => self.load_space(mid),
            Route::Dynamic(id) => {
                self.load_dynamic(id.clone());
            }
            Route::Room(room) => self.open_room(room),
            Route::Notices(kind) => self.load_notices(kind, false),
            Route::Chat(talker) => self.open_chat(talker),
            Route::Favorites(folder) => self.load_folders(None, folder.is_none()),
            Route::Messages => {
                if let Some(key) = self.current_key().map(str::to_owned) {
                    self.poll(key);
                }
            }
            _ => {}
        }
        self.settle_fullscreen();
        self.announce();
    }

    pub(crate) fn load_feed(&mut self, source: Source, loading: Loading) {
        let Some(cursor) = self.here_mut().feeds.begin(&source, loading) else {
            skip_view();
            return;
        };
        let client = self.client();
        let landing = source.clone();
        spawn_keyed(
            (FEED, source.clone(), loading == Loading::More),
            async move { client.feed(source, cursor).await },
            move |bili: &mut Bili, listing: bilibili_api::Result<Listing>| {
                if let Err(error) = &listing
                    && error.is_signed_out()
                {
                    bili.failed(error);
                }
                bili.here_mut().feeds.landed(&landing, loading, listing);
            },
        );
    }

    pub(crate) fn approach(&mut self, source: &Source, shown: usize, count: usize) {
        if shown + NEAR_END >= count {
            self.load_feed(source.clone(), Loading::More);
        } else {
            skip_view();
        }
    }

    pub(crate) fn retry_feed(&mut self, source: Source) {
        let first = self
            .here()
            .feeds
            .feed(&source)
            .is_none_or(|feed| feed.entries.is_empty());
        match first {
            true => {
                self.here_mut().feeds.forget(&source);
                self.load_feed(source, Loading::First);
            }
            false => {
                self.here_mut().feeds.retry(&source);
                self.load_feed(source, Loading::More);
            }
        }
    }

    pub(crate) fn load_video(&mut self, bvid: Bvid) {
        if !self.here_mut().feeds.videos.begin(&bvid) {
            return;
        }
        self.here_mut().feeds.changed();
        self.load_relation(Some(bvid.clone()));
        let client = self.client();
        let landing = bvid.clone();
        spawn_keyed(
            (DETAIL, "video", bvid.to_string()),
            async move { client.video(&bvid).await.map(Arc::new) },
            move |bili: &mut Bili, detail: bilibili_api::Result<Arc<VideoDetail>>| {
                bili.video_landed(&landing, detail)
            },
        );
    }

    fn video_landed(&mut self, bvid: &Bvid, detail: bilibili_api::Result<Arc<VideoDetail>>) {
        match &detail {
            Ok(detail) => {
                self.here_mut()
                    .feeds
                    .follows
                    .entry(detail.video.owner.mid)
                    .or_insert(detail.following);
                self.adopt_detail(detail);
            }
            Err(error) => self.detail_failed(bvid, error),
        }
        self.here_mut().feeds.videos.land(bvid, detail);
        self.here_mut().feeds.changed();
    }

    pub(crate) fn load_relation(&mut self, bvid: Option<Bvid>) {
        let Some(bvid) = bvid else {
            return;
        };
        if !self.is_signed_in() || self.here().feeds.relations.contains_key(&bvid) {
            return;
        }
        let client = self.client();
        let landing = bvid.clone();
        spawn_keyed(
            (DETAIL, "relation", bvid.to_string()),
            async move { client.relation(&bvid).await },
            move |bili: &mut Bili, relation: bilibili_api::Result<Relation>| match relation {
                Ok(relation) => {
                    bili.here_mut()
                        .feeds
                        .relations
                        .insert(landing.clone(), relation);
                    bili.here_mut().feeds.changed();
                }
                Err(error) => {
                    skip_view();
                    tracing::debug!("failed to read the video relation: {error}");
                }
            },
        );
    }

    pub(crate) fn load_space(&mut self, mid: Mid) {
        if !self.here_mut().feeds.spaces.begin(&mid) {
            return;
        }
        self.here_mut().feeds.changed();
        let client = self.client();
        spawn_keyed(
            (DETAIL, "space", mid.to_string()),
            async move { client.space(mid).await.map(Arc::new) },
            move |bili: &mut Bili, space: bilibili_api::Result<Arc<Space>>| {
                if let Ok(space) = &space {
                    bili.here_mut()
                        .feeds
                        .follows
                        .entry(mid)
                        .or_insert(space.following);
                }
                bili.here_mut().feeds.spaces.land(&mid, space);
                bili.here_mut().feeds.changed();
            },
        );
    }

    pub(crate) fn load_dynamic(&mut self, id: String) {
        if !self.here_mut().feeds.dynamics.begin(&id) {
            return;
        }
        self.here_mut().feeds.changed();
        let client = self.client();
        let landing = id.clone();
        spawn_keyed(
            (DETAIL, "dynamic", id.clone()),
            async move { client.dynamic(&id).await.map(Arc::new) },
            move |bili: &mut Bili, dynamic: bilibili_api::Result<Arc<Dynamic>>| {
                if let Ok(dynamic) = &dynamic
                    && let Some(thread) = dynamic.thread
                {
                    bili.load_comments(thread, false);
                }
                bili.here_mut().feeds.dynamics.land(&landing, dynamic);
                bili.here_mut().feeds.changed();
            },
        );
    }

    pub(crate) fn load_room(&mut self, room: RoomId) {
        if !self.here_mut().feeds.rooms.begin(&room) {
            return;
        }
        self.here_mut().feeds.changed();
        let client = self.client();
        spawn_keyed(
            (DETAIL, "room", room.to_string()),
            async move { client.room(room).await.map(Arc::new) },
            move |bili: &mut Bili, info: bilibili_api::Result<Arc<LiveRoom>>| {
                if let Ok(info) = &info {
                    bili.adopt_room(info);
                }
                bili.here_mut().feeds.rooms.land(&room, info);
                bili.here_mut().feeds.changed();
            },
        );
    }

    pub(crate) fn load_folders(&mut self, aid: Option<Aid>, open_first: bool) {
        if !self.is_signed_in() {
            return;
        }
        let client = self.client();
        if aid.is_none() {
            if self.here().feeds.folders.is_some() {
                self.open_first_folder(open_first);
                return;
            }
            self.here_mut().feeds.folders = Some(social_surface::Loadable::Loading);
            self.here_mut().feeds.changed();
        }
        spawn_keyed(
            (DETAIL, "folders", aid.map(Aid::get)),
            async move { client.folders(aid).await },
            move |bili: &mut Bili, folders: bilibili_api::Result<Vec<Folder>>| match aid {
                None => {
                    bili.here_mut().feeds.folders =
                        Some(social_surface::Loadable::from_result(folders));
                    bili.here_mut().feeds.changed();
                    bili.open_first_folder(open_first);
                }
                Some(aid) => match folders {
                    Ok(folders) => {
                        let chosen: Vec<FolderId> = folders
                            .iter()
                            .filter(|folder| folder.contains)
                            .map(|folder| folder.id)
                            .collect();
                        bili.here_mut().feeds.folders =
                            Some(social_surface::Loadable::Ready(folders));
                        bili.here_mut().feeds.changed();
                        bili.here_mut().filing.set(Some(Filing {
                            aid,
                            before: chosen.clone(),
                            chosen,
                        }));
                    }
                    Err(error) => bili.failed(&error),
                },
            },
        );
    }

    fn open_first_folder(&mut self, open: bool) {
        if !open || self.here().nav.top() != &Route::Favorites(None) {
            return;
        }
        let first = self
            .here()
            .feeds
            .folders
            .as_ref()
            .and_then(|folders| folders.ready())
            .and_then(|folders| folders.first())
            .map(|folder| folder.id);
        if let Some(folder) = first {
            self.retab(Route::Favorites(Some(folder)));
        }
    }

    pub(crate) fn load_notices(&mut self, kind: NoticeKind, more: bool) {
        let Some(cursor) = self.here_mut().feeds.begin_notices(kind, more) else {
            skip_view();
            return;
        };
        let client = self.client();
        spawn_keyed(
            (DETAIL, "notices", format!("{kind:?}")),
            async move { client.notices(kind, cursor).await },
            move |bili: &mut Bili, page: bilibili_api::Result<NoticePage>| {
                if !more && page.is_ok() {
                    bili.notices_seen(kind);
                }
                bili.here_mut().feeds.notices_landed(kind, more, page);
            },
        );
    }

    pub(crate) fn search_for(&mut self, query: String) {
        let query = query.trim().to_owned();
        if query.is_empty() {
            return;
        }
        self.here_mut().suggestions.set(None);
        self.here_mut().search.set_text(&query);
        if let Some(address) = Address::parse(&query) {
            self.follow_address(address);
            return;
        }
        if let Some(bvid) = Bvid::parse(&query) {
            self.go(Route::Video { bvid, part: None });
            return;
        }
        self.go(Route::Search {
            query,
            kind: SearchKind::Videos,
            order: SearchOrder::Relevance,
        });
    }

    pub(crate) fn submit_search(&mut self) {
        let query = self.here().search.text().to_string();
        self.search_for(query);
    }

    pub(crate) fn suggest(&mut self) {
        let term = self.here().search.text().trim().to_owned();
        if term.is_empty() {
            self.here_mut().suggestions.set(None);
            cancel(SUGGEST);
            cancel(SUGGEST_ANSWER);
            return;
        }
        let client = self.client();
        after_keyed(SUGGEST, SUGGEST_PAUSE, move |_: &mut Bili| {
            skip_view();
            let client = client.clone();
            let term = term.clone();
            spawn_keyed(
                SUGGEST_ANSWER,
                async move { client.suggestions(&term).await },
                |bili: &mut Bili, suggestions: bilibili_api::Result<Vec<String>>| {
                    let suggestions = suggestions
                        .ok()
                        .filter(|suggestions| !suggestions.is_empty());
                    if *bili.here().suggestions != suggestions {
                        bili.here_mut().suggestions.set(suggestions);
                    }
                },
            );
        });
    }

    pub(crate) fn close_suggestions(&mut self) {
        self.here_mut().suggestions.set(None);
    }

    pub(crate) fn follow_url(&mut self, url: String) {
        match Address::parse(&url) {
            Some(address) => self.follow_address(address),
            None => {
                self.opener.follow(url);
                skip_view();
            }
        }
    }

    pub(crate) fn follow_address(&mut self, address: Address) {
        if let Address::Short(code) = address {
            let client = self.client();
            spawn(
                async move { client.resolve_short(&code).await },
                |bili: &mut Bili, resolved: bilibili_api::Result<Address>| match resolved {
                    Ok(address) => bili.follow_address(address),
                    Err(error) => bili.failed(&error),
                },
            );
            return;
        }
        let at = match &address {
            Address::Video { at, .. } => *at,
            _ => None,
        };
        if let Some(route) = Route::from_address(address) {
            let seek = match (&route, at) {
                (Route::Video { bvid, .. }, Some(at)) => Some((bvid.clone(), at)),
                _ => None,
            };
            self.go(route);
            if let Some((bvid, at)) = seek {
                self.seek_video(&bvid, at);
            }
        }
    }

    pub(crate) fn like_video(&mut self, bvid: Bvid) {
        let Some(client) = self.signed_client() else {
            return;
        };
        let before = self
            .here()
            .feeds
            .relations
            .get(&bvid)
            .copied()
            .unwrap_or_default();
        let liked = !before.liked;
        self.patch_relation(&bvid, |relation| relation.liked = liked);
        let landing = bvid.clone();
        spawn(
            async move { client.like(&bvid, liked).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| {
                if let Err(error) = done {
                    bili.patch_relation(&landing, |relation| *relation = before);
                    bili.failed(&error);
                }
            },
        );
    }

    pub(crate) fn triple(&mut self, bvid: Bvid) {
        let Some(client) = self.signed_client() else {
            return;
        };
        let before = self
            .here()
            .feeds
            .relations
            .get(&bvid)
            .copied()
            .unwrap_or_default();
        self.patch_relation(&bvid, |relation| {
            relation.liked = true;
            relation.favorited = true;
            relation.coins = relation.coins.max(MOST_COINS);
        });
        let landing = bvid.clone();
        spawn(
            async move { client.triple(&bvid).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| match done {
                Ok(()) => {
                    bili.here_mut().feeds.relations.remove(&landing);
                    bili.load_relation(Some(landing.clone()));
                    bili.tell(tr!("bilibili.video.tripled").to_string());
                }
                Err(error) => {
                    bili.patch_relation(&landing, |relation| *relation = before);
                    bili.failed(&error);
                }
            },
        );
    }

    pub(crate) fn open_coining(&mut self, bvid: Bvid) {
        if self.signed_client().is_none() {
            return;
        }
        let given = self
            .here()
            .feeds
            .relations
            .get(&bvid)
            .map_or(0, |relation| relation.coins);
        if given >= MOST_COINS {
            self.tell(tr!("bilibili.video.coins-full").to_string());
            return;
        }
        self.here_mut().coining.set(Some(Coining {
            bvid,
            count: MOST_COINS - given,
            like: true,
        }));
    }

    pub(crate) fn set_coining(&mut self, count: u32, like: bool) {
        if let Some(coining) = self.here_mut().coining.as_mut() {
            coining.count = count.clamp(1, MOST_COINS);
            coining.like = like;
        }
    }

    pub(crate) fn close_coining(&mut self) {
        self.here_mut().coining.set(None);
    }

    pub(crate) fn give_coins(&mut self) {
        let Some(coining) = self.here_mut().coining.take() else {
            return;
        };
        let before = self
            .here()
            .feeds
            .relations
            .get(&coining.bvid)
            .copied()
            .unwrap_or_default();
        self.patch_relation(&coining.bvid, |relation| {
            relation.coins += coining.count;
            relation.liked |= coining.like;
        });
        let client = self.client();
        let Coining { bvid, count, like } = coining;
        let landing = bvid.clone();
        spawn(
            async move { client.coin(&bvid, count, like).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| {
                if let Err(error) = done {
                    bili.patch_relation(&landing, |relation| *relation = before);
                    bili.failed(&error);
                }
            },
        );
    }

    pub(crate) fn open_filing(&mut self, aid: Aid) {
        if self.signed_client().is_none() {
            return;
        }
        self.load_folders(Some(aid), false);
    }

    pub(crate) fn toggle_folder(&mut self, folder: FolderId) {
        if let Some(filing) = self.here_mut().filing.as_mut() {
            match filing.chosen.iter().position(|known| *known == folder) {
                Some(at) => {
                    filing.chosen.remove(at);
                }
                None => filing.chosen.push(folder),
            }
        }
    }

    pub(crate) fn close_filing(&mut self) {
        self.here_mut().filing.set(None);
    }

    pub(crate) fn save_filing(&mut self) {
        let Some(filing) = self.here_mut().filing.take() else {
            return;
        };
        let add: Vec<FolderId> = filing
            .chosen
            .iter()
            .filter(|folder| !filing.before.contains(folder))
            .copied()
            .collect();
        let remove: Vec<FolderId> = filing
            .before
            .iter()
            .filter(|folder| !filing.chosen.contains(folder))
            .copied()
            .collect();
        if add.is_empty() && remove.is_empty() {
            return;
        }
        let bvid = Bvid::from_aid(filing.aid);
        let favorited = !filing.chosen.is_empty();
        self.patch_relation(&bvid, |relation| relation.favorited = favorited);
        self.here_mut().feeds.folders = None;
        for folder in add.iter().chain(&remove) {
            self.here_mut().feeds.forget(&Source::Favorites(*folder));
        }
        let client = self.client();
        let aid = filing.aid;
        spawn(
            async move { client.favorite(aid, add, remove).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| match done {
                Ok(()) => bili.tell(tr!("bilibili.video.filed").to_string()),
                Err(error) => {
                    bili.patch_relation(&bvid, |relation| relation.favorited = !favorited);
                    bili.failed(&error);
                }
            },
        );
    }

    pub(crate) fn watch_later(&mut self, aid: Aid, add: bool) {
        let Some(client) = self.signed_client() else {
            return;
        };
        self.here_mut().feeds.forget(&Source::WatchLater);
        spawn(
            async move { client.watch_later(aid, add).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| match done {
                Ok(()) => bili.tell(match add {
                    true => tr!("bilibili.video.later-added").to_string(),
                    false => tr!("bilibili.video.later-removed").to_string(),
                }),
                Err(error) => bili.failed(&error),
            },
        );
    }

    pub(crate) fn follow_user(&mut self, mid: Mid, follow: bool) {
        let Some(client) = self.signed_client() else {
            return;
        };
        self.here_mut().feeds.follows.insert(mid, follow);
        self.here_mut().feeds.changed();
        spawn(
            async move { client.follow(mid, follow).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| {
                if let Err(error) = done {
                    bili.here_mut().feeds.follows.insert(mid, !follow);
                    bili.here_mut().feeds.changed();
                    bili.failed(&error);
                }
            },
        );
    }

    pub(crate) fn is_following(&self, mid: Mid, known: bool) -> bool {
        self.here()
            .feeds
            .seen()
            .follows
            .get(&mid)
            .copied()
            .unwrap_or(known)
    }

    fn patch_relation(&mut self, bvid: &Bvid, change: impl FnOnce(&mut Relation)) {
        let feeds = &mut self.here_mut().feeds;
        change(feeds.relations.entry(bvid.clone()).or_default());
        feeds.changed();
    }

    pub(crate) fn load_comments(&mut self, thread: Thread, more: bool) {
        let sort = self
            .here()
            .feeds
            .discussion(&thread)
            .map_or(CommentSort::Hot, |discussion| discussion.sort);
        self.load_comments_sorted(thread, sort, more);
    }

    pub(crate) fn sort_comments(&mut self, thread: Thread, sort: CommentSort) {
        self.load_comments_sorted(thread, sort, false);
    }

    fn load_comments_sorted(&mut self, thread: Thread, sort: CommentSort, more: bool) {
        let Some(offset) = self.here_mut().feeds.begin_discussion(thread, sort, more) else {
            skip_view();
            return;
        };
        let client = self.client();
        spawn_keyed(
            ("bilibili-comments", thread.kind, thread.oid, more),
            async move { client.comments(thread, sort, offset).await },
            move |bili: &mut Bili, page: bilibili_api::Result<CommentPage>| {
                bili.here_mut().feeds.discussion_landed(thread, more, page);
            },
        );
    }

    pub(crate) fn toggle_replies(&mut self, thread: Thread, root: Rpid) {
        if !self.here_mut().feeds.toggle_replies(thread, root) {
            return;
        }
        self.load_replies(thread, root, 1);
    }

    pub(crate) fn more_replies(&mut self, thread: Thread, root: Rpid, page: u32) {
        self.load_replies(thread, root, page);
    }

    fn load_replies(&mut self, thread: Thread, root: Rpid, page: u32) {
        let client = self.client();
        spawn_keyed(
            ("bilibili-replies", thread.oid, root.get(), page),
            async move { client.replies(thread, root, page).await },
            move |bili: &mut Bili, replies: bilibili_api::Result<ReplyPage>| {
                bili.here_mut().feeds.replies_landed(thread, root, replies);
            },
        );
    }

    pub(crate) fn reply_to(&mut self, comment: &Comment) {
        if self.signed_client().is_none() {
            return;
        }
        self.here_mut().composer.replying.set(Some(Replying {
            thread: comment.thread,
            root: Some(comment.root.unwrap_or(comment.rpid)),
            parent: Some(comment.rpid),
            name: comment.member.owner.name.clone(),
        }));
    }

    pub(crate) fn cancel_reply(&mut self) {
        self.here_mut().composer.replying.set(None);
    }

    pub(crate) fn send_comment(&mut self, thread: Thread) {
        let Some(client) = self.signed_client() else {
            return;
        };
        let text = self.here().composer.draft.text().trim().to_owned();
        if text.is_empty() || *self.here().composer.sending {
            return;
        }
        let replying = (*self.here().composer.replying)
            .clone()
            .filter(|replying| replying.thread == thread);
        let (root, parent) =
            replying.map_or((None, None), |replying| (replying.root, replying.parent));
        self.here_mut().composer.sending.set(true);
        spawn_keyed(
            "bilibili-comment-send",
            async move { client.comment(thread, &text, root, parent).await },
            move |bili: &mut Bili, sent: bilibili_api::Result<Option<Comment>>| {
                bili.here_mut().composer.sending.set(false);
                match sent {
                    Ok(comment) => {
                        bili.here_mut().composer.draft.set_text("");
                        bili.here_mut().composer.replying.set(None);
                        match comment {
                            Some(comment) => bili.here_mut().feeds.add_comment(thread, comment),
                            None => {
                                bili.here_mut().feeds.reset_discussion(thread);
                                bili.load_comments(thread, false);
                            }
                        }
                    }
                    Err(error) => bili.failed(&error),
                }
            },
        );
    }

    pub(crate) fn like_comment(&mut self, comment: &Comment) {
        let Some(client) = self.signed_client() else {
            return;
        };
        let liked = !comment.liked;
        let (thread, rpid) = (comment.thread, comment.rpid);
        let flip = move |comment: &mut Comment, liked: bool| {
            if comment.liked != liked {
                comment.liked = liked;
                comment.likes = match liked {
                    true => comment.likes + 1,
                    false => comment.likes.saturating_sub(1),
                };
            }
        };
        self.here_mut()
            .feeds
            .patch_comment(thread, rpid, |comment| flip(comment, liked));
        spawn(
            async move { client.like_comment(thread, rpid, liked).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| {
                if let Err(error) = done {
                    bili.here_mut()
                        .feeds
                        .patch_comment(thread, rpid, |comment| flip(comment, !liked));
                    bili.failed(&error);
                }
            },
        );
    }

    pub(crate) fn delete_comment(&mut self, thread: Thread, rpid: Rpid) {
        let client = self.client();
        spawn(
            async move { client.delete_comment(thread, rpid).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| match done {
                Ok(()) => bili.here_mut().feeds.remove_comment(thread, rpid),
                Err(error) => bili.failed(&error),
            },
        );
    }

    pub(crate) fn like_dynamic(&mut self, dynamic: &Dynamic) {
        let Some(client) = self.signed_client() else {
            return;
        };
        let id = dynamic.id.clone();
        let liked = !self
            .here()
            .feeds
            .liked_dynamics
            .get(&id)
            .copied()
            .unwrap_or(dynamic.liked);
        self.here_mut()
            .feeds
            .liked_dynamics
            .insert(id.clone(), liked);
        self.here_mut().feeds.changed();
        let landing = id.clone();
        spawn(
            async move { client.like_dynamic(&id, liked).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| {
                if let Err(error) = done {
                    bili.here_mut()
                        .feeds
                        .liked_dynamics
                        .insert(landing.clone(), !liked);
                    bili.here_mut().feeds.changed();
                    bili.failed(&error);
                }
            },
        );
    }

    pub(crate) fn is_dynamic_liked(&self, dynamic: &Dynamic) -> bool {
        self.here()
            .feeds
            .seen()
            .liked_dynamics
            .get(&dynamic.id)
            .copied()
            .unwrap_or(dynamic.liked)
    }

    pub(crate) fn post_dynamic(&mut self, forwarding: Option<String>) {
        let Some(client) = self.signed_client() else {
            return;
        };
        let text = self.here().post_draft.text().trim().to_owned();
        if text.is_empty() && forwarding.is_none() {
            return;
        }
        spawn_keyed(
            "bilibili-post",
            async move { client.post_dynamic(&text, forwarding.as_deref()).await },
            |bili: &mut Bili, done: bilibili_api::Result<()>| match done {
                Ok(()) => {
                    bili.here_mut().post_draft.set_text("");
                    bili.here_mut().feeds.forget(&Source::Dynamics);
                    bili.load_feed(Source::Dynamics, Loading::First);
                    bili.tell(tr!("bilibili.dynamics.posted").to_string());
                }
                Err(error) => bili.failed(&error),
            },
        );
    }

    pub(crate) fn open_chat(&mut self, talker: Mid) {
        if !self.is_signed_in() {
            return;
        }
        let Some(cursor) = self.here_mut().feeds.begin_chat(talker, false) else {
            return;
        };
        self.fetch_chat(talker, cursor, false);
    }

    pub(crate) fn older_chat(&mut self, talker: Mid) {
        let Some(cursor) = self.here_mut().feeds.begin_chat(talker, true) else {
            skip_view();
            return;
        };
        self.fetch_chat(talker, cursor, true);
    }

    fn fetch_chat(&mut self, talker: Mid, cursor: Option<u64>, older: bool) {
        let client = self.client();
        let kind = self.conversation_kind(talker);
        spawn_keyed(
            ("bilibili-chat", talker.get(), older),
            async move { client.chat(talker, kind, cursor).await },
            move |bili: &mut Bili, page: bilibili_api::Result<ChatPage>| {
                let newest = page
                    .as_ref()
                    .ok()
                    .and_then(|page| page.messages.last().map(|message| message.seqno));
                bili.here_mut().feeds.chat_landed(talker, older, page);
                if let (false, Some(seqno)) = (older, newest) {
                    bili.mark_read(talker, seqno);
                }
            },
        );
    }

    pub(crate) fn conversation_kind(&self, talker: Mid) -> u32 {
        self.here_linked()
            .and_then(|linked| {
                linked
                    .conversations
                    .iter()
                    .find(|conversation| conversation.talker == talker)
                    .map(|conversation| conversation.kind)
            })
            .unwrap_or(1)
    }

    fn mark_read(&mut self, talker: Mid, seqno: u64) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        let unread = self
            .linked(&key)
            .and_then(|linked| {
                linked
                    .conversations
                    .iter()
                    .find(|conversation| conversation.talker == talker)
            })
            .is_some_and(|conversation| conversation.unread > 0);
        if !unread {
            return;
        }
        if let Some(linked) = self.linked_mut(&key) {
            let updated: Arc<[bilibili_api::Conversation]> = linked
                .conversations
                .iter()
                .cloned()
                .map(|mut conversation| {
                    if conversation.talker == talker {
                        conversation.unread = 0;
                    }
                    conversation
                })
                .collect();
            linked.conversations.set(updated);
            self.shown.changed();
        }
        let client = self.client();
        let kind = self.conversation_kind(talker);
        spawn(
            async move { client.read_chat(talker, kind, seqno).await },
            |_: &mut Bili, done: bilibili_api::Result<()>| {
                skip_view();
                if let Err(error) = done {
                    tracing::debug!("failed to mark a bilibili chat read: {error}");
                }
            },
        );
    }

    pub(crate) fn send_message(&mut self, talker: Mid) {
        let text = self.here().chat_draft.text().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let client = self.client();
        spawn_keyed(
            "bilibili-message-send",
            async move { client.send_message(talker, &text).await },
            move |bili: &mut Bili, done: bilibili_api::Result<()>| match done {
                Ok(()) => {
                    bili.here_mut().chat_draft.set_text("");
                    let Some(cursor) = bili.here_mut().feeds.begin_chat(talker, false) else {
                        return;
                    };
                    bili.fetch_chat(talker, cursor, false);
                }
                Err(error) => bili.failed(&error),
            },
        );
    }
}
