use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_symbols::{BrandSymbol, IconFont, IconGlyph};
use social_kit::{
    Address, Alert, AlertKind, Connection, Found, Opening, Presence, Saved, Service, ShareTarget,
    SharedLink, Thread, Unread, ViewId,
};
use social_playback::{NowPlaying, Order, leading};
use social_surface::{Keeping, Room, Searching, Surface};
use twitter_chat::Message;
use twitter_client::{Address as XAddress, ChatConversation, ChatSnapshot, Client};
use twitter_core::{Cursor, Entry, NotificationKind, NotificationTab, Patch, Tweet, TweetId, User};

use super::{Twitter, XView};
use crate::chats::{self, Phase};
use crate::desk::{destination_label, framed};
use crate::navigation::{Destination, Link, Route};

pub(crate) static SERVICE: Service = Service {
    slug: "x",
    name: "X",
    mark: IconGlyph::new(
        IconFont::FontAwesomeBrands,
        BrandSymbol::X_TWITTER.codepoint(),
    ),
    accent: 0x1D9BF0,
    mark_background: 0x000000,
    signing: social_kit::Signing::Required,
};

const POST: &str = "post";
const CHAT_ALERT: &str = "chat:";
const PICTURE: u32 = 96;
const EXCERPT: usize = 120;
const SHARE_TARGETS: usize = 20;

fn picture_of(user: &User) -> Option<String> {
    user.avatar.as_ref().map(|avatar| avatar.url_for(PICTURE))
}

fn millis(tweet: &Tweet) -> i64 {
    tweet.created_at.as_millisecond()
}

fn sent_at(message: &Message) -> i64 {
    message.sent_at_ms.unwrap_or_default()
}

fn tweet_address(account: &str, tweet: TweetId) -> Address {
    Address::new(Some(account.to_owned()), Route::Tweet(tweet).url(None))
}

fn kept_from(account: &str, tweet: &Tweet) -> Saved {
    Saved {
        service: SERVICE.slug.to_owned(),
        address: tweet_address(account, tweet.id),
        title: rikka_format::truncate(tweet.text.text(), EXCERPT).into_owned(),
        detail: format!("{} @{}", tweet.author.name, tweet.author.handle),
        picture: picture_of(&tweet.author),
        at: millis(tweet),
    }
}

fn thread_of(
    account: &str,
    snapshot: &ChatSnapshot,
    conversation: &ChatConversation,
    me: &User,
) -> Option<Thread> {
    let last = conversation.thread.messages().last()?;
    let mine = last.sender == me.id.to_string();
    let others = chats::others(snapshot, conversation, Some(me.id));
    Some(Thread {
        service: SERVICE.slug,
        account: account.to_owned(),
        id: conversation.id.clone(),
        title: chats::title(snapshot, conversation, Some(me.id)),
        picture: match conversation.group {
            Some(_) => None,
            None => others.first().and_then(|user| picture_of(user)),
        },
        preview: chats::summary(last, mine),
        at: sent_at(last),
        unread: u32::try_from(conversation.unread).unwrap_or(u32::MAX),
        muted: conversation.muted,
    })
}

pub(crate) fn report_seen(client: Client, tab: NotificationTab, cursor: Cursor) {
    spawn(
        async move { client.mark_notifications_seen(tab, cursor).await },
        |_: &mut Twitter, result: twitter_core::Result<()>| {
            skip_view();
            if let Err(error) = result {
                tracing::debug!("failed to mark notifications seen: {error}");
            }
        },
    );
}

fn chat_of(alert: &Alert) -> Option<&str> {
    let (conversation, _) = alert.id.strip_prefix(CHAT_ALERT)?.rsplit_once(':')?;
    Some(conversation)
}

