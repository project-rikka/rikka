use std::sync::Arc;
use std::time::Duration;

use pixiv_account::{Account, Change, Enrollment, Observed, Stage, Step};
use pixiv_api::{Address, Notification, Page, Work};
use pixiv_client::Link;
use rikka_app::prelude::*;
use rikka_web::Event;
use social_kit::{Alert, AlertKind, ViewId};

use crate::hub::{Linked, Pixiv};
use crate::nav::Route;
use crate::surface::SERVICE;

const FAMILY: &str = "pixiv-family";
const PORTAL: &str = "pixiv-sign-in-portal";
const SIGN_IN: &str = "pixiv-sign-in";
const RESUME: &str = "pixiv-resume";
const NOTICES: &str = "pixiv-notices";
const NOTICE_POLL: &str = "pixiv-notice-poll";
const NOTICE_PERIOD: Duration = Duration::from_secs(180);
const BOOKMARKED: u32 = 7;
const FOLLOWED: u32 = 8;

impl Pixiv {
    pub(crate) fn start_accounts(&mut self) {
        stream_keyed(FAMILY, self.family.listen(), Pixiv::family_changed);
        for saved in self.family.all() {
            self.resume(saved.key);
        }
    }

    fn family_changed(&mut self, change: Change) {
        self.saved.set(self.family.all());
        match change {
            Change::Joined(key) => {
                let enrolling = self.views.values().any(|view| {
                    view.signing
                        .enrollment
                        .as_ref()
                        .is_some_and(|enrollment| enrollment.key() == key)
                });
                if self.linked(&key).is_none() && !enrolling {
                    self.resume(key);
                }
            }
            Change::Updated(_) => {}
            Change::Left(key) => self.dropped(&key),
        }
    }

    fn resume(&mut self, key: String) {
        if self.failures.contains_key(&key) {
            self.failures.remove(&key);
        }
        let folder = self.family.folder(&key);
        let language = self.language.clone();
        spawn_keyed(
            (RESUME, key.clone()),
            async move { pixiv_client::resume(&folder, &language).await },
            move |pixiv: &mut Pixiv, resumed: pixiv_api::Result<Option<Link>>| match resumed {
                Ok(Some(link)) => pixiv.install(key.clone(), link),
                Ok(None) => pixiv.expired(&key),
                Err(error) => {
                    pixiv.failures.insert(key.clone(), error.to_string());
                }
            },
        );
    }

    fn expired(&mut self, key: &str) {
        let name = self
            .family
            .find(key)
            .map(|saved| saved.account.name)
            .unwrap_or_default();
        self.failures.insert(
            key.to_owned(),
            tr!("pixiv.accounts.expired", name = name.as_str()).to_string(),
        );
    }

