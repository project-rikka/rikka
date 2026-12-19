use std::time::Duration;

use fanbox_api::{Address, Notice, Page};
use fanbox_client::Client;
use pixiv_account::{Change, Enrollment, Observed, Stage, Step};
use pixiv_client::Link;
use rikka_app::prelude::*;
use rikka_web::Event;
use social_kit::{Alert, AlertKind, ViewId};

use crate::hub::{Bond, Fanbox, Linked};
use crate::nav::Route;
use crate::surface::SERVICE;

const FAMILY: &str = "fanbox-family";
const PORTAL: &str = "fanbox-sign-in-portal";
const SIGN_IN: &str = "fanbox-sign-in";
const CHECK: &str = "fanbox-check";
const NOTICES: &str = "fanbox-notices";
const NOTICE_POLL: &str = "fanbox-notice-poll";
const NOTICE_PERIOD: Duration = Duration::from_secs(600);
const COMMENTED: &str = "on_post_comment";
const LIKED: &str = "on_post_like";

impl Fanbox {
    pub(crate) fn start_accounts(&mut self) {
        stream_keyed(FAMILY, self.family.listen(), Fanbox::family_changed);
        for saved in self.family.all() {
            self.link(saved.key);
        }
    }

    fn family_changed(&mut self, change: Change) {
        self.saved.set(self.family.all());
        match change {
            Change::Joined(key) => match self.linked(&key).map(|linked| (*linked.bond).clone()) {
                Some(Bond::Connected | Bond::Checking) => {}
                Some(Bond::Unconnected | Bond::Failed(_)) => self.check(key),
                None => self.link(key),
            },
            Change::Updated(_) => {}
            Change::Left(key) => self.unlink(&key),
        }
    }

    fn link(&mut self, key: String) {
        if self.linked(&key).is_some() {
            return;
        }
        self.links.push(Linked {
            key: key.clone(),
            client: Client::new(self.family.browser(&key)),
            bond: Tracked::new(Bond::Checking),
            unread: Tracked::new(0),
        });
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
        self.check(key);
    }

    pub(crate) fn check(&mut self, key: String) {
        let Some(linked) = self.linked_mut(&key) else {
            return;
        };
        if *linked.bond != Bond::Checking {
            linked.bond.set(Bond::Checking);
        }
        let client = linked.client.clone();
        spawn_keyed(
            (CHECK, key.clone()),
            async move { client.signed_in().await },
            move |fanbox: &mut Fanbox, signed: fanbox_api::Result<bool>| {
                let bond = match signed {
                    Ok(true) => Bond::Connected,
                    Ok(false) => Bond::Unconnected,
                    Err(error) => Bond::Failed(error.to_string()),
                };
                fanbox.bonded(&key, bond);
            },
        );
    }

    pub(crate) fn recheck(&mut self) {
        if let Some(key) = self.current_key().map(str::to_owned) {
            act_unscoped(move |fanbox: &mut Fanbox| fanbox.check(key.clone()));
        }
    }

    fn bonded(&mut self, key: &str, bond: Bond) {
        let connected = bond == Bond::Connected;
        let Some(linked) = self.linked_mut(key) else {
            return;
        };
        linked.bond.set(bond);
        if !connected {
            return;
        }
        for id in self.views_of(key) {
            act_keyed(id, Fanbox::view_mut, Fanbox::arrive);
        }
        self.poll_notices(key.to_owned());
        let polled = key.to_owned();
        every_keyed(
            (NOTICES, key.to_owned()),
            NOTICE_PERIOD,
            move |fanbox: &mut Fanbox| {
                fanbox.poll_notices(polled.clone());
            },
        );
    }

    pub(crate) fn arrive(&mut self) {
        if *self.here().signing.open {
            return;
        }
        let view = self.here_mut();
        view.feeds.clear();
        view.nav.root(Route::Home);
        self.open_top();
    }

    fn poll_notices(&mut self, key: String) {
        skip_view();
        let Some(client) = self.client_of(&key) else {
            return;
        };
        spawn_keyed(
            (NOTICE_POLL, key.clone()),
            async move { futures_util::try_join!(client.unread_notices(), client.notices(1)) },
            move |fanbox: &mut Fanbox, result: fanbox_api::Result<(u32, Page<Notice>)>| match result
            {
                Ok((unread, page)) => fanbox.notices_landed(&key, unread, &page),
                Err(error) if error.is_signed_out() => fanbox.disconnected(&key),
                Err(error) => {
                    skip_view();
                    tracing::debug!("failed to read FANBOX notifications: {error}");
                }
            },
        );
    }

