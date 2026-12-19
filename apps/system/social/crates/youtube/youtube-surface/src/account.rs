use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_account_book::{FolderSecret, Vault};
use rikka_app::prelude::*;
use rikka_innertube::{Cookies, Innertube, Jar, Keep, Keeping, PROOF};
use rikka_web::{CloseReason, Event, SignInPortal, UserContent};
use youtube_api::{OwnedChannel, PageId, Roster, Subscription, YouTube};

use crate::tube::Tube;

pub(crate) use youtube_api::Account;

const VAULT: Vault = Vault::new("os.rikka.YouTube");
const KIND: &str = "cookies";
const LABEL: &str = "YouTube sign-in";
const CHANNEL_KIND: &str = "channel";
const CHANNEL_LABEL: &str = "YouTube channel";
const SIGN_IN: &str = "https://accounts.google.com/ServiceLogin?service=youtube&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26next%3D%252F";
const LANDING: &str = "https://www.youtube.com/";
const PORTAL: &str = "youtube-portal";
const PORTAL_COOKIES: &str = "youtube-portal-cookies";
const RESUME: &str = "youtube-resume";
const SWITCH: &str = "youtube-switch";
const ROSTER: &str = "youtube-roster";
const GUIDE: &str = "youtube-guide";

pub(crate) enum Session {
    Connecting,
    Guest,
    SignedIn {
        account: Account,
        subscriptions: Vec<Subscription>,
        roster: Vec<OwnedChannel>,
        switching: bool,
    },
}

struct Keyring {
    folder: PathBuf,
}

impl Keep for Keyring {
    fn keep(&self, cookies: Cookies) -> Keeping {
        let secret = secret(&self.folder);
        Box::pin(async move {
            if let Err(error) = secret.renew(LABEL, &cookies).await {
                tracing::warn!("failed to save YouTube cookies: {error}");
            }
        })
    }
}

fn secret(folder: &Path) -> FolderSecret {
    VAULT.secret(folder).kind(KIND)
}

fn channel_secret(folder: &Path) -> FolderSecret {
    VAULT.secret(folder).kind(CHANNEL_KIND)
}

async fn chosen(folder: &Path) -> Option<PageId> {
    match channel_secret(folder).kept::<Option<String>>().await {
        Ok(kept) => kept.flatten().map(PageId::new),
        Err(error) => {
            tracing::warn!("failed to read the chosen YouTube channel: {error}");
            None
        }
    }
}

async fn choose(folder: &Path, page: Option<&PageId>) -> Result<(), String> {
    channel_secret(folder)
        .keep(CHANNEL_LABEL, &page.map(PageId::as_str))
        .await
        .map_err(|error| error.to_string())
}

async fn account_of(tube: &Arc<Innertube>) -> Result<Account, String> {
    YouTube::new(Arc::clone(tube))
        .account()
        .await
        .map_err(|error| error.to_string())
}

fn innertube(folder: &Path, cookies: Cookies) -> rikka_innertube::Result<Arc<Innertube>> {
    let jar = Jar::new(
        cookies,
        Keyring {
            folder: folder.to_owned(),
        },
    )?;
    Ok(Arc::new(Innertube::new(Tube::locale(), Some(jar))))
}

struct Link {
    tube: Arc<Innertube>,
    account: Account,
    stranded: bool,
}

type Linked = Result<Option<Link>, String>;

type Switched = Result<(Arc<Innertube>, Account), String>;

async fn link(folder: PathBuf, cookies: Option<Cookies>) -> Linked {
    let (cookies, page) = match cookies {
        Some(cookies) => {
            secret(&folder)
                .keep(LABEL, &cookies)
                .await
                .map_err(|error| error.to_string())?;
            choose(&folder, None).await?;
            (cookies, None)
        }
        None => match secret(&folder).kept::<Cookies>().await {
            Ok(Some(cookies)) => (cookies, chosen(&folder).await),
            Ok(None) => return Ok(None),
            Err(error) => return Err(error.to_string()),
        },
    };
    let owner = innertube(&folder, cookies).map_err(|error| error.to_string())?;
    if page.is_some() {
        let acting = Arc::new(owner.acting_for(page.clone()));
        match account_of(&acting).await {
            Ok(account) => {
                return Ok(Some(Link {
                    tube: acting,
                    account,
                    stranded: false,
                }));
            }
            Err(reason) => tracing::warn!("failed to act as the chosen YouTube channel: {reason}"),
        }
    }
    let account = account_of(&owner).await?;
    Ok(Some(Link {
        tube: owner,
        account,
        stranded: page.is_some(),
    }))
}

impl Tube {
    pub(crate) fn resume_account(&mut self) {
        let folder = self.folders.state.clone();
        unscoped(|| {
            spawn_keyed(
                RESUME,
                link(folder, None),
                |tube: &mut Tube, linked: Linked| {
                    tube.linked(linked, false);
                },
            );
        });
    }

    fn linked(&mut self, linked: Linked, asked: bool) {
        match linked {
            Ok(Some(link)) => {
                self.signed_in(link.tube, link.account, Vec::new());
                if link.stranded {
                    self.notify(tr!("youtube.account.channel-unavailable").to_string());
                }
                self.reload_subscriptions();
                self.reload_roster();
            }
            Ok(None) => {
                self.session = Session::Guest;
                self.each_view(Tube::arrive);
            }
            Err(reason) => {
                tracing::warn!("YouTube sign-in failed: {reason}");
                self.session = Session::Guest;
                if asked {
                    self.notify(
                        tr!("youtube.account.failed", reason = reason.as_str()).to_string(),
                    );
                } else {
                    self.notify(tr!("youtube.account.expired").to_string());
                }
                self.each_view(Tube::arrive);
            }
        }
    }

