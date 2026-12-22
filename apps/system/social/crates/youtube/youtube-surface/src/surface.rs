use std::collections::HashSet;

use rikka_app::prelude::*;
use rikka_symbols::{BrandSymbol, IconFont, IconGlyph};
use social_kit::{
    Address, Alert, Connection, Found, Opening, Presence, Saved, Service, Unread, ViewId,
};
use social_playback::{NowPlaying, Order};
use social_surface::{Keeping, Room, Searching, Surface};
use youtube_api::{PlaylistId, Target, Video, WATCH_LATER};

use crate::account::Session;
use crate::desk::{framed, mini_player};
use crate::nav::Place;
use crate::tube::{Details, Tube, TubeView};

pub(crate) static SERVICE: Service = Service {
    slug: "youtube",
    name: "YouTube",
    mark: IconGlyph::new(
        IconFont::FontAwesomeBrands,
        BrandSymbol::YOUTUBE.codepoint(),
    ),
    accent: 0xFF0033,
    mark_background: 0xFF0033,
    signing: social_kit::Signing::Optional,
};

const PICTURE: u32 = 320;
const AVATAR: u32 = 96;
const FOUND: usize = 8;
const REMEMBERED: usize = 5;

fn kept_from(video: &Video) -> Saved {
    Saved {
        service: SERVICE.slug.to_owned(),
        address: Address::new(None, video.id.watch_url()),
        title: video.title.clone(),
        detail: video
            .channel
            .as_ref()
            .map(|channel| channel.name.clone())
            .unwrap_or_default(),
        picture: video.thumbnails.fitting(PICTURE).map(str::to_owned),
        at: 0,
    }
}

fn found_from(video: &Video) -> Found {
    let kept = kept_from(video);
    Found {
        service: SERVICE.slug,
        title: kept.title,
        detail: kept.detail,
        picture: kept.picture,
        address: kept.address,
    }
}

impl Tube {
    fn open_here(&mut self, opening: Opening) {
        match opening {
            Opening::Address(address) => match Place::from_url(&address.url) {
                Some(place) => self.root(place),
                None if Target::from_url(&address.url).is_some() => self.open_link(&address.url),
                None => self.arrive(),
            },
            Opening::SignIn => self.sign_in(),
            Opening::Account(_) | Opening::Thread { .. } => self.arrive(),
        }
    }

    pub(crate) fn reopen_watch(&mut self) {
        let Some(video) = self.player.as_ref().map(|player| player.video.clone()) else {
            return;
        };
        self.opener.open(
            SERVICE.slug,
            Opening::Address(Address::new(None, video.id.watch_url())),
        );
    }

    fn video_of(&self, video: &youtube_api::VideoId) -> Option<Video> {
        if let Some(player) = self
            .player
            .as_ref()
            .filter(|player| &player.video.id == video)
        {
            return Some(player.video.clone());
        }
        match self.details.get(video) {
            Some(Details::Ready(watch)) => Some(Video {
                title: watch.title.clone(),
                channel: watch.owner.as_ref().map(|owner| owner.channel.clone()),
                ..Video::bare(video.clone(), youtube_api::Form::Regular)
            }),
            _ => None,
        }
    }

    fn place_title(&self, view: &TubeView) -> String {
        match view.nav.current() {
            Place::Home => tr!("youtube.nav.home").to_string(),
            Place::Explore(topic) => topic.label().to_string(),
            Place::Shorts => tr!("youtube.nav.shorts").to_string(),
            Place::Subscriptions => tr!("youtube.nav.subscriptions").to_string(),
            Place::History => tr!("youtube.nav.history").to_string(),
            Place::Playlists => tr!("youtube.nav.playlists").to_string(),
            Place::Downloads => tr!("youtube.nav.downloads").to_string(),
            Place::Settings => tr!("youtube.nav.settings").to_string(),
            Place::Search { query, .. } => query.clone(),
            Place::Watch { video, .. } => self
                .video_of(video)
                .map(|video| video.title)
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| SERVICE.name.to_owned()),
            Place::Channel { .. } | Place::Playlist(_) => SERVICE.name.to_owned(),
        }
    }
}

