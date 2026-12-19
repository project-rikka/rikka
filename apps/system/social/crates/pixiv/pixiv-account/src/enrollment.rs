use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use pixiv_api::{Error, Result, oauth};
use pixiv_browser::Page;
use pixiv_client::{Link, SignIn};
use rikka_account_book::PendingAccount;
use rikka_web::{CloseReason, Event, Session, SessionSettings};

use crate::family::{Account, Family};

const FANBOX_SIGN_IN: &str = "https://www.fanbox.cc/login?return_to=https%3A%2F%2Fwww.fanbox.cc%2F";
const FANBOX_SITE: &str = "https://www.fanbox.cc/";
const FANBOX_COOKIE: &str = "FANBOXSESSID";

pub enum Step {
    Exchange(Pin<Box<dyn Future<Output = Result<Link>> + Send>>),
    CheckFanbox(Pin<Box<dyn Future<Output = bool> + Send>>),
}

impl std::fmt::Debug for Step {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Step::Exchange(_) => "Exchange",
            Step::CheckFanbox(_) => "CheckFanbox",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Pixiv,
    Exchanging,
    Fanbox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observed {
    Moved,
    Closed,
    Quiet,
}

pub struct Enrollment {
    family: Family,
    key: String,
    pending: Option<PendingAccount>,
    sign_in: Option<SignIn>,
    code: Option<String>,
    page: Arc<Page>,
    stage: Stage,
}

impl Enrollment {
    pub fn begin(family: &Family) -> Result<Enrollment> {
        let pending = family.reserve().map_err(storage)?;
        let key = pending
            .folder()
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::Storage("the account folder has no name".to_owned()))?
            .to_owned();
        let sign_in = SignIn::new();
        let page = open(family, &key)?;
        page.session().load(sign_in.url());
        Ok(Enrollment {
            family: family.clone(),
            key,
            pending: Some(pending),
            sign_in: Some(sign_in),
            code: None,
            page,
            stage: Stage::Pixiv,
        })
    }

    pub fn connect_fanbox(family: &Family, key: &str) -> Result<Enrollment> {
        let page = open(family, key)?;
        page.session().load(FANBOX_SIGN_IN);
        Ok(Enrollment {
            family: family.clone(),
            key: key.to_owned(),
            pending: None,
            sign_in: None,
            code: None,
            page,
            stage: Stage::Fanbox,
        })
    }

    #[must_use]
    pub fn session(&self) -> &Session {
        self.page.session()
    }

    #[must_use]
    pub fn stage(&self) -> Stage {
        self.stage
    }

    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn observe(&mut self, event: Event) -> Observed {
        match event {
            Event::NewSession(opening) => {
                let uri = opening.uri.clone();
                opening.deny();
                self.session().load(uri);
                Observed::Quiet
            }
            Event::LoadRequest(request) => match self.caught(&request.uri) {
                true => {
                    request.deny();
                    Observed::Moved
                }
                false => {
                    request.allow();
                    Observed::Quiet
                }
            },
            Event::PageStarted(_) | Event::PageStopped { .. } | Event::Changed => Observed::Moved,
            Event::Closed(CloseReason::EngineExited) => Observed::Closed,
            _ => Observed::Quiet,
        }
    }

    fn caught(&mut self, uri: &str) -> bool {
        if self.stage != Stage::Pixiv || self.code.is_some() {
            return false;
        }
        self.code = oauth::callback_code(uri);
        self.code.is_some()
    }

    pub fn next(&mut self, language: &str) -> Option<Step> {
        match self.stage {
            Stage::Pixiv => self
                .exchange(language)
                .map(|exchange| Step::Exchange(Box::pin(exchange))),
            Stage::Fanbox => self
                .fanbox_signed_in()
                .map(|check| Step::CheckFanbox(Box::pin(check))),
            Stage::Exchanging => None,
        }
    }

    fn exchange(
        &mut self,
        language: &str,
    ) -> Option<impl Future<Output = Result<Link>> + Send + use<>> {
        if self.stage != Stage::Pixiv {
            return None;
        }
        let code = self.code.take()?;
        let sign_in = self.sign_in.take()?;
        let folder = self.pending.as_ref()?.folder().to_owned();
        let language = language.to_owned();
        self.stage = Stage::Exchanging;
        Some(async move { pixiv_client::adopt(&folder, code, sign_in, &language).await })
    }

    pub fn exchanged(&mut self, link: &Link) -> Result<String> {
        let pending = self
            .pending
            .take()
            .ok_or_else(|| Error::Storage("the sign-in was already saved".to_owned()))?;
        let key = self
            .family
            .commit(pending, Account::from_me(&link.me))
            .map_err(storage)?;
        self.stage = Stage::Fanbox;
        self.session().load(FANBOX_SIGN_IN);
        Ok(key)
    }

    pub fn retry(&mut self) {
        if self.pending.is_none() {
            return;
        }
        let sign_in = SignIn::new();
        self.session().load(sign_in.url());
        self.sign_in = Some(sign_in);
        self.code = None;
        self.stage = Stage::Pixiv;
    }

    fn fanbox_signed_in(&self) -> Option<impl Future<Output = bool> + Send + use<>> {
        if self.stage != Stage::Fanbox || !self.session().page().uri.starts_with(FANBOX_SITE) {
            return None;
        }
        let page = Arc::clone(&self.page);
        Some(async move {
            match page.cookies(FANBOX_SITE).await {
                Ok(cookies) => cookies
                    .iter()
                    .any(|cookie| cookie.name == FANBOX_COOKIE && !cookie.value.is_empty()),
                Err(error) => {
                    tracing::debug!("failed to read FANBOX cookies: {error}");
                    false
                }
            }
        })
    }
}

impl Drop for Enrollment {
    fn drop(&mut self) {
        if self.pending.is_some() {
            self.family.discard_browser(&self.key);
        }
    }
}

impl std::fmt::Debug for Enrollment {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Enrollment")
            .field("stage", &self.stage)
            .finish_non_exhaustive()
    }
}

fn open(family: &Family, key: &str) -> Result<Arc<Page>> {
    family
        .browser(key)
        .open(SessionSettings::new().handle_load_requests(true))
        .map(Arc::new)
        .map_err(Error::unreachable)
}

fn storage(error: rikka_account_book::Error) -> Error {
    Error::Storage(error.to_string())
}
