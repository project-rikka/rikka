use pixiv_api::{
    Address as PixivAddress, Entry, Illust, Novel, Search, Source, Subject, User, Visibility, Work,
};
use rikka_app::prelude::*;
use rikka_symbols::{BrandSymbol, IconFont, IconGlyph};
use social_kit::{
    Address, Alert, Connection, Found, Opening, Presence, Saved, Service, Unread, ViewId,
};
use social_surface::{Keeping, Room, Searching, Surface};

use crate::brand;
use crate::desk::framed;
use crate::hub::Pixiv;
use crate::nav::{Destination, Route};

pub(crate) static SERVICE: Service = Service {
    slug: "pixiv",
    name: "pixiv",
    mark: IconGlyph::new(IconFont::FontAwesomeBrands, BrandSymbol::PIXIV.codepoint()),
    accent: brand::BLUE,
    mark_background: brand::BLUE,
    signing: social_kit::Signing::Required,
};

const FOUND_USERS: usize = 6;
const FOUND_TAGS: usize = 6;

fn saved_illust(account: &str, illust: &Illust) -> Saved {
    Saved {
        service: SERVICE.slug.to_owned(),
        address: Address::new(
            Some(account.to_owned()),
            PixivAddress::Illust(illust.id).url(),
        ),
        title: illust.title.clone(),
        detail: illust.user.name.clone(),
        picture: illust
            .cover()
            .and_then(|cover| cover.thumbnail())
            .map(str::to_owned),
        at: illust.created.as_millisecond(),
    }
}

fn saved_novel(account: &str, novel: &Novel) -> Saved {
    Saved {
        service: SERVICE.slug.to_owned(),
        address: Address::new(
            Some(account.to_owned()),
            PixivAddress::Novel(novel.id).url(),
        ),
        title: novel.title.clone(),
        detail: novel.user.name.clone(),
        picture: novel.cover.thumbnail().map(str::to_owned),
        at: novel.created.as_millisecond(),
    }
}

fn found_user(account: &str, user: &User) -> Found {
    Found {
        service: SERVICE.slug,
        title: user.name.clone(),
        detail: format!("@{}", user.account),
        picture: user.avatar.clone(),
        address: Address::new(Some(account.to_owned()), PixivAddress::User(user.id).url()),
    }
}

impl Pixiv {
    fn open_here(&mut self, opening: Opening) {
        match opening {
            Opening::SignIn => self.sign_in(),
            Opening::Address(address) => match PixivAddress::parse(&address.url) {
                Some(target) if self.here_linked().is_some() => self.open_address(target),
                _ => {}
            },
            Opening::Account(_) | Opening::Thread { .. } => {
                if self.here_linked().is_some() && self.here().feeds.is_empty() {
                    self.arrive();
                }
            }
        }
    }

    fn view_title(&self, view: ViewId) -> String {
        let Some(shown) = self.views.get(&view) else {
            return SERVICE.name.to_owned();
        };
        let me = shown
            .current
            .as_deref()
            .and_then(|key| self.linked(key))
            .map(|linked| linked.me.id);
        let route = shown.nav.top();
        let feeds = shown.feeds.seen();
        match route {
            Route::Illust(illust) => feeds.find_illust(*illust).map_or_else(
                || tr!("pixiv.work.title").to_string(),
                |illust| illust.title.clone(),
            ),
            Route::Novel(novel) => feeds.find_novel(*novel).map_or_else(
                || tr!("pixiv.novel.title").to_string(),
                |novel| novel.title.clone(),
            ),
            Route::User { user, .. } => feeds.profiles.ready(user).map_or_else(
                || tr!("pixiv.user.title").to_string(),
                |profile| profile.user.name.clone(),
            ),
            Route::Search(search) => search.word.clone(),
            Route::People(word) => word.clone(),
            Route::IllustSeries { .. } | Route::NovelSeries(_) => {
                tr!("pixiv.series.title").to_string()
            }
            route => route.destination(me).map_or_else(
                || SERVICE.name.to_owned(),
                |destination| destination.label().to_string(),
            ),
        }
    }
}

