use bilibili_api::{
    Address as BiliAddress, Entry, Mid, NoticeKind, SearchKind, SearchOrder, Source, Video,
};
use rikka_app::prelude::*;
use rikka_symbols::{BrandSymbol, IconFont, IconGlyph};
use social_kit::{
    Address, Alert, Connection, Found, Opening, Presence, Saved, Service, Thread, Unread, ViewId,
};
use social_playback::{NowPlaying, Order};
use social_surface::{Keeping, Room, Searching, Surface};

use crate::brand;
use crate::desk::{framed, mini_player};
use crate::hub::Bili;
use crate::nav::{Destination, Route};

pub(crate) static SERVICE: Service = Service {
    slug: "bilibili",
    name: "bilibili",
    mark: IconGlyph::new(
        IconFont::FontAwesomeBrands,
        BrandSymbol::BILIBILI.codepoint(),
    ),
    accent: brand::PINK,
    mark_background: brand::PINK,
    signing: social_kit::Signing::Optional,
};

const FOUND: usize = 8;

fn saved_video(account: Option<&str>, video: &Video) -> Saved {
    Saved {
        service: SERVICE.slug.to_owned(),
        address: Address::new(
            account.map(str::to_owned),
            BiliAddress::video(video.bvid.clone()).url(),
        ),
        title: video.title.clone(),
        detail: video.owner.name.clone(),
        picture: Some(video.cover.clone()).filter(|cover| !cover.is_empty()),
        at: video.published.unwrap_or_default() * 1000,
    }
}

fn found_video(video: &Video) -> Found {
    let saved = saved_video(None, video);
    Found {
        service: SERVICE.slug,
        title: saved.title,
        detail: saved.detail,
        picture: saved.picture,
        address: saved.address,
    }
}

impl Bili {
    fn open_here(&mut self, opening: Opening) {
        match opening {
            Opening::SignIn => self.sign_in(),
            Opening::Address(address) => match BiliAddress::parse(&address.url) {
                Some(target) => self.follow_address(target),
                None => self.arrive_once(),
            },
            Opening::Thread { id, .. } => match id.parse::<u64>() {
                Ok(talker) => self.go(Route::Chat(Mid::new(talker))),
                Err(_) => self.arrive_once(),
            },
            Opening::Account(_) => self.arrive_once(),
        }
    }

    fn arrive_once(&mut self) {
        if self.here().feeds.is_empty() {
            self.arrive();
        } else {
            skip_view();
        }
    }

    fn view_title(&self, view: ViewId) -> String {
        let Some(shown) = self.views.get(&view) else {
            return SERVICE.name.to_owned();
        };
        let feeds = shown.feeds.seen();
        match shown.nav.top() {
            Route::Video { bvid, .. } => feeds
                .find_video(bvid)
                .map_or_else(|| SERVICE.name.to_owned(), |video| video.title),
            Route::User { mid, .. } => feeds.spaces.ready(mid).map_or_else(
                || tr!("bilibili.user.title").to_string(),
                |space| space.owner.name.clone(),
            ),
            Route::Room(room) => feeds.rooms.ready(room).map_or_else(
                || tr!("bilibili.nav.live").to_string(),
                |info| info.title.clone(),
            ),
            Route::Search { query, .. } => query.clone(),
            Route::Dynamic(_) => tr!("bilibili.dynamics.title").to_string(),
            route => route.destination().map_or_else(
                || SERVICE.name.to_owned(),
                |destination| destination.label().to_string(),
            ),
        }
    }

    fn reachable_client(&self) -> bilibili_client::Client {
        self.first_linked()
            .map_or_else(|| self.service.guest(), |linked| linked.client.clone())
    }
}

