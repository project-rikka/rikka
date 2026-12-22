use discord_core::{ChannelId, ChannelKind, Draft, Link, unwatched};
use rikka_app::prelude::*;
use rikka_symbols::{BrandSymbol, IconFont, IconGlyph};
use social_kit::{
    Address, Alert, Connection, Found, Opening, Presence, Saved, Service, ShareTarget, SharedLink,
    Thread, Unread, ViewId,
};
use social_playback::{NowPlaying, Order, leading};
use social_surface::{Room, Surface};

use crate::account::{LinkedAccount, Location, Scope};
use crate::chat::{Chat, DiscordView};
use crate::desk::place_title;
use crate::finding;
use crate::finding::Goal;

pub static SERVICE: Service = Service {
    slug: "discord",
    name: "Discord",
    mark: IconGlyph::new(
        IconFont::FontAwesomeBrands,
        BrandSymbol::DISCORD.codepoint(),
    ),
    accent: 0x5865F2,
    mark_background: 0x5865F2,
    signing: social_kit::Signing::Required,
};

pub(crate) const PICTURE: u32 = 96;
const PREVIEW: usize = 120;
const SHARE_TARGETS: usize = 20;

fn excerpt(text: &str) -> String {
    rikka_format::truncate(text.lines().next().unwrap_or_default(), PREVIEW).into_owned()
}

fn direct_picture(linked: &LinkedAccount, channel: &discord_core::Channel) -> Option<String> {
    if let Some(icon) = &channel.icon {
        return Some(icon.url_for_size(PICTURE));
    }
    let user = linked.user(channel.recipients.first()?)?;
    user.avatar
        .as_ref()
        .map(|picture| picture.url_for_size(PICTURE))
}

fn goal_picture(linked: &LinkedAccount, goal: &Goal) -> Option<String> {
    let picture = match goal {
        Goal::Space(space) => linked.space(space)?.icon.as_ref()?,
        Goal::Channel(Some(space), _) => linked.space(space)?.icon.as_ref()?,
        Goal::Channel(None, channel) => return direct_picture(linked, linked.channel(channel)?),
        Goal::User(user) => linked.user(user)?.avatar.as_ref()?,
    };
    Some(picture.url_for_size(PICTURE))
}

pub(crate) fn location_url(location: &Location) -> String {
    match (&location.scope, location.channel) {
        (Scope::Home, None) => Link::Home,
        (Scope::Home, Some(channel)) => Link::Direct(channel),
        (Scope::Space(space), None) => Link::Space(*space),
        (Scope::Space(space), Some(channel)) => Link::Channel {
            space: *space,
            channel,
        },
    }
    .url()
}

impl Chat {
    fn open_here(&mut self, opening: Opening) {
        match opening {
            Opening::Account(_) => {
                if self.current().is_some() {
                    self.arrive();
                }
            }
            Opening::Address(address) => match Link::parse(&address.url) {
                Some(link) => self.follow(link),
                None => self.arrive(),
            },
            Opening::Thread { id, .. } => {
                self.here_mut().thread.set(true);
                if let Ok(channel) = id.parse::<u64>() {
                    self.open_dm(channel.into());
                }
            }
            Opening::SignIn => self.add_account(),
        }
    }

    pub fn follow(&mut self, link: Link) {
        match link {
            Link::Home => self.open_friends(),
            Link::Direct(channel) => self.open_dm(channel),
            Link::Space(space) => self.open_space(&space),
            Link::Channel { channel, .. } => self.open_channel(&channel),
            Link::Invite(code) => {
                self.close_overlays();
                self.here_mut().space_sheet.invited_with(code.as_str());
            }
            Link::User(user) => {
                if let Some(key) = self.current_key().map(str::to_owned) {
                    self.message_user(&key, &user);
                }
            }
        }
    }

    pub fn follow_url(&mut self, url: &str) {
        match Link::parse(url) {
            Some(link) => self.follow(link),
            None => self.opener.follow(url),
        }
    }

    pub fn is_thread(&self) -> bool {
        *self.here().thread
    }

    fn view_location(&self, view: &DiscordView) -> Option<(String, Location)> {
        let key = view.current.as_deref()?;
        let location = view
            .places
            .get(key)
            .map_or_else(Location::home, |navigation| navigation.location().clone());
        Some((key.to_owned(), location))
    }

    fn leading_view(&self) -> Option<ViewId> {
        leading(
            self.views
                .iter()
                .filter_map(|(id, view)| view.conversation.media.contender(*id)),
        )
    }