impl Surface for Pixiv {
    fn service(&self) -> &'static Service {
        &SERVICE
    }

    fn start(&mut self) {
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
                Presence {
                    account: Some(saved.key.clone()),
                    name: saved.account.name.clone(),
                    picture: saved.account.avatar.clone(),
                    unread: Unread {
                        count: linked.map_or(0, |linked| *linked.unread),
                        mentions: 0,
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
        .filter(|key| self.family.find(key).is_some())
        .or_else(|| {
            self.views
                .get(&view)
                .and_then(|known| (*known.current).clone())
        })
        .or_else(|| self.first_linked().map(|linked| linked.key.clone()))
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
        act_keyed(view, Pixiv::view_mut, move |pixiv: &mut Pixiv| {
            pixiv.open_here(opening.clone());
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
        scope_keyed(view, Pixiv::view_mut, framed())
    }

    fn title(&self, view: ViewId) -> String {
        self.shown.read();
        self.view_title(view)
    }

    fn address(&self, view: ViewId) -> Option<Address> {
        let shown = self.views.get(&view)?;
        let account = (*shown.current).clone();
        let me = account
            .as_deref()
            .and_then(|key| self.linked(key))
            .map(|linked| linked.me.id);
        Some(Address::new(account, shown.nav.top().address(me).url()))
    }

    fn account(&self, view: ViewId) -> Option<String> {
        (*self.views.get(&view)?.current).clone()
    }

    fn keepable(&self, view: ViewId) -> Option<Saved> {
        let shown = self.views.get(&view)?;
        let account = shown.current.as_deref()?;
        let feeds = shown.feeds.seen();
        match shown.nav.top() {
            Route::Illust(illust) => feeds
                .find_illust(*illust)
                .map(|illust| saved_illust(account, &illust)),
            Route::Novel(novel) => feeds
                .find_novel(*novel)
                .map(|novel| saved_novel(account, &novel)),
            _ => None,
        }
    }

    fn can_go_back(&self, view: ViewId) -> bool {
        self.views
            .get(&view)
            .is_some_and(|shown| shown.nav.can_go_back())
    }

    fn back(&mut self, view: ViewId) {
        act_keyed(view, Pixiv::view_mut, Pixiv::back);
    }

    fn claims(&self, url: &str) -> bool {
        PixivAddress::parse(url).is_some()
    }

    fn alerts(&self) -> Vec<Alert> {
        self.alerted.read();
        self.alerts.iter().cloned().collect()
    }

    fn see_alerts(&mut self) {
        self.read_every_notice();
    }

    fn find(&self, query: &str) -> Vec<Found> {
        let Some(linked) = self.first_linked() else {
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
            .filter_map(|destination| {
                let route = destination.route(Work::Illust, Some(linked.me.id))?;
                Some(Found {
                    service: SERVICE.slug,
                    title: destination.label().to_string(),
                    detail: SERVICE.name.to_owned(),
                    picture: None,
                    address: Address::new(
                        Some(linked.key.clone()),
                        route.address(Some(linked.me.id)).url(),
                    ),
                })
            })
            .collect();
        if !needle.is_empty() {
            for work in [Work::Illust, Work::Novel] {
                found.push(Found {
                    service: SERVICE.slug,
                    title: tr!("pixiv.find.search", query = query.trim()).to_string(),
                    detail: crate::pages::work_label(work).to_string(),
                    picture: None,
                    address: Address::new(
                        Some(linked.key.clone()),
                        Route::Search(Search::new(query.trim(), work))
                            .address(None)
                            .url(),
                    ),
                });
            }
        }
        found
    }

    fn search(&self, query: &str) -> Vec<Searching> {
        let query = query.trim().to_owned();
        let Some(linked) = self.first_linked().filter(|_| !query.is_empty()) else {
            return Vec::new();
        };
        let users = {
            let client = linked.client.clone();
            let account = linked.key.clone();
            let query = query.clone();
            Box::pin(async move {
                match client.feed(Source::People(query), None).await {
                    Ok(listing) => listing
                        .page
                        .items
                        .iter()
                        .filter_map(|entry| match entry {
                            Entry::User(preview) => Some(found_user(&account, &preview.user)),
                            _ => None,
                        })
                        .take(FOUND_USERS)
                        .collect(),
                    Err(error) => {
                        tracing::debug!("pixiv user search failed: {error}");
                        Vec::new()
                    }
                }
            }) as Searching
        };
        let tags = {
            let client = linked.client.clone();
            let account = linked.key.clone();
            Box::pin(async move {
                match client.autocomplete(query).await {
                    Ok(tags) => tags
                        .iter()
                        .take(FOUND_TAGS)
                        .map(|tag| Found {
                            service: SERVICE.slug,
                            title: format!("#{}", tag.name),
                            detail: tag
                                .translated
                                .clone()
                                .unwrap_or_else(|| SERVICE.name.to_owned()),
                            picture: None,
                            address: Address::new(
                                Some(account.clone()),
                                PixivAddress::Search {
                                    word: tag.name.clone(),
                                    work: Work::Illust,
                                }
                                .url(),
                            ),
                        })
                        .collect(),
                    Err(error) => {
                        tracing::debug!("pixiv tag search failed: {error}");
                        Vec::new()
                    }
                }
            }) as Searching
        };
        vec![tags, users]
    }

    fn keep(&mut self, address: &Address, kept: bool) {
        let subject = match PixivAddress::parse(&address.url) {
            Some(PixivAddress::Illust(illust)) => Subject::Illust(illust),
            Some(PixivAddress::Novel(novel)) => Subject::Novel(novel),
            _ => return,
        };
        let key = address
            .account
            .clone()
            .or_else(|| self.first_linked().map(|linked| linked.key.clone()));
        if let Some(key) = key {
            self.bookmark_as(key, subject, kept, Visibility::Public, Vec::new());
        }
    }

    fn kept(&self) -> Vec<Keeping> {
        self.joined.read();
        self.links
            .iter()
            .flat_map(|linked| {
                [Work::Illust, Work::Novel].map(|work| {
                    let client = linked.client.clone();
                    let account = linked.key.clone();
                    let me = linked.me.id;
                    Box::pin(async move {
                        let source = Source::Bookmarks {
                            user: me,
                            work,
                            visibility: Visibility::Public,
                            tag: None,
                        };
                        match client.feed(source, None).await {
                            Ok(listing) => listing
                                .page
                                .items
                                .iter()
                                .filter_map(|entry| match entry {
                                    Entry::Illust(illust) => Some(saved_illust(&account, illust)),
                                    Entry::Novel(novel) => Some(saved_novel(&account, novel)),
                                    Entry::User(_) => None,
                                })
                                .collect(),
                            Err(error) => {
                                tracing::debug!("failed to read pixiv bookmarks: {error}");
                                Vec::new()
                            }
                        }
                    }) as Keeping
                })
            })
            .collect()
    }

    fn forget(&mut self, account: &str) {
        self.family.forget(account);
    }
}
