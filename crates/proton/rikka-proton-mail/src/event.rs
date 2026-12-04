use rikka_proton_account::{Address, AddressId, EventId, Refresh};
use rikka_proton_api::change;
use serde::Deserialize;

use crate::conversation::Conversation;
use crate::count::LabelCount;
use crate::identifier::{ConversationId, LabelId, MessageId};
use crate::label::Label;
use crate::message::MessageMetadata;

change!(MessageEvent, MessageId, message, MessageMetadata, "Message");
change!(
    ConversationEvent,
    ConversationId,
    conversation,
    Conversation,
    "Conversation"
);
change!(LabelEvent, LabelId, label, Label, "Label");
change!(AddressEvent, AddressId, address, Address, "Address");

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Event {
    #[serde(rename = "EventID", default)]
    pub id: EventId,
    #[serde(default)]
    pub refresh: Refresh,
    #[serde(default, deserialize_with = "rikka_proton_api::flag::deserialize")]
    pub more: bool,
    #[serde(default)]
    pub messages: Vec<MessageEvent>,
    #[serde(default)]
    pub conversations: Vec<ConversationEvent>,
    #[serde(default)]
    pub labels: Vec<LabelEvent>,
    #[serde(default)]
    pub addresses: Vec<AddressEvent>,
    #[serde(default)]
    pub message_counts: Option<Vec<LabelCount>>,
    #[serde(default)]
    pub conversation_counts: Option<Vec<LabelCount>>,
    #[serde(default)]
    pub used_space: Option<i64>,
}

impl Event {
    #[must_use]
    pub fn needs_refresh(&self) -> bool {
        !self.refresh.is_none()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
            && self.conversations.is_empty()
            && self.labels.is_empty()
            && self.addresses.is_empty()
            && self.message_counts.is_none()
            && self.conversation_counts.is_none()
    }
}
