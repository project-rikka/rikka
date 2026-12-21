use std::time::Duration;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_kit::{Address, Alert, AlertKind, Alerts};
use youtube_api::{Notification, Notifications};

use crate::pictures::{framed, round};
use crate::surface::SERVICE;
use crate::tube::Tube;

const POLL: &str = "youtube-bell-poll";
const COUNT: &str = "youtube-bell-count";
const LIST: &str = "youtube-bell-list";
const MORE: &str = "youtube-bell-more";
const PERIOD: Duration = Duration::from_secs(120);
const KEPT: usize = 200;
const ACCOUNT: &str = "";
const SERVICE_HOME: &str = "https://www.youtube.com/";
const ALERT_PICTURE: u32 = 96;
const BUTTON: &str = "youtube-bell";
const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 560.0;
const FACE: f32 = 40.0;
const DOT: f32 = 6.0;
const THUMB_WIDTH: f32 = 86.0;
const THUMB_HEIGHT: f32 = 48.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Listing {
    Unlisted,
    Loading,
    Listed,
    Failed,
}

pub(crate) struct Bell {
    pub(crate) unseen: u32,
    pub(crate) listing: Listing,
    pub(crate) items: Vec<Notification>,
    pub(crate) continuation: Option<String>,
    pub(crate) growing: bool,
    pub(crate) alerts: Alerts,
}

impl Bell {
    pub(crate) fn new() -> Bell {
        Bell {
            unseen: 0,
            listing: Listing::Unlisted,
            items: Vec::new(),
            continuation: None,
            growing: false,
            alerts: Alerts::new(KEPT),
        }
    }

    fn alert(item: &Notification, at: i64, unread: bool) -> Alert {
        Alert {
            service: SERVICE.slug,
            account: ACCOUNT.to_owned(),
            id: item.id.clone(),
            kind: AlertKind::Upload,
            title: item.message.clone(),
            body: String::new(),
            picture: item.face.fitting(ALERT_PICTURE).map(str::to_owned),
            at,
            unread,
            address: Address::new(
                None,
                item.url.clone().unwrap_or_else(|| SERVICE_HOME.to_owned()),
            ),
        }
    }

    fn adopt(&mut self, items: &[Notification], unread: u32, mut previous: i64) {
        let now = rikka_types::unix_millis().cast_signed();
        for (index, item) in items.iter().enumerate() {
            let at = match self.alerts.get(ACCOUNT, &item.id) {
                Some(known) => known.at,
                None => item
                    .age
                    .map_or(previous, |age| {
                        now - i64::try_from(age.as_millis()).unwrap_or(i64::MAX)
                    })
                    .min(previous - 1),
            };
            previous = at;
            self.alerts
                .push(Bell::alert(item, at, index < unread as usize));
        }
    }

    fn read_all(&mut self) -> bool {
        self.alerts.mark_read(|_| true)
    }

    fn oldest(&self) -> i64 {
        self.items
            .last()
            .and_then(|item| self.alerts.get(ACCOUNT, &item.id))
            .map_or_else(
                || rikka_types::unix_millis().cast_signed(),
                |alert| alert.at,
            )
    }
}

impl Tube {
    pub(crate) fn start_bell(&mut self) {
        self.bell = Bell::new();
        unscoped(|| {
            cancel(COUNT);
            cancel(LIST);
            cancel(MORE);
            every_keyed(POLL, PERIOD, |tube: &mut Tube| {
                skip_view();
                tube.poll_bell();
            });
        });
        self.poll_bell();
    }

    pub(crate) fn stop_bell(&mut self) {
        self.bell = Bell::new();
        unscoped(|| {
            cancel(POLL);
            cancel(COUNT);
            cancel(LIST);
            cancel(MORE);
        });
    }

