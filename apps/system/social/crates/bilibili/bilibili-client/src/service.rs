use std::path::{Path, PathBuf};
use std::sync::Arc;

use bilibili_api::{Credentials, Error, Me, Mid, Poll, QrCode, Request, Result};
use rikka_account_book::{Accounts, FolderSecret, Record, Removal, Vault};
use rikka_secrets::schema;
use rikka_sync::Mutex;
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::device::Device;
use crate::runtime::{handle, now, run};
use crate::session::{Keeper, Session};

pub const VAULT: Vault = Vault::new(schema::BILIBILI);
const FOLDER: &str = "bilibili";
const CREDENTIALS: &str = "credentials";
const LABEL: &str = "bilibili sign-in";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub mid: Mid,
    pub name: String,
    pub face: String,
    pub premium: bool,
}

impl Account {
    #[must_use]
    pub fn from_me(me: &Me) -> Account {
        Account {
            mid: me.mid,
            name: me.name.clone(),
            face: me.face.clone(),
            premium: me.premium,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedAccount {
    pub key: String,
    pub account: Account,
}

impl Record for SavedAccount {
    const VAULT: Vault = VAULT;

    fn key(&self) -> &str {
        &self.key
    }

    fn is_same_account(&self, other: &SavedAccount) -> bool {
        self.account.mid == other.account.mid
    }
}

#[derive(Clone, Debug)]
pub struct Link {
    pub me: Arc<Me>,
    pub client: Client,
}

#[derive(Clone, Debug)]
pub struct Bilibili {
    device: Arc<Device>,
    accounts: Arc<Mutex<Accounts<SavedAccount>>>,
    guest: Client,
}

fn secret(folder: &Path) -> FolderSecret {
    VAULT.secret(folder).kind(CREDENTIALS)
}

fn keeper(folder: &Path) -> Keeper {
    let secret = secret(folder);
    Arc::new(move |credentials: &Credentials| {
        let secret = secret.clone();
        let credentials = credentials.clone();
        handle().spawn(async move {
            if let Err(error) = secret.renew(LABEL, &credentials).await {
                tracing::warn!("failed to keep the renewed bilibili sign-in: {error}");
            }
        });
    })
}

fn wait_aside(removal: Removal) {
    let spawned = std::thread::Builder::new()
        .name("rikka-bilibili-forget".into())
        .spawn(move || {
            if let Err(error) = removal.wait() {
                tracing::warn!("failed to remove a bilibili account folder: {error}");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!("failed to wait for an account removal: {error}");
    }
}

impl Bilibili {
    pub fn open(state: &Path) -> Result<Bilibili> {
        let root = state.join(FOLDER);
        let accounts: Accounts<SavedAccount> =
            Accounts::open(&root).map_err(|error| Error::Storage(error.to_string()))?;
        let device = Arc::new(Device::open(&root));
        let guest = Client::new(Session::new(Arc::clone(&device), None)?, None);
        Ok(Bilibili {
            device,
            accounts: Arc::new(Mutex::new(accounts)),
            guest,
        })
    }

    #[must_use]
    pub fn guest(&self) -> Client {
        self.guest.clone()
    }

    #[must_use]
    pub fn accounts(&self) -> Vec<SavedAccount> {
        self.accounts.lock().all().to_vec()
    }

    #[must_use]
    pub fn find(&self, key: &str) -> Option<SavedAccount> {
        self.accounts.lock().find(key).cloned()
    }

    fn folder(&self, key: &str) -> PathBuf {
        self.accounts.lock().folder(key)
    }

    pub fn update(&self, key: &str, account: Account) {
        let mut accounts = self.accounts.lock();
        if accounts
            .find(key)
            .is_none_or(|saved| saved.account == account)
        {
            return;
        }
        if let Err(error) = accounts.update(key, |saved| saved.account = account) {
            tracing::warn!("failed to update the bilibili account: {error}");
        }
    }

    pub fn forget(&self, key: &str) {
        let removal = self.accounts.lock().forget(key);
        match removal {
            Ok(Some(removal)) => wait_aside(removal),
            Ok(None) => {}
            Err(error) => tracing::warn!("failed to forget the bilibili account: {error}"),
        }
    }

    fn connect(&self, folder: &Path, credentials: Credentials) -> Result<Client> {
        let mid = credentials.mid().ok_or(Error::SignedOut)?;
        let session = Session::new(
            Arc::clone(&self.device),
            Some((credentials, keeper(folder))),
        )?;
        Ok(Client::new(session, Some(mid)))
    }

    async fn link(client: Client) -> Result<Link> {
        let me = client.nav().await?.me.ok_or(Error::SignedOut)?;
        Ok(Link {
            me: Arc::new(me),
            client,
        })
    }

    pub async fn resume(&self, key: &str) -> Result<Option<Link>> {
        let folder = self.folder(key);
        let secret = secret(&folder);
        let kept: Option<Credentials> =
            run(async move { secret.kept().await.map_err(|_| Error::Locked) }).await?;
        let Some(credentials) = kept else {
            return Ok(None);
        };
        let client = self.connect(&folder, credentials)?;
        let session = Arc::clone(client.session());
        match run(async move { session.refresh_if_needed().await }).await {
            Ok(()) | Err(Error::Refused { .. } | Error::Unreadable(_) | Error::Risk(_)) => {}
            Err(Error::SignedOut) => return Ok(None),
            Err(error) => return Err(error),
        }
        match Bilibili::link(client).await {
            Ok(link) => {
                self.update(key, Account::from_me(&link.me));
                Ok(Some(link))
            }
            Err(Error::SignedOut) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub async fn adopt(&self, credentials: Credentials) -> Result<(String, Link)> {
        let pending = self
            .accounts
            .lock()
            .reserve()
            .map_err(|error| Error::Storage(error.to_string()))?;
        let folder = pending.folder().to_owned();
        let client = self.connect(&folder, credentials.clone())?;
        let link = Bilibili::link(client).await?;
        let kept = secret(&folder);
        run(async move {
            kept.keep(LABEL, &credentials)
                .await
                .map_err(|error| Error::Storage(error.to_string()))
        })
        .await?;
        let account = Account::from_me(&link.me);
        let committed = self
            .accounts
            .lock()
            .commit(pending, |key| SavedAccount { key, account })
            .map_err(|error| Error::Storage(error.to_string()))?;
        if let Some(removal) = committed.replaced {
            wait_aside(removal);
        }
        Ok((committed.saved.key, link))
    }

    pub async fn qr_code(&self) -> Result<QrCode> {
        let session = Arc::clone(self.guest.session());
        let data = run(async move { session.data(&Request::qr_code()).await }).await?;
        QrCode::from_json(&data)
    }

    pub async fn poll(&self, code: &str) -> Result<Poll> {
        let session = Arc::clone(self.guest.session());
        let request = Request::qr_poll(code);
        let body = run(async move { session.body(&request).await }).await?;
        Poll::from_body(&body, now())
    }
}