fn alert_kind(kind: NotificationKind) -> AlertKind {
    match kind {
        NotificationKind::Like => AlertKind::Reaction,
        NotificationKind::Repost => AlertKind::Repost,
        NotificationKind::Follow => AlertKind::Follow,
        NotificationKind::Mention | NotificationKind::Quote => AlertKind::Mention,
        NotificationKind::Reply => AlertKind::Reply,
        NotificationKind::Alert
        | NotificationKind::Milestone
        | NotificationKind::Security
        | NotificationKind::Live
        | NotificationKind::List
        | NotificationKind::Community
        | NotificationKind::Other => AlertKind::Notice,
    }
}

impl Twitter {
    fn open_here(&mut self, opening: Opening) {
        match opening {
            Opening::Account(_) => {
                if self.has_desk() {
                    self.arrive();
                }
            }
            Opening::Address(address) => match Link::parse(&address.url) {
                Some(link) if self.has_desk() => self.follow_link(link),
                _ => {}
            },
            Opening::Thread { id, .. } => {
                self.here_mut().thread.set(true);
                self.open_chats();
                self.open_chat(id);
            }
            Opening::SignIn => self.sign_in(),
        }
    }

    pub(crate) fn follow_link(&mut self, link: Link) {
        match link {
            Link::Route(route) => self.open(route),
            Link::Post(text) => self.compose_with(&text),
            Link::Chat(id) => {
                self.go(Destination::Messages);
                self.open_chat(id);
            }
        }
    }

    pub(crate) fn alert_mail(&mut self, key: &str) {
        let Some(linked) = self.linked(key) else {
            return;
        };
        let me = Arc::clone(&linked.me);
        let snapshot = Arc::clone(linked.mail.snapshot());
        let fresh: Vec<Alert> = snapshot
            .conversations
            .iter()
            .filter(|conversation| conversation.unread > 0 && !conversation.muted)
            .filter_map(|conversation| {
                let last = conversation.thread.messages().last()?;
                if last.sender == me.id.to_string() {
                    return None;
                }
                Some(Alert {
                    service: SERVICE.slug,
                    account: key.to_owned(),
                    id: format!("{CHAT_ALERT}{}:{}", conversation.id, last.sequence),
                    kind: AlertKind::Message,
                    title: chats::title(&snapshot, conversation, Some(me.id)),
                    body: chats::summary(last, false),
                    picture: chats::others(&snapshot, conversation, Some(me.id))
                        .first()
                        .and_then(|user| picture_of(user)),
                    at: sent_at(last),
                    unread: true,
                    address: Address::new(
                        Some(key.to_owned()),
                        XAddress::Chat(conversation.id.clone()).url(),
                    ),
                })
            })
            .collect();
        let mut added = false;
        for alert in fresh {
            added |= self.alerts.push(alert);
        }
        if added {
            self.alerted.changed();
        }
    }

    pub(crate) fn fetch_alerts(&mut self, key: &str) {
        let Some(client) = self.client_of(key) else {
            return;
        };
        let key = key.to_owned();
        spawn_keyed(
            ("twitter-alerts", key.clone()),
            async move { client.notifications(NotificationTab::All, None).await },
            move |twitter: &mut Twitter, page: twitter_core::Result<twitter_core::Page>| {
                let page = match page {
                    Ok(page) => page,
                    Err(error) => {
                        skip_view();
                        tracing::debug!("failed to read notifications: {error}");
                        return;
                    }
                };
                if let Some(linked) = twitter.linked_mut(&key) {
                    linked.notices_top = page.top.clone();
                }
                let mut added = false;
                for entry in page.entries {
                    let Entry::Notification(notification) = entry else {
                        continue;
                    };
                    let url = notification
                        .url
                        .clone()
                        .or_else(|| {
                            notification
                                .tweets
                                .first()
                                .map(|tweet| Route::Tweet(tweet.id).url(None))
                        })
                        .unwrap_or_else(|| Route::Notifications(NotificationTab::All).url(None));
                    added |= twitter.alerts.push(Alert {
                        service: SERVICE.slug,
                        account: key.clone(),
                        id: notification.id.clone(),
                        kind: alert_kind(notification.kind),
                        title: notification.message.text().to_owned(),
                        body: notification
                            .tweets
                            .first()
                            .map(|tweet| {
                                rikka_format::truncate(tweet.text.text(), EXCERPT).into_owned()
                            })
                            .unwrap_or_default(),
                        picture: notification.users.first().and_then(|user| picture_of(user)),
                        at: notification.at.map_or(0, |at| at.as_millisecond()),
                        unread: notification.unread,
                        address: Address::new(Some(key.clone()), url),
                    });
                }
                match added {
                    true => twitter.alerted.changed(),
                    false => skip_view(),
                }
            },
        );
    }

