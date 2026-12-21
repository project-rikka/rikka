use fanbox_api::{Address as FanboxAddress, Post};
use rikka_app::prelude::*;
use rikka_symbols::{IconFont, IconGlyph};
use social_kit::{
    Address, Alert, Connection, Found, Opening, Presence, Saved, Service, Unread, ViewId,
};
use social_surface::{Room, Searching, Surface};

use crate::brand;
use crate::desk::framed;
use crate::hub::{Bond, Fanbox};
use crate::nav::{Destination, Route};

pub(crate) static SERVICE: Service = Service {
    slug: "fanbox",
    name: "FANBOX",
    mark: IconGlyph::new(
        IconFont::MaterialSymbols,
        MaterialSymbol::VOLUNTEER_ACTIVISM.codepoint(),
    ),
    accent: brand::YELLOW,
    mark_background: brand::INK,
    signing: social_kit::Signing::Required,
};

const FOUND_CREATORS: usize = 8;

fn saved_post(account: &str, post: &Post) -> Saved {
    Saved {
        service: SERVICE.slug.to_owned(),
        address: Address::new(
            Some(account.to_owned()),
            FanboxAddress::Post {
                creator: Some(post.creator.clone()),
                id: post.id.clone(),
            }
            .url(),
        ),
        title: post.title.clone(),
        detail: post.author.name.clone(),
        picture: post.cover.clone(),
        at: post.published.as_millisecond(),
    }
}

impl Fanbox {
    fn open_here(&mut self, opening: Opening) {
        match opening {
            Opening::SignIn => self.add_account(),
            Opening::Address(address) => {
                if let Some(target) = FanboxAddress::parse(&address.url)
                    && self.client().is_some()
                {
                    self.open(Route::from_address(target));
                }
            }
            Opening::Account(_) | Opening::Thread { .. } => {
                if self.client().is_some() && self.here().feeds.is_empty() {
                    self.arrive();
                }
            }
        }
    }
}