impl Surface for Tube {
    fn service(&self) -> &'static Service {
        &SERVICE
    }

    fn start(&mut self) {
        Tube::start(self);
    }

    fn presences(&self) -> Vec<Presence> {
        let Session::SignedIn { account, .. } = &self.session else {
            return Vec::new();
        };
        vec![Presence {
            account: None,
            name: account.name.clone(),
            picture: account.avatar.fitting(AVATAR).map(str::to_owned),
            unread: Unread {
                count: self.bell.unseen,
                ..Unread::default()
            },
            connection: Connection::Linked,
        }]
    }

    fn open(&mut self, view: ViewId, opening: Opening) {
        self.views.entry(view).or_insert_with(TubeView::new);
        act_keyed(view, Tube::view_mut, move |tube: &mut Tube| {
            tube.open_here(opening.clone());
        });
    }

    fn close(&mut self, view: ViewId) {
        if self.fullscreen == Some(view) {
            self.fullscreen = None;
        }
        self.views.remove(&view);
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.video.is_short())
            && self.shorts_view().is_none()
        {
            self.stop_player();
        }
        self.prune();
    }

    fn arrange(&mut self, view: ViewId, room: Room) {
        let Some(view) = self.views.get_mut(&view) else {
            return;
        };
        let shown = matches!(room, Room::Shown(_));
        if let Room::Shown(size) = room
            && *view.size != size
        {
            view.size.set(size);
        }
        if *view.shown != shown {
            view.shown.set(shown);
        }
        if !shown {
            self.settle_fullscreen();
        }
    }

    fn view(&self, view: ViewId) -> Element {
        scope_keyed(view, Tube::view_mut, framed())
    }

    fn title(&self, view: ViewId) -> String {
        self.views
            .get(&view)
            .map_or_else(|| SERVICE.name.to_owned(), |shown| self.place_title(shown))
    }

    fn address(&self, view: ViewId) -> Option<Address> {
        let shown = self.views.get(&view)?;
        Some(Address::new(None, shown.nav.current().url()))
    }

    fn account(&self, _: ViewId) -> Option<String> {
        None
    }

    fn keepable(&self, view: ViewId) -> Option<Saved> {
        let shown = self.views.get(&view)?;
        let Place::Watch { video, .. } = shown.nav.current() else {
            return None;
        };
        let video = self.video_of(video)?;
        Some(kept_from(&video))
    }

    fn can_go_back(&self, view: ViewId) -> bool {
        self.views
            .get(&view)
            .is_some_and(|shown| shown.nav.can_go_back())
    }

    fn back(&mut self, view: ViewId) {
        act_keyed(view, Tube::view_mut, Tube::back);
    }

    fn claims(&self, url: &str) -> bool {
        Place::from_url(url).is_some() || Target::from_url(url).is_some()
    }

    fn alerts(&self) -> Vec<Alert> {
        self.bell.alerts.iter().cloned().collect()
    }

    fn unlisted_alerts(&self) -> u32 {
        self.bell.unseen
    }

    fn see_alerts(&mut self) {
        if self.is_signed_in() {
            self.see_bell();
        }
    }

    fn alert_opened(&mut self, alert: &Alert) {
        self.notification_opened(&alert.id);
    }

    fn translates(&self) -> bool {
        true
    }

    fn find(&self, query: &str) -> Vec<Found> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut seen = HashSet::new();
        self.library
            .history()
            .iter()
            .filter(|watched| watched.video.title.to_lowercase().contains(&needle))
            .filter(|watched| seen.insert(watched.video.id.clone()))
            .take(REMEMBERED)
            .map(|watched| found_from(&watched.video))
            .chain(std::iter::once(Found {
                service: SERVICE.slug,
                title: tr!("youtube.find.search", query = query.trim()).to_string(),
                detail: SERVICE.name.to_owned(),
                picture: None,
                address: Address::new(
                    None,
                    Place::Search {
                        query: query.trim().to_owned(),
                        filter: None,
                    }
                    .url(),
                ),
            }))
            .collect()
    }

    fn search(&self, query: &str) -> Vec<Searching> {
        let query = query.trim().to_owned();
        if query.is_empty() {
            return Vec::new();
        }
        let youtube = self.youtube.clone();
        vec![Box::pin(async move {
            match youtube.search(&query, None).await {
                Ok(results) => results
                    .page
                    .videos()
                    .filter(|video| !video.is_short())
                    .take(FOUND)
                    .map(found_from)
                    .collect(),
                Err(error) => {
                    tracing::debug!("YouTube search failed: {error}");
                    Vec::new()
                }
            }
        })]
    }

    fn keep(&mut self, address: &Address, kept: bool) {
        let Some(Target::Video { id: video, .. }) = Target::from_url(&address.url) else {
            return;
        };
        if !self.is_signed_in() {
            return;
        }
        let youtube = self.youtube.clone();
        spawn(
            async move { youtube.watch_later(&video, kept).await },
            |_: &mut Tube, result: youtube_api::Result<()>| {
                skip_view();
                if let Err(error) = result {
                    tracing::warn!("failed to change Watch later: {error}");
                }
            },
        );
    }

    fn kept(&self) -> Vec<Keeping> {
        if !self.is_signed_in() {
            return Vec::new();
        }
        let youtube = self.youtube.clone();
        vec![Box::pin(async move {
            match youtube.playlist(&PlaylistId::new(WATCH_LATER)).await {
                Ok(page) => page.videos.videos().map(kept_from).collect(),
                Err(error) => {
                    tracing::debug!("failed to read Watch later: {error}");
                    Vec::new()
                }
            }
        }) as Keeping]
    }

    fn now(&self) -> Option<Element> {
        mini_player(self)
    }

    fn now_playing(&self) -> NowPlaying {
        Tube::now_playing(self)
    }

    fn steer(&mut self, order: Order) {
        Tube::steer(self, order);
    }

    fn forget(&mut self, _account: &str) {
        self.sign_out();
    }

    fn closing(&mut self) {
        Tube::closing(self);
    }

    fn takes_over(&self) -> Option<ViewId> {
        self.fullscreen
    }

    fn windowed(&mut self) {
        self.fullscreen = None;
    }
}