    pub(crate) fn notices_read(&mut self, key: &str, kinds: impl Fn(AlertKind) -> bool) -> bool {
        let read = self.alerts.mark_read(|alert| {
            alert.account == key && chat_of(alert).is_none() && kinds(alert.kind)
        });
        if read {
            self.alerted.changed();
        }
        read
    }

    fn see_notices(&mut self, key: &str) {
        let listed = self
            .alerts
            .iter()
            .any(|alert| alert.account == key && alert.unread && chat_of(alert).is_none());
        let client = self.client_of(key);
        let Some(linked) = self.linked_mut(key) else {
            return;
        };
        let counted = linked.badges.notifications > 0;
        if !listed && !counted {
            return;
        }
        if counted {
            let mut counts = *linked.badges;
            counts.notifications = 0;
            linked.badges.set(counts);
        }
        let (Some(client), Some(cursor)) = (client, linked.notices_top.clone()) else {
            return;
        };
        unscoped(|| report_seen(client, NotificationTab::All, cursor));
    }

    fn chat_unread(&self, key: &str, conversation: &str) -> bool {
        self.linked(key).is_some_and(|linked| {
            linked
                .mail
                .snapshot()
                .conversations
                .iter()
                .any(|known| known.id == conversation && known.unread > 0)
        })
    }

    fn patch_everywhere(&mut self, key: &str, tweet: TweetId, patch: Patch) {
        for id in self.views_of(key) {
            if let Some(view) = self.views.get_mut(&id) {
                view.feeds.patch(tweet, patch);
            }
        }
    }

    fn first_linked(&self) -> Option<&super::Linked> {
        self.joined.read();
        self.links.first()
    }

    fn view_route(view: &XView) -> &Route {
        view.nav.top()
    }

    fn leading_view(&self) -> Option<ViewId> {
        leading(
            self.views
                .iter()
                .filter_map(|(id, view)| view.gallery.contender(*id)),
        )
    }
}

