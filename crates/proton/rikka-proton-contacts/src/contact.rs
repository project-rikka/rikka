use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::card::{CardType, ContactCard};
use crate::contact_email::ContactEmail;
use crate::identifier::{ContactId, GroupId};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Contact {
    #[serde(rename = "ID", default)]
    pub id: ContactId,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "UID", default)]
    pub uid: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub modify_time: Timestamp,
    #[serde(rename = "ContactEmails", default)]
    pub emails: Vec<ContactEmail>,
    #[serde(rename = "LabelIDs", default)]
    pub groups: Vec<GroupId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<ContactCard>,
}

impl Contact {
    #[must_use]
    pub fn card(&self, kind: CardType) -> Option<&ContactCard> {
        self.cards.iter().find(|card| card.kind == kind)
    }

    #[must_use]
    pub fn has_cards(&self) -> bool {
        !self.cards.is_empty()
    }
}
