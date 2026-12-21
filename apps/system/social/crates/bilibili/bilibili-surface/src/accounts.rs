use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bilibili_api::{Conversation, Credentials, NoticeKind, NoticePage, Poll, QrCode, Unread};
use bilibili_client::Link;
use rikka_app::prelude::*;
use rikka_web::{
    CloseReason, Event, InjectAt, MessageHandler, SignInPortal, UserContent, UserScript, World,
};
use social_kit::{Alert, AlertKind, ViewId};

use crate::hub::{Bili, Linked, Qr};
use crate::nav::Route;
use crate::surface::SERVICE;

const RESUME: &str = "bilibili-resume";
const QR: &str = "bilibili-qr";
const QR_POLL: &str = "bilibili-qr-poll";
const QR_EVERY: Duration = Duration::from_secs(2);
const PORTAL: &str = "bilibili-portal";
const PORTAL_COOKIES: &str = "bilibili-portal-cookies";
const ADOPT: &str = "bilibili-adopt";
const POLL: &str = "bilibili-poll";
const POLL_EVERY: Duration = Duration::from_secs(120);
const LIST: &str = "bilibili-list-notices";
const SIGN_IN_PAGE: &str =
    "https://passport.bilibili.com/login?gourl=https%3A%2F%2Fwww.bilibili.com%2F";
const LANDING: &str = "https://www.bilibili.com/";
const MESSAGE: &str = "rikkaBilibiliRefresh";
const SCRIPT: &str = r#"(() => {
  if (window.__rikkaBilibiliHooked) return;
  window.__rikkaBilibiliHooked = true;
  const post = (token) => {
    if (typeof token !== "string" || token.length < 8 || window.__rikkaBilibiliSent === token) return;
    window.__rikkaBilibiliSent = token;
    try { window.rikka.messageHandlers.rikkaBilibiliRefresh.postMessage(token); } catch (_) {}
  };
  const read = (body) => {
    const data = body && body.data;
    if (data && typeof data.refresh_token === "string") post(data.refresh_token);
  };
  const answers = /passport-login\/web\/(login|login\/sms|qrcode\/poll)/;
  const open = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, url) {
    if (answers.test(String(url))) {
      this.addEventListener("load", () => { try { read(JSON.parse(this.responseText)); } catch (_) {} });
    }
    return open.apply(this, arguments);
  };
  const original = window.fetch;
  window.fetch = function (input, init) {
    const url = typeof input === "string" ? input : (input && input.url) || "";
    return original.apply(this, arguments).then((response) => {
      if (answers.test(url)) response.clone().json().then(read).catch(() => {});
      return response;
    });
  };
  try { const kept = localStorage.getItem("ac_time_value"); if (kept) post(kept); } catch (_) {}
})();"#;

struct Listed {
    page: NoticePage,
    unread: u32,
}

fn alert_kind(kind: NoticeKind) -> AlertKind {
    match kind {
        NoticeKind::Reply => AlertKind::Reply,
        NoticeKind::Mention => AlertKind::Mention,
        NoticeKind::Like => AlertKind::Reaction,
    }
}

impl Bili {
    pub(crate) fn start_accounts(&mut self) {
        for saved in self.service.accounts() {
            self.resume(saved.key);
        }
    }

    fn resume(&mut self, key: String) {
        if self.failures.contains_key(&key) {
            self.failures.remove(&key);
        }
        let service = self.service.clone();
        let resumed = key.clone();
        spawn_keyed(
            (RESUME, key.clone()),
            async move { service.resume(&resumed).await },
            move |bili: &mut Bili, resumed: bilibili_api::Result<Option<Link>>| match resumed {
                Ok(Some(link)) => bili.install(key.clone(), link),
                Ok(None) => bili.expired(&key),
                Err(error) => {
                    bili.failures.insert(key.clone(), error.to_string());
                }
            },
        );
    }

