mod accounts;
mod actions;
mod browsing;
pub(crate) mod surface;

use std::collections::HashMap;
use std::sync::Arc;

use rikka_account_book::Accounts;
use rikka_app::prelude::*;
use social_kit::{Alerts, ViewId};
use social_surface::{Opener, Translations};
use twitter_client::{BadgeCounts, Client, Link};
use twitter_core::{SavedAccount, User};

use crate::chats::{Chats, Mail};
use crate::composer::Composers;
use crate::feeds::Feeds;
use crate::gallery::Gallery;
use crate::navigation::Navigation;
use crate::signing::Signing;

pub(crate) use actions::Confirm;

const OUTSIDE: &str = "an X view handler runs inside its view's scope";
const ALERTS_KEPT: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    SignIn,
    Connecting,
    Desk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Breadth {
    Wide,
    Medium,
    Narrow,
}

const WIDE: f32 = 1280.0;
const MEDIUM: f32 = 1000.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Toast {
    pub(crate) message: String,
    pub(crate) serial: u64,
}

pub(crate) struct Linked {
    pub(crate) key: String,
    pub(crate) link: Link,
    pub(crate) me: Arc<User>,
    pub(crate) badges: Tracked<BadgeCounts>,
    pub(crate) mail: Mail,
}

#[derive(State)]
pub(crate) struct Twitter {
    #[untracked]
    opener: Opener,
    #[untracked]
    accounts: Accounts<SavedAccount>,
    saved: Tracked<Vec<SavedAccount>>,
    #[untracked]
    links: Vec<Linked>,
    joined: Revision,
    failures: Tracked<HashMap<String, String>>,
    #[untracked]
    language: String,
    #[untracked]
    serial: u64,
    #[untracked]
    quiet: bool,
    #[untracked]
    views: HashMap<ViewId, XView>,
    shown: Revision,
    #[untracked]
    alerts: Alerts,
    alerted: Revision,
    #[untracked]
    pub(crate) translations: Translations,
}

#[derive(State)]
pub(crate) struct XView {
    current: Tracked<Option<String>>,
    breadth: Tracked<Breadth>,
    thread: Tracked<bool>,
    toast: Tracked<Option<Toast>>,
    confirm: Tracked<Option<Confirm>>,
    #[state]
    pub(crate) signing: Signing,
    #[state]
    pub(crate) nav: Navigation,
    #[state]
    pub(crate) feeds: Feeds,
    #[state]
    pub(crate) composers: Composers,
    #[state]
    pub(crate) gallery: Gallery,
    #[state]
    pub(crate) chats: Chats,
    #[state]
    pub(crate) search: Search,
}

impl XView {
    fn new(current: Option<String>) -> XView {
        XView {
            current: Tracked::new(current),
            breadth: Tracked::new(Breadth::Wide),
            thread: Tracked::new(false),
            toast: Tracked::new(None),
            confirm: Tracked::new(None),
            signing: Signing::new(),
            nav: Navigation::new(),
            feeds: Feeds::new(),
            composers: Composers::new(),
            gallery: Gallery::new(),
            chats: Chats::new(),
            search: Search::new(),
        }
    }
}

#[derive(State)]
pub(crate) struct Search {
    #[untracked]
    pub(crate) draft: TextDocument,
    pub(crate) suggestions: Tracked<Option<twitter_client::Typeahead>>,
}

impl Search {
    fn new() -> Search {
        Search {
            draft: TextDocument::new(""),
            suggestions: Tracked::new(None),
        }
    }
}

impl std::fmt::Debug for Search {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Search").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for XView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("XView")
            .field("current", &*self.current)
            .finish_non_exhaustive()
    }
}

impl Twitter {
    #[must_use]
    pub(crate) fn new(
        accounts: Accounts<SavedAccount>,
        opener: Opener,
        translations: Translations,
    ) -> Twitter {
        let saved = accounts.all().to_vec();
        Twitter {
            opener,
            accounts,
            saved: Tracked::new(saved),
            links: Vec::new(),
            joined: Revision::new(),
            failures: Tracked::new(HashMap::new()),
            language: rikka_i18n::current_locale().language().to_owned(),
            serial: 0,
            quiet: false,
            views: HashMap::new(),
            shown: Revision::new(),
            alerts: Alerts::new(ALERTS_KEPT),
            alerted: Revision::new(),
            translations,
        }
    }

    pub(crate) fn view_mut(twitter: &mut Twitter, id: ViewId) -> Option<&mut XView> {
        twitter.views.get_mut(&id)
    }

    pub(crate) fn here_id() -> ViewId {
        scope_key::<ViewId>().expect(OUTSIDE)
    }

    pub(crate) fn here(&self) -> &XView {
        self.views.get(&Twitter::here_id()).expect(OUTSIDE)
    }