impl Surface for Bili {
    fn service(&self) -> &'static Service {
        &SERVICE
    }

    fn start(&mut self) {
        self.start_playback();
        self.start_accounts();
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
                let unread = linked.map(|linked| *linked.unread).unwrap_or_default();
                Presence {
                    account: Some(saved.key.clone()),
                    name: saved.account.name.clone(),
                    picture: Some(saved.account.face.clone()).filter(|face| !face.is_empty()),
                    unread: Unread {
                        count: unread.replies + unread.likes,
                        mentions: unread.mentions,
                    },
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
        .filter(|key| self.service.find(key).is_some())
        .or_else(|| {
            self.views
                .get(&view)
                .and_then(|known| (*known.current).clone())
        })
        .or_else(|| self.first_linked().map(|linked| linked.key.clone()))
        .or_else(|| {
            self.service
                .accounts()
                .first()
                .map(|saved| saved.key.clone())
        });
        let known = self.ensure_view(view, account.clone());
        if let Some(entry) = self.views.get_mut(&view)
            && known
            && *entry.current != account
        {
            entry.current.set(account);
            entry.feeds.clear();
        }
        self.shown.changed();
        act_keyed(view, Bili::view_mut, move |bili: &mut Bili| {
            bili.open_here(opening.clone())
        });
    }

    fn close(&mut self, view: ViewId) {
        if *self.fullscreen == Some(view) {
            self.fullscreen.set(None);
        }
        if self.views.remove(&view).is_some() {
            self.shown.changed();
            self.announce();
        }
    }

    fn arrange(&mut self, view: ViewId, room: Room) {
        let Some(entry) = self.views.get_mut(&view) else {
            return;
        };
        let shown = matches!(room, Room::Shown(_));
        if let Room::Shown(size) = room
            && *entry.size != size
        {
            entry.size.set(size);
        }
        if *entry.shown != shown {
            entry.shown.set(shown);
            self.playing.changed();
        }
        if !shown {
            self.settle_fullscreen();
        }
    }

    fn view(&self, view: ViewId) -> Element {
        scope_keyed(view, Bili::view_mut, framed())
    }

    fn title(&self, view: ViewId) -> String {
        self.shown.read();
        self.view_title(view)
    }

    fn address(&self, view: ViewId) -> Option<Address> {
        let shown = self.views.get(&view)?;
        Some(Address::new(
            (*shown.current).clone(),
            shown.nav.top().address().url(),
        ))
    }

    fn account(&self, view: ViewId) -> Option<String> {
        (*self.views.get(&view)?.current).clone()
    }

    fn keepable(&self, view: ViewId) -> Option<Saved> {
        let shown = self.views.get(&view)?;
        let Route::Video { bvid, .. } = shown.nav.top() else {
            return None;
        };
        let video = shown.feeds.find_video(bvid)?;
        Some(saved_video(shown.current.as_deref(), &video))
    }

    fn can_go_back(&self, view: ViewId) -> bool {
        self.views
            .get(&view)
            .is_some_and(|shown| shown.nav.can_go_back())
    }

    fn back(&mut self, view: ViewId) {
        act_keyed(view, Bili::view_mut, Bili::back);
    }

    fn claims(&self, url: &str) -> bool {
        BiliAddress::parse(url).is_some()
    }

    fn inbox(&self) -> Vec<Thread> {
        self.shown.read();
        self.joined.read();
        self.links
            .iter()
            .flat_map(|linked| {
                linked
                    .conversations
                    .iter()
                    .filter(|conversation| conversation.is_user())
                    .map(|conversation| Thread {
                        service: SERVICE.slug,
                        account: linked.key.clone(),
                        id: conversation.talker.to_string(),
                        title: conversation
                            .name
                            .clone()
                            .unwrap_or_else(|| conversation.talker.to_string()),
                        picture: conversation.face.clone(),
                        preview: conversation
                            .last
                            .as_ref()
                            .map(|last| crate::pages::preview(&last.said))
                            .unwrap_or_default(),
                        at: conversation.at,
                        unread: conversation.unread,
                        muted: conversation.muted,
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn unread_threads(&self) -> u32 {
        self.shown.read();
        self.joined.read();
        self.links
            .iter()
            .flat_map(|linked| linked.conversations.iter())
            .filter(|conversation| {
                conversation.is_user() && conversation.unread > 0 && !conversation.muted
            })
            .count() as u32
    }

    fn alerts(&self) -> Vec<Alert> {
        self.alerted.read();
        self.alerts.iter().cloned().collect()
    }

    fn unlisted_alerts(&self) -> u32 {
        self.joined.read();
        self.links
            .iter()
            .map(|linked| {
                NoticeKind::ALL
                    .into_iter()
                    .map(|kind| linked.unread.of(kind))
                    .sum::<u32>()
            })
            .sum()
    }

    fn see_alerts(&mut self) {
        if self.alerts.mark_read(|_| true) {
            self.alerted.changed();
        }
        let keys: Vec<String> = self.links.iter().map(|linked| linked.key.clone()).collect();
        for key in &keys {
            self.list_notices(key);
        }
    }

    fn translates(&self) -> bool {
        true
    }

    fn find(&self, query: &str) -> Vec<Found> {
        let needle = query.trim().to_lowercase();
        let account = self.first_linked().map(|linked| linked.key.clone());
        let signed_in = account.is_some();
        let mut found: Vec<Found> = Destination::ALL
            .iter()
            .filter(|destination| signed_in || !destination.needs_account())
            .filter(|destination| {
                destination
                    .label()
                    .to_string()
                    .to_lowercase()
                    .contains(&needle)
            })
            .map(|destination| Found {
                service: SERVICE.slug,
                title: destination.label().to_string(),
                detail: SERVICE.name.to_owned(),
                picture: None,
                address: Address::new(account.clone(), destination.route().address().url()),
            })
            .collect();
        if !needle.is_empty() {
            found.push(Found {
                service: SERVICE.slug,
                title: tr!("bilibili.find.search", query = query.trim()).to_string(),
                detail: SERVICE.name.to_owned(),
                picture: None,
                address: Address::new(
                    account,
                    Route::Search {
                        query: query.trim().to_owned(),
                        kind: SearchKind::Videos,
                        order: SearchOrder::Relevance,
                    }
                    .address()
                    .url(),
                ),
            });
        }
        found
    }

    fn search(&self, query: &str) -> Vec<Searching> {
        let query = query.trim().to_owned();
        if query.is_empty() {
            return Vec::new();
        }
        let client = self.reachable_client();
        vec![Box::pin(async move {
            let source = Source::Search {
                query,
                kind: SearchKind::Videos,
                order: SearchOrder::Relevance,
            };
            match client.feed(source, None).await {
                Ok(listing) => listing
                    .entries
                    .iter()
                    .filter_map(|entry| match entry {
                        Entry::Video(video) => Some(found_video(video)),
                        _ => None,
                    })
                    .take(FOUND)
                    .collect(),
                Err(error) => {
                    tracing::debug!("bilibili search failed: {error}");
                    Vec::new()
                }
            }
        }) as Searching]
    }

    fn keep(&mut self, address: &Address, kept: bool) {
        let Some(BiliAddress::Video { bvid, .. }) = BiliAddress::parse(&address.url) else {
            return;
        };
        let client = address
            .account
            .as_deref()
            .and_then(|key| self.client_of(key))
            .or_else(|| self.first_linked().map(|linked| linked.client.clone()));
        let Some(client) = client else {
            return;
        };
        spawn(
            async move { client.watch_later(bvid.to_aid(), kept).await },
            |_: &mut Bili, done: bilibili_api::Result<()>| {
                skip_view();
                if let Err(error) = done {
                    tracing::warn!("failed to change bilibili Watch later: {error}");
                }
            },
        );
    }

    fn kept(&self) -> Vec<Keeping> {
        self.joined.read();
        self.links
            .iter()
            .map(|linked| {
                let client = linked.client.clone();
                let account = linked.key.clone();
                Box::pin(async move {
                    match client.feed(Source::WatchLater, None).await {
                        Ok(listing) => listing
                            .entries
                            .iter()
                            .filter_map(|entry| match entry {
                                Entry::Video(video) => Some(saved_video(Some(&account), video)),
                                _ => None,
                            })
                            .collect(),
                        Err(error) => {
                            tracing::debug!("failed to read bilibili Watch later: {error}");
                            Vec::new()
                        }
                    }
                }) as Keeping
            })
            .collect()
    }

    fn now(&self) -> Option<Element> {
        mini_player(self)
    }

    fn now_playing(&self) -> NowPlaying {
        Bili::now_playing(self)
    }

    fn steer(&mut self, order: Order) {
        Bili::steer(self, order);
    }

    fn forget(&mut self, account: &str) {
        self.forget_account(account);
    }

    fn closing(&mut self) {
        Bili::closing(self);
    }

    fn takes_over(&self) -> Option<ViewId> {
        *self.fullscreen
    }

    fn windowed(&mut self) {
        self.fullscreen.set(None);
    }
}
