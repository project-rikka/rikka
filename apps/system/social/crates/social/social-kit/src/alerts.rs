use std::collections::VecDeque;

use crate::Address;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlertKind {
    Mention,
    Reply,
    Message,
    Reaction,
    Follow,
    Repost,
    Upload,
    Call,
    Notice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub service: &'static str,
    pub account: String,
    pub id: String,
    pub kind: AlertKind,
    pub title: String,
    pub body: String,
    pub picture: Option<String>,
    pub at: i64,
    pub unread: bool,
    pub address: Address,
}

impl Alert {
    #[must_use]
    pub fn key(&self) -> String {
        format!("{}:{}:{}:{}", self.service, self.account, self.id, self.at)
    }

    fn is(&self, account: &str, id: &str) -> bool {
        self.account == account && self.id == id
    }
}

#[derive(Clone, Debug)]
pub struct Alerts {
    limit: usize,
    items: VecDeque<Alert>,
}

impl Alerts {
    #[must_use]
    pub fn new(limit: usize) -> Alerts {
        Alerts {
            limit,
            items: VecDeque::new(),
        }
    }

    pub fn push(&mut self, alert: Alert) -> bool {
        let Some(index) = self
            .items
            .iter()
            .position(|known| known.is(&alert.account, &alert.id))
        else {
            return self.insert(alert);
        };
        let known = &mut self.items[index];
        if alert.at > known.at {
            self.items.remove(index);
            return self.insert(alert);
        }
        let read = known.unread && !alert.unread;
        if read {
            known.unread = false;
        }
        read
    }

    fn insert(&mut self, alert: Alert) -> bool {
        let at = self
            .items
            .iter()
            .position(|known| known.at <= alert.at)
            .unwrap_or(self.items.len());
        if at >= self.limit {
            return false;
        }
        self.items.insert(at, alert);
        self.items.truncate(self.limit);
        true
    }

    pub fn mark_read(&mut self, mut read: impl FnMut(&Alert) -> bool) -> bool {
        let mut changed = false;
        for alert in self.items.iter_mut().filter(|alert| alert.unread) {
            if read(alert) {
                alert.unread = false;
                changed = true;
            }
        }
        changed
    }

    #[must_use]
    pub fn get(&self, account: &str, id: &str) -> Option<&Alert> {
        self.items.iter().find(|known| known.is(account, id))
    }

    pub fn forget_account(&mut self, account: &str) {
        self.items.retain(|alert| alert.account != account);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Alert> {
        self.items.iter()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
