pub mod marks;
pub mod navigation;
pub mod reading;

use discord_client::{Client, Link};
use discord_core::{Account, Area, Store, Update, Updates};

use crate::account::marks::Marks;

pub use navigation::Navigation;
pub use navigation::{Location, Scope};

pub struct LinkedAccount {
    pub key: String,
    pub account: Account,
    pub client: Client,
    store: Store,
    pub marks: Marks,
}

impl LinkedAccount {
    pub(crate) fn new(key: &str, link: Link) -> (LinkedAccount, Updates) {
        let linked = LinkedAccount {
            key: key.to_owned(),
            account: link.account,
            client: link.client,
            store: Store::default(),
            marks: Marks::default(),
        };
        (linked, link.updates)
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub(crate) fn describe(&mut self, account: Account) {
        self.account = account;
    }

    pub(crate) fn apply(&mut self, update: Update) -> Vec<Area> {
        self.change(|store| store.apply(update))
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Store) -> Vec<Area>) -> Vec<Area> {
        let areas = change(&mut self.store);
        self.marks.invalidate(&areas);
        for area in &areas {
            if let Area::Channel(channel) = area
                && self.store.channel(channel).is_none()
            {
                self.marks.forget(channel);
            }
        }
        areas
    }
}

impl std::fmt::Debug for LinkedAccount {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LinkedAccount")
            .field("key", &self.key)
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}
