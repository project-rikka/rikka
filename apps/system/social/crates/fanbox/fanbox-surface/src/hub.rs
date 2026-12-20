use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use fanbox_api::{Article, PostId};
use fanbox_client::Client;
use pixiv_account::{Family, SavedAccount, Signing};
use rikka_app::prelude::*;
use social_kit::{Alerts, ViewId};
use social_surface::{Navigation, Opener, Toast, views};

use crate::feeds::Feeds;
use crate::nav::Route;

const OUTSIDE: &str = "a FANBOX view handler runs inside its view's scope";
const ALERTS_KEPT: usize = 200;
const WIDE: f32 = 1100.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Bond {
    Checking,
    Connected,
    Unconnected,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    SignIn,
    Connect,
    Checking,
    Desk,
}

pub(crate) struct Linked {
    pub(crate) key: String,
    pub(crate) client: Client,
    pub(crate) bond: Tracked<Bond>,
    pub(crate) unread: Tracked<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Replying {
    pub(crate) post: PostId,
    pub(crate) root: String,
    pub(crate) parent: String,
    pub(crate) name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Viewing {
    pub(crate) article: Arc<Article>,
    pub(crate) index: usize,
}

#[derive(State)]
pub(crate) struct Composer {
    #[untracked]
    pub(crate) draft: TextDocument,
    pub(crate) replying: Tracked<Option<Replying>>,
    pub(crate) sending: Tracked<bool>,
}

#[derive(State)]
pub(crate) struct FanboxView {
    pub(crate) current: Tracked<Option<String>>,
    pub(crate) size: Tracked<Size>,
    pub(crate) toast: Tracked<Option<Toast>>,
    pub(crate) viewing: Tracked<Option<Viewing>>,
    pub(crate) revealed: Tracked<HashSet<String>>,
    #[untracked]
    pub(crate) search: TextDocument,
    #[untracked]
    pub(crate) page_place: Place,
    #[state]
    pub(crate) nav: Navigation<Route>,
    #[state]
    pub(crate) feeds: Feeds,
    #[state]
    pub(crate) composer: Composer,
    #[state]
    pub(crate) signing: Signing,
}

impl FanboxView {
    fn new(current: Option<String>) -> FanboxView {
        FanboxView {
            current: Tracked::new(current),
            size: Tracked::new(Size::ZERO),
            toast: Tracked::new(None),
            viewing: Tracked::new(None),
            revealed: Tracked::new(HashSet::new()),
            search: TextDocument::new(""),
            page_place: Place::new(),
            nav: Navigation::new(),
            feeds: Feeds::new(),
            composer: Composer {
                draft: TextDocument::new(""),
                replying: Tracked::new(None),
                sending: Tracked::new(false),
            },
            signing: Signing::new(),
        }
    }

    pub(crate) fn is_wide(&self) -> bool {
        self.size.width >= WIDE
    }
}

#[derive(State)]
pub(crate) struct Fanbox {
    #[untracked]
    pub(crate) opener: Opener,
    #[untracked]
    pub(crate) family: Family,
    pub(crate) saved: Tracked<Vec<SavedAccount>>,
    #[untracked]
    pub(crate) links: Vec<Linked>,
    pub(crate) joined: Revision,
    #[untracked]
    pub(crate) views: HashMap<ViewId, FanboxView>,
    pub(crate) shown: Revision,
    #[untracked]
    pub(crate) alerts: Alerts,
    pub(crate) alerted: Revision,
}

impl Fanbox {
    pub(crate) fn new(family: Family, opener: Opener) -> Fanbox {
        Fanbox {
            opener,
            saved: Tracked::new(family.all()),
            family,
            links: Vec::new(),
            joined: Revision::new(),
            views: HashMap::new(),
            shown: Revision::new(),
            alerts: Alerts::new(ALERTS_KEPT),
            alerted: Revision::new(),
        }
    }

    pub(crate) fn view_mut(fanbox: &mut Fanbox, id: ViewId) -> Option<&mut FanboxView> {
        fanbox.views.get_mut(&id)
    }

    pub(crate) fn ensure_view(&mut self, id: ViewId, account: Option<String>) -> bool {
        views::ensure(&mut self.views, id, || FanboxView::new(account))
    }

    pub(crate) fn here_id() -> ViewId {
        views::here_id(OUTSIDE)
    }

    pub(crate) fn here(&self) -> &FanboxView {
        views::here(&self.views, OUTSIDE)
    }

    pub(crate) fn here_mut(&mut self) -> &mut FanboxView {
        views::here_mut(&mut self.views, OUTSIDE)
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

    pub(crate) fn first_connected(&self) -> Option<&Linked> {
        self.joined.read();
        self.links
            .iter()
            .find(|linked| *linked.bond == Bond::Connected)
    }

    pub(crate) fn current_key(&self) -> Option<&str> {
        self.here().current.as_deref()
    }

    pub(crate) fn client(&self) -> Option<Client> {
        self.here_linked()
            .filter(|linked| *linked.bond == Bond::Connected)
            .map(|linked| linked.client.clone())
    }

    pub(crate) fn client_of(&self, key: &str) -> Option<Client> {
        self.linked(key).map(|linked| linked.client.clone())
    }

    pub(crate) fn views_of(&self, key: &str) -> Vec<ViewId> {
        views::of_account(&self.views, key, |view| view.current.as_deref())
    }

    pub(crate) fn stage(&self) -> Stage {
        let view = self.here();
        if *view.signing.open {
            return Stage::SignIn;
        }
        match view.current.as_deref().and_then(|key| self.linked(key)) {
            Some(linked) => match &*linked.bond {
                Bond::Connected => Stage::Desk,
                Bond::Checking => Stage::Checking,
                Bond::Unconnected | Bond::Failed(_) => Stage::Connect,
            },
            None => match view.current.is_some() {
                true => Stage::Checking,
                false => Stage::SignIn,
            },
        }
    }

    pub(crate) fn account_name(&self, key: &str) -> String {
        self.saved
            .iter()
            .find(|saved| saved.key == key)
            .map(|saved| saved.account.name.clone())
            .unwrap_or_default()
    }

    pub(crate) fn is_revealed(&self, post: &PostId) -> bool {
        self.here().revealed.contains(&post.0)
    }

    pub(crate) fn reveal(&mut self, post: PostId) {
        self.here_mut().revealed.insert(post.0);
    }

    pub(crate) fn show_toast(&mut self, message: impl Into<String>) {
        social_surface::toast::show(self, "fanbox-toast", message, |fanbox| {
            &mut fanbox.here_mut().toast
        });
    }

    pub(crate) fn dismiss_toast(&mut self) {
        self.here_mut().toast.set(None);
    }

    pub(crate) fn failed(&mut self, error: &fanbox_api::Error) {
        if error.is_signed_out()
            && let Some(key) = self.current_key().map(str::to_owned)
        {
            self.disconnected(&key);
            return;
        }
        self.show_toast(error.to_string());
    }
}

impl std::fmt::Debug for Fanbox {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Fanbox")
            .field("views", &self.views.len())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for FanboxView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FanboxView")
            .field("current", &*self.current)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Composer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Composer").finish_non_exhaustive()
    }
}
