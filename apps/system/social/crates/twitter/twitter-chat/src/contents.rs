use crate::error::Result;
use crate::thrift::{self, Fields, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Message(Contents),
    ReactionAdd { target: String, emoji: String },
    ReactionRemove { target: String, emoji: String },
    Edit { target: String, text: String },
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub reply: Option<ReplyPreview>,
    pub forwarded: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attachment {
    Media(MediaAttachment),
    Post {
        id: Option<String>,
        url: Option<String>,
    },
    Link {
        url: String,
        title: Option<String>,
    },
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaAttachment {
    pub hash_key: String,
    pub kind: MediaType,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub duration_ms: Option<i64>,
    pub filename: Option<String>,
    pub attachment_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaType {
    Image,
    Gif,
    Video,
    Audio,
    File,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplyPreview {
    pub sender: Option<i64>,
    pub text: Option<String>,
    pub sequence: Option<String>,
    pub message_id: Option<String>,
    pub sender_name: Option<String>,
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Entry> {
    let holder = thrift::decode(bytes)?;
    let Some((id, value)) = holder.structure(1).and_then(Fields::union) else {
        return Ok(Entry::Other);
    };
    let Some(fields) = value.as_struct() else {
        return Ok(Entry::Other);
    };
    Ok(match id {
        1 => Entry::Message(contents(fields)),
        2 => Entry::ReactionAdd {
            target: fields.string(1).unwrap_or_default(),
            emoji: fields.string(2).unwrap_or_default(),
        },
        3 => Entry::ReactionRemove {
            target: fields.string(1).unwrap_or_default(),
            emoji: fields.string(2).unwrap_or_default(),
        },
        4 => Entry::Edit {
            target: fields.string(1).unwrap_or_default(),
            text: fields.string(2).unwrap_or_default(),
        },
        _ => Entry::Other,
    })
}

fn contents(fields: &Fields) -> Contents {
    Contents {
        text: fields.string(1).unwrap_or_default(),
        attachments: fields.list(3).iter().map(attachment).collect(),
        reply: fields.structure(4).map(|preview| ReplyPreview {
            sender: preview.integer(1),
            text: preview.string(2),
            sequence: preview.string(6),
            message_id: preview.string(7),
            sender_name: preview.string(5),
        }),
        forwarded: fields
            .structure(6)
            .and_then(|forwarded| forwarded.string(1)),
    }
}

fn attachment(value: &Value) -> Attachment {
    let Some((id, inner)) = value.as_struct().and_then(Fields::union) else {
        return Attachment::Other;
    };
    let Some(fields) = inner.as_struct() else {
        return Attachment::Other;
    };
    match id {
        1 => match fields.string(1) {
            Some(hash_key) => Attachment::Media(MediaAttachment {
                hash_key,
                kind: match fields.integer(3) {
                    Some(2) => MediaType::Gif,
                    Some(3) => MediaType::Video,
                    Some(4) => MediaType::Audio,
                    Some(5) => MediaType::File,
                    _ => MediaType::Image,
                },
                width: fields
                    .structure(2)
                    .and_then(|dimensions| dimensions.integer(1)),
                height: fields
                    .structure(2)
                    .and_then(|dimensions| dimensions.integer(2)),
                duration_ms: fields.integer(4),
                filename: fields.string(6),
                attachment_id: fields.string(7),
            }),
            None => Attachment::Other,
        },
        2 => Attachment::Post {
            id: fields.string(1),
            url: fields.string(2),
        },
        3 => match fields.string(1) {
            Some(url) => Attachment::Link {
                url,
                title: fields.string(4),
            },
            None => Attachment::Other,
        },
        _ => Attachment::Other,
    }
}

#[must_use]
pub(crate) fn encode_text(text: &str, reply: Option<&ReplyPreview>) -> Vec<u8> {
    let mut message = Fields::new().with(1, Value::string(text));
    if let Some(reply) = reply {
        message.set(
            4,
            Value::Struct(
                Fields::new()
                    .with(1, reply.sender.map(Value::I64))
                    .with(2, reply.text.clone().map(Value::string))
                    .with(5, reply.sender_name.clone().map(Value::string))
                    .with(6, reply.sequence.clone().map(Value::string))
                    .with(7, reply.message_id.clone().map(Value::string)),
            ),
        );
    }
    let contents = Fields::new().with(1, Value::Struct(message));
    thrift::encode(&Fields::new().with(1, Value::Struct(contents)))
}

#[must_use]
pub(crate) fn encode_reaction(target: &str, emoji: &str, adding: bool) -> Vec<u8> {
    let reaction = Fields::new()
        .with(1, Value::string(target))
        .with(2, Value::string(emoji));
    let contents = Fields::new().with(if adding { 2 } else { 3 }, Value::Struct(reaction));
    thrift::encode(&Fields::new().with(1, Value::Struct(contents)))
}