    pub(crate) fn sign_in(&mut self) {
        let portal = match SignInPortal::open(SIGN_IN, UserContent::new()) {
            Ok(portal) => portal,
            Err(error) => {
                self.notify(
                    tr!(
                        "youtube.account.failed",
                        reason = error.to_string().as_str()
                    )
                    .to_string(),
                );
                return;
            }
        };
        if let Some(events) = portal.session().events() {
            stream_keyed(PORTAL, events, |tube: &mut Tube, event: Event| {
                tube.portal_heard(event)
            });
        }
        self.here_mut().portal = Some(portal);
    }

    pub(crate) fn cancel_sign_in(&mut self) {
        cancel(PORTAL);
        cancel(PORTAL_COOKIES);
        self.here_mut().portal = None;
    }

    fn portal_heard(&mut self, event: Event) {
        let Some(portal) = &self.here().portal else {
            skip_view();
            return;
        };
        match event {
            Event::NewSession(opening) => {
                portal.follow(opening);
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
                                .collect::<Cookies>()
                        })
                    },
                    |tube: &mut Tube, cookies: rikka_web::Result<Cookies>| {
                        tube.portal_cookies(cookies);
                    },
                );
                skip_view();
            }
            Event::Closed(CloseReason::EngineExited) => {
                self.cancel_sign_in();
                self.notify(tr!("youtube.account.page-closed").to_string());
            }
            _ => skip_view(),
        }
    }

    fn portal_cookies(&mut self, cookies: rikka_web::Result<Cookies>) {
        let cookies = match cookies {
            Ok(cookies) => cookies,
            Err(error) => {
                tracing::warn!("failed to read sign-in cookies: {error}");
                skip_view();
                return;
            }
        };
        if !PROOF.iter().any(|proof| cookies.contains_key(*proof)) {
            skip_view();
            return;
        }
        cancel(PORTAL);
        self.here_mut().portal = None;
        self.session = Session::Connecting;
        let folder = self.folders.state.clone();
        unscoped(|| {
            spawn_keyed(
                RESUME,
                link(folder, Some(cookies)),
                |tube: &mut Tube, linked: Linked| {
                    tube.linked(linked, true);
                },
            );
        });
    }

    pub(crate) fn acting_page(&self) -> Option<&PageId> {
        self.youtube.innertube().page()
    }

    pub(crate) fn switch_channel(&mut self, page: Option<PageId>) {
        if self.acting_page() == page.as_ref() {
            return;
        }
        let Session::SignedIn { switching, .. } = &mut self.session else {
            return;
        };
        *switching = true;
        let acting = Arc::new(self.youtube.innertube().acting_for(page.clone()));
        let folder = self.folders.state.clone();
        unscoped(|| {
            spawn_keyed(
                SWITCH,
                async move {
                    let account = account_of(&acting).await?;
                    if let Err(reason) = choose(&folder, page.as_ref()).await {
                        tracing::warn!("failed to remember the chosen YouTube channel: {reason}");
                    }
                    Ok((acting, account))
                },
                |tube: &mut Tube, switched: Switched| tube.switched(switched),
            );
        });
    }

    fn switched(&mut self, switched: Switched) {
        let Session::SignedIn {
            roster, switching, ..
        } = &mut self.session
        else {
            return;
        };
        match switched {
            Ok((acting, account)) => {
                let roster = std::mem::take(roster);
                let name = account.name.clone();
                self.signed_in(acting, account, roster);
                self.reload_subscriptions();
                self.notify(tr!("youtube.account.switched", name = name.as_str()).to_string());
            }
            Err(reason) => {
                *switching = false;
                tracing::warn!("failed to switch the YouTube channel: {reason}");
                self.notify(
                    tr!("youtube.account.switch-failed", reason = reason.as_str()).to_string(),
                );
            }
        }
    }

    fn reload_roster(&mut self) {
        let youtube = self.youtube.clone();
        unscoped(|| {
            spawn_keyed(
                ROSTER,
                async move { youtube.roster().await },
                |tube: &mut Tube, found: youtube_api::Result<Roster>| match found {
                    Ok(found) => {
                        if let Session::SignedIn { roster, .. } = &mut tube.session {
                            *roster = found.channels;
                        }
                    }
                    Err(error) => {
                        tracing::warn!("failed to list the account's channels: {error}");
                        skip_view();
                    }
                },
            );
        });
    }

    pub(crate) fn sign_out(&mut self) {
        let account = VAULT.secret(&self.folders.state);
        unscoped(|| {
            cancel(SWITCH);
            cancel(ROSTER);
            spawn(
                async move { account.forget().await },
                |tube: &mut Tube, forgotten: rikka_account_book::Result<()>| {
                    if let Err(error) = forgotten {
                        tracing::warn!("failed to forget the YouTube sign-in: {error}");
                    }
                    tube.signed_out();
                },
            );
        });
    }

    pub(crate) fn reload_subscriptions(&mut self) {
        if !self.is_signed_in() {
            return;
        }
        let youtube = self.youtube.clone();
        unscoped(|| {
            spawn_keyed(
                GUIDE,
                async move { youtube.subscriptions().await },
                |tube: &mut Tube, found: youtube_api::Result<Vec<Subscription>>| match found {
                    Ok(found) => {
                        if let Session::SignedIn { subscriptions, .. } = &mut tube.session {
                            *subscriptions = found;
                        }
                    }
                    Err(error) => {
                        tracing::warn!("failed to load subscriptions: {error}");
                        skip_view();
                    }
                },
            );
        });
    }

    pub(crate) fn subscriptions(&self) -> &[Subscription] {
        match &self.session {
            Session::SignedIn { subscriptions, .. } => subscriptions,
            _ => &[],
        }
    }
}
