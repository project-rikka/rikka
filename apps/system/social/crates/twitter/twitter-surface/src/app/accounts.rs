use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rikka_account_book::PendingAccount;
use rikka_app::prelude::*;
use rikka_web::{CloseReason, Cookie, Event};
use social_kit::ViewId;
use twitter_client::{BadgeCounts, COOKIE_SITE, Feed, Link, SIGN_IN_URL};
use twitter_core::{Cookies, Error, SavedAccount};

use super::{Linked, Twitter};
use crate::chats::Mail;
use crate::navigation::Route;

const PORTAL: &str = "twitter-sign-in-portal";
const SIGN_IN: &str = "twitter-sign-in";
const RESUME: &str = "twitter-resume";
const BADGES: &str = "twitter-badges";
const BADGE_PERIOD: Duration = Duration::from_secs(60);

impl Twitter {
    pub(crate) fn resume_all(&mut self) {
        for saved in self.accounts.all().to_vec() {
            self.resume(&saved);
        }
    }

    fn resume(&mut self, saved: &SavedAccount) {
        if self.failures.contains_key(&saved.key) {
            self.failures.remove(&saved.key);
        }
        let folder = self.accounts.folder(&saved.key);
        let language = self.language.clone();
        let key = saved.key.clone();
        spawn_keyed(
            (RESUME, key.clone()),
            async move { twitter_client::resume(&folder, &language).await },
            move |twitter: &mut Twitter, resumed: twitter_core::Result<Option<Link>>| {
                twitter.resumed(&key, resumed);
            },
        );
    }

    fn resumed(&mut self, key: &str, resumed: twitter_core::Result<Option<Link>>) {
        if self.accounts.find(key).is_none() {
            return;
        }
        match resumed {
            Ok(Some(link)) => self.install(key.to_owned(), link),
            Ok(None) => {
                let name = self
                    .accounts
                    .find(key)
                    .map(|saved| saved.account.handle.clone())
                    .unwrap_or_default();
                self.failures.insert(
                    key.to_owned(),
                    tr!("twitter.accounts.expired", name = name.as_str()).to_string(),
                );
            }
            Err(error) => {
                self.failures.insert(key.to_owned(), error.to_string());
            }
        }
    }

    pub(crate) fn retry(&mut self) {
        let Some(saved) = self
            .current_key()
            .and_then(|key| self.accounts.find(key))
            .cloned()
        else {
            return;
        };
        act_unscoped(move |twitter: &mut Twitter| twitter.resume(&saved));
    }

    pub(crate) fn sign_in(&mut self) {
        self.close_overlays();
        cancel(SIGN_IN);
        cancel(PORTAL);
        let view = self.here_mut();
        match view.signing.begin(SIGN_IN_URL) {
            Ok(attempt) => {
                if let Some(events) = view.signing.session().and_then(rikka_web::Session::events) {
                    stream_keyed(
                        PORTAL,
                        events,
                        move |twitter: &mut Twitter, event: Event| {
                            twitter.portal_event(attempt, event);
                        },
                    );
                }
            }
            Err(message) => view.signing.fail(message),
        }
    }

    pub(crate) fn leave_sign_in(&mut self) {
        cancel(PORTAL);
        cancel(SIGN_IN);
        self.here_mut().signing.close();
    }

    fn portal_event(&mut self, attempt: u64, event: Event) {
        skip_view();
        let signing = &mut self.here_mut().signing;
        if !signing.is_attempt(attempt) {
            return;
        }
        match event {
            Event::NewSession(opening) => {
                if let Some(portal) = signing.portal() {
                    portal.follow(opening);
                }
            }
            Event::PageStopped { .. } | Event::Changed => self.check_cookies(attempt),
            Event::Closed(CloseReason::EngineExited) => {
                cancel(PORTAL);
                signing.fail(tr!("twitter.signing.page-closed").to_string());
            }
            _ => {}
        }
    }