impl Surface for Twitter {
    fn service(&self) -> &'static Service {
        &SERVICE
    }

    fn start(&mut self) {
        self.resume_all();
    }

    fn presences(&self) -> Vec<Presence> {
        self.saved
            .iter()
            .map(|saved| {
                let linked = self.linked(&saved.key);
                let connection = match (linked, self.failures.contains_key(&saved.key)) {
                    (Some(_), _) => Connection::Linked,
                    (None, true) => Connection::Failed,
                    (None, false) => Connection::Connecting,
                };
                let unread = linked.map_or(Unread::default(), |linked| {
                    let chats = linked.mail.unread().unwrap_or(linked.badges.chats);
                    Unread {
                        count: u32::try_from(linked.badges.notifications + chats)
                            .unwrap_or(u32::MAX),
                        mentions: u32::try_from(chats).unwrap_or(u32::MAX),
                    }
                });
                Presence {
                    account: Some(saved.key.clone()),
                    name: format!("@{}", saved.account.handle),
                    picture: saved.account.avatar.clone(),
                    unread,
                    connection,
                }
            })
            .collect()
    }

    fn open(&mut self, view: ViewId, opening: Opening) {
        let account = match &opening {
            Opening::Account(account) => account.clone(),
            Opening::Address(address) => address.account.clone(),
            Opening::Thread { account, .. } => Some(account.clone()),
            Opening::SignIn => None,
        }
        .filter(|key| self.accounts.find(key).is_some())
        .or_else(|| {
            self.views
                .get(&view)
                .and_then(|known| (*known.current).clone())
        })
        .or_else(|| self.first_linked().map(|linked| linked.key.clone()))
        .or_else(|| self.accounts.current().map(|saved| saved.key.clone()));
        let known = self.views.contains_key(&view);
        let entry = self
            .views
            .entry(view)
            .or_insert_with(|| XView::new(account.clone(), self.opener.clone()));
        if known && *entry.current != account {
            entry.current.set(account);
            entry.feeds.clear();
        }
        self.shown.changed();
        act_keyed(view, Twitter::view_mut, move |twitter: &mut Twitter| {
            twitter.open_here(opening.clone());
        });
    }

    fn close(&mut self, view: ViewId) {
        if let Some(mut closed) = self.views.remove(&view) {
            closed.gallery.stop();
            self.shown.changed();
        }
    }

    fn arrange(&mut self, view: ViewId, room: Room) {
        if let (Some(view), Room::Shown(size)) = (self.views.get_mut(&view), room) {
            Twitter::resized(view, size);
        }
    }

    fn view(&self, view: ViewId) -> Element {
        scope_keyed(view, Twitter::view_mut, framed())
    }

    fn title(&self, view: ViewId) -> String {
        self.shown.read();
        let Some(shown) = self.views.get(&view) else {
            return SERVICE.name.to_owned();
        };
        if *shown.thread {
            return tr!("twitter.nav.messages").to_string();
        }
        match Twitter::view_route(shown) {
            Route::Profile { handle, .. } | Route::People { handle, .. } => format!("@{handle}"),
            Route::Search { query, .. } => query.clone(),
            Route::Tweet(_) | Route::Engagers { .. } => tr!("twitter.detail.title").to_string(),
            route => route.destination().map_or_else(
                || SERVICE.name.to_owned(),
                |destination| destination_label(destination).to_string(),
            ),
        }
    }

    fn address(&self, view: ViewId) -> Option<Address> {
        let shown = self.views.get(&view)?;
        let account = (*shown.current).clone();
        let me = account
            .as_deref()
            .and_then(|key| self.linked(key))
            .map(|linked| linked.me.handle.clone());
        let url = match (*shown.thread, shown.chats.open_id()) {
            (true, Some(chat)) => XAddress::Chat(chat.to_owned()).url(),
            _ => Twitter::view_route(shown).url(me.as_deref()),
        };
        Some(Address::new(account, url))
    }

    fn account(&self, view: ViewId) -> Option<String> {
        (*self.views.get(&view)?.current).clone()
    }

    fn keepable(&self, view: ViewId) -> Option<Saved> {
        let shown = self.views.get(&view)?;
        let account = shown.current.as_deref()?;
        let Route::Tweet(tweet) = Twitter::view_route(shown) else {
            return None;
        };
        let timeline = shown
            .feeds
            .timeline(&crate::feeds::FeedKey::Conversation(*tweet))?;
        let focal = timeline.focal.as_ref()?;
        Some(kept_from(account, &focal.tweet))
    }

    fn can_go_back(&self, view: ViewId) -> bool {
        self.views
            .get(&view)
            .is_some_and(|shown| shown.nav.can_go_back())
    }

    fn back(&mut self, view: ViewId) {
        act_keyed(view, Twitter::view_mut, Twitter::back);
    }

    fn claims(&self, url: &str) -> bool {
        Link::parse(url).is_some()
    }

    fn inbox(&self) -> Vec<Thread> {
        self.joined.read();
        self.links
            .iter()
            .filter(|linked| *linked.mail.phase() == Phase::Ready)
            .flat_map(|linked| {
                let snapshot = linked.mail.snapshot();
                snapshot
                    .conversations
                    .iter()
                    .filter_map(|conversation| {
                        thread_of(&linked.key, snapshot, conversation, &linked.me)
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn unread_threads(&self) -> u32 {
        self.joined.read();
        self.links
            .iter()
            .filter(|linked| *linked.mail.phase() == Phase::Ready)
            .flat_map(|linked| &linked.mail.snapshot().conversations)
            .filter(|conversation| {
                conversation.unread > 0
                    && !conversation.muted
                    && conversation.thread.messages().last().is_some()
            })
            .count() as u32
    }

    fn alerts(&self) -> Vec<Alert> {
        self.alerted.read();
        self.alerts
            .iter()
            .map(|alert| {
                let mut alert = alert.clone();
                if alert.unread
                    && let Some(conversation) = chat_of(&alert)
                {
                    alert.unread = self.chat_unread(&alert.account, conversation);
                }
                alert
            })
            .collect()
    }

    fn see_alerts(&mut self) {
        let keys: Vec<String> = self.links.iter().map(|linked| linked.key.clone()).collect();
        for key in &keys {
            self.see_notices(key);
        }
        if self.alerts.mark_read(|_| true) {
            self.alerted.changed();
        }
    }

    fn translates(&self) -> bool {
        true
    }

    fn find(&self, query: &str) -> Vec<Found> {
        let needle = query.trim().to_lowercase();
        let Some(linked) = self.first_linked() else {
            return Vec::new();
        };
        let mut found: Vec<Found> = Destination::ALL
            .iter()
            .filter(|destination| {
                destination_label(**destination)
                    .to_string()
                    .to_lowercase()
                    .contains(&needle)
            })
            .map(|destination| {
                let route = match destination {
                    Destination::Home => Route::Home(twitter_client::Feed::ForYou),
                    Destination::Explore => Route::Explore,
                    Destination::Notifications => Route::Notifications(NotificationTab::All),
                    Destination::Messages => Route::Messages,
                    Destination::Bookmarks => Route::Bookmarks,
                    Destination::Lists => Route::Lists,
                    Destination::Profile => Route::Profile {
                        handle: linked.me.handle.clone(),
                        tab: twitter_client::ProfileTab::Posts,
                    },
                };
                Found {
                    service: SERVICE.slug,
                    title: destination_label(*destination).to_string(),
                    detail: SERVICE.name.to_owned(),
                    picture: None,
                    address: Address::new(
                        Some(linked.key.clone()),
                        route.url(Some(&linked.me.handle)),
                    ),
                }
            })
            .collect();
        if !needle.is_empty() {
            found.push(Found {
                service: SERVICE.slug,
                title: tr!("twitter.find.search", query = query.trim()).to_string(),
                detail: SERVICE.name.to_owned(),
                picture: None,
                address: Address::new(
                    Some(linked.key.clone()),
                    Route::Search {
                        query: query.trim().to_owned(),
                        tab: twitter_client::SearchTab::Top,
                    }
                    .url(None),
                ),
            });
        }
        found
    }

    fn search(&self, query: &str) -> Vec<Searching> {
        let query = query.trim().to_owned();
        let Some(linked) = self.first_linked().filter(|_| !query.is_empty()) else {
            return Vec::new();
        };
        let client = linked.link.client.clone();
        let account = linked.key.clone();
        vec![Box::pin(async move {
            match client.typeahead(query).await {
                Ok(found) => found
                    .users
                    .iter()
                    .map(|user| Found {
                        service: SERVICE.slug,
                        title: user.name.clone(),
                        detail: format!("@{}", user.handle),
                        picture: picture_of(user),
                        address: Address::new(
                            Some(account.clone()),
                            XAddress::Profile(user.handle.clone()).url(),
                        ),
                    })
                    .collect(),
                Err(error) => {
                    tracing::debug!("typeahead failed: {error}");
                    Vec::new()
                }
            }
        })]
    }

    fn share_targets(&self) -> Vec<ShareTarget> {
        self.joined.read();
        let mut targets: Vec<ShareTarget> = self
            .links
            .iter()
            .map(|linked| ShareTarget {
                service: SERVICE.slug,
                account: linked.key.clone(),
                id: POST.to_owned(),
                title: tr!("twitter.share.post").to_string(),
                detail: format!("@{}", linked.me.handle),
                picture: picture_of(&linked.me),
            })
            .collect();
        for linked in self
            .links
            .iter()
            .filter(|linked| *linked.mail.phase() == Phase::Ready)
        {
            let snapshot = linked.mail.snapshot();
            let mut threads: Vec<Thread> = snapshot
                .conversations
                .iter()
                .filter_map(|conversation| {
                    thread_of(&linked.key, snapshot, conversation, &linked.me)
                })
                .collect();
            social_kit::newest_first(&mut threads);
            targets.extend(
                threads
                    .into_iter()
                    .take(SHARE_TARGETS)
                    .map(|thread| ShareTarget {
                        service: SERVICE.slug,
                        account: linked.key.clone(),
                        id: thread.id,
                        title: thread.title,
                        detail: format!("@{}", linked.me.handle),
                        picture: thread.picture,
                    }),
            );
        }
        targets
    }

    fn share(&mut self, target: &ShareTarget, shared: &SharedLink) -> Option<Opening> {
        if target.id == POST {
            let text = format!("{} {}", shared.title, shared.url);
            return Some(Opening::Address(Address::new(
                Some(target.account.clone()),
                XAddress::Post(text).url(),
            )));
        }
        let client = self.client_of(&target.account)?;
        let chats = client.chats().clone();
        let conversation = target.id.clone();
        let text = shared.url.clone();
        let key = target.account.clone();
        spawn(
            async move { chats.send(conversation, text, None).await },
            move |twitter: &mut Twitter, sent: twitter_core::Result<ChatSnapshot>| {
                twitter.land_mail(&key, sent);
            },
        );
        None
    }

    fn keep(&mut self, address: &Address, kept: bool) {
        let Some(Link::Route(Route::Tweet(tweet))) = Link::parse(&address.url) else {
            return;
        };
        let key = address
            .account
            .clone()
            .or_else(|| self.first_linked().map(|linked| linked.key.clone()));
        let Some(key) = key else {
            return;
        };
        let Some(client) = self.client_of(&key) else {
            return;
        };
        self.patch_everywhere(&key, tweet, Patch::Bookmark(kept));
        spawn(
            async move { client.bookmark(tweet, kept).await },
            move |twitter: &mut Twitter, result: twitter_core::Result<()>| match result {
                Ok(()) => skip_view(),
                Err(error) => {
                    tracing::warn!("failed to change a bookmark: {error}");
                    twitter.patch_everywhere(&key, tweet, Patch::Bookmark(!kept));
                }
            },
        );
    }

    fn kept(&self) -> Vec<Keeping> {
        self.joined.read();
        self.links
            .iter()
            .map(|linked| {
                let client = linked.link.client.clone();
                let account = linked.key.clone();
                Box::pin(async move {
                    match client.bookmarks(None).await {
                        Ok(page) => page
                            .entries
                            .iter()
                            .filter_map(|entry| match entry {
                                Entry::Post(post) => Some(kept_from(&account, &post.tweet)),
                                _ => None,
                            })
                            .collect(),
                        Err(error) => {
                            tracing::debug!("failed to read bookmarks: {error}");
                            Vec::new()
                        }
                    }
                }) as Keeping
            })
            .collect()
    }

    fn now_playing(&self) -> NowPlaying {
        self.leading_view()
            .and_then(|view| self.views.get(&view)?.gallery.clip())
            .map(NowPlaying::from)
            .unwrap_or_default()
    }

    fn steer(&mut self, order: Order) {
        if let Some(leading) = self.leading_view()
            && let Some(view) = self.views.get_mut(&leading)
        {
            view.gallery.steer(order);
        }
    }

    fn forget(&mut self, account: &str) {
        self.forget_account(account);
    }
}