    fn poll_bell(&mut self) {
        if !self.is_signed_in() {
            return;
        }
        let youtube = self.youtube.clone();
        unscoped(|| {
            spawn_keyed(
                COUNT,
                async move { youtube.unseen_notifications().await },
                |tube: &mut Tube, counted: youtube_api::Result<u32>| match counted {
                    Ok(unseen) => tube.bell_counted(unseen),
                    Err(error) => {
                        skip_view();
                        tracing::debug!("failed to read YouTube's unseen notifications: {error}");
                    }
                },
            );
        });
    }

    fn bell_counted(&mut self, unseen: u32) {
        if !self.is_signed_in() || self.bell.listing == Listing::Loading {
            skip_view();
            return;
        }
        let before = self.bell.unseen;
        self.bell.unseen = unseen;
        let seen_elsewhere = before > 0 && unseen == 0 && self.bell.read_all();
        if unseen == 0 && self.bell.listing == Listing::Unlisted {
            self.list_bell();
        }
        if before == unseen && !seen_elsewhere {
            skip_view();
        }
    }

    pub(crate) fn see_bell(&mut self) {
        self.bell.read_all();
        let stale = matches!(self.bell.listing, Listing::Unlisted | Listing::Failed);
        if self.bell.unseen > 0 || stale {
            self.list_bell();
        }
    }

    fn list_bell(&mut self) {
        if !self.is_signed_in() || self.bell.listing == Listing::Loading {
            return;
        }
        let unseen = std::mem::take(&mut self.bell.unseen);
        self.bell.listing = Listing::Loading;
        self.bell.growing = false;
        let youtube = self.youtube.clone();
        unscoped(|| {
            cancel(MORE);
            spawn_keyed(
                LIST,
                async move { youtube.notifications(None).await },
                move |tube: &mut Tube, listed: youtube_api::Result<Notifications>| {
                    tube.bell_listed(unseen, listed);
                },
            );
        });
    }

    fn bell_listed(&mut self, unseen: u32, listed: youtube_api::Result<Notifications>) {
        match listed {
            Ok(listed) => {
                let now = rikka_types::unix_millis().cast_signed();
                self.bell.adopt(&listed.items, unseen, now + 1);
                if self.views.values().any(|view| view.bell_open) {
                    self.bell.read_all();
                }
                self.bell.items = listed.items;
                self.bell.continuation = listed.continuation;
                self.bell.listing = Listing::Listed;
            }
            Err(error) => {
                tracing::warn!("failed to read YouTube notifications: {error}");
                self.bell.unseen = self.bell.unseen.max(unseen);
                self.bell.listing = Listing::Failed;
            }
        }
    }

    pub(crate) fn grow_bell(&mut self) {
        let Some(token) = self
            .bell
            .continuation
            .clone()
            .filter(|_| !self.bell.growing)
        else {
            skip_view();
            return;
        };
        self.bell.growing = true;
        let youtube = self.youtube.clone();
        unscoped(|| {
            spawn_keyed(
                MORE,
                async move { youtube.notifications(Some(&token)).await },
                |tube: &mut Tube, listed: youtube_api::Result<Notifications>| {
                    tube.bell.growing = false;
                    match listed {
                        Ok(listed) => {
                            let oldest = tube.bell.oldest();
                            tube.bell.adopt(&listed.items, 0, oldest);
                            tube.bell.items.extend(listed.items);
                            tube.bell.continuation = listed.continuation;
                        }
                        Err(error) => {
                            tracing::warn!("failed to read more YouTube notifications: {error}");
                        }
                    }
                },
            );
        });
    }

    pub(crate) fn toggle_bell(&mut self) {
        let open = !self.here().bell_open;
        self.here_mut().bell_open = open;
        if open {
            self.see_bell();
        }
    }

    pub(crate) fn close_bell(&mut self) {
        self.here_mut().bell_open = false;
    }

    pub(crate) fn open_notification(&mut self, id: &str) {
        self.here_mut().bell_open = false;
        let url = self.notification_opened(id);
        match url {
            Some(url) => self.open_link(&url),
            None => skip_view(),
        }
    }