    fn check_cookies(&mut self, attempt: u64) {
        let signing = &mut self.here_mut().signing;
        let Some(portal) = signing.portal() else {
            return;
        };
        let address = portal.session().page().uri.clone();
        if !(address.starts_with("https://x.com/") || address.starts_with("https://twitter.com/")) {
            return;
        }
        let cookies = portal.cookies(COOKIE_SITE);
        if !signing.try_check() {
            return;
        }
        spawn(
            cookies,
            move |twitter: &mut Twitter, found: rikka_web::Result<Vec<Cookie>>| {
                twitter.here_mut().signing.checked();
                match found {
                    Ok(found) => twitter.cookies_found(attempt, found),
                    Err(error) => tracing::warn!("failed to read sign-in cookies: {error}"),
                }
            },
        );
    }

    fn cookies_found(&mut self, attempt: u64, found: Vec<Cookie>) {
        if !self.here().signing.is_attempt(attempt) {
            return;
        }
        let mut cookies = Cookies::new();
        for cookie in found {
            if cookie.host.trim_start_matches('.').ends_with("x.com") {
                cookies.set(cookie.name, cookie.value);
            }
        }
        if !cookies.is_signed_in() {
            return;
        }
        cancel(PORTAL);
        self.here_mut().signing.verifying();
        let pending = match self.accounts.reserve() {
            Ok(pending) => pending,
            Err(error) => {
                self.here_mut().signing.fail(error.to_string());
                return;
            }
        };
        let folder: PathBuf = pending.folder().to_owned();
        let language = self.language.clone();
        spawn_keyed(
            SIGN_IN,
            async move {
                let linked = twitter_client::adopt(&folder, cookies, &language).await;
                (pending, linked)
            },
            move |twitter: &mut Twitter,
                  (pending, linked): (PendingAccount, twitter_core::Result<Link>)| {
                twitter.signed(attempt, pending, linked);
            },
        );
    }

    fn signed(
        &mut self,
        attempt: u64,
        pending: PendingAccount,
        linked: twitter_core::Result<Link>,
    ) {
        if !self.here().signing.is_attempt(attempt) {
            return;
        }
        let link = match linked {
            Ok(link) => link,
            Err(Error::Cancelled) => return,
            Err(error) => {
                self.here_mut().signing.fail(error.to_string());
                return;
            }
        };
        let account = link.account.clone();
        match self
            .accounts
            .commit(pending, |key| SavedAccount { key, account })
        {
            Ok(committed) => {
                if let Some(removal) = committed.replaced {
                    spawn_blocking(
                        move || removal.wait(),
                        |result: rikka_account_book::Result<()>| {
                            if let Err(error) = result {
                                tracing::warn!("failed to remove a replaced account: {error}");
                            }
                        },
                    );
                }
                let key = committed.saved.key;
                let view = self.here_mut();
                view.signing.close();
                view.current.set(Some(key.clone()));
                self.saved.set(self.accounts.all().to_vec());
                let link = std::cell::Cell::new(Some(link));
                act_unscoped(move |twitter: &mut Twitter| {
                    if let Some(link) = link.take() {
                        twitter.install(key.clone(), link);
                    }
                });
            }
            Err(error) => self.here_mut().signing.fail(error.to_string()),
        }
    }