    fn expired(&mut self, key: &str) {
        let name = self
            .service
            .find(key)
            .map(|saved| saved.account.name)
            .unwrap_or_default();
        self.failures.insert(
            key.to_owned(),
            tr!("bilibili.accounts.expired", name = name.as_str()).to_string(),
        );
    }

    pub(crate) fn retry(&mut self) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        act_unscoped(move |bili: &mut Bili| bili.resume(key.clone()));
    }

    pub(crate) fn install(&mut self, key: String, link: Link) {
        self.saved.set(self.service.accounts());
        self.failures.remove(&key);
        let linked = Linked {
            key: key.clone(),
            me: Arc::clone(&link.me),
            client: link.client,
            unread: Tracked::new(Unread::default()),
            conversations: Tracked::new(Arc::from([])),
        };
        match self.links.iter().position(|known| known.key == key) {
            Some(at) => self.links[at] = linked,
            None => self.links.push(linked),
        }
        self.joined.changed();
        let unclaimed: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.current.is_none() && !*view.signing.open)
            .map(|(id, _)| *id)
            .collect();
        for id in unclaimed {
            if let Some(view) = self.views.get_mut(&id) {
                view.current.set(Some(key.clone()));
                view.feeds.clear();
            }
        }
        for id in self.views_of(&key) {
            act_keyed(id, Bili::view_mut, Bili::arrive);
        }
        self.poll(key.clone());
        let polled = key.clone();
        unscoped(|| {
            every_keyed((POLL, key), POLL_EVERY, move |bili: &mut Bili| {
                skip_view();
                bili.poll(polled.clone());
            });
        });
    }

    pub(crate) fn signed_out(&mut self, key: &str) {
        self.expired(key);
        self.links.retain(|linked| linked.key != key);
        self.joined.changed();
        unscoped(|| cancel((POLL, key.to_owned())));
    }

    pub(crate) fn sign_out(&mut self) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        if let Some(client) = self.client_of(&key) {
            unscoped(|| {
                spawn(
                    async move { client.sign_out().await },
                    |_: &mut Bili, done: bilibili_api::Result<()>| {
                        skip_view();
                        if let Err(error) = done {
                            tracing::debug!("bilibili sign-out answered: {error}");
                        }
                    },
                );
            });
        }
        self.forget_account(&key);
    }

    pub(crate) fn forget_account(&mut self, key: &str) {
        self.service.forget(key);
        self.links.retain(|linked| linked.key != key);
        self.alerts.forget_account(key);
        self.alerted.changed();
        self.joined.changed();
        self.failures.remove(key);
        self.saved.set(self.service.accounts());
        unscoped(|| cancel((POLL, key.to_owned())));
        let next = self.links.first().map(|linked| linked.key.clone());
        let orphans: Vec<ViewId> = self
            .views
            .iter()
            .filter(|(_, view)| view.current.as_deref() == Some(key))
            .map(|(id, _)| *id)
            .collect();
        for id in orphans {
            if let Some(view) = self.views.get_mut(&id) {
                view.current.set(next.clone());
                view.feeds.clear();
            }
            act_keyed(id, Bili::view_mut, Bili::arrive);
        }
    }

    pub(crate) fn switch_account(&mut self, key: Option<String>) {
        if self.here().current.as_ref() == key.as_ref() {
            return;
        }
        let view = self.here_mut();
        view.current.set(key);
        view.feeds.clear();
        self.arrive();
        self.shown.changed();
    }

    pub(crate) fn arrive(&mut self) {
        if *self.here().signing.open {
            return;
        }
        let signed_in = self.is_signed_in();
        let top = self.here().nav.top().clone();
        if top.needs_account() && !signed_in {
            self.here_mut()
                .nav
                .root(Route::Home(crate::nav::HomeTab::Recommended));
        }
        self.open_top();
    }

    pub(crate) fn poll(&mut self, key: String) {
        let Some(linked) = self.linked(&key) else {
            return;
        };
        let client = linked.client.clone();
        unscoped(|| {
            spawn_keyed(
                ("bilibili-poll-work", key.clone()),
                async move {
                    let unread = client.unread().await?;
                    let conversations = client.conversations().await?;
                    Ok((unread, conversations))
                },
                move |bili: &mut Bili,
                      polled: bilibili_api::Result<(Unread, Vec<Conversation>)>| {
                    match polled {
                        Ok((unread, conversations)) => bili.polled(&key, unread, conversations),
                        Err(error) if error.is_signed_out() => bili.signed_out(&key),
                        Err(error) => {
                            skip_view();
                            tracing::debug!("failed to poll bilibili: {error}");
                        }
                    }
                },
            )
        });
    }

    fn polled(&mut self, key: &str, unread: Unread, conversations: Vec<Conversation>) {
        let Some(linked) = self.linked_mut(key) else {
            return;
        };
        let before = *linked.unread;
        if before != unread {
            linked.unread.set(unread);
        }
        let conversations: Arc<[Conversation]> = conversations.into();
        if *linked.conversations != conversations {
            linked.conversations.set(conversations);
            self.shown.changed();
        }
        for kind in NoticeKind::ALL {
            if before.of(kind) > 0 && unread.of(kind) == 0 {
                self.notices_read(key, kind);
            }
        }
    }

    pub(crate) fn list_notices(&mut self, key: &str) {
        let Some(linked) = self.linked_mut(key) else {
            return;
        };
        let unread = *linked.unread;
        let kinds: Vec<(NoticeKind, u32)> = NoticeKind::ALL
            .into_iter()
            .map(|kind| (kind, unread.of(kind)))
            .filter(|(_, count)| *count > 0)
            .collect();
        if kinds.is_empty() {
            return;
        }
        linked.unread.set(
            kinds
                .iter()
                .fold(unread, |unread, (kind, _)| unread.without(*kind)),
        );
        let client = linked.client.clone();
        let key = key.to_owned();
        unscoped(|| {
            spawn_keyed(
                (LIST, key.clone()),
                async move {
                    let mut listed = Vec::new();
                    for (kind, unread) in kinds {
                        match client.notices(kind, None).await {
                            Ok(page) => listed.push(Listed { page, unread }),
                            Err(error) => {
                                tracing::debug!("failed to read bilibili {kind:?} notices: {error}")
                            }
                        }
                    }
                    listed
                },
                move |bili: &mut Bili, listed: Vec<Listed>| bili.notices_listed(&key, listed),
            );
        });
    }

    pub(crate) fn notices_seen(&mut self, kind: NoticeKind) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        if let Some(linked) = self.linked_mut(&key) {
            let unread = linked.unread.without(kind);
            if *linked.unread != unread {
                linked.unread.set(unread);
            }
        }
        self.notices_read(&key, kind);
    }

    fn notices_read(&mut self, key: &str, kind: NoticeKind) {
        let kind = alert_kind(kind);
        if self
            .alerts
            .mark_read(|alert| alert.account == key && alert.kind == kind)
        {
            self.alerted.changed();
        }
    }

    fn notices_listed(&mut self, key: &str, listed: Vec<Listed>) {
        if self.linked(key).is_none() {
            return;
        }
        let mut added = false;
        for Listed { page, unread } in listed {
            for (index, notice) in page.notices.into_iter().enumerate() {
                let body = match notice.said.is_empty() {
                    true => notice.title.clone(),
                    false => notice.said.clone(),
                };
                added |= self.alerts.push(Alert {
                    service: SERVICE.slug,
                    account: key.to_owned(),
                    id: format!("{:?}-{}", notice.kind, notice.id),
                    kind: alert_kind(notice.kind),
                    title: notice.user.name.clone(),
                    body,
                    picture: Some(notice.user.face.clone()).filter(|face| !face.is_empty()),
                    at: notice.at * 1000,
                    unread: index < unread as usize,
                    address: social_kit::Address::new(
                        Some(key.to_owned()),
                        notice
                            .url
                            .clone()
                            .unwrap_or_else(|| bilibili_api::Address::Notifications.url()),
                    ),
                });
            }
        }
        match added {
            true => self.alerted.changed(),
            false => skip_view(),
        }
    }

    pub(crate) fn refresh_inbox(&mut self) {
        let keys: Vec<String> = self.links.iter().map(|linked| linked.key.clone()).collect();
        for key in keys {
            self.poll(key);
        }
    }

    pub(crate) fn sign_in(&mut self) {
        let signing = &mut self.here_mut().signing;
        signing.open.set(true);
        signing.error.set(None);
        signing.adopting.set(false);
        signing.portal = None;
        signing.web_refresh = None;
        signing.shown.changed();
        cancel(PORTAL);
        self.fetch_qr();
    }

    pub(crate) fn fetch_qr(&mut self) {
        self.here_mut().signing.qr.set(Qr::Fetching);
        let service = self.service.clone();
        spawn_keyed(
            QR,
            async move { service.qr_code().await },
            |bili: &mut Bili, code: bilibili_api::Result<QrCode>| match code {
                Ok(code) => {
                    bili.here_mut().signing.qr.set(Qr::Showing {
                        code: code.code.clone(),
                        url: code.url,
                        scanned: false,
                    });
                    let polled = code.code;
                    every_keyed(QR_POLL, QR_EVERY, move |bili: &mut Bili| {
                        bili.poll_qr(polled.clone())
                    });
                }
                Err(error) => bili
                    .here_mut()
                    .signing
                    .qr
                    .set(Qr::Failed(error.to_string())),
            },
        );
    }

    fn poll_qr(&mut self, code: String) {
        skip_view();
        if !*self.here().signing.open {
            cancel(QR_POLL);
            return;
        }
        let service = self.service.clone();
        let asked = code.clone();
        spawn_keyed(
            "bilibili-qr-answer",
            async move { service.poll(&asked).await },
            move |bili: &mut Bili, poll: bilibili_api::Result<Poll>| {
                let still = matches!(&*bili.here().signing.qr, Qr::Showing { code: shown, .. } if *shown == code);
                if !still {
                    skip_view();
                    return;
                }
                match poll {
                    Ok(Poll::Waiting) => skip_view(),
                    Ok(Poll::Scanned) => {
                        if let Qr::Showing { scanned, .. } = &mut *bili.here_mut().signing.qr
                            && !*scanned
                        {
                            *scanned = true;
                        } else {
                            skip_view();
                        }
                    }
                    Ok(Poll::Expired) => {
                        cancel(QR_POLL);
                        bili.here_mut().signing.qr.set(Qr::Expired);
                    }
                    Ok(Poll::Confirmed(credentials)) => {
                        cancel(QR_POLL);
                        bili.adopt(credentials);
                    }
                    Err(error) => {
                        skip_view();
                        tracing::debug!("bilibili sign-in poll failed: {error}");
                    }
                }
            },
        );
    }

    pub(crate) fn sign_in_web(&mut self) {
        cancel(QR_POLL);
        let content = UserContent::new()
            .script(
                UserScript::new("rikka-bilibili-refresh", SCRIPT)
                    .inject_at(InjectAt::Start)
                    .world(World::Page),
            )
            .handler(MessageHandler::new(MESSAGE).world(World::Page));
        let portal = match SignInPortal::open(SIGN_IN_PAGE, content) {
            Ok(portal) => portal,
            Err(error) => {
                self.here_mut().signing.error.set(Some(error.to_string()));
                return;
            }
        };
        if let Some(events) = portal.session().events() {
            stream_keyed(PORTAL, events, |bili: &mut Bili, event: Event| {
                bili.portal_heard(event)
            });
        }
        let signing = &mut self.here_mut().signing;
        signing.portal = Some(portal);
        signing.shown.changed();
    }

    pub(crate) fn leave_web(&mut self) {
        cancel(PORTAL);
        cancel(PORTAL_COOKIES);
        let signing = &mut self.here_mut().signing;
        signing.portal = None;
        signing.shown.changed();
        self.fetch_qr();
    }

    fn portal_heard(&mut self, event: Event) {
        let Some(portal) = &self.here().signing.portal else {
            skip_view();
            return;
        };
        match event {
            Event::NewSession(opening) => {
                portal.follow(opening);
                skip_view();
            }
            Event::ScriptMessage(message) if message.name == MESSAGE => {
                if let Some(token) = message
                    .body
                    .as_str()
                    .map(str::trim)
                    .filter(|token| !token.is_empty())
                {
                    self.here_mut().signing.web_refresh = Some(token.to_owned());
                }
                skip_view();
            }
            Event::Changed | Event::PageStopped { .. }
                if portal.session().page().uri.starts_with(LANDING) =>
            {
                let reading = portal.cookies(LANDING);
                spawn_keyed(
                    PORTAL_COOKIES,
                    async move {
                        reading.await.map(|cookies| {
                            cookies
                                .into_iter()
                                .filter(|cookie| !cookie.name.is_empty())
                                .map(|cookie| (cookie.name, cookie.value))
                                .collect::<BTreeMap<String, String>>()
                        })
                    },
                    |bili: &mut Bili, cookies: rikka_web::Result<BTreeMap<String, String>>| {
                        bili.portal_cookies(cookies)
                    },
                );
                skip_view();
            }
            Event::Closed(CloseReason::EngineExited) => {
                self.leave_web();
                self.here_mut()
                    .signing
                    .error
                    .set(Some(tr!("bilibili.signing.page-closed").to_string()));
            }
            _ => skip_view(),
        }
    }

    fn portal_cookies(&mut self, cookies: rikka_web::Result<BTreeMap<String, String>>) {
        let cookies = match cookies {
            Ok(cookies) => cookies,
            Err(error) => {
                tracing::warn!("failed to read bilibili sign-in cookies: {error}");
                skip_view();
                return;
            }
        };
        let refresh = self.here().signing.web_refresh.clone();
        let Ok(credentials) = Credentials::from_cookies(cookies, refresh) else {
            skip_view();
            return;
        };
        cancel(PORTAL);
        self.here_mut().signing.portal = None;
        self.adopt(credentials);
    }

    fn adopt(&mut self, credentials: Credentials) {
        self.here_mut().signing.adopting.set(true);
        let service = self.service.clone();
        spawn_keyed(
            ADOPT,
            async move { service.adopt(credentials).await },
            |bili: &mut Bili, adopted: bilibili_api::Result<(String, Link)>| {
                bili.here_mut().signing.adopting.set(false);
                match adopted {
                    Ok((key, link)) => {
                        let name = link.me.name.clone();
                        let signing = &mut bili.here_mut().signing;
                        signing.open.set(false);
                        signing.shown.changed();
                        bili.here_mut().current.set(Some(key.clone()));
                        bili.here_mut().feeds.clear();
                        bili.links.retain(|known| known.key != key);
                        bili.install(key, link);
                        bili.show_toast(
                            tr!("bilibili.accounts.welcome", name = name.as_str()).to_string(),
                        );
                    }
                    Err(error) => {
                        bili.here_mut().signing.error.set(Some(error.to_string()));
                        bili.fetch_qr();
                    }
                }
            },
        );
    }

    pub(crate) fn leave_sign_in(&mut self) {
        cancel(QR_POLL);
        cancel(PORTAL);
        let signing = &mut self.here_mut().signing;
        signing.open.set(false);
        signing.portal = None;
        signing.shown.changed();
        self.arrive();
    }
}
