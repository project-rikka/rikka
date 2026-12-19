use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};

use crate::error::{Error, Result};
use crate::thrift::{self, Fields, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub sequence: String,
    pub message_id: String,
    pub sender: String,
    pub conversation: String,
    pub created_at_ms: Option<i64>,
    pub detail: Detail,
    pub signature: Option<Signature>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    Message(MessageCreate),
    KeyChange(KeyChange),
    Delete { sequences: Vec<String> },
    ConversationDelete,
    Read { until: String, at_ms: Option<i64> },
    Group(GroupChange),
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageCreate {
    pub contents: Vec<u8>,
    pub key_version: Option<String>,
    pub contents_version: i64,
    pub should_notify: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChange {
    pub version: String,
    pub participants: Vec<ParticipantKey>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParticipantKey {
    pub user: String,
    pub wrapped_key: Vec<u8>,
    pub public_key_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupChange {
    Create {
        members: Vec<String>,
        title: Option<String>,
    },
    Title(Option<String>),
    MembersAdded(Vec<String>),
    MembersRemoved(Vec<String>),
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub signature: Vec<u8>,
    pub public_key_version: Option<String>,
    pub version: Option<String>,
    pub signing_public_key: Option<Vec<u8>>,
}

pub fn decode_base64(text: &str) -> Result<Vec<u8>> {
    let trimmed = text.trim().trim_end_matches('=');
    STANDARD_NO_PAD
        .decode(trimmed)
        .map_err(|_| Error::Malformed("bad base64"))
}

#[must_use]
pub fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

#[must_use]
pub(crate) fn encode_base64_unpadded(bytes: &[u8]) -> String {
    STANDARD_NO_PAD.encode(bytes)
}

pub fn decode_event_base64(encoded: &str) -> Result<Event> {
    decode_event(&decode_base64(encoded)?)
}

pub fn decode_event(bytes: &[u8]) -> Result<Event> {
    let fields = thrift::decode(bytes)?;
    event_from(&fields)
}

pub(crate) fn event_from(fields: &Fields) -> Result<Event> {
    let detail = fields
        .structure(7)
        .and_then(Fields::union)
        .map_or(Detail::Other, |(id, value)| detail(id, value));
    Ok(Event {
        sequence: fields.string(1).unwrap_or_default(),
        message_id: fields.string(2).unwrap_or_default(),
        sender: fields
            .string(3)
            .ok_or(Error::Malformed("event without a sender"))?,
        conversation: fields.string(4).unwrap_or_default(),
        created_at_ms: fields.string(6).and_then(|at| at.parse().ok()),
        detail,
        signature: fields.structure(9).map(signature),
    })
}

fn strings(values: &[Value]) -> Vec<String> {
    values
        .iter()
        .filter_map(|value| value.as_str().map(str::to_owned))
        .collect()
}

fn detail(id: i16, value: &Value) -> Detail {
    let Some(fields) = value.as_struct() else {
        return Detail::Other;
    };
    match id {
        1 => Detail::Message(MessageCreate {
            contents: fields.binary(100).map(<[u8]>::to_vec).unwrap_or_default(),
            key_version: fields.string(101),
            contents_version: fields.integer(112).unwrap_or(0),
            should_notify: fields.boolean(102).unwrap_or(true),
        }),
        3 => Detail::KeyChange(KeyChange {
            version: fields.string(1).unwrap_or_default(),
            participants: fields
                .list(2)
                .iter()
                .filter_map(|participant| {
                    let participant = participant.as_struct()?;
                    Some(ParticipantKey {
                        user: participant.string(1)?,
                        wrapped_key: decode_base64(&participant.string(2)?).ok()?,
                        public_key_version: participant.string(3),
                    })
                })
                .collect(),
        }),
        4 => Detail::Group(group(fields)),
        7 => Detail::Delete {
            sequences: strings(fields.list(1)),
        },
        8 => Detail::ConversationDelete,
        12 => Detail::Read {
            until: fields.string(1).unwrap_or_default(),
            at_ms: fields.integer(2),
        },
        _ => Detail::Other,
    }
}

fn group(fields: &Fields) -> GroupChange {
    let Some((id, change)) = fields.structure(1).and_then(Fields::union) else {
        return GroupChange::Other;
    };
    let Some(change) = change.as_struct() else {
        return GroupChange::Other;
    };
    match id {
        1 => GroupChange::Create {
            members: strings(change.list(1)),
            title: change.string(3),
        },
        2 => GroupChange::Title(change.string(1)),
        5 => GroupChange::MembersAdded(strings(change.list(1))),
        7 => GroupChange::MembersRemoved(strings(change.list(1))),
        _ => GroupChange::Other,
    }
}

fn signature(fields: &Fields) -> Signature {
    Signature {
        signature: fields
            .string(1)
            .and_then(|text| decode_base64(&text).ok())
            .unwrap_or_default(),
        public_key_version: fields.string(2),
        version: fields.string(3),
        signing_public_key: fields.string(4).and_then(|text| decode_base64(&text).ok()),
    }
}

#[must_use]
pub(crate) fn message_create_fields(create: &MessageCreate) -> Fields {
    Fields::new()
        .with(100, Value::Binary(create.contents.clone()))
        .with(101, create.key_version.clone().map(Value::string))
        .with(102, Value::Bool(create.should_notify))
        .with(
            112,
            (create.contents_version > 0).then_some(Value::I16(create.contents_version as i16)),
        )
}

#[must_use]
pub(crate) fn signature_fields(signature: &Signature) -> Fields {
    Fields::new()
        .with(
            1,
            Value::string(encode_base64_unpadded(&signature.signature)),
        )
        .with(2, signature.public_key_version.clone().map(Value::string))
        .with(3, signature.version.clone().map(Value::string))
        .with(
            4,
            signature
                .signing_public_key
                .as_deref()
                .map(|key| Value::string(encode_base64(key))),
        )
}