    pub(crate) fn here_mut(&mut self) -> &mut XView {
        self.views.get_mut(&Twitter::here_id()).expect(OUTSIDE)
    }

    pub(crate) fn linked(&self, key: &str) -> Option<&Linked> {
        self.joined.read();
        self.links.iter().find(|linked| linked.key == key)
    }

    pub(crate) fn linked_mut(&mut self, key: &str) -> Option<&mut Linked> {
        self.links.iter_mut().find(|linked| linked.key == key)
    }

    fn here_linked(&self) -> Option<&Linked> {
        let key = self.here().current.as_deref()?;
        self.linked(key)
    }

    pub(crate) fn here_linked_mut(&mut self) -> Option<&mut Linked> {
        let key = self.here().current.as_ref()?.clone();
        self.linked_mut(&key)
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
        if view.signing.is_open() {
            return Stage::SignIn;
        }
        match view.current.as_deref() {
            Some(key) if self.linked(key).is_some() => Stage::Desk,
            Some(key) if self.saved.iter().any(|saved| saved.key == key) => Stage::Connecting,
            _ => Stage::SignIn,
        }
    }

    pub(crate) fn error_message(&self) -> Option<&str> {
        let key = self.here().current.as_deref()?;
        self.failures.get(key).map(String::as_str)
    }

    pub(crate) fn breadth(&self) -> Breadth {
        *self.here().breadth
    }

    pub(crate) fn is_thread(&self) -> bool {
        *self.here().thread
    }

    pub(crate) fn resized(view: &mut XView, size: Size) {
        let width = size.width;
        let breadth = if width >= WIDE {
            Breadth::Wide
        } else if width >= MEDIUM {
            Breadth::Medium
        } else {
            Breadth::Narrow
        };
        if breadth != *view.breadth {
            view.breadth.set(breadth);
        }
    }

    pub(crate) fn saved(&self) -> &[SavedAccount] {
        &self.saved
    }

    pub(crate) fn current_key(&self) -> Option<&str> {
        self.here().current.as_deref()
    }

    pub(crate) fn me(&self) -> Option<&Arc<User>> {
        self.here_linked().map(|linked| &linked.me)
    }

    pub(crate) fn badges(&self) -> BadgeCounts {
        self.here_linked()
            .map(|linked| *linked.badges)
            .unwrap_or_default()
    }

    pub(crate) fn mail(&self) -> Option<&Mail> {
        self.here_linked().map(|linked| &linked.mail)
    }

    pub(crate) fn toast(&self) -> Option<&Toast> {
        self.here().toast.as_ref()
    }

    pub(crate) fn confirm(&self) -> Option<&Confirm> {
        self.here().confirm.as_ref()
    }

    pub(crate) fn signing(&self) -> &Signing {
        &self.here().signing
    }

    pub(crate) fn nav(&self) -> &Navigation {
        &self.here().nav
    }

    pub(crate) fn feeds(&self) -> &Feeds {
        &self.here().feeds
    }

    pub(crate) fn gallery(&self) -> &Gallery {
        &self.here().gallery
    }

    pub(crate) fn chats(&self) -> &Chats {
        &self.here().chats
    }

    pub(crate) fn search(&self) -> &Search {
        &self.here().search
    }

    pub(crate) fn has_desk(&self) -> bool {
        self.here_linked().is_some()
    }

    pub(crate) fn client(&self) -> Option<Client> {
        self.here_linked().map(|linked| linked.link.client.clone())
    }

    pub(crate) fn client_of(&self, key: &str) -> Option<Client> {
        self.linked(key).map(|linked| linked.link.client.clone())
    }

    pub(crate) fn show_toast(&mut self, message: impl Into<String>) {
        self.serial += 1;
        let serial = self.serial;
        self.here_mut().toast.set(Some(Toast {
            message: message.into(),
            serial,
        }));
        after_keyed("twitter-toast", TOAST_TIME, move |twitter: &mut Twitter| {
            let view = twitter.here_mut();
            if view
                .toast
                .as_ref()
                .is_some_and(|toast| toast.serial == serial)
            {
                view.toast.set(None);
            }
        });
    }

    pub(crate) fn dismiss_toast(&mut self) {
        self.here_mut().toast.set(None);
    }

    pub(crate) fn failed(&mut self, error: &twitter_core::Error) {
        if error.is_signed_out() {
            if let Some(key) = self.current_key().map(str::to_owned) {
                self.signed_out(&key);
            }
            return;
        }
        self.show_toast(error.to_string());
    }
}

const TOAST_TIME: std::time::Duration = std::time::Duration::from_secs(4);

impl std::fmt::Debug for Twitter {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Twitter")
            .field("views", &self.views.len())
            .finish_non_exhaustive()
    }
}
