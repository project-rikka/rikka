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
    pub address: Address,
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
        if self
            .items
            .iter()
            .any(|known| known.id == alert.id && known.account == alert.account)
        {
            return false;
        }
        let at = self
            .items
            .iter()
            .position(|known| known.at <= alert.at)
            .unwrap_or(self.items.len());
        self.items.insert(at, alert);
        self.items.truncate(self.limit);
        true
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
