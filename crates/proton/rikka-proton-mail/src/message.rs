use jiff::Timestamp;
use std::collections::BTreeMap;

use rikka_proton_account::AddressId;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::address::MailAddress;
use crate::attachment::Attachment;
use crate::flags::MessageFlags;
use crate::identifier::{AttachmentId, ConversationId, LabelId, MessageId};
use crate::mime::MimeType;
use crate::system_label::SystemLabel;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MessageMetadata {
    #[serde(rename = "ID", default)]
    pub id: MessageId,
    #[serde(rename = "ConversationID", default)]
    pub conversation_id: ConversationId,
    #[serde(rename = "AddressID", default)]
    pub address_id: AddressId,
    #[serde(rename = "Subject", default)]
    pub subject: String,
    #[serde(rename = "Sender", default)]
    pub sender: MailAddress,
    #[serde(rename = "ToList", default)]
    pub to: Vec<MailAddress>,
    #[serde(rename = "CCList", default)]
    pub cc: Vec<MailAddress>,
    #[serde(rename = "BCCList", default)]
    pub bcc: Vec<MailAddress>,
    #[serde(rename = "ReplyTos", default)]
    pub reply_tos: Vec<MailAddress>,
    #[serde(rename = "LabelIDs", default)]
    pub label_ids: Vec<LabelId>,
    #[serde(rename = "ExternalID", default)]
    pub external_id: Option<String>,
    #[serde(rename = "Flags", default)]
    pub flags: MessageFlags,
    #[serde(rename = "Time", default, with = "rikka_proton_api::unix_seconds")]
    pub time: Timestamp,
    #[serde(rename = "Size", default)]
    pub size: i64,
    #[serde(rename = "Order", default)]
    pub order: i64,
    #[serde(
        rename = "ExpirationTime",
        default,
        with = "rikka_proton_api::unix_seconds"
    )]
    pub expiration_time: Timestamp,
    #[serde(rename = "NumAttachments", default)]
    pub attachment_count: i32,
    #[serde(rename = "Unread", default, with = "rikka_proton_api::flag")]
    pub unread: bool,
    #[serde(rename = "IsReplied", default, with = "rikka_proton_api::flag")]
    pub replied: bool,
    #[serde(rename = "IsRepliedAll", default, with = "rikka_proton_api::flag")]
    pub replied_all: bool,
    #[serde(rename = "IsForwarded", default, with = "rikka_proton_api::flag")]
    pub forwarded: bool,
}

impl MessageMetadata {
    #[must_use]
    pub fn is_draft(&self) -> bool {
        self.flags.is_draft()
    }

    #[must_use]
    pub fn is_starred(&self) -> bool {
        self.has_label(&SystemLabel::Starred.id())
    }

    #[must_use]
    pub fn has_label(&self, label: &LabelId) -> bool {
        self.label_ids.contains(label)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Message {
    #[serde(flatten)]
    pub metadata: MessageMetadata,
    #[serde(default)]
    pub body: String,
    #[serde(rename = "MIMEType", default)]
    pub mime_type: MimeType,
    #[serde(default)]
    pub header: String,
    #[serde(default)]
    pub parsed_headers: BTreeMap<String, Value>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

impl Message {
    #[must_use]
    pub fn id(&self) -> &MessageId {
        &self.metadata.id
    }

    #[must_use]
    pub fn address_id(&self) -> &AddressId {
        &self.metadata.address_id
    }

    #[must_use]
    pub fn subject(&self) -> &str {
        &self.metadata.subject
    }

    #[must_use]
    pub fn sender(&self) -> &MailAddress {
        &self.metadata.sender
    }

    #[must_use]
    pub fn attachment(&self, id: &AttachmentId) -> Option<&Attachment> {
        self.attachments
            .iter()
            .find(|attachment| attachment.id() == id)
    }
}
