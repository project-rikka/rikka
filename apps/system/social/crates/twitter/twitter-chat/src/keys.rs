use std::collections::HashMap;

use p256::SecretKey;
use p256::ecdsa::{SigningKey, VerifyingKey};
use p256::elliptic_curve::sec1::ToSec1Point;
use zeroize::Zeroizing;

use crate::contents::{self, Entry, ReplyPreview};
use crate::crypto::{self, KEY_LENGTH, SymmetricKey};
use crate::error::{Error, Result};
use crate::events::{
    Detail, Event, MessageCreate, Signature, encode_base64, encode_base64_unpadded,
    message_create_fields, signature_fields,
};
use crate::thrift::{self, Fields, Value};

const SEND_SIGNATURE_VERSION: &str = "7";
const SUFFIX_FROM: i64 = 9;
const CONTENTS_VERSION_FROM: i64 = 10;
const MIN_SIGNATURE_VERSION: i64 = 2;
const MAX_SIGNATURE_VERSION: i64 = 11;
const PRIVATE_BLOB: usize = 64;
const READ_DETAIL: i16 = 12;
const KEY_CHANGE_DETAIL: i16 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipient {
    pub user: String,
    pub key_version: String,
    pub identity_key: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrappedKey {
    pub user: String,
    pub wrapped_key: String,
    pub public_key_version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedAction {
    pub message_id: String,
    pub encoded_detail: String,
    pub signature: String,
    pub signature_version: String,
    pub public_key_version: String,
    pub signing_public_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChange {
    pub conversation: String,
    pub version: String,
    pub participants: Vec<WrappedKey>,
    pub signature: SignedAction,
}

pub struct Identity {
    user: String,
    key_version: String,
    identity: SecretKey,
    signing: SigningKey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    pub message_id: String,
    pub conversation: String,
    pub encoded_create_event: String,
    pub encoded_signature: String,
    pub event: Event,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub entry: Entry,
    pub verified: Option<bool>,
}

pub struct Keys {
    identity: Identity,
    conversations: HashMap<String, HashMap<String, SymmetricKey>>,
}

impl Identity {
    pub fn from_blob(
        user: impl Into<String>,
        key_version: impl Into<String>,
        blob: &[u8],
    ) -> Result<Identity> {
        if blob.len() < PRIVATE_BLOB {
            return Err(Error::InvalidKey("the recovered key blob is too short"));
        }
        let identity = SecretKey::from_slice(&blob[..32])
            .map_err(|_| Error::InvalidKey("bad identity key"))?;
        let signing = SigningKey::from_slice(&blob[32..PRIVATE_BLOB])
            .map_err(|_| Error::InvalidKey("bad signing key"))?;
        Ok(Identity {
            user: user.into(),
            key_version: key_version.into(),
            identity,
            signing,
        })
    }

    #[must_use]
    pub fn user(&self) -> &str {
        &self.user
    }

    #[must_use]
    pub fn key_version(&self) -> &str {
        &self.key_version
    }

    #[must_use]
    pub fn identity_public_key(&self) -> Vec<u8> {
        self.identity
            .public_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec()
    }

    #[must_use]
    pub fn signing_public_key(&self) -> Vec<u8> {
        VerifyingKey::from(&self.signing)
            .as_affine()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec()
    }

    fn sign(&self, payload: &str) -> SignedParts {
        SignedParts {
            signature: crypto::sign(&self.signing, payload).to_vec(),
            signing_public_key: self.signing_public_key(),
        }
    }
}

struct SignedParts {
    signature: Vec<u8>,
    signing_public_key: Vec<u8>,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Identity")
            .field("user", &self.user)
            .field("key_version", &self.key_version)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Keys")
            .field("identity", &self.identity)
            .field("conversations", &self.conversations.len())
            .finish()
    }
}

#[must_use]
pub fn canonical_conversation(id: &str) -> String {
    if let Some((first, second)) = id.split_once([':', '-'])
        && let (Ok(first), Ok(second)) = (first.parse::<u64>(), second.parse::<u64>())
    {
        let (low, high) = if first <= second {
            (first, second)
        } else {
            (second, first)
        };
        return format!("{low}:{high}");
    }
    id.to_owned()
}

fn integer(text: Option<&str>) -> String {
    text.and_then(|text| text.parse::<i64>().ok())
        .map_or_else(|| "null".to_owned(), |value| value.to_string())
}

#[must_use]
pub fn message_payload(event: &Event, create: &MessageCreate, version: i64) -> Option<String> {
    let parts = [
        "MessageCreateEvent".to_owned(),
        event.message_id.clone(),
        event.sender.clone(),
        canonical_conversation(&event.conversation),
        integer(create.key_version.as_deref()),
        encode_base64_unpadded(&create.contents),
    ];
    if parts.iter().any(|part| part.contains(',')) {
        return None;
    }
    let mut payload = parts.join(",");
    if version >= CONTENTS_VERSION_FROM {
        payload.push(',');
        if create.contents_version > 0 {
            payload.push_str(&create.contents_version.to_string());
        } else {
            payload.push_str("null");
        }
    }
    if version >= SUFFIX_FROM {
        payload.push_str(&format!(",signature_version={version}"));
    }
    Some(payload)
}

#[must_use]
pub fn new_message_id() -> String {
    let mut bytes = crypto::random_bytes::<16>();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

impl Keys {
    #[must_use]
    pub fn new(identity: Identity) -> Keys {
        Keys {
            identity,
            conversations: HashMap::new(),
        }
    }

    #[must_use]
    pub fn user(&self) -> &str {
        self.identity.user()
    }

    pub fn absorb(&mut self, event: &Event) -> bool {
        let Detail::KeyChange(change) = &event.detail else {
            return false;
        };
        let Some(own) = change
            .participants
            .iter()
            .find(|participant| participant.user == self.identity.user)
        else {
            return false;
        };
        match crypto::ecies_open(&self.identity.identity, &own.wrapped_key) {
            Ok(key) => match crypto::symmetric_key(&key) {
                Ok(key) => {
                    self.conversations
                        .entry(canonical_conversation(&event.conversation))
                        .or_default()
                        .insert(change.version.clone(), key);
                    true
                }
                Err(_) => false,
            },
            Err(error) => {
                tracing::debug!("failed to unwrap a conversation key: {error}");
                false
            }
        }
    }

    #[must_use]
    pub fn has_keys(&self, conversation: &str) -> bool {
        self.conversations
            .get(&canonical_conversation(conversation))
            .is_some_and(|keys| !keys.is_empty())
    }

    #[must_use]
    pub fn latest_version(&self, conversation: &str) -> Option<String> {
        self.conversations
            .get(&canonical_conversation(conversation))?
            .keys()
            .max_by_key(|version| version.parse::<i64>().unwrap_or(i64::MIN))
            .cloned()
    }

    fn key(&self, conversation: &str, version: &str) -> Result<&[u8; KEY_LENGTH]> {
        self.conversations
            .get(&canonical_conversation(conversation))
            .and_then(|keys| keys.get(version))
            .map(|key| &**key)
            .ok_or_else(|| Error::MissingKey(version.to_owned()))
    }

    pub fn open(&self, event: &Event, signing_key: Option<&[u8]>) -> Result<Opened> {
        let Detail::Message(create) = &event.detail else {
            return Ok(Opened {
                entry: Entry::Other,
                verified: None,
            });
        };
        let plaintext = match &create.key_version {
            Some(version) => {
                let conversation_key = self.key(&event.conversation, version)?;
                if create.contents_version > 0 {
                    let message_key =
                        crypto::message_key(conversation_key, &event.sender, &event.message_id);
                    Zeroizing::new(crypto::open(&message_key, &create.contents)?)
                } else {
                    Zeroizing::new(crypto::open(conversation_key, &create.contents)?)
                }
            }
            None => Zeroizing::new(create.contents.clone()),
        };
        let entry = contents::decode(&plaintext)?;
        let verified = signing_key.map(|key| verify(event, create, key));
        Ok(Opened { entry, verified })
    }

    pub fn compose(&self, conversation: &str, contents: &[u8]) -> Result<Outgoing> {
        let canonical = canonical_conversation(conversation);
        let version = self
            .latest_version(&canonical)
            .ok_or_else(|| Error::MissingKey("latest".to_owned()))?;
        let key = self.key(&canonical, &version)?;
        let message_id = new_message_id();
        let create = MessageCreate {
            contents: crypto::seal(key, contents),
            key_version: Some(version),
            contents_version: 0,
            should_notify: true,
        };
        let mut event = Event {
            sequence: String::new(),
            message_id: message_id.clone(),
            sender: self.identity.user.clone(),
            conversation: canonical.clone(),
            created_at_ms: None,
            detail: Detail::Message(create.clone()),
            signature: None,
        };
        let version: i64 = SEND_SIGNATURE_VERSION
            .parse()
            .expect("the send version is numeric");
        let payload = message_payload(&event, &create, version)
            .ok_or(Error::Malformed("a signed field contains a comma"))?;
        let signature = self.signature(&payload);
        let encoded_create_event = encode_base64(&thrift::encode(&message_create_fields(&create)));
        let encoded_signature = encode_base64(&thrift::encode(&signature_fields(&signature)));
        event.signature = Some(signature);
        Ok(Outgoing {
            message_id,
            conversation: canonical,
            encoded_create_event,
            encoded_signature,
            event,
        })
    }

    pub fn compose_text(
        &self,
        conversation: &str,
        text: &str,
        reply: Option<&ReplyPreview>,
    ) -> Result<Outgoing> {
        self.compose(conversation, &contents::encode_text(text, reply))
    }

    pub fn compose_reaction(
        &self,
        conversation: &str,
        target: &str,
        emoji: &str,
        adding: bool,
    ) -> Result<Outgoing> {
        self.compose(
            conversation,
            &contents::encode_reaction(target, emoji, adding),
        )
    }

    pub fn open_file(
        &self,
        conversation: &str,
        message: &crate::history::Message,
        attachment: usize,
        encrypted: &[u8],
    ) -> Result<Vec<u8>> {
        let version = message
            .key_version
            .as_deref()
            .ok_or_else(|| Error::MissingKey("unencrypted".to_owned()))?;
        let conversation_key = self.key(conversation, version)?;
        if message.contents_version == 0 {
            return crate::files::decrypt_file(conversation_key, encrypted);
        }
        let message_key =
            crypto::message_key(conversation_key, &message.sender, &message.message_id);
        let explicit = match &message.body {
            crate::history::Body::Contents(contents) => {
                match contents.attachments.get(attachment) {
                    Some(crate::contents::Attachment::Media(media)) => media.attachment_id.clone(),
                    _ => None,
                }
            }
            _ => None,
        };
        let id = explicit.unwrap_or_else(|| match attachment {
            0 => message.message_id.clone(),
            index => format!("{}#{index}", message.message_id),
        });
        crate::files::decrypt_file(&crypto::attachment_key(&message_key, &id), encrypted)
    }

    fn signature(&self, payload: &str) -> Signature {
        let parts = self.identity.sign(payload);
        Signature {
            signature: parts.signature,
            public_key_version: Some(self.identity.key_version.clone()),
            version: Some(SEND_SIGNATURE_VERSION.to_owned()),
            signing_public_key: Some(parts.signing_public_key),
        }
    }

    pub fn mark_read(&self, conversation: &str, seen_until: &str, at_ms: i64) -> Result<String> {
        let canonical = canonical_conversation(conversation);
        let message_id = new_message_id();
        let payload = [
            "MarkConversationReadEvent",
            &message_id,
            &self.identity.user,
            &canonical,
            seen_until,
            &at_ms.to_string(),
        ];
        if payload.iter().any(|part| part.contains(',')) {
            return Err(Error::Malformed("a signed field contains a comma"));
        }
        let signature = self.signature(&payload.join(","));
        let detail = Fields::new().with(
            READ_DETAIL,
            Value::Struct(
                Fields::new()
                    .with(1, Value::string(seen_until))
                    .with(2, Value::I64(at_ms)),
            ),
        );
        let event = Fields::new()
            .with(2, Value::string(message_id))
            .with(3, Value::string(self.identity.user.clone()))
            .with(4, Value::string(canonical))
            .with(7, Value::Struct(detail))
            .with(9, Value::Struct(signature_fields(&signature)));
        Ok(encode_base64(&thrift::encode(&event)))
    }

    pub fn start(
        &mut self,
        conversation: &str,
        recipients: &[Recipient],
        version: &str,
    ) -> Result<KeyChange> {
        let canonical = canonical_conversation(conversation);
        let key = Zeroizing::new(crypto::random_bytes::<KEY_LENGTH>());
        let participants = recipients
            .iter()
            .map(|recipient| {
                let public = crypto::public_key(&recipient.identity_key)?;
                Ok(WrappedKey {
                    user: recipient.user.clone(),
                    wrapped_key: encode_base64(&crypto::ecies_seal(&public, &key[..])?),
                    public_key_version: recipient.key_version.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let message_id = new_message_id();
        let key_text = Zeroizing::new(encode_base64_unpadded(&key[..]));
        let payload = Zeroizing::new(
            [
                "ConversationKeyChangeEvent",
                &message_id,
                &self.identity.user,
                &canonical,
                version,
                &key_text,
            ]
            .join(","),
        );
        if [&message_id, &canonical, version]
            .iter()
            .any(|part| part.contains(','))
        {
            return Err(Error::Malformed("a signed field contains a comma"));
        }
        let parts = self.identity.sign(&payload);
        let keys: Vec<Value> = participants
            .iter()
            .map(|participant| {
                Value::Struct(
                    Fields::new()
                        .with(1, Value::string(participant.user.clone()))
                        .with(2, Value::string(participant.wrapped_key.clone()))
                        .with(3, Value::string(participant.public_key_version.clone())),
                )
            })
            .collect();
        let detail = Fields::new().with(
            KEY_CHANGE_DETAIL,
            Value::Struct(
                Fields::new()
                    .with(1, Value::string(version))
                    .with(2, Value::List(keys))
                    .with(5, Value::Bool(false)),
            ),
        );
        self.conversations
            .entry(canonical.clone())
            .or_default()
            .insert(version.to_owned(), crypto::symmetric_key(&key[..])?);
        Ok(KeyChange {
            conversation: canonical,
            version: version.to_owned(),
            participants,
            signature: SignedAction {
                message_id,
                encoded_detail: encode_base64(&thrift::encode(&detail)),
                signature: encode_base64_unpadded(&parts.signature),
                signature_version: SEND_SIGNATURE_VERSION.to_owned(),
                public_key_version: self.identity.key_version.clone(),
                signing_public_key: encode_base64(&parts.signing_public_key),
            },
        })
    }
}

fn verify(event: &Event, create: &MessageCreate, signing_key: &[u8]) -> bool {
    let Some(signature) = &event.signature else {
        return false;
    };
    let Some(version) = signature
        .version
        .as_deref()
        .and_then(|version| version.parse::<i64>().ok())
    else {
        return false;
    };
    if !(MIN_SIGNATURE_VERSION..=MAX_SIGNATURE_VERSION).contains(&version) {
        return false;
    }
    let Some(payload) = message_payload(event, create, version) else {
        return false;
    };
    crypto::verify(signing_key, &payload, &signature.signature).is_ok()
}
