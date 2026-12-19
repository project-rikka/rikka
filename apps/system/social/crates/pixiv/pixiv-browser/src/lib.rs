use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use rikka_sync::Mutex;
use rikka_web::{Cookie, Profile, Runtime, Session, SessionSettings};

const REMOVER: &str = "rikka-pixiv-browser-remove";

#[derive(Clone, Debug)]
pub struct Browsers {
    shared: Arc<Mutex<Shared>>,
}

#[derive(Debug)]
struct Shared {
    root: PathBuf,
    held: HashMap<String, Weak<Held>>,
    doomed: HashSet<String>,
}

#[derive(Debug)]
struct Held {
    key: String,
    runtime: Option<Runtime>,
    shared: Weak<Mutex<Shared>>,
}

#[derive(Clone, Debug)]
pub struct Browser {
    browsers: Browsers,
    key: String,
}

#[derive(Debug)]
pub struct Page {
    session: Session,
    held: Arc<Held>,
}

impl Browsers {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, kept: &[String]) -> Browsers {
        let root = root.into();
        sweep(&root, kept);
        Browsers {
            shared: Arc::new(Mutex::new(Shared {
                root,
                held: HashMap::new(),
                doomed: HashSet::new(),
            })),
        }
    }

    #[must_use]
    pub fn browser(&self, key: &str) -> Browser {
        Browser {
            browsers: self.clone(),
            key: key.to_owned(),
        }
    }

    fn hold(&self, key: &str) -> rikka_web::Result<Arc<Held>> {
        let mut shared = self.shared.lock();
        if let Some(held) = shared.held.get(key).and_then(Weak::upgrade) {
            return Ok(held);
        }
        shared.doomed.remove(key);
        let runtime = Runtime::builder()
            .profile(Profile::Persistent(shared.root.join(key)))
            .start()?;
        let held = Arc::new(Held {
            key: key.to_owned(),
            runtime: Some(runtime),
            shared: Arc::downgrade(&self.shared),
        });
        shared.held.insert(key.to_owned(), Arc::downgrade(&held));
        Ok(held)
    }

    pub fn discard(&self, key: &str) {
        let mut shared = self.shared.lock();
        let live = shared
            .held
            .get(key)
            .is_some_and(|held| held.strong_count() > 0);
        match live {
            true => {
                shared.doomed.insert(key.to_owned());
            }
            false => {
                shared.held.remove(key);
                remove_later(shared.root.join(key));
            }
        }
    }
}

impl Browser {
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn open(&self, settings: SessionSettings) -> rikka_web::Result<Page> {
        let held = self.browsers.hold(&self.key)?;
        let session = held.runtime().session(settings)?;
        Ok(Page { session, held })
    }
}

impl Page {
    #[must_use]
    pub fn session(&self) -> &Session {
        &self.session
    }

    pub async fn cookies(&self, site: &str) -> rikka_web::Result<Vec<Cookie>> {
        self.held
            .runtime()
            .storage()
            .cookies(site, &self.session.partition())
            .await
    }
}

impl Held {
    fn runtime(&self) -> &Runtime {
        self.runtime
            .as_ref()
            .expect("a held browser keeps its runtime until dropped")
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        drop(self.runtime.take());
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        let mut shared = shared.lock();
        let gone = shared
            .held
            .get(&self.key)
            .is_none_or(|held| held.strong_count() == 0);
        if gone {
            shared.held.remove(&self.key);
        }
        if gone && shared.doomed.remove(&self.key) {
            remove_later(shared.root.join(&self.key));
        }
    }
}

fn sweep(root: &Path, kept: &[String]) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let known = name
            .to_str()
            .is_some_and(|name| kept.iter().any(|kept| kept == name));
        if !known {
            remove(&entry.path());
        }
    }
}

fn remove_later(folder: PathBuf) {
    let spawned = std::thread::Builder::new()
        .name(REMOVER.into())
        .spawn(move || {
            rikka_web::wait_for_closed_runtimes();
            remove(&folder);
        });
    if let Err(error) = spawned {
        tracing::warn!("failed to spawn {REMOVER}: {error}");
    }
}

fn remove(folder: &Path) {
    match std::fs::remove_dir_all(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => tracing::warn!(
            "failed to remove the browser profile {}: {error}",
            folder.display()
        ),
    }
}
