use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::address::MailAddress;
use crate::identifier::{ConversationId, LabelId};
use crate::message::MessageMetadata;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConversationLabel {
    #[serde(rename = "ID", default)]
    pub id: LabelId,
    #[serde(
        rename = "ContextTime",
        default,
        with = "rikka_proton_api::unix_seconds"
    )]
    pub time: Timestamp,
    #[serde(rename = "ContextSize", default)]
    pub size: i64,
    #[serde(rename = "ContextNumMessages", default)]
    pub messages: i64,
    #[serde(rename = "ContextNumUnread", default)]
    pub unread: i64,
    #[serde(rename = "ContextNumAttachments", default)]
    pub attachments: i64,
    #[serde(
        rename = "ContextExpirationTime",
        default,
        with = "rikka_proton_api::unix_seconds"
    )]
    pub expiration_time: Timestamp,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Conversation {
    #[serde(rename = "ID", default)]
    pub id: ConversationId,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub senders: Vec<MailAddress>,
    #[serde(default)]
    pub recipients: Vec<MailAddress>,
    #[serde(default)]
    pub labels: Vec<ConversationLabel>,
    #[serde(rename = "NumMessages", default)]
    pub messages: i64,
    #[serde(rename = "NumUnread", default)]
    pub unread: i64,
    #[serde(rename = "NumAttachments", default)]
    pub attachments: i64,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub order: i64,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub context_time: Timestamp,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub expiration_time: Timestamp,
}

impl Conversation {
    #[must_use]
    pub fn label(&self, id: &LabelId) -> Option<&ConversationLabel> {
        self.labels.iter().find(|label| &label.id == id)
    }

    #[must_use]
    pub fn is_unread(&self) -> bool {
        self.unread > 0
    }
}

#[derive(Debug, Clone, Default)]
pub struct ConversationThread {
    conversation: Conversation,
    messages: Vec<MessageMetadata>,
}

impl ConversationThread {
    #[must_use]
    pub fn new(conversation: Conversation, messages: Vec<MessageMetadata>) -> ConversationThread {
        ConversationThread {
            conversation,
            messages,
        }
    }

    #[must_use]
    pub fn conversation(&self) -> &Conversation {
        &self.conversation
    }

    #[must_use]
    pub fn messages(&self) -> &[MessageMetadata] {
        &self.messages
    }

    #[must_use]
    pub fn into_parts(self) -> (Conversation, Vec<MessageMetadata>) {
        (self.conversation, self.messages)
    }
}
