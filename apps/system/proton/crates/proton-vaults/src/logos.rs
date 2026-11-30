use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::error::Result;
use crate::logo::Logo;

const FETCHES_AT_ONCE: usize = 4;

#[derive(Debug, Default)]
pub struct Logos {
    logos: Arc<HashMap<String, Logo>>,
    queued: VecDeque<String>,
    fetching: HashSet<String>,
    settled: HashSet<String>,
}

impl Logos {
    #[must_use]
    pub fn new() -> Logos {
        Logos::default()
    }

    #[must_use]
    pub fn all(&self) -> Arc<HashMap<String, Logo>> {
        Arc::clone(&self.logos)
    }

    #[must_use]
    pub fn get(&self, domain: &str) -> Option<&Logo> {
        self.logos.get(domain)
    }

    pub fn want(&mut self, domains: impl IntoIterator<Item = String>) {
        self.queued.clear();
        for domain in domains {
            if !self.settled.contains(&domain)
                && !self.fetching.contains(&domain)
                && !self.queued.contains(&domain)
            {
                self.queued.push_back(domain);
            }
        }
    }

    pub fn start_fetch(&mut self) -> Option<String> {
        if self.fetching.len() >= FETCHES_AT_ONCE {
            return None;
        }
        let domain = self.queued.pop_front()?;
        self.fetching.insert(domain.clone());
        Some(domain)
    }

    pub fn land(&mut self, domain: String, fetched: Result<Option<Logo>>) -> bool {
        self.fetching.remove(&domain);
        let Ok(logo) = fetched else {
            return false;
        };
        self.settled.insert(domain.clone());
        match logo {
            Some(logo) => {
                if self
                    .logos
                    .get(&domain)
                    .is_some_and(|known| known.bytes == logo.bytes)
                {
                    return false;
                }
                Arc::make_mut(&mut self.logos).insert(domain, logo);
                true
            }
            None => {
                self.logos.contains_key(&domain)
                    && Arc::make_mut(&mut self.logos).remove(&domain).is_some()
            }
        }
    }

    pub fn renew(&mut self) {
        self.settled.clear();
    }
}
