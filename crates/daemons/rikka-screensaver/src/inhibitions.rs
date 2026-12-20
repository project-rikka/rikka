use std::collections::BTreeMap;

use rikka_sync::Mutex;

/// One program keeping the session from idling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inhibition {
    pub cookie: u32,
    pub owner: String,
    pub application: String,
    pub reason: String,
}

#[derive(Debug, Default)]
struct Held {
    last: u32,
    by_cookie: BTreeMap<u32, Inhibition>,
}

pub(crate) struct Inhibitions {
    held: Mutex<Held>,
    changed: Box<dyn Fn(bool) + Send + Sync>,
}

impl Inhibitions {
    pub(crate) fn new(changed: Box<dyn Fn(bool) + Send + Sync>) -> Inhibitions {
        Inhibitions {
            held: Mutex::new(Held::default()),
            changed,
        }
    }

    pub(crate) fn inhibit(&self, owner: &str, application: String, reason: String) -> u32 {
        let mut held = self.held.lock();
        let first = held.by_cookie.is_empty();
        let mut cookie = held.last.wrapping_add(1).max(1);
        while held.by_cookie.contains_key(&cookie) {
            cookie = cookie.wrapping_add(1).max(1);
        }
        held.last = cookie;
        held.by_cookie.insert(
            cookie,
            Inhibition {
                cookie,
                owner: owner.to_owned(),
                application,
                reason,
            },
        );
        if first {
            (self.changed)(true);
        }
        cookie
    }

    pub(crate) fn release(&self, owner: &str, cookie: u32) {
        self.drop_where(|inhibition| inhibition.cookie == cookie && inhibition.owner == owner);
    }

    pub(crate) fn forget(&self, owner: &str) {
        self.drop_where(|inhibition| inhibition.owner == owner);
    }

    pub(crate) fn held(&self) -> Vec<Inhibition> {
        self.held.lock().by_cookie.values().cloned().collect()
    }

    fn drop_where(&self, matches: impl Fn(&Inhibition) -> bool) {
        let mut held = self.held.lock();
        let before = held.by_cookie.len();
        held.by_cookie.retain(|_, inhibition| !matches(inhibition));
        if before > 0 && held.by_cookie.is_empty() {
            (self.changed)(false);
        }
    }
}

impl std::fmt::Debug for Inhibitions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inhibitions")
            .field("held", &self.held.lock().by_cookie.len())
            .finish_non_exhaustive()
    }
}