    pub(crate) fn notices_landed(&mut self, key: &str, unread: u32, page: &Page<Notice>) {
        let Some(linked) = self.linked_mut(key) else {
            return;
        };
        if *linked.bond != Bond::Connected {
            return;
        }
        if *linked.unread != unread {
            linked.unread.set(unread);
        }
        let mut added = false;
        for notice in page.items.iter().take(unread as usize) {
            added |= self.alerts.push(Alert {
                service: SERVICE.slug,
                account: key.to_owned(),
                id: notice.id.clone(),
                kind: match notice.kind.as_str() {
                    COMMENTED => AlertKind::Reply,
                    LIKED => AlertKind::Reaction,
                    _ => AlertKind::Upload,
                },
                title: notice.title.clone(),
                body: notice.detail.clone(),
                picture: notice.picture.clone(),
                at: notice.at.as_millisecond(),
                address: social_kit::Address::new(
                    Some(key.to_owned()),
                    notice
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

    pub(crate) fn connect(&mut self) {
        cancel(PORTAL);
        cancel(SIGN_IN);
        let enrollment = match self.current_key().map(str::to_owned) {
            Some(key) => Enrollment::connect_fanbox(&self.family, &key),
            None => Enrollment::begin(&self.family),
        };
        self.open_enrollment(enrollment);
    }

    pub(crate) fn add_account(&mut self) {
        cancel(PORTAL);
        cancel(SIGN_IN);
        let enrollment = Enrollment::begin(&self.family);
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
                    stream_keyed(PORTAL, events, move |fanbox: &mut Fanbox, event: Event| {
                        fanbox.portal_event(attempt, event);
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
            Observed::Moved => self.advance(attempt),
            Observed::Quiet => {}
            Observed::Closed => {
                cancel(PORTAL);
                let signing = &mut self.here_mut().signing;
                signing.enrollment = None;
                signing.shown.changed();
                signing
                    .error
                    .set(Some(tr!("fanbox.signing.page-closed").to_string()));
            }
        }
    }

    fn advance(&mut self, attempt: u64) {
        let language = rikka_i18n::current_locale().language().to_owned();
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
                spawn_keyed(
                    SIGN_IN,
                    exchange,
                    move |fanbox: &mut Fanbox, linked: pixiv_api::Result<Link>| {
                        fanbox.exchanged(attempt, linked);
                    },
                );
            }
            Some(Step::CheckFanbox(check)) => {
                signing.checking = true;
                spawn(check, move |fanbox: &mut Fanbox, signed: bool| {
                    let signing = &mut fanbox.here_mut().signing;
                    signing.checking = false;
                    if signed && signing.attempt == attempt {
                        fanbox.finish_sign_in();
                    }
                });
            }
            None => {}
        }
    }

    fn exchanged(&mut self, attempt: u64, linked: pixiv_api::Result<Link>) {
        let signing = &mut self.here_mut().signing;
        if signing.attempt != attempt {
            return;
        }
        signing.verifying.set(false);
        signing.shown.changed();
        let Some(enrollment) = signing.enrollment.as_mut() else {
            return;
        };
        let committed = linked.and_then(|link| enrollment.exchanged(&link));
        match committed {
            Ok(key) => {
                signing.error.set(None);
                self.here_mut().current.set(Some(key));
            }
            Err(error) => {
                enrollment.retry();
                signing.error.set(Some(error.to_string()));
            }
        }
    }

    pub(crate) fn finish_sign_in(&mut self) {
        let key = self
            .here()
            .signing
            .enrollment
            .as_ref()
            .map(|enrollment| enrollment.key().to_owned());
        self.leave_sign_in();
        if let Some(key) = key {
            self.here_mut().current.set(Some(key.clone()));
            act_unscoped(move |fanbox: &mut Fanbox| match fanbox.linked(&key) {
                Some(_) => fanbox.check(key.clone()),
                None => fanbox.link(key.clone()),
            });
        }
    }

    pub(crate) fn switch_account(&mut self, key: String) {
        if self.current_key() == Some(key.as_str()) || self.family.find(&key).is_none() {
            return;
        }
        self.here_mut().current.set(Some(key.clone()));
        if self.client().is_some() {
            self.arrive();
        }
    }

    pub(crate) fn sign_out(&mut self) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        self.family.forget(&key);
    }

    pub(crate) fn disconnected(&mut self, key: &str) {
        stop_notices(key);
        if let Some(linked) = self.linked_mut(key) {
            linked.bond.set(Bond::Unconnected);
        }
    }

    fn unlink(&mut self, key: &str) {
        stop_notices(key);
        unscoped(|| cancel((CHECK, key.to_owned())));
        self.links.retain(|linked| linked.key != key);
        self.joined.changed();
        self.alerts.forget_account(key);
        self.alerted.changed();
        let next = self.links.first().map(|linked| linked.key.clone());
        for id in self.views_of(key) {
            if let Some(view) = self.views.get_mut(&id) {
                view.current.set(next.clone());
                view.feeds.clear();
            }
            if next.is_some() {
                act_keyed(id, Fanbox::view_mut, Fanbox::arrive);
            }
        }
    }
}

fn stop_notices(key: &str) {
    unscoped(|| {
        cancel((NOTICES, key.to_owned()));
        cancel((NOTICE_POLL, key.to_owned()));
    });
}