    pub(crate) fn notification_opened(&mut self, id: &str) -> Option<String> {
        let item = self.bell.items.iter_mut().find(|item| item.id == id)?;
        let opening = item.opening.clone().filter(|_| !item.read);
        item.read = true;
        let url = item.url.clone();
        self.bell.alerts.mark_read(|alert| alert.id == id);
        if let Some(opening) = opening {
            let youtube = self.youtube.clone();
            unscoped(|| {
                spawn(
                    async move { youtube.notification_opened(&opening).await },
                    |_: &mut Tube, recorded: youtube_api::Result<()>| {
                        skip_view();
                        if let Err(error) = recorded {
                            tracing::debug!("failed to mark a YouTube notification read: {error}");
                        }
                    },
                );
            });
        }
        url
    }
}

pub(crate) fn button_of(tube: &Tube) -> Element {
    let glyph = icon(MaterialSymbol::NOTIFICATIONS).extent(Length::px(20.0));
    let unseen = tube.bell.unseen;
    let marked = match unseen {
        0 => glyph.any(),
        count => badged(glyph, count_badge(count).tint(palette().danger)),
    };
    button(marked)
        .ghost()
        .icon_only()
        .small()
        .on_press(|tube: &mut Tube| tube.toggle_bell())
        .tooltip(tr!("youtube.bell.title"))
        .build()
        .keyed(BUTTON)
}

pub(crate) fn panel(tube: &Tube) -> Option<Element> {
    if !tube.here().bell_open || !tube.is_signed_in() {
        return None;
    }
    let bell = &tube.bell;
    let body = match &bell.listing {
        Listing::Unlisted | Listing::Loading => {
            motion::swap("loading", container(spinner()).center().fill())
        }
        Listing::Failed => motion::swap(
            "failed",
            status_page(MaterialSymbol::ERROR, tr!("youtube.bell.failed"))
                .tint(palette().danger)
                .fill(),
        ),
        Listing::Listed if bell.items.is_empty() => motion::swap(
            "empty",
            status_page(MaterialSymbol::NOTIFICATIONS, tr!("youtube.bell.empty")).fill(),
        ),
        Listing::Listed => {
            let mut rows: Vec<Element> = bell.items.iter().map(line).collect();
            if bell.continuation.is_some() {
                rows.push(
                    container(
                        button(text(tr!("youtube.bell.more")))
                            .ghost()
                            .small()
                            .enabled(!bell.growing)
                            .on_press(|tube: &mut Tube| tube.grow_bell()),
                    )
                    .center()
                    .padding(Inset::all(Space::SNUG))
                    .fill_width()
                    .any(),
                );
            }
            motion::swap("rows", scrollable(column_of(rows).fill_width()).fill())
        }
    };
    Some(
        popover(
            column! {
                text(tr!("youtube.bell.title")).heading().semibold();
                body;
            }
            .gap(Space::NORMAL)
            .size(Length::px(WIDTH), Length::px(HEIGHT)),
        )
        .on_dismiss(|tube: &mut Tube| tube.close_bell())
        .build()
        .anchored(Anchor::new(BUTTON, AnchorEdge::BelowEnd).offset(0.0, Space::TIGHT.px())),
    )
}

fn line(item: &Notification) -> Element {
    let id = item.id.clone();
    container(
        row! {
            container(spacer())
                .size(Length::px(DOT), Length::px(DOT))
                .radius(DOT / 2.0)
                .background(match item.read {
                    true => Color::TRANSPARENT,
                    false => palette().accent,
                });
            round(&item.face, &item.message, FACE);
            column! {
                text(item.message.clone()).label().fill_width();
                text(item.sent.clone()).caption().muted().no_wrap();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            if !item.picture.is_empty() {
                framed(&item.picture, THUMB_WIDTH, THUMB_HEIGHT, 4.0);
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .padding(Inset::all(Space::SNUG))
    .on_press(move |tube: &mut Tube| tube.open_notification(&id))
    .fill_width()
    .build()
    .keyed(item.id.clone())
}
