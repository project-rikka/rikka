use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use pixiv_account::{Enrollment, Family, SavedAccount};
use pixiv_api::{CommentId, Me, Rating, Stamp, Subject, Tag, UserId, Visibility};
use pixiv_client::Client;
use rikka_app::prelude::*;
use social_kit::{Alerts, ViewId};
use social_surface::{Navigation, Opener};

use crate::feeds::Feeds;
use crate::nav::Route;
use crate::preferences::Preferences;

const OUTSIDE: &str = "a pixiv view handler runs inside its view's scope";
const ALERTS_KEPT: usize = 200;
const TOAST_TIME: Duration = Duration::from_secs(4);
const WIDE: f32 = 1100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    SignIn,
    Connecting,
    Desk,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Toast {
    pub(crate) message: String,
    pub(crate) serial: u64,
}

pub(crate) struct Linked {
    pub(crate) key: String,
    pub(crate) me: Arc<Me>,
    pub(crate) client: Client,
    pub(crate) unread: Tracked<u32>,
    pub(crate) stamps: Tracked<Option<Arc<[Stamp]>>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Marking {
    pub(crate) subject: Subject,
    pub(crate) visibility: Visibility,
    pub(crate) tags: Vec<(String, bool)>,
    pub(crate) bookmarked: bool,
    pub(crate) loading: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Replying {
    pub(crate) subject: Subject,
    pub(crate) parent: Option<(CommentId, String)>,
}

#[derive(State)]
pub(crate) struct Search {
    #[untracked]
    pub(crate) draft: TextDocument,
    pub(crate) suggestions: Tracked<Option<Vec<Tag>>>,
}

#[derive(State)]
pub(crate) struct Composer {
    #[untracked]
    pub(crate) draft: TextDocument,
    pub(crate) replying: Tracked<Option<Replying>>,
    pub(crate) sending: Tracked<bool>,
    pub(crate) stamps: Tracked<bool>,
}

#[derive(State)]
pub(crate) struct Signing {
    pub(crate) open: Tracked<bool>,
    pub(crate) error: Tracked<Option<String>>,
    pub(crate) verifying: Tracked<bool>,
    #[untracked]
    pub(crate) enrollment: Option<Enrollment>,
    pub(crate) shown: Revision,
    #[untracked]
    pub(crate) attempt: u64,
    #[untracked]
    pub(crate) checking: bool,
}

#[derive(State)]
pub(crate) struct PixivView {
    pub(crate) current: Tracked<Option<String>>,
    pub(crate) size: Tracked<Size>,
    pub(crate) toast: Tracked<Option<Toast>>,
    pub(crate) marking: Tracked<Option<Marking>>,
    pub(crate) revealed: Tracked<HashSet<(u8, u64)>>,
    pub(crate) reading: Tracked<HashMap<pixiv_api::NovelId, usize>>,
    pub(crate) pages: Tracked<HashSet<pixiv_api::IllustId>>,
    #[untracked]
    pub(crate) page_place: Place,
    #[state]
    pub(crate) nav: Navigation<Route>,
    #[state]
    pub(crate) feeds: Feeds,
    #[state]
    pub(crate) search: Search,
    #[state]
    pub(crate) composer: Composer,
    #[state]
    pub(crate) viewer: crate::viewer::Viewer,
    #[state]
    pub(crate) signing: Signing,
}

impl PixivView {
    fn new(current: Option<String>) -> PixivView {
        PixivView {
            current: Tracked::new(current),
            size: Tracked::new(Size::ZERO),
            toast: Tracked::new(None),
            marking: Tracked::new(None),
            revealed: Tracked::new(HashSet::new()),
            reading: Tracked::new(HashMap::new()),
            pages: Tracked::new(HashSet::new()),
            page_place: Place::new(),
            nav: Navigation::new(),
            feeds: Feeds::new(),
            search: Search {
                draft: TextDocument::new(""),
                suggestions: Tracked::new(None),
            },
            composer: Composer {
                draft: TextDocument::new(""),
                replying: Tracked::new(None),
                sending: Tracked::new(false),
                stamps: Tracked::new(false),
            },
            viewer: crate::viewer::Viewer::new(),
            signing: Signing {
                open: Tracked::new(false),
                error: Tracked::new(None),
                verifying: Tracked::new(false),
                enrollment: None,
                shown: Revision::new(),
                attempt: 0,
                checking: false,
            },
        }
    }

    pub(crate) fn is_wide(&self) -> bool {
        self.size.width >= WIDE
    }
}

#[derive(State)]
pub(crate) struct Pixiv {
    #[untracked]
    pub(crate) opener: Opener,
    #[untracked]
    pub(crate) family: Family,
    pub(crate) saved: Tracked<Vec<SavedAccount>>,
    #[untracked]
    pub(crate) links: Vec<Linked>,
    pub(crate) joined: Revision,
    pub(crate) failures: Tracked<HashMap<String, String>>,
    #[untracked]
    pub(crate) language: String,
    #[untracked]
    pub(crate) views: HashMap<ViewId, PixivView>,
    pub(crate) shown: Revision,
    #[untracked]
    pub(crate) alerts: Alerts,
    pub(crate) alerted: Revision,
    #[untracked]
    pub(crate) preferences: Preferences,
    pub(crate) chosen: Revision,
    #[untracked]
    serial: u64,
}

impl Pixiv {
    pub(crate) fn new(family: Family, preferences: Preferences, opener: Opener) -> Pixiv {
        Pixiv {
            opener,
            saved: Tracked::new(family.all()),
            family,
            links: Vec::new(),
            joined: Revision::new(),
            failures: Tracked::new(HashMap::new()),
            language: rikka_i18n::current_locale().language().to_owned(),
            views: HashMap::new(),
            shown: Revision::new(),
            alerts: Alerts::new(ALERTS_KEPT),
            alerted: Revision::new(),
            preferences,
            chosen: Revision::new(),
            serial: 0,
        }
    }

    pub(crate) fn view_mut(pixiv: &mut Pixiv, id: ViewId) -> Option<&mut PixivView> {
        pixiv.views.get_mut(&id)
    }

    pub(crate) fn ensure_view(&mut self, id: ViewId, account: Option<String>) -> bool {
        let known = self.views.contains_key(&id);
        if !known {
            self.views.insert(id, PixivView::new(account));
        }
        known
    }

    pub(crate) fn here_id() -> ViewId {
        scope_key::<ViewId>().expect(OUTSIDE)
    }

    pub(crate) fn here(&self) -> &PixivView {
        self.views.get(&Pixiv::here_id()).expect(OUTSIDE)
    }

    pub(crate) fn here_mut(&mut self) -> &mut PixivView {
        self.views.get_mut(&Pixiv::here_id()).expect(OUTSIDE)
    }

    pub(crate) fn linked(&self, key: &str) -> Option<&Linked> {
        self.joined.read();
        self.links.iter().find(|linked| linked.key == key)
    }

    pub(crate) fn linked_mut(&mut self, key: &str) -> Option<&mut Linked> {
        self.links.iter_mut().find(|linked| linked.key == key)
    }

    pub(crate) fn here_linked(&self) -> Option<&Linked> {
        self.linked(self.here().current.as_deref()?)
    }

    pub(crate) fn first_linked(&self) -> Option<&Linked> {
        self.joined.read();
        self.links.first()
    }

    pub(crate) fn current_key(&self) -> Option<&str> {
        self.here().current.as_deref()
    }

    pub(crate) fn client(&self) -> Option<Client> {
        self.here_linked().map(|linked| linked.client.clone())
    }

    pub(crate) fn client_of(&self, key: &str) -> Option<Client> {
        self.linked(key).map(|linked| linked.client.clone())
    }

    pub(crate) fn me(&self) -> Option<&Arc<Me>> {
        self.here_linked().map(|linked| &linked.me)
    }

    pub(crate) fn me_id(&self) -> Option<UserId> {
        self.me().map(|me| me.id)
    }

    pub(crate) fn allowed(&self) -> Rating {
        self.me().map_or(Rating::General, |me| me.allowed)
    }

    pub(crate) fn views_of(&self, key: &str) -> Vec<ViewId> {
        self.views
            .iter()
            .filter(|(_, view)| view.current.as_deref() == Some(key))
            .map(|(id, _)| *id)
            .collect()
    }

    pub(crate) fn stage(&self) -> Stage {
        let view = self.here();
        if *view.signing.open {
            return Stage::SignIn;
        }
        match view.current.as_deref() {
            Some(key) if self.linked(key).is_some() => Stage::Desk,
            Some(key) if self.saved.iter().any(|saved| saved.key == key) => Stage::Connecting,
            _ => Stage::SignIn,
        }
    }

    pub(crate) fn failure(&self) -> Option<&str> {
        let key = self.here().current.as_deref()?;
        self.failures.get(key).map(String::as_str)
    }

    pub(crate) fn reveals_adult(&self) -> bool {
        self.chosen.read();
        self.preferences.choices.reveal_adult
    }

    pub(crate) fn is_revealed(&self, key: (u8, u64)) -> bool {
        self.reveals_adult() || self.here().revealed.contains(&key)
    }

    pub(crate) fn reveal(&mut self, key: (u8, u64)) {
        self.here_mut().revealed.insert(key);
    }

    pub(crate) fn set_reveal_adult(&mut self, reveal: bool) {
        self.preferences.choices.reveal_adult = reveal;
        self.preferences.save();
        self.chosen.changed();
    }

    pub(crate) fn text_size(&self) -> f32 {
        self.chosen.read();
        self.preferences.text_size()
    }

    pub(crate) fn step_text_size(&mut self, by: isize) {
        let sizes = crate::preferences::TEXT_SIZES.len() as isize;
        let next = (self.preferences.choices.text_size as isize + by).clamp(0, sizes - 1);
        self.preferences.choices.text_size = next as usize;
        self.preferences.save();
        self.chosen.changed();
    }

    pub(crate) fn show_toast(&mut self, message: impl Into<String>) {
        self.serial += 1;
        let serial = self.serial;
        self.here_mut().toast.set(Some(Toast {
            message: message.into(),
            serial,
        }));
        after_keyed("pixiv-toast", TOAST_TIME, move |pixiv: &mut Pixiv| {
            let view = pixiv.here_mut();
            if view
                .toast
                .as_ref()
                .is_some_and(|toast| toast.serial == serial)
            {
                view.toast.set(None);
            }
        });
    }

    pub(crate) fn tell(&mut self, message: impl Into<String>) {
        let message = message.into();
        match scope_key::<ViewId>().is_some_and(|id| self.views.contains_key(&id)) {
            true => self.show_toast(message),
            false => tracing::warn!("pixiv: {message}"),
        }
    }

    pub(crate) fn dismiss_toast(&mut self) {
        self.here_mut().toast.set(None);
    }

    pub(crate) fn failed(&mut self, error: &pixiv_api::Error) {
        if error.is_signed_out() {
            if let Some(key) = self.current_key().map(str::to_owned) {
                self.signed_out(&key);
            }
            return;
        }
        self.show_toast(error.to_string());
    }
}

impl std::fmt::Debug for Pixiv {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Pixiv")
            .field("views", &self.views.len())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for PixivView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PixivView")
            .field("current", &*self.current)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Search {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Search").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Composer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Composer").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Signing {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Signing")
            .field("open", &*self.open)
            .finish_non_exhaustive()
    }
}