impl Surface for Fanbox {
    fn service(&self) -> &'static Service {
        &SERVICE
    }

    fn start(&mut self) {
        self.start_accounts();
    }

    fn presences(&self) -> Vec<Presence> {
        self.saved
            .iter()
            .filter_map(|saved| {
                let linked = self.linked(&saved.key)?;
                let connection = match &*linked.bond {
                    Bond::Connected => Connection::Linked,
                    Bond::Checking => Connection::Connecting,
                    Bond::Unconnected | Bond::Failed(_) => Connection::Failed,
                };
                Some(Presence {
                    account: Some(saved.key.clone()),
                    name: saved.account.name.clone(),
                    picture: saved.account.avatar.clone(),
                    unread: Unread {
                        count: *linked.unread,
                        mentions: 0,
                    },
                    connection,
                })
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
        .filter(|key| self.family.find(key).is_some())
        .or_else(|| {
            self.views
                .get(&view)
                .and_then(|known| (*known.current).clone())
        })
        .or_else(|| self.first_connected().map(|linked| linked.key.clone()))
        .or_else(|| self.family.current().map(|saved| saved.key));
        let known = self.ensure_view(view, account.clone());
        if let Some(entry) = self.views.get_mut(&view)
            && known
            && *entry.current != account
        {
            entry.current.set(account);
            entry.feeds.clear();
        }
        self.shown.changed();
        act_keyed(view, Fanbox::view_mut, move |fanbox: &mut Fanbox| {
            fanbox.open_here(opening.clone());
        });
    }

    fn close(&mut self, view: ViewId) {
        if self.views.remove(&view).is_some() {
            self.shown.changed();
        }
    }

    fn arrange(&mut self, view: ViewId, room: Room) {
        if let (Some(view), Room::Shown(size)) = (self.views.get_mut(&view), room)
            && *view.size != size
        {
            view.size.set(size);
        }
    }

    fn view(&self, view: ViewId) -> Element {
        scope_keyed(view, Fanbox::view_mut, framed())
    }

    fn title(&self, view: ViewId) -> String {
        self.shown.read();
        let Some(shown) = self.views.get(&view) else {
            return SERVICE.name.to_owned();
        };
        let feeds = shown.feeds.seen();
        match shown.nav.top() {
            Route::Post { id, .. } => feeds
                .articles
                .ready(id)
                .map(|article| article.post.title.clone())
                .or_else(|| feeds.find_post(id).map(|post| post.title.clone()))
                .unwrap_or_else(|| tr!("fanbox.post.title").to_string()),
            Route::Creator { id, .. } => feeds
                .creators
                .ready(id)
                .map_or_else(|| id.clone(), |creator| creator.user.name.clone()),
            route => route.destination().map_or_else(
                || SERVICE.name.to_owned(),
                |destination| destination.label().to_string(),
            ),
        }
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
        let account = shown.current.as_deref()?;
        let Route::Post { id, .. } = shown.nav.top() else {
            return None;
        };
        let feeds = shown.feeds.seen();
        let post = feeds
            .articles
            .ready(id)
            .map(|article| article.post.clone())
            .or_else(|| feeds.find_post(id).map(|post| (*post).clone()))?;
        Some(saved_post(account, &post))
    }

    fn can_go_back(&self, view: ViewId) -> bool {
        self.views
            .get(&view)
            .is_some_and(|shown| shown.nav.can_go_back())
    }

    fn back(&mut self, view: ViewId) {
        act_keyed(view, Fanbox::view_mut, Fanbox::back);
    }

    fn claims(&self, url: &str) -> bool {
        FanboxAddress::parse(url).is_some()
    }

    fn alerts(&self) -> Vec<Alert> {
        self.alerted.read();
        self.alerts.iter().cloned().collect()
    }

    fn see_alerts(&mut self) {
        let keys: Vec<String> = self.links.iter().map(|linked| linked.key.clone()).collect();
        for key in &keys {
            self.see_notices(key);
        }
    }

    fn find(&self, query: &str) -> Vec<Found> {
        let Some(linked) = self.first_connected() else {
            return Vec::new();
        };
        let needle = query.trim().to_lowercase();
        let mut found: Vec<Found> = Destination::ALL
            .iter()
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
                address: Address::new(
                    Some(linked.key.clone()),
                    destination.route().address().url(),
                ),
            })
            .collect();
        if !needle.is_empty() {
            found.push(Found {
                service: SERVICE.slug,
                title: tr!("fanbox.find.search", query = query.trim()).to_string(),
                detail: SERVICE.name.to_owned(),
                picture: None,
                address: Address::new(
                    Some(linked.key.clone()),
                    FanboxAddress::Search(query.trim().to_owned()).url(),
                ),
            });
        }
        found
    }

    fn search(&self, query: &str) -> Vec<Searching> {
        let query = query.trim().to_owned();
        let Some(linked) = self.first_connected().filter(|_| !query.is_empty()) else {
            return Vec::new();
        };
        let client = linked.client.clone();
        let account = linked.key.clone();
        vec![Box::pin(async move {
            match client.search_creators(query, 0).await {
                Ok(found) => found
                    .creators
                    .iter()
                    .take(FOUND_CREATORS)
                    .map(|creator| Found {
                        service: SERVICE.slug,
                        title: creator.user.name.clone(),
                        detail: format!("@{}", creator.id),
                        picture: creator.user.icon.clone(),
                        address: Address::new(
                            Some(account.clone()),
                            FanboxAddress::Creator(creator.id.clone()).url(),
                        ),
                    })
                    .collect(),
                Err(error) => {
                    tracing::debug!("FANBOX creator search failed: {error}");
                    Vec::new()
                }
            }
        })]
    }

    fn forget(&mut self, account: &str) {
        self.family.forget(account);
    }
}