    fn install(&mut self, key: String, link: Link) {
        let account = link.account.clone();
        if let Err(error) = self.accounts.update(&key, |saved| saved.account = account) {
            tracing::warn!("failed to update the saved account: {error}");
        }
        self.saved.set(self.accounts.all().to_vec());
        self.failures.remove(&key);
        let linked = Linked {
            key: key.clone(),
            me: Arc::clone(&link.user),
            link,
            badges: Tracked::new(BadgeCounts::default()),
            mail: Mail::new(),
        };
        match self.links.iter().position(|known| known.key == key) {
            Some(at) => self.links[at] = linked,
            None => self.links.push(linked),
        }
        self.joined.changed();
        let unclaimed: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.current.is_none() && !view.signing.is_open())
            .map(|(id, _)| *id)
            .collect();
        for id in unclaimed {
            if let Some(view) = self.views.get_mut(&id) {
                view.current.set(Some(key.clone()));
            }
        }
        for id in self.views_of(&key) {
            act_keyed(id, Twitter::view_mut, Twitter::arrive);
        }
        self.poll_badges(key.clone());
        let polled = key.clone();
        every_keyed(
            (BADGES, key.clone()),
            BADGE_PERIOD,
            move |twitter: &mut Twitter| {
                twitter.poll_badges(polled.clone());
            },
        );
        self.check_mail(&key);
        self.fetch_alerts(&key);
    }

    pub(crate) fn arrive(&mut self) {
        let view = self.here_mut();
        view.feeds.clear();
        view.chats.reset();
        view.nav.root(Route::Home(Feed::ForYou));
        self.composer_reset();
        self.open_top();
        self.load(crate::feeds::FeedKey::Trends, crate::feeds::Loading::First);
    }

    fn poll_badges(&mut self, key: String) {
        skip_view();
        let Some(client) = self.client_of(&key) else {
            return;
        };
        spawn(
            async move { client.badge_counts().await },
            move |twitter: &mut Twitter, counts: twitter_core::Result<BadgeCounts>| match counts {
                Ok(counts) => match twitter.linked_mut(&key) {
                    Some(linked) if counts != *linked.badges => {
                        let more = counts.notifications > linked.badges.notifications;
                        linked.badges.set(counts);
                        if more {
                            twitter.fetch_alerts(&key);
                        }
                    }
                    _ => skip_view(),
                },
                Err(error) if error.is_signed_out() => twitter.signed_out(&key),
                Err(error) => tracing::debug!("failed to read badge counts: {error}"),
            },
        );
    }

    pub(crate) fn clear_notification_badge(&mut self) {
        let Some(linked) = self.here_linked_mut() else {
            return;
        };
        if linked.badges.notifications != 0 {
            let mut counts = *linked.badges;
            counts.notifications = 0;
            linked.badges.set(counts);
        }
    }

    pub(crate) fn switch_account(&mut self, key: String) {
        self.close_overlays();
        if self.current_key() == Some(key.as_str()) || self.accounts.find(&key).is_none() {
            return;
        }
        self.here_mut().current.set(Some(key.clone()));
        if self.linked(&key).is_some() {
            self.arrive();
        }
    }

    pub(crate) fn sign_out(&mut self) {
        self.close_overlays();
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        act_unscoped(move |twitter: &mut Twitter| twitter.forget_account(&key));
    }

    pub(crate) fn forget_account(&mut self, key: &str) {
        self.unlink(key);
        match self.accounts.forget(key) {
            Ok(Some(removal)) => {
                spawn_blocking(
                    move || removal.wait(),
                    |result: rikka_account_book::Result<()>| {
                        if let Err(error) = result {
                            tracing::warn!("failed to remove the account: {error}");
                        }
                    },
                );
            }
            Ok(None) => {}
            Err(error) => tracing::warn!("failed to forget the account: {error}"),
        }
        self.saved.set(self.accounts.all().to_vec());
        self.failures.remove(key);
        self.alerts.forget_account(key);
        self.alerted.changed();
        let next = self.links.first().map(|linked| linked.key.clone());
        for id in self.views_of(key) {
            if let Some(view) = self.views.get_mut(&id) {
                view.current.set(next.clone());
            }
            if next.is_some() {
                act_keyed(id, Twitter::view_mut, Twitter::arrive);
            }
        }
    }

    pub(crate) fn signed_out_here(&mut self) {
        if let Some(key) = self.current_key().map(str::to_owned) {
            self.signed_out(&key);
        }
    }

    pub(crate) fn signed_out(&mut self, key: &str) {
        if self.linked(key).is_none() {
            return;
        }
        let handle = self
            .linked(key)
            .map(|linked| linked.me.handle.clone())
            .unwrap_or_default();
        self.unlink(key);
        self.failures.insert(
            key.to_owned(),
            tr!("twitter.accounts.expired", name = handle.as_str()).to_string(),
        );
    }

    fn unlink(&mut self, key: &str) {
        unscoped(|| {
            cancel((BADGES, key.to_owned()));
            cancel((RESUME, key.to_owned()));
        });
        self.stop_mail(key);
        let before = self.links.len();
        self.links.retain(|linked| linked.key != key);
        if self.links.len() != before {
            self.joined.changed();
        }
    }
}
