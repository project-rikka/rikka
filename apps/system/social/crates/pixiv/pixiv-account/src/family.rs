use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use pixiv_api::{Me, UserId};
use pixiv_browser::{Browser, Browsers};
use rikka_account_book::{Accounts, PendingAccount, Record, Vault};
use rikka_sync::Mutex;
use serde::{Deserialize, Serialize};

const FOLDER: &str = "pixiv";
const BROWSERS: &str = "browsers";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: u64,
    pub name: String,
    pub handle: String,
    pub avatar: Option<String>,
    pub premium: bool,
}

impl Account {
    #[must_use]
    pub fn from_me(me: &Me) -> Account {
        Account {
            id: me.id.get(),
            name: me.name.clone(),
            handle: me.account.clone(),
            avatar: me.avatar.clone(),
            premium: me.premium,
        }
    }

    #[must_use]
    pub fn user(&self) -> UserId {
        UserId::new(self.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAccount {
    pub key: String,
    pub account: Account,
}

impl Record for SavedAccount {
    const VAULT: Vault = pixiv_client::VAULT;

    fn key(&self) -> &str {
        &self.key
    }

    fn is_same_account(&self, other: &SavedAccount) -> bool {
        self.account.id == other.account.id
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Joined(String),
    Updated(String),
    Left(String),
}

#[derive(Clone, Debug)]
pub struct Family {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    accounts: Mutex<Accounts<SavedAccount>>,
    browsers: Browsers,
    listeners: Mutex<Vec<UnboundedSender<Change>>>,
}

impl Family {
    pub fn open(state: &Path) -> rikka_account_book::Result<Family> {
        let root = state.join(FOLDER);
        let accounts: Accounts<SavedAccount> = Accounts::open(&root)?;
        let kept: Vec<String> = accounts
            .all()
            .iter()
            .map(|saved| saved.key.clone())
            .collect();
        Ok(Family {
            inner: Arc::new(Inner {
                accounts: Mutex::new(accounts),
                browsers: Browsers::new(root.join(BROWSERS), &kept),
                listeners: Mutex::new(Vec::new()),
            }),
        })
    }

    #[must_use]
    pub fn all(&self) -> Vec<SavedAccount> {
        self.inner.accounts.lock().all().to_vec()
    }

    #[must_use]
    pub fn find(&self, key: &str) -> Option<SavedAccount> {
        self.inner.accounts.lock().find(key).cloned()
    }

    #[must_use]
    pub fn current(&self) -> Option<SavedAccount> {
        self.inner.accounts.lock().current().cloned()
    }

    #[must_use]
    pub fn folder(&self, key: &str) -> PathBuf {
        self.inner.accounts.lock().folder(key)
    }

    #[must_use]
    pub fn browser(&self, key: &str) -> Browser {
        self.inner.browsers.browser(key)
    }

    #[must_use]
    pub fn listen(&self) -> UnboundedReceiver<Change> {
        let (told, heard) = unbounded();
        self.inner.listeners.lock().push(told);
        heard
    }

    pub fn update(&self, key: &str, account: Account) {
        let changed = {
            let mut accounts = self.inner.accounts.lock();
            let before = accounts.find(key).map(|saved| saved.account.clone());
            if before.as_ref() == Some(&account) || before.is_none() {
                false
            } else if let Err(error) = accounts.update(key, |saved| saved.account = account) {
                tracing::warn!("failed to update the pixiv account: {error}");
                false
            } else {
                true
            }
        };
        if changed {
            self.tell(Change::Updated(key.to_owned()));
        }
    }

    pub fn forget(&self, key: &str) {
        let removal = self.inner.accounts.lock().forget(key);
        match removal {
            Ok(Some(removal)) => {
                wait_aside(removal);
                self.inner.browsers.discard(key);
                self.tell(Change::Left(key.to_owned()));
            }
            Ok(None) => {}
            Err(error) => tracing::warn!("failed to forget the pixiv account: {error}"),
        }
    }

    pub(crate) fn reserve(&self) -> rikka_account_book::Result<PendingAccount> {
        self.inner.accounts.lock().reserve()
    }

    pub(crate) fn commit(
        &self,
        pending: PendingAccount,
        account: Account,
    ) -> rikka_account_book::Result<String> {
        let (committed, replaced) = {
            let mut accounts = self.inner.accounts.lock();
            let replaced = accounts
                .all()
                .iter()
                .find(|saved| saved.account.id == account.id)
                .map(|saved| saved.key.clone());
            let committed = accounts.commit(pending, |key| SavedAccount { key, account })?;
            (committed, replaced)
        };
        let key = committed.saved.key;
        if let Some(removal) = committed.replaced {
            wait_aside(removal);
        }
        if let Some(old) = replaced {
            self.inner.browsers.discard(&old);
            self.tell(Change::Left(old));
        }
        self.tell(Change::Joined(key.clone()));
        Ok(key)
    }

    pub(crate) fn discard_browser(&self, key: &str) {
        self.inner.browsers.discard(key);
    }

    fn tell(&self, change: Change) {
        self.inner
            .listeners
            .lock()
            .retain(|listener| listener.unbounded_send(change.clone()).is_ok());
    }
}

fn wait_aside(removal: rikka_account_book::Removal) {
    let spawned = std::thread::Builder::new()
        .name("rikka-pixiv-forget".into())
        .spawn(move || {
            if let Err(error) = removal.wait() {
                tracing::warn!("failed to remove a pixiv account folder: {error}");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!("failed to wait for an account removal: {error}");
    }
}