    fn threads_of(&self, linked: &LinkedAccount) -> Vec<Thread> {
        linked
            .directs()
            .into_iter()
            .map(|channel| {
                let last = linked
                    .timeline(&channel.id)
                    .and_then(|timeline| timeline.messages().last().cloned());
                Thread {
                    service: SERVICE.slug,
                    account: linked.key().to_owned(),
                    id: channel.id.get().to_string(),
                    title: linked.channel_title(channel),
                    picture: direct_picture(linked, channel),
                    preview: last
                        .as_ref()
                        .map(|message| excerpt(&message.plain_text()))
                        .unwrap_or_default(),
                    at: last
                        .as_ref()
                        .map(|message| message.at)
                        .or(channel.last_activity)
                        .unwrap_or_default(),
                    unread: match linked.unseen(&channel.id) {
                        unseen if unseen.mentions > 0 => unseen.mentions,
                        unseen => u32::from(unseen.unread),
                    },
                    muted: channel.muted,
                }
            })
            .collect()
    }
}

impl Surface for Chat {
    fn service(&self) -> &'static Service {
        &SERVICE
    }

    fn start(&mut self) {
        Chat::start(self);
    }

    fn presences(&self) -> Vec<Presence> {
        self.accounts
            .all()
            .iter()
            .map(|saved| {
                let linked = self.linked(&saved.key);
                let connection = match (linked, self.connection_error(&saved.key)) {
                    (Some(_), _) => Connection::Linked,
                    (None, Some(_)) => Connection::Failed,
                    (None, None) => Connection::Connecting,
                };
                let unread = linked.map_or(Unread::default(), |linked| {
                    let directs = linked.directs_unseen();
                    let spaces: u32 = linked
                        .rail()
                        .iter()
                        .flat_map(|item| match item {
                            discord_core::RailItem::Space(space) => vec![space.id],
                            discord_core::RailItem::Folder { spaces, .. } => {
                                spaces.iter().map(|space| space.id).collect()
                            }
                        })
                        .map(|space| linked.space_unseen(&space).mentions)
                        .sum();
                    Unread {
                        count: u32::from(directs.unread) + directs.mentions + spaces,
                        mentions: directs.mentions + spaces,
                    }
                });
                Presence {
                    account: Some(saved.key.clone()),
                    name: saved.account.name.clone(),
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
        .filter(|key| self.accounts.find(key).is_some());
        let linked = self.links().first().map(|linked| linked.key().to_owned());
        let waiting = self
            .accounts
            .current()
            .or_else(|| self.accounts.all().first())
            .map(|saved| saved.key.clone());
        let shown = account.clone().or(linked);
        let signing = matches!(opening, Opening::SignIn);
        let entry = self.views.entry(view).or_insert_with(|| {
            let mut fresh = DiscordView::new(shown.clone(), self.opener.clone());
            if shown.is_none() && !signing {
                fresh.pending_account.set(waiting);
            }
            fresh
        });
        if let Some(account) = account
            && entry.current.as_deref() != Some(account.as_str())
        {
            entry.current.set(Some(account));
        }
        self.shown.changed();
        act_keyed(view, Chat::view_mut, move |chat: &mut Chat| {
            chat.open_here(opening.clone());
        });
    }

    fn close(&mut self, view: ViewId) {
        if self.views.remove(&view).is_some() {
            self.shown.changed();
            self.opener.playback_changed(SERVICE.slug);
        }
    }

    fn arrange(&mut self, view: ViewId, room: Room) {
        if let (Some(view), Room::Shown(size)) = (self.views.get_mut(&view), room) {
            view.resized(size.width);
        }
    }

    fn view(&self, view: ViewId) -> Element {
        scope_keyed(view, Chat::view_mut, (self.rendering.desk)())
    }

    fn title(&self, view: ViewId) -> String {
        self.shown.read();
        let Some(shown) = self.views.get(&view) else {
            return SERVICE.name.to_owned();
        };
        if shown.settings.is_open() {
            return tr!("discord.settings.title").to_string();
        }
        match self.view_location(shown) {
            Some((key, location)) => match self.linked(&key) {
                Some(linked) => place_title(linked, &location),
                None => SERVICE.name.to_owned(),
            },
            None => SERVICE.name.to_owned(),
        }
    }

    fn address(&self, view: ViewId) -> Option<Address> {
        let shown = self.views.get(&view)?;
        let (key, location) = self.view_location(shown)?;
        Some(Address::new(Some(key), location_url(&location)))
    }

    fn account(&self, view: ViewId) -> Option<String> {
        (*self.views.get(&view)?.current).clone()
    }

    fn keepable(&self, view: ViewId) -> Option<Saved> {
        let shown = self.views.get(&view)?;
        let (key, location) = self.view_location(shown)?;
        let linked = self.linked(&key)?;
        let channel = linked.channel(location.channel.as_ref()?)?;
        Some(Saved {
            service: SERVICE.slug.to_owned(),
            address: Address::new(Some(key.clone()), location_url(&location)),
            title: place_title(linked, &location),
            detail: linked.account().name.clone(),
            picture: match channel.space {
                Some(space) => linked
                    .space(&space)
                    .and_then(|space| space.icon.as_ref())
                    .map(|icon| icon.url_for_size(PICTURE)),
                None => direct_picture(linked, channel),
            },
            at: 0,
        })
    }

    fn can_go_back(&self, _view: ViewId) -> bool {
        false
    }

    fn back(&mut self, _view: ViewId) {}

    fn claims(&self, url: &str) -> bool {
        Link::parse(url).is_some()
    }

    fn inbox(&self) -> Vec<Thread> {
        self.links()
            .iter()
            .flat_map(|linked| self.threads_of(linked))
            .collect()
    }

    fn unread_threads(&self) -> u32 {
        self.links()
            .iter()
            .flat_map(|linked| {
                linked.directs().into_iter().filter(|channel| {
                    let unseen = linked.unseen(&channel.id);
                    !channel.muted && (unseen.mentions > 0 || unseen.unread)
                })
            })
            .count() as u32
    }

    fn alerts(&self) -> Vec<Alert> {
        self.alerted.read();
        self.alerts
            .iter()
            .map(|alert| {
                let mut alert = alert.clone();
                alert.unread = alert.unread && !self.read_in_channel(&alert);
                alert
            })
            .collect()
    }

    fn see_alerts(&mut self) {
        if self.alerts.mark_read(|_| true) {
            self.alerted.changed();
        }
    }

    fn translates(&self) -> bool {
        true
    }

    fn find(&self, query: &str) -> Vec<Found> {
        self.links()
            .iter()
            .flat_map(|linked| {
                finding::search(linked, query).into_iter().map(move |hit| {
                    let picture = goal_picture(linked, &hit.goal);
                    let url = match hit.goal {
                        Goal::Space(space) => location_url(&Location {
                            scope: Scope::Space(space),
                            channel: None,
                        }),
                        Goal::Channel(space, channel) => {
                            crate::chat::alerts::channel_url(space.as_ref(), &channel)
                        }
                        Goal::User(user) => Link::User(user).url(),
                    };
                    Found {
                        service: SERVICE.slug,
                        title: hit.name,
                        detail: hit.within.unwrap_or_else(|| linked.account().name.clone()),
                        picture,
                        address: Address::new(Some(linked.key().to_owned()), url),
                    }
                })
            })
            .collect()
    }

    fn share_targets(&self) -> Vec<ShareTarget> {
        let mut targets: Vec<ShareTarget> = Vec::new();
        for linked in self.links() {
            let mut threads = self.threads_of(linked);
            social_kit::newest_first(&mut threads);
            targets.extend(
                threads
                    .into_iter()
                    .take(SHARE_TARGETS)
                    .map(|thread| ShareTarget {
                        service: SERVICE.slug,
                        account: thread.account,
                        id: thread.id,
                        title: thread.title,
                        detail: linked.account().name.clone(),
                        picture: thread.picture,
                    }),
            );
        }
        targets
    }

    fn share(&mut self, target: &ShareTarget, shared: &SharedLink) -> Option<Opening> {
        let linked = self.linked(&target.account)?;
        let channel: ChannelId = target.id.parse::<u64>().ok()?.into();
        if linked
            .channel(&channel)
            .is_none_or(|known| !known.kind.holds_messages() || known.kind == ChannelKind::Forum)
        {
            return None;
        }
        let client = linked.client().clone();
        let draft = Draft {
            nonce: client.mint(),
            text: shared.url.clone(),
            reply: None,
            uploads: Vec::new(),
            stickers: Vec::new(),
            silent: false,
        };
        spawn(
            async move { client.send(&channel, draft, unwatched()).await },
            |chat: &mut Chat, sent: discord_core::Result<discord_core::Message>| {
                if let Err(error) = sent {
                    chat.trouble.set(Some(error.to_string()));
                }
            },
        );
        None
    }

    fn forget(&mut self, account: &str) {
        let key = account.to_owned();
        if let Some(linked) = self.linked(&key) {
            let client = linked.client().clone();
            spawn(
                async move { client.sign_out().await },
                |result: discord_core::Result<()>| {
                    if let Err(error) = result {
                        tracing::warn!("failed to sign out of Discord remotely: {error}");
                    }
                    skip_view();
                },
            );
        }
        Chat::forget(self, &key);
    }

    fn quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
    }

    fn focused(&mut self, focused: bool) {
        Chat::focused(self, focused);
    }

    fn now(&self) -> Option<Element> {
        (self.rendering.call_strip)(self)
    }

    fn now_playing(&self) -> NowPlaying {
        self.leading_view()
            .and_then(|view| self.views.get(&view)?.conversation.media.clip())
            .map(NowPlaying::from)
            .unwrap_or_default()
    }

    fn steer(&mut self, order: Order) {
        if let Some(leading) = self.leading_view()
            && let Some(view) = self.views.get_mut(&leading)
        {
            view.conversation.media.steer(order);
        }
    }

    fn takes_over(&self) -> Option<ViewId> {
        None
    }

    fn windowed(&mut self) {}
}
