use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bilibili_api::{Conversation, Error, Me, Mid, Rpid, Thread, Unread};
use bilibili_client::{Bilibili, Client, SavedAccount};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender};
use rikka_app::prelude::*;
use rikka_web::SignInPortal;
use social_kit::{Alerts, ViewId};
use social_surface::{Navigation, Opener, Translations};

use crate::downloads::Downloads;
use crate::feeds::Feeds;
use crate::nav::Route;
use crate::player::{Heard, Player};
use crate::preferences::Preferences;

const OUTSIDE: &str = "a bilibili view handler runs inside its view's scope";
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
    pub(crate) unread: Tracked<Unread>,
    pub(crate) conversations: Tracked<Arc<[Conversation]>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Qr {
    Fetching,
    Showing {
        code: String,
        url: String,
        scanned: bool,
    },
    Expired,
    Failed(String),
}

#[derive(State)]
pub(crate) struct Signing {
    pub(crate) open: Tracked<bool>,
    pub(crate) qr: Tracked<Qr>,
    pub(crate) adopting: Tracked<bool>,
    pub(crate) error: Tracked<Option<String>>,
    #[untracked]
    pub(crate) portal: Option<SignInPortal>,
    pub(crate) shown: Revision,
    #[untracked]
    pub(crate) web_refresh: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Replying {
    pub(crate) thread: Thread,
    pub(crate) root: Option<Rpid>,
    pub(crate) parent: Option<Rpid>,
    pub(crate) name: String,
}

#[derive(State)]
pub(crate) struct Composer {
    #[untracked]
    pub(crate) draft: TextDocument,
    pub(crate) replying: Tracked<Option<Replying>>,
    pub(crate) sending: Tracked<bool>,
}

impl Composer {
    fn new() -> Composer {
        Composer {
            draft: TextDocument::new(""),
            replying: Tracked::new(None),
            sending: Tracked::new(false),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Coining {
    pub(crate) bvid: bilibili_api::Bvid,
    pub(crate) count: u32,
    pub(crate) like: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Filing {
    pub(crate) aid: bilibili_api::Aid,
    pub(crate) chosen: Vec<bilibili_api::FolderId>,
    pub(crate) before: Vec<bilibili_api::FolderId>,
}

#[derive(State)]
pub(crate) struct BiliView {
    pub(crate) current: Tracked<Option<String>>,
    pub(crate) size: Tracked<Size>,
    pub(crate) shown: Tracked<bool>,
    pub(crate) toast: Tracked<Option<Toast>>,
    pub(crate) controls: Tracked<bool>,
    pub(crate) coining: Tracked<Option<Coining>>,
    pub(crate) filing: Tracked<Option<Filing>>,
    pub(crate) suggestions: Tracked<Option<Vec<String>>>,
    pub(crate) description_open: Tracked<bool>,
    #[untracked]
    pub(crate) search: TextDocument,
    #[untracked]
    pub(crate) danmaku_draft: TextDocument,
    #[untracked]
    pub(crate) chat_draft: TextDocument,
    #[untracked]
    pub(crate) post_draft: TextDocument,
    #[untracked]
    pub(crate) page_place: Place,
    #[untracked]
    pub(crate) side_place: Place,
    #[state]
    pub(crate) nav: Navigation<Route>,
    #[state]
    pub(crate) feeds: Feeds,
    #[state]
    pub(crate) composer: Composer,
    #[state]
    pub(crate) signing: Signing,
}

impl BiliView {
    fn new(current: Option<String>) -> BiliView {
        BiliView {
            current: Tracked::new(current),
            size: Tracked::new(Size::ZERO),
            shown: Tracked::new(true),
            toast: Tracked::new(None),
            controls: Tracked::new(true),
            coining: Tracked::new(None),
            filing: Tracked::new(None),
            suggestions: Tracked::new(None),
            description_open: Tracked::new(false),
            search: TextDocument::new(""),
            danmaku_draft: TextDocument::new(""),
            chat_draft: TextDocument::new(""),
            post_draft: TextDocument::new(""),
            page_place: Place::new(),
            side_place: Place::new(),
            nav: Navigation::new(),
            feeds: Feeds::new(),
            composer: Composer::new(),
            signing: Signing {
                open: Tracked::new(false),
                qr: Tracked::new(Qr::Fetching),
                adopting: Tracked::new(false),
                error: Tracked::new(None),
                portal: None,
                shown: Revision::new(),
                web_refresh: None,
            },
        }
    }

    pub(crate) fn is_wide(&self) -> bool {
        self.size.width >= WIDE
    }
}

#[derive(State)]
pub(crate) struct Bili {
    #[untracked]
    pub(crate) opener: Opener,
    #[untracked]
    pub(crate) service: Bilibili,
    pub(crate) saved: Tracked<Vec<SavedAccount>>,
    #[untracked]
    pub(crate) links: Vec<Linked>,
    pub(crate) joined: Revision,
    pub(crate) failures: Tracked<HashMap<String, String>>,
    #[untracked]
    pub(crate) views: HashMap<ViewId, BiliView>,
    pub(crate) shown: Revision,
    #[untracked]
    pub(crate) alerts: Alerts,
    pub(crate) alerted: Revision,
    #[untracked]
    pub(crate) preferences: Preferences,
    pub(crate) chosen: Revision,
    #[untracked]
    pub(crate) translations: Translations,
    #[untracked]
    pub(crate) player: Option<Player>,
    pub(crate) playing: Revision,
    #[untracked]
    pub(crate) heard: UnboundedSender<Heard>,
    #[untracked]
    pub(crate) hearing: Option<UnboundedReceiver<Heard>>,
    pub(crate) fullscreen: Tracked<Option<ViewId>>,
    #[state]
    pub(crate) downloads: Downloads,
    #[untracked]
    serial: u64,
}

impl Bili {
    pub(crate) fn new(
        service: Bilibili,
        preferences: Preferences,
        opener: Opener,
        translations: Translations,
    ) -> Bili {
        let (heard, hearing) = futures_channel::mpsc::unbounded();
        Bili {
            opener,
            saved: Tracked::new(service.accounts()),
            service,
            links: Vec::new(),
            joined: Revision::new(),
            failures: Tracked::new(HashMap::new()),
            views: HashMap::new(),
            shown: Revision::new(),
            alerts: Alerts::new(ALERTS_KEPT),
            alerted: Revision::new(),
            preferences,
            chosen: Revision::new(),
            translations,
            player: None,
            playing: Revision::new(),
            heard,
            hearing: Some(hearing),
            fullscreen: Tracked::new(None),
            downloads: Downloads::default(),
            serial: 0,
        }
    }

    pub(crate) fn view_mut(bili: &mut Bili, id: ViewId) -> Option<&mut BiliView> {
        bili.views.get_mut(&id)
    }

    pub(crate) fn ensure_view(&mut self, id: ViewId, account: Option<String>) -> bool {
        let known = self.views.contains_key(&id);
        if !known {
            self.views.insert(id, BiliView::new(account));
        }
        known
    }

    pub(crate) fn here_id() -> ViewId {
        scope_key::<ViewId>().expect(OUTSIDE)
    }

    pub(crate) fn here(&self) -> &BiliView {
        self.views.get(&Bili::here_id()).expect(OUTSIDE)
    }

    pub(crate) fn here_mut(&mut self) -> &mut BiliView {
        self.views.get_mut(&Bili::here_id()).expect(OUTSIDE)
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

    pub(crate) fn client(&self) -> Client {
        self.here_linked()
            .map_or_else(|| self.service.guest(), |linked| linked.client.clone())
    }

    pub(crate) fn client_of(&self, key: &str) -> Option<Client> {
        self.linked(key).map(|linked| linked.client.clone())
    }

    pub(crate) fn me(&self) -> Option<&Arc<Me>> {
        self.here_linked().map(|linked| &linked.me)
    }

    pub(crate) fn me_id(&self) -> Option<Mid> {
        self.me().map(|me| me.mid)
    }

    pub(crate) fn is_signed_in(&self) -> bool {
        self.here_linked().is_some()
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
            None => Stage::Desk,
            Some(key) if self.linked(key).is_some() => Stage::Desk,
            Some(_) => Stage::Connecting,
        }
    }

    pub(crate) fn failure(&self) -> Option<&str> {
        let key = self.here().current.as_deref()?;
        self.failures.get(key).map(String::as_str)
    }

    pub(crate) fn show_toast(&mut self, message: impl Into<String>) {
        self.serial += 1;
        let serial = self.serial;
        self.here_mut().toast.set(Some(Toast {
            message: message.into(),
            serial,
        }));
        after_keyed("bilibili-toast", TOAST_TIME, move |bili: &mut Bili| {
            let view = bili.here_mut();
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
            false => tracing::warn!("bilibili: {message}"),
        }
    }

    pub(crate) fn dismiss_toast(&mut self) {
        self.here_mut().toast.set(None);
    }

    pub(crate) fn failed(&mut self, error: &Error) {
        if error.is_signed_out()
            && let Some(key) = self.current_key().map(str::to_owned)
            && self.linked(&key).is_some()
        {
            self.signed_out(&key);
            return;
        }
        let message = match error {
            Error::SignedOut => tr!("bilibili.notice.sign-in").to_string(),
            Error::Risk(_) => tr!("bilibili.notice.risk").to_string(),
            error => error.to_string(),
        };
        self.tell(message);
    }

    pub(crate) fn ask_sign_in(&mut self) {
        self.tell(tr!("bilibili.notice.sign-in").to_string());
    }

    pub(crate) fn signed_client(&mut self) -> Option<Client> {
        let client = self.here_linked().map(|linked| linked.client.clone());
        if client.is_none() {
            self.ask_sign_in();
        }
        client
    }

    pub(crate) fn copy_link(&mut self, url: String) {
        rikka_ui::clipboard::set_text(&url);
        self.tell(tr!("bilibili.notice.copied").to_string());
    }
}

impl std::fmt::Debug for Bili {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Bili")
            .field("views", &self.views.len())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for BiliView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BiliView")
            .field("current", &*self.current)
            .finish_non_exhaustive()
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

impl std::fmt::Debug for Composer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Composer").finish_non_exhaustive()
    }
}