    pub(crate) fn retry(&mut self) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        act_unscoped(move |pixiv: &mut Pixiv| pixiv.resume(key.clone()));
    }

    pub(crate) fn install(&mut self, key: String, link: Link) {
        if self.family.find(&key).is_none() {
            return;
        }
        self.family.update(&key, Account::from_me(&link.me));
        self.saved.set(self.family.all());
        self.failures.remove(&key);
        let linked = Linked {
            key: key.clone(),
            me: Arc::clone(&link.me),
            client: link.client,
            unread: Tracked::new(0),
            stamps: Tracked::new(None),
        };
        match self.links.iter().position(|known| known.key == key) {
            Some(at) => self.links[at] = linked,
            None => self.links.push(linked),
        }
        self.joined.changed();
        let unclaimed: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.current.is_none())
            .map(|(id, _)| *id)
            .collect();
        for id in unclaimed {
            if let Some(view) = self.views.get_mut(&id) {
                view.current.set(Some(key.clone()));
            }
        }
        for id in self.views_of(&key) {
            act_keyed(id, Pixiv::view_mut, Pixiv::arrive);
        }
        self.poll_notices(key.clone());
        let polled = key.clone();
        every_keyed((NOTICES, key), NOTICE_PERIOD, move |pixiv: &mut Pixiv| {
            pixiv.poll_notices(polled.clone());
        });
    }

    pub(crate) fn arrive(&mut self) {
        if *self.here().signing.open {
            return;
        }
        let view = self.here_mut();
        view.feeds.clear();
        view.nav.root(Route::Home(Work::Illust));
        self.open_top();
    }

    fn poll_notices(&mut self, key: String) {
        skip_view();
        let Some(client) = self.client_of(&key) else {
            return;
        };
        spawn_keyed(
            (NOTICE_POLL, key.clone()),
            async move { client.notifications(None).await },
            move |pixiv: &mut Pixiv, page: pixiv_api::Result<Page<Notification>>| match page {
                Ok(page) => pixiv.notices_landed(&key, &page),
                Err(error) if error.is_signed_out() => pixiv.signed_out(&key),
                Err(error) => {
                    skip_view();
                    tracing::debug!("failed to read pixiv notifications: {error}");
                }
            },
        );
    }

    pub(crate) fn notices_landed(&mut self, key: &str, page: &Page<Notification>) {
        let unread = page.items.iter().filter(|item| item.unread).count() as u32;
        let Some(linked) = self.linked_mut(key) else {
            return;
        };
        if *linked.unread != unread {
            linked.unread.set(unread);
        }
        let mut added = false;
        for notification in page.items.iter().filter(|item| item.unread) {
            added |= self.alerts.push(Alert {
                service: SERVICE.slug,
                account: key.to_owned(),
                id: notification.id.to_string(),
                kind: match notification.kind {
                    BOOKMARKED => AlertKind::Reaction,
                    FOLLOWED => AlertKind::Follow,
                    _ => AlertKind::Notice,
                },
                title: notification.text.text().to_owned(),
                body: notification.group.clone().unwrap_or_default(),
                picture: notification.face.clone(),
                at: notification.at.as_millisecond(),
                address: social_kit::Address::new(
                    Some(key.to_owned()),
                    notification
                        .target
                        .as_ref()
                        .unwrap_or(&Address::Notifications)
                        .url(),
                ),
            });
        }
        if added {
            self.alerted.changed();
        }
    }

    pub(crate) fn clear_unread(&mut self) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        if let Some(linked) = self.linked_mut(&key)
            && *linked.unread != 0
        {
            linked.unread.set(0);
        }
    }

    pub(crate) fn sign_in(&mut self) {
        cancel(PORTAL);
        cancel(SIGN_IN);
        let enrollment = Enrollment::begin(&self.family);
        self.open_enrollment(enrollment);
    }

    pub(crate) fn connect_fanbox(&mut self) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        cancel(PORTAL);
        let enrollment = Enrollment::connect_fanbox(&self.family, &key);
        self.open_enrollment(enrollment);
    }

    fn open_enrollment(&mut self, enrollment: pixiv_api::Result<Enrollment>) {
        let signing = &mut self.here_mut().signing;
        signing.attempt += 1;
        signing.checking = false;
        signing.verifying.set(false);
        signing.open.set(true);
        let attempt = signing.attempt;
        match enrollment {
            Ok(enrollment) => {
                let events = enrollment.session().events();
                signing.enrollment = Some(enrollment);
                signing.error.set(None);
                signing.shown.changed();
                if let Some(events) = events {
                    stream_keyed(PORTAL, events, move |pixiv: &mut Pixiv, event: Event| {
                        pixiv.portal_event(attempt, event);
                    });
                }
            }
            Err(error) => {
                signing.enrollment = None;
                signing.shown.changed();
                signing.error.set(Some(error.to_string()));
            }
        }
    }

    pub(crate) fn leave_sign_in(&mut self) {
        cancel(PORTAL);
        cancel(SIGN_IN);
        let signing = &mut self.here_mut().signing;
        signing.attempt += 1;
        signing.enrollment = None;
        signing.checking = false;
        signing.open.set(false);
        signing.verifying.set(false);
        signing.error.set(None);
        signing.shown.changed();
        if self.here_linked().is_some() && self.here().feeds.is_empty() {
            self.arrive();
        }
    }

    fn portal_event(&mut self, attempt: u64, event: Event) {
        skip_view();
        if self.here().signing.attempt != attempt {
            return;
        }
        let Some(enrollment) = self.here_mut().signing.enrollment.as_mut() else {
            return;
        };
        match enrollment.observe(event) {
            Observed::Moved => self.check_enrollment(attempt),
            Observed::Quiet => {}
            Observed::Closed => {
                cancel(PORTAL);
                let signing = &mut self.here_mut().signing;
                signing.enrollment = None;
                signing.shown.changed();
                signing
                    .error
                    .set(Some(tr!("pixiv.signing.page-closed").to_string()));
            }
        }
    }

    fn check_enrollment(&mut self, attempt: u64) {
        let language = self.language.clone();
        let signing = &mut self.here_mut().signing;
        let Some(enrollment) = signing.enrollment.as_mut() else {
            return;
        };
        if signing.checking && enrollment.stage() == Stage::Fanbox {
            return;
        }
        match enrollment.next(&language) {
            Some(Step::Exchange(exchange)) => {
                signing.verifying.set(true);
                signing.shown.changed();
                spawn_keyed(
                    SIGN_IN,
                    exchange,
                    move |pixiv: &mut Pixiv, linked: pixiv_api::Result<Link>| {
                        pixiv.exchanged(attempt, linked);
                    },
                );
            }
            Some(Step::CheckFanbox(check)) => {
                signing.checking = true;
                spawn(check, move |pixiv: &mut Pixiv, signed: bool| {
                    let signing = &mut pixiv.here_mut().signing;
                    signing.checking = false;
                    if signed && signing.attempt == attempt {
                        pixiv.finish_sign_in();
                    }
                });
            }
            None => {}
        }
    }

    fn exchanged(&mut self, attempt: u64, linked: pixiv_api::Result<Link>) {
        let key = {
            let signing = &mut self.here_mut().signing;
            if signing.attempt != attempt {
                return;
            }
            signing.verifying.set(false);
            signing.shown.changed();
            let Some(enrollment) = signing.enrollment.as_mut() else {
                return;
            };
            let committed = linked.and_then(|link| {
                let key = enrollment.exchanged(&link)?;
                Ok((key, link))
            });
            match committed {
                Ok(committed) => {
                    signing.error.set(None);
                    committed
                }
                Err(error) => {
                    enrollment.retry();
                    signing.error.set(Some(error.to_string()));
                    return;
                }
            }
        };
        let (key, link) = key;
        self.here_mut().current.set(Some(key.clone()));
        self.saved.set(self.family.all());
        act_unscoped(move |pixiv: &mut Pixiv| {
            pixiv.install(key.clone(), link.clone());
        });
    }

    pub(crate) fn finish_sign_in(&mut self) {
        self.leave_sign_in();
        if self.here_linked().is_some() {
            self.arrive();
        }
    }

    pub(crate) fn switch_account(&mut self, key: String) {
        if self.current_key() == Some(key.as_str()) || self.family.find(&key).is_none() {
            return;
        }
        self.here_mut().current.set(Some(key.clone()));
        if self.linked(&key).is_some() {
            self.arrive();
        }
    }

    pub(crate) fn sign_out(&mut self) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        self.family.forget(&key);
    }

    pub(crate) fn dropped(&mut self, key: &str) {
        self.unlink(key);
        self.failures.remove(key);
        self.alerts.forget_account(key);
        self.alerted.changed();
        let next = self.links.first().map(|linked| linked.key.clone());
        for id in self.views_of(key) {
            if let Some(view) = self.views.get_mut(&id) {
                view.current.set(next.clone());
                view.feeds.clear();
            }
            if next.is_some() {
                act_keyed(id, Pixiv::view_mut, Pixiv::arrive);
            }
        }
    }

    pub(crate) fn signed_out(&mut self, key: &str) {
        if self.linked(key).is_none() {
            return;
        }
        self.unlink(key);
        self.expired(key);
    }

    fn unlink(&mut self, key: &str) {
        unscoped(|| {
            cancel((NOTICES, key.to_owned()));
            cancel((NOTICE_POLL, key.to_owned()));
            cancel((RESUME, key.to_owned()));
        });
        let before = self.links.len();
        self.links.retain(|linked| linked.key != key);
        if self.links.len() != before {
            self.joined.changed();
        }
    }
}
